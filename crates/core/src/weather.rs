//! Launcher weather provider: Open-Meteo geocoding and forecast through an injectable transport.
//!
//! T8 integration API:
//! - [`resolve_city`] resolves a manual city label to a [`WeatherLocation`] with Open-Meteo geocoding.
//! - [`parse_geocoding`] is the pure parser behind it.
//! - [`fetch_forecast`] fetches current conditions and the next [`FORECAST_HOURS`] hourly entries for a
//!   resolved [`WeatherLocation`], explicit [`TemperatureUnit`] and the location's IANA timezone.
//! - [`parse_forecast`] is the pure parser behind it.
//! - [`fetch_weather`] uses a [`WeatherConfig`] read-only: when `location` is set it fetches directly,
//!   otherwise it resolves the non-empty manual `city` first. An empty city returns
//!   [`WeatherError::EmptyCity`] without touching the transport.
//! - [`geocoding_url`] and [`forecast_url`] expose the exact request URLs for inspection/tests.
//! - [`CurlTransport`] is the minimal production GET adapter using the project's `/usr/bin/curl`
//!   precedent with a bounded timeout and response size. Tests inject a mock [`Transport`].
//!
//! This module adds no UI strings, location permission, secrets, polls or app state.

use crate::placeholders::percent_encode;
use crate::widgets::{TemperatureUnit, WeatherConfig, WeatherLocation};
use serde_json::Value;

/// Open-Meteo geocoding endpoint for manual city resolution (no API key, no device location).
pub const GEOCODING_URL: &str = "https://geocoding-api.open-meteo.com/v1/search";
/// Open-Meteo forecast endpoint for current conditions and hourly forecast.
pub const FORECAST_URL: &str = "https://api.open-meteo.com/v1/forecast";
/// Maximum city label length in characters.
pub const MAX_CITY_CHARS: usize = 100;
/// Number of hourly entries returned for the next 24 hours.
pub const FORECAST_HOURS: usize = 24;
/// Production curl timeout in seconds.
pub const REQUEST_TIMEOUT_SECS: u64 = 10;
/// Maximum accepted response body size in bytes.
pub const MAX_RESPONSE_BYTES: usize = 256 * 1024;
const HOUR_SECS: i64 = 3600;

/// UI-friendly weather condition derived from a WMO weather code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeatherCondition {
    Clear,
    MainlyClear,
    PartlyCloudy,
    Overcast,
    Fog,
    Drizzle,
    FreezingDrizzle,
    Rain,
    FreezingRain,
    Snow,
    RainShowers,
    SnowShowers,
    Thunderstorm,
    Unknown,
}

impl WeatherCondition {
    /// Map an Open-Meteo WMO weather code to a stable UI condition kind.
    pub fn from_wmo(code: u8) -> WeatherCondition {
        match code {
            0 => WeatherCondition::Clear,
            1 => WeatherCondition::MainlyClear,
            2 => WeatherCondition::PartlyCloudy,
            3 => WeatherCondition::Overcast,
            45 | 48 => WeatherCondition::Fog,
            51 | 53 | 55 => WeatherCondition::Drizzle,
            56 | 57 => WeatherCondition::FreezingDrizzle,
            61 | 63 | 65 => WeatherCondition::Rain,
            66 | 67 => WeatherCondition::FreezingRain,
            71 | 73 | 75 | 77 => WeatherCondition::Snow,
            80..=82 => WeatherCondition::RainShowers,
            85 | 86 => WeatherCondition::SnowShowers,
            95 | 96 | 99 => WeatherCondition::Thunderstorm,
            _ => WeatherCondition::Unknown,
        }
    }
}

/// Current conditions for the resolved location.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurrentWeather {
    /// Unix seconds (UTC) of the current observation.
    pub time: i64,
    /// Temperature in the requested [`Weather::unit`].
    pub temperature: f64,
    pub condition: WeatherCondition,
}

/// One hourly forecast entry within the next 24-hour window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HourlyForecast {
    /// Unix seconds (UTC) of the forecast hour (Open-Meteo `timeformat=unixtime`).
    pub time: i64,
    /// Temperature in the requested [`Weather::unit`].
    pub temperature: f64,
    pub condition: WeatherCondition,
}

/// Current conditions and the next 24 hours of hourly entries for a resolved location.
#[derive(Debug, Clone, PartialEq)]
pub struct Weather {
    pub location: WeatherLocation,
    pub unit: TemperatureUnit,
    pub current: CurrentWeather,
    pub hourly: Vec<HourlyForecast>,
}

/// Typed weather provider errors; no rendered/localized UI strings live here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherError {
    /// City is empty or whitespace only.
    EmptyCity,
    /// City is too long or contains control characters.
    InvalidCity,
    /// Geocoding returned no matches.
    NoMatches,
    /// Transport could not reach the service or timed out.
    Offline,
    /// Service answered HTTP 429.
    RateLimited,
    /// Service answered a non-200, non-429 HTTP status.
    Http(u16),
    /// Response was missing, malformed, oversized, or had invalid values.
    Parse,
}

/// Response returned by a [`Transport`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

/// Transport failures that are not HTTP statuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportError {
    Offline,
    ResponseTooLarge,
}

/// Injectable GET transport used by the weather provider.
pub trait Transport {
    fn get(&self, url: &str) -> Result<HttpResponse, TransportError>;
}

/// Minimal production GET adapter following the project's `/usr/bin/curl` precedent.
#[derive(Debug, Clone, Copy, Default)]
pub struct CurlTransport;

fn curl_args(url: &str) -> Vec<String> {
    vec![
        "-sS".into(),
        "--location".into(),
        "--proto".into(),
        "=https".into(),
        "--max-time".into(),
        REQUEST_TIMEOUT_SECS.to_string(),
        "--max-filesize".into(),
        MAX_RESPONSE_BYTES.to_string(),
        "--write-out".into(),
        "\n%{http_code}".into(),
        url.into(),
    ]
}

impl Transport for CurlTransport {
    fn get(&self, url: &str) -> Result<HttpResponse, TransportError> {
        let out = std::process::Command::new("/usr/bin/curl")
            .args(curl_args(url))
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|_| TransportError::Offline)?;
        if !out.status.success() {
            return Err(if out.status.code() == Some(63) { TransportError::ResponseTooLarge } else { TransportError::Offline });
        }
        if out.stdout.len() > MAX_RESPONSE_BYTES + 16 {
            return Err(TransportError::ResponseTooLarge);
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let (body, status) = crate::update::split_status(&text);
        if body.len() > MAX_RESPONSE_BYTES {
            return Err(TransportError::ResponseTooLarge);
        }
        Ok(HttpResponse { status, body: body.to_string() })
    }
}

/// Validate a manual city label, returning its trimmed form.
pub fn validate_city(city: &str) -> Result<&str, WeatherError> {
    let trimmed = city.trim();
    if trimmed.is_empty() {
        return Err(WeatherError::EmptyCity);
    }
    if trimmed.chars().count() > MAX_CITY_CHARS || trimmed.chars().any(char::is_control) {
        return Err(WeatherError::InvalidCity);
    }
    Ok(trimmed)
}

fn validate_location(location: &WeatherLocation) -> Result<(), WeatherError> {
    if !location.latitude.is_finite() || !(-90.0..=90.0).contains(&location.latitude) {
        return Err(WeatherError::Parse);
    }
    if !location.longitude.is_finite() || !(-180.0..=180.0).contains(&location.longitude) {
        return Err(WeatherError::Parse);
    }
    let timezone = location.timezone.trim();
    if timezone.is_empty() || timezone != location.timezone || timezone.parse::<chrono_tz::Tz>().is_err() {
        return Err(WeatherError::Parse);
    }
    Ok(())
}

/// Build the Open-Meteo geocoding request URL for `city`.
pub fn geocoding_url(city: &str) -> Result<String, WeatherError> {
    let city = validate_city(city)?;
    Ok(format!("{GEOCODING_URL}?name={}&count=1&format=json", percent_encode(city)))
}

/// Build the Open-Meteo forecast request URL for a resolved location and explicit unit/timezone.
pub fn forecast_url(location: &WeatherLocation, unit: TemperatureUnit) -> Result<String, WeatherError> {
    validate_location(location)?;
    let unit = match unit {
        TemperatureUnit::Celsius => "celsius",
        TemperatureUnit::Fahrenheit => "fahrenheit",
    };
    let timezone = percent_encode(&location.timezone);
    Ok(format!(
        "{FORECAST_URL}?latitude={}&longitude={}&current=temperature_2m,weather_code&hourly=temperature_2m,weather_code&temperature_unit={unit}&timezone={timezone}&timeformat=unixtime",
        location.latitude, location.longitude
    ))
}

fn get_json(transport: &dyn Transport, url: &str) -> Result<String, WeatherError> {
    let response = transport.get(url).map_err(|error| match error {
        TransportError::Offline => WeatherError::Offline,
        TransportError::ResponseTooLarge => WeatherError::Parse,
    })?;
    match response.status {
        200 => {
            if response.body.len() > MAX_RESPONSE_BYTES {
                Err(WeatherError::Parse)
            } else {
                Ok(response.body)
            }
        }
        429 => Err(WeatherError::RateLimited),
        status => Err(WeatherError::Http(status)),
    }
}

/// Parse an Open-Meteo geocoding response, taking the first match.
pub fn parse_geocoding(json: &str) -> Result<WeatherLocation, WeatherError> {
    let root: Value = serde_json::from_str(json).map_err(|_| WeatherError::Parse)?;
    let obj = root.as_object().ok_or(WeatherError::Parse)?;
    if obj.get("error").and_then(Value::as_bool) == Some(true) {
        return Err(WeatherError::Parse);
    }
    let results = match obj.get("results") {
        Some(Value::Array(items)) => items,
        Some(Value::Null) | None => return Err(WeatherError::NoMatches),
        Some(_) => return Err(WeatherError::Parse),
    };
    let first = results.first().ok_or(WeatherError::NoMatches)?;
    let item = first.as_object().ok_or(WeatherError::Parse)?;
    let latitude =
        item.get("latitude").and_then(Value::as_f64).filter(|v| v.is_finite() && (-90.0..=90.0).contains(v)).ok_or(WeatherError::Parse)?;
    let longitude = item
        .get("longitude")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && (-180.0..=180.0).contains(v))
        .ok_or(WeatherError::Parse)?;
    let timezone = item.get("timezone").and_then(Value::as_str).map(str::trim).filter(|tz| !tz.is_empty()).ok_or(WeatherError::Parse)?;
    if timezone.parse::<chrono_tz::Tz>().is_err() {
        return Err(WeatherError::Parse);
    }
    Ok(WeatherLocation { latitude, longitude, timezone: timezone.to_string() })
}

impl WeatherLocation {
    /// Format a Unix timestamp as `HH:MM` in this location's IANA time zone.
    /// Returns `None` for an out-of-range timestamp or an invalid timezone name.
    pub fn hour_label(&self, timestamp: i64) -> Option<String> {
        let timezone = self.timezone.parse::<chrono_tz::Tz>().ok()?;
        let instant = chrono::DateTime::<chrono::Utc>::from_timestamp(timestamp, 0)?;
        Some(instant.with_timezone(&timezone).format("%H:%M").to_string())
    }
}

/// Resolve a manual city via Open-Meteo geocoding.
pub fn resolve_city(transport: &dyn Transport, city: &str) -> Result<WeatherLocation, WeatherError> {
    let url = geocoding_url(city)?;
    let body = get_json(transport, &url)?;
    parse_geocoding(&body)
}

fn field_i64(obj: &serde_json::Map<String, Value>, key: &str) -> Result<i64, WeatherError> {
    obj.get(key).and_then(Value::as_i64).ok_or(WeatherError::Parse)
}

fn field_f64(obj: &serde_json::Map<String, Value>, key: &str) -> Result<f64, WeatherError> {
    obj.get(key).and_then(Value::as_f64).filter(|v| v.is_finite()).ok_or(WeatherError::Parse)
}

fn field_wmo(obj: &serde_json::Map<String, Value>, key: &str) -> Result<u8, WeatherError> {
    let code = obj.get(key).and_then(Value::as_i64).ok_or(WeatherError::Parse)?;
    u8::try_from(code).map_err(|_| WeatherError::Parse)
}

fn field_array<'a>(obj: &'a serde_json::Map<String, Value>, key: &str) -> Result<&'a Vec<Value>, WeatherError> {
    obj.get(key).and_then(Value::as_array).ok_or(WeatherError::Parse)
}

/// Parse an Open-Meteo forecast response into current conditions and the next 24 hourly entries.
pub fn parse_forecast(json: &str, location: &WeatherLocation, unit: TemperatureUnit, now: i64) -> Result<Weather, WeatherError> {
    validate_location(location)?;
    let root: Value = serde_json::from_str(json).map_err(|_| WeatherError::Parse)?;
    let obj = root.as_object().ok_or(WeatherError::Parse)?;
    if obj.get("error").and_then(Value::as_bool) == Some(true) {
        return Err(WeatherError::Parse);
    }
    let current_obj = obj.get("current").and_then(Value::as_object).ok_or(WeatherError::Parse)?;
    let current = CurrentWeather {
        time: field_i64(current_obj, "time")?,
        temperature: field_f64(current_obj, "temperature_2m")?,
        condition: WeatherCondition::from_wmo(field_wmo(current_obj, "weather_code")?),
    };
    let hourly_obj = obj.get("hourly").and_then(Value::as_object).ok_or(WeatherError::Parse)?;
    let times = field_array(hourly_obj, "time")?;
    let temperatures = field_array(hourly_obj, "temperature_2m")?;
    let codes = field_array(hourly_obj, "weather_code")?;
    if times.len() != temperatures.len() || times.len() != codes.len() {
        return Err(WeatherError::Parse);
    }
    let end = now.checked_add(FORECAST_HOURS as i64 * HOUR_SECS).unwrap_or(i64::MAX);
    let mut hourly = Vec::new();
    for ((time, temperature), code) in times.iter().zip(temperatures).zip(codes) {
        let time = time.as_i64().ok_or(WeatherError::Parse)?;
        let temperature = temperature.as_f64().filter(|v| v.is_finite()).ok_or(WeatherError::Parse)?;
        let code = code.as_i64().and_then(|n| u8::try_from(n).ok()).ok_or(WeatherError::Parse)?;
        if time >= now && time < end && hourly.len() < FORECAST_HOURS {
            hourly.push(HourlyForecast { time, temperature, condition: WeatherCondition::from_wmo(code) });
        }
    }
    Ok(Weather { location: location.clone(), unit, current, hourly })
}

/// Fetch current conditions and the next 24 hourly entries for a resolved location.
pub fn fetch_forecast(
    transport: &dyn Transport,
    location: &WeatherLocation,
    unit: TemperatureUnit,
    now: i64,
) -> Result<Weather, WeatherError> {
    let url = forecast_url(location, unit)?;
    let body = get_json(transport, &url)?;
    parse_forecast(&body, location, unit, now)
}

/// Fetch weather for a persisted configuration without mutating it.
pub fn fetch_weather(transport: &dyn Transport, config: &WeatherConfig, now: i64) -> Result<Weather, WeatherError> {
    validate_city(&config.city)?;
    let location = match &config.location {
        Some(location) => location.clone(),
        None => resolve_city(transport, &config.city)?,
    };
    fetch_forecast(transport, &location, config.unit, now)
}

/// One curated city entry for the Weather widget configuration screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CityEntry {
    /// Canonical city value stored in settings and resolved through Open-Meteo geocoding.
    pub city: &'static str,
    /// English display name.
    pub name_en: &'static str,
    /// Spanish display name.
    pub name_es: &'static str,
    /// English country name.
    pub country_en: &'static str,
    /// Spanish country name.
    pub country_es: &'static str,
    /// Extra search aliases (local names, common spellings).
    pub aliases: &'static [&'static str],
}

/// Curated popular-first major world cities for the Weather widget screen, including
/// Spanish-speaking, European, North American, Asian, African and Oceanian hubs.
pub static CITY_CATALOG: &[CityEntry] = &[
    CityEntry { city: "Madrid", name_en: "Madrid", name_es: "Madrid", country_en: "Spain", country_es: "España", aliases: &[] },
    CityEntry { city: "Barcelona", name_en: "Barcelona", name_es: "Barcelona", country_en: "Spain", country_es: "España", aliases: &[] },
    CityEntry { city: "Valencia", name_en: "Valencia", name_es: "Valencia", country_en: "Spain", country_es: "España", aliases: &[] },
    CityEntry {
        city: "Sevilla", name_en: "Seville", name_es: "Sevilla", country_en: "Spain", country_es: "España", aliases: &["Seville"]
    },
    CityEntry { city: "Málaga", name_en: "Malaga", name_es: "Málaga", country_en: "Spain", country_es: "España", aliases: &["Malaga"] },
    CityEntry { city: "Bilbao", name_en: "Bilbao", name_es: "Bilbao", country_en: "Spain", country_es: "España", aliases: &[] },
    CityEntry {
        city: "Ciudad de México",
        name_en: "Mexico City",
        name_es: "Ciudad de México",
        country_en: "Mexico",
        country_es: "México",
        aliases: &["CDMX"],
    },
    CityEntry {
        city: "Guadalajara",
        name_en: "Guadalajara",
        name_es: "Guadalajara",
        country_en: "Mexico",
        country_es: "México",
        aliases: &[],
    },
    CityEntry { city: "Monterrey", name_en: "Monterrey", name_es: "Monterrey", country_en: "Mexico", country_es: "México", aliases: &[] },
    CityEntry {
        city: "Buenos Aires",
        name_en: "Buenos Aires",
        name_es: "Buenos Aires",
        country_en: "Argentina",
        country_es: "Argentina",
        aliases: &[],
    },
    CityEntry { city: "Córdoba", name_en: "Cordoba", name_es: "Córdoba", country_en: "Argentina", country_es: "Argentina", aliases: &[] },
    CityEntry { city: "Bogotá", name_en: "Bogota", name_es: "Bogotá", country_en: "Colombia", country_es: "Colombia", aliases: &[] },
    CityEntry {
        city: "Medellín", name_en: "Medellin", name_es: "Medellín", country_en: "Colombia", country_es: "Colombia", aliases: &[]
    },
    CityEntry { city: "Lima", name_en: "Lima", name_es: "Lima", country_en: "Peru", country_es: "Perú", aliases: &[] },
    CityEntry { city: "Santiago", name_en: "Santiago", name_es: "Santiago", country_en: "Chile", country_es: "Chile", aliases: &[] },
    CityEntry { city: "Caracas", name_en: "Caracas", name_es: "Caracas", country_en: "Venezuela", country_es: "Venezuela", aliases: &[] },
    CityEntry { city: "Quito", name_en: "Quito", name_es: "Quito", country_en: "Ecuador", country_es: "Ecuador", aliases: &[] },
    CityEntry {
        city: "Havana",
        name_en: "Havana",
        name_es: "La Habana",
        country_en: "Cuba",
        country_es: "Cuba",
        aliases: &["La Habana", "Habana"],
    },
    CityEntry {
        city: "Santo Domingo",
        name_en: "Santo Domingo",
        name_es: "Santo Domingo",
        country_en: "Dominican Republic",
        country_es: "República Dominicana",
        aliases: &[],
    },
    CityEntry {
        city: "Montevideo",
        name_en: "Montevideo",
        name_es: "Montevideo",
        country_en: "Uruguay",
        country_es: "Uruguay",
        aliases: &[],
    },
    CityEntry { city: "São Paulo", name_en: "Sao Paulo", name_es: "São Paulo", country_en: "Brazil", country_es: "Brasil", aliases: &[] },
    CityEntry {
        city: "Rio de Janeiro",
        name_en: "Rio de Janeiro",
        name_es: "Rio de Janeiro",
        country_en: "Brazil",
        country_es: "Brasil",
        aliases: &[],
    },
    CityEntry {
        city: "New York",
        name_en: "New York",
        name_es: "Nueva York",
        country_en: "United States",
        country_es: "Estados Unidos",
        aliases: &["NYC"],
    },
    CityEntry {
        city: "Los Angeles",
        name_en: "Los Angeles",
        name_es: "Los Ángeles",
        country_en: "United States",
        country_es: "Estados Unidos",
        aliases: &[],
    },
    CityEntry {
        city: "Miami",
        name_en: "Miami",
        name_es: "Miami",
        country_en: "United States",
        country_es: "Estados Unidos",
        aliases: &[],
    },
    CityEntry {
        city: "Chicago",
        name_en: "Chicago",
        name_es: "Chicago",
        country_en: "United States",
        country_es: "Estados Unidos",
        aliases: &[],
    },
    CityEntry {
        city: "Houston",
        name_en: "Houston",
        name_es: "Houston",
        country_en: "United States",
        country_es: "Estados Unidos",
        aliases: &[],
    },
    CityEntry {
        city: "San Francisco",
        name_en: "San Francisco",
        name_es: "San Francisco",
        country_en: "United States",
        country_es: "Estados Unidos",
        aliases: &[],
    },
    CityEntry {
        city: "Seattle",
        name_en: "Seattle",
        name_es: "Seattle",
        country_en: "United States",
        country_es: "Estados Unidos",
        aliases: &[],
    },
    CityEntry {
        city: "Boston",
        name_en: "Boston",
        name_es: "Boston",
        country_en: "United States",
        country_es: "Estados Unidos",
        aliases: &[],
    },
    CityEntry { city: "Toronto", name_en: "Toronto", name_es: "Toronto", country_en: "Canada", country_es: "Canadá", aliases: &[] },
    CityEntry { city: "Vancouver", name_en: "Vancouver", name_es: "Vancouver", country_en: "Canada", country_es: "Canadá", aliases: &[] },
    CityEntry {
        city: "London",
        name_en: "London",
        name_es: "Londres",
        country_en: "United Kingdom",
        country_es: "Reino Unido",
        aliases: &[],
    },
    CityEntry { city: "Paris", name_en: "Paris", name_es: "París", country_en: "France", country_es: "Francia", aliases: &[] },
    CityEntry { city: "Berlin", name_en: "Berlin", name_es: "Berlín", country_en: "Germany", country_es: "Alemania", aliases: &[] },
    CityEntry { city: "Roma", name_en: "Rome", name_es: "Roma", country_en: "Italy", country_es: "Italia", aliases: &["Rome"] },
    CityEntry {
        city: "Lisboa",
        name_en: "Lisbon",
        name_es: "Lisboa",
        country_en: "Portugal",
        country_es: "Portugal",
        aliases: &["Lisbon"],
    },
    CityEntry {
        city: "Amsterdam",
        name_en: "Amsterdam",
        name_es: "Ámsterdam",
        country_en: "Netherlands",
        country_es: "Países Bajos",
        aliases: &[],
    },
    CityEntry { city: "Brussels", name_en: "Brussels", name_es: "Bruselas", country_en: "Belgium", country_es: "Bélgica", aliases: &[] },
    CityEntry { city: "Vienna", name_en: "Vienna", name_es: "Viena", country_en: "Austria", country_es: "Austria", aliases: &[] },
    CityEntry { city: "Zurich", name_en: "Zurich", name_es: "Zúrich", country_en: "Switzerland", country_es: "Suiza", aliases: &[] },
    CityEntry { city: "Stockholm", name_en: "Stockholm", name_es: "Estocolmo", country_en: "Sweden", country_es: "Suecia", aliases: &[] },
    CityEntry { city: "Dublin", name_en: "Dublin", name_es: "Dublín", country_en: "Ireland", country_es: "Irlanda", aliases: &[] },
    CityEntry {
        city: "Copenhagen",
        name_en: "Copenhagen",
        name_es: "Copenhague",
        country_en: "Denmark",
        country_es: "Dinamarca",
        aliases: &[],
    },
    CityEntry { city: "Prague", name_en: "Prague", name_es: "Praga", country_en: "Czechia", country_es: "Chequia", aliases: &[] },
    CityEntry { city: "Warsaw", name_en: "Warsaw", name_es: "Varsovia", country_en: "Poland", country_es: "Polonia", aliases: &[] },
    CityEntry { city: "Athens", name_en: "Athens", name_es: "Atenas", country_en: "Greece", country_es: "Grecia", aliases: &[] },
    CityEntry { city: "Moscow", name_en: "Moscow", name_es: "Moscú", country_en: "Russia", country_es: "Rusia", aliases: &[] },
    CityEntry { city: "Milan", name_en: "Milan", name_es: "Milán", country_en: "Italy", country_es: "Italia", aliases: &[] },
    CityEntry { city: "Tokyo", name_en: "Tokyo", name_es: "Tokio", country_en: "Japan", country_es: "Japón", aliases: &[] },
    CityEntry { city: "Seoul", name_en: "Seoul", name_es: "Seúl", country_en: "South Korea", country_es: "Corea del Sur", aliases: &[] },
    CityEntry { city: "Beijing", name_en: "Beijing", name_es: "Pekín", country_en: "China", country_es: "China", aliases: &["Peking"] },
    CityEntry { city: "Shanghai", name_en: "Shanghai", name_es: "Shanghái", country_en: "China", country_es: "China", aliases: &[] },
    CityEntry {
        city: "Singapore",
        name_en: "Singapore",
        name_es: "Singapur",
        country_en: "Singapore",
        country_es: "Singapur",
        aliases: &[],
    },
    CityEntry { city: "Bangkok", name_en: "Bangkok", name_es: "Bangkok", country_en: "Thailand", country_es: "Tailandia", aliases: &[] },
    CityEntry { city: "Jakarta", name_en: "Jakarta", name_es: "Yakarta", country_en: "Indonesia", country_es: "Indonesia", aliases: &[] },
    CityEntry { city: "Manila", name_en: "Manila", name_es: "Manila", country_en: "Philippines", country_es: "Filipinas", aliases: &[] },
    CityEntry { city: "Mumbai", name_en: "Mumbai", name_es: "Mumbai", country_en: "India", country_es: "India", aliases: &["Bombay"] },
    CityEntry {
        city: "New Delhi",
        name_en: "New Delhi",
        name_es: "Nueva Delhi",
        country_en: "India",
        country_es: "India",
        aliases: &["Delhi"],
    },
    CityEntry {
        city: "Dubai",
        name_en: "Dubai",
        name_es: "Dubái",
        country_en: "United Arab Emirates",
        country_es: "Emiratos Árabes Unidos",
        aliases: &[],
    },
    CityEntry { city: "Istanbul", name_en: "Istanbul", name_es: "Estambul", country_en: "Turkey", country_es: "Turquía", aliases: &[] },
    CityEntry { city: "Cairo", name_en: "Cairo", name_es: "El Cairo", country_en: "Egypt", country_es: "Egipto", aliases: &[] },
    CityEntry {
        city: "Cape Town",
        name_en: "Cape Town",
        name_es: "Ciudad del Cabo",
        country_en: "South Africa",
        country_es: "Sudáfrica",
        aliases: &[],
    },
    CityEntry {
        city: "Johannesburg",
        name_en: "Johannesburg",
        name_es: "Johannesburgo",
        country_en: "South Africa",
        country_es: "Sudáfrica",
        aliases: &[],
    },
    CityEntry { city: "Lagos", name_en: "Lagos", name_es: "Lagos", country_en: "Nigeria", country_es: "Nigeria", aliases: &[] },
    CityEntry { city: "Nairobi", name_en: "Nairobi", name_es: "Nairobi", country_en: "Kenya", country_es: "Kenia", aliases: &[] },
    CityEntry { city: "Sydney", name_en: "Sydney", name_es: "Sídney", country_en: "Australia", country_es: "Australia", aliases: &[] },
    CityEntry {
        city: "Melbourne",
        name_en: "Melbourne",
        name_es: "Melbourne",
        country_en: "Australia",
        country_es: "Australia",
        aliases: &[],
    },
];

fn city_rank(entry: &CityEntry, query: &str) -> Option<u8> {
    let mut best: Option<u8> = None;
    let mut consider = |rank: u8| {
        best = Some(best.map_or(rank, |current| current.min(rank)));
    };
    for field in [entry.city, entry.name_en, entry.name_es].into_iter().chain(entry.aliases.iter().copied()) {
        let normalized = crate::settings_index::normalize(field);
        if normalized == query {
            consider(0);
        } else if normalized.starts_with(query) {
            consider(1);
        } else if normalized.contains(query) {
            consider(3);
        }
    }
    for field in [entry.country_en, entry.country_es] {
        let normalized = crate::settings_index::normalize(field);
        if normalized == query || normalized.starts_with(query) {
            consider(2);
        } else if normalized.contains(query) {
            consider(4);
        }
    }
    best
}

/// Search the curated city catalog.
///
/// The query is trimmed, lower-cased and stripped of basic Latin accents, and matched against the
/// canonical city, English and Spanish names, search aliases and both country names. An empty or
/// whitespace-only query returns the whole catalog in curated order. Exact city/name/alias matches
/// rank first, then name/alias prefixes, country matches, name substrings and country substrings,
/// preserving curated order within ties.
pub fn search_cities(query: &str) -> Vec<&'static CityEntry> {
    let query = query.trim();
    if query.is_empty() {
        return CITY_CATALOG.iter().collect();
    }
    let normalized_query = crate::settings_index::normalize(query);
    let mut ranked: Vec<(u8, &'static CityEntry)> =
        CITY_CATALOG.iter().filter_map(|entry| city_rank(entry, &normalized_query).map(|rank| (rank, entry))).collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().map(|(_, entry)| entry).collect()
}

/// Look up a curated city entry by canonical city, English/Spanish display name or search alias,
/// case-insensitively and ignoring basic Latin accents.
pub fn city_entry(city: &str) -> Option<&'static CityEntry> {
    let query = city.trim();
    if query.is_empty() {
        return None;
    }
    let normalized = crate::settings_index::normalize(query);
    CITY_CATALOG.iter().find(|entry| {
        [entry.city, entry.name_en, entry.name_es]
            .into_iter()
            .chain(entry.aliases.iter().copied())
            .any(|field| crate::settings_index::normalize(field) == normalized)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;

    const NOW: i64 = 1_700_000_000;

    type Reply = Box<dyn Fn(&str) -> Result<HttpResponse, TransportError>>;

    struct MockTransport {
        calls: RefCell<Vec<String>>,
        reply: Reply,
    }

    impl MockTransport {
        fn new(reply: impl Fn(&str) -> Result<HttpResponse, TransportError> + 'static) -> Self {
            MockTransport { calls: RefCell::new(Vec::new()), reply: Box::new(reply) }
        }

        fn constant(status: u16, body: impl Into<String>) -> Self {
            let body = body.into();
            MockTransport::new(move |_| Ok(HttpResponse { status, body: body.clone() }))
        }

        fn error(error: TransportError) -> Self {
            MockTransport::new(move |_| Err(error))
        }

        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    impl Transport for MockTransport {
        fn get(&self, url: &str) -> Result<HttpResponse, TransportError> {
            self.calls.borrow_mut().push(url.to_string());
            (self.reply)(url)
        }
    }

    fn madrid() -> WeatherLocation {
        WeatherLocation { latitude: 40.4168, longitude: -3.7038, timezone: "Europe/Madrid".into() }
    }

    fn geocoding_body() -> String {
        json!({
            "results": [{
                "name": "Madrid",
                "latitude": 40.4168,
                "longitude": -3.7038,
                "timezone": "Europe/Madrid"
            }]
        })
        .to_string()
    }

    fn forecast_body(now: i64) -> String {
        let hours: Vec<i64> = (-2..=26).collect();
        let times: Vec<i64> = hours.iter().map(|h| now + h * HOUR_SECS).collect();
        let temps: Vec<f64> = hours.iter().map(|h| 10.0 + *h as f64).collect();
        let codes: Vec<u8> = (0..hours.len()).map(|i| [0u8, 1, 2, 3][i % 4]).collect();
        json!({
            "latitude": 40.4168,
            "longitude": -3.7038,
            "timezone": "Europe/Madrid",
            "current": { "time": now, "temperature_2m": 21.5, "weather_code": 2 },
            "hourly": { "time": times, "temperature_2m": temps, "weather_code": codes }
        })
        .to_string()
    }

    #[test]
    fn city_validation_rejects_empty_and_invalid_without_network() {
        assert_eq!(validate_city("   "), Err(WeatherError::EmptyCity));
        assert_eq!(validate_city(""), Err(WeatherError::EmptyCity));
        let long = "a".repeat(MAX_CITY_CHARS + 1);
        assert_eq!(validate_city(&long), Err(WeatherError::InvalidCity));
        assert_eq!(validate_city("Ma\ndrid"), Err(WeatherError::InvalidCity));
        assert_eq!(validate_city("  San José  "), Ok("San José"));

        for city in ["", "  "] {
            let t = MockTransport::constant(200, geocoding_body());
            assert_eq!(resolve_city(&t, city), Err(WeatherError::EmptyCity));
            assert!(t.calls().is_empty());
            let cfg = WeatherConfig { city: city.into(), location: Some(madrid()), unit: TemperatureUnit::Celsius };
            assert_eq!(fetch_weather(&t, &cfg, NOW), Err(WeatherError::EmptyCity));
            assert!(t.calls().is_empty(), "empty config never touches the transport");
        }

        let t = MockTransport::constant(200, geocoding_body());
        assert_eq!(resolve_city(&t, &long), Err(WeatherError::InvalidCity));
        assert_eq!(resolve_city(&t, "Ma\ndrid"), Err(WeatherError::InvalidCity));
        assert!(t.calls().is_empty());
    }

    #[test]
    fn geocoding_url_is_encoded_and_resolve_city_takes_the_first_match() {
        let url = geocoding_url("  San José  ").unwrap();
        assert_eq!(url, format!("{GEOCODING_URL}?name=San%20Jos%C3%A9&count=1&format=json"));
        assert!(!url.contains(' '));

        let t = MockTransport::constant(200, geocoding_body());
        let location = resolve_city(&t, "  Madrid  ").unwrap();
        assert_eq!(location, madrid());
        assert_eq!(t.calls(), vec![format!("{GEOCODING_URL}?name=Madrid&count=1&format=json")]);
    }

    #[test]
    fn parse_geocoding_reports_no_matches_and_rejects_malformed_payloads() {
        assert_eq!(parse_geocoding(r#"{"results":[]}"#), Err(WeatherError::NoMatches));
        assert_eq!(parse_geocoding(r#"{"generationtime_ms":0.1}"#), Err(WeatherError::NoMatches));
        assert_eq!(parse_geocoding(r#"{"results":null}"#), Err(WeatherError::NoMatches));
        assert_eq!(parse_geocoding("not json"), Err(WeatherError::Parse));
        assert_eq!(parse_geocoding("[]"), Err(WeatherError::Parse));
        assert_eq!(parse_geocoding(r#"{"error":true,"reason":"bad"}"#), Err(WeatherError::Parse));
        assert_eq!(parse_geocoding(r#"{"results":"Madrid"}"#), Err(WeatherError::Parse));
        assert_eq!(
            parse_geocoding(r#"{"results":[{"longitude":-3.7,"timezone":"Europe/Madrid"}]}"#),
            Err(WeatherError::Parse),
            "missing latitude is malformed"
        );
        assert_eq!(
            parse_geocoding(r#"{"results":[{"latitude":40.0,"longitude":-3.0,"timezone":"Not/AZone"}]}"#),
            Err(WeatherError::Parse),
            "timezone must be a known IANA zone"
        );
        assert_eq!(
            parse_geocoding(r#"{"results":[{"latitude":140.0,"longitude":-3.0,"timezone":"Europe/Madrid"}]}"#),
            Err(WeatherError::Parse)
        );
    }

    #[test]
    fn forecast_url_carries_coordinates_explicit_unit_and_timezone() {
        let celsius = forecast_url(&madrid(), TemperatureUnit::Celsius).unwrap();
        assert!(celsius.starts_with(&format!("{FORECAST_URL}?")));
        assert!(celsius.contains("latitude=40.4168"));
        assert!(celsius.contains("longitude=-3.7038"));
        assert!(celsius.contains("temperature_unit=celsius"));
        assert!(celsius.contains("timezone=Europe%2FMadrid"));
        assert!(celsius.contains("timeformat=unixtime"));
        assert!(celsius.contains("current=temperature_2m,weather_code"));
        assert!(celsius.contains("hourly=temperature_2m,weather_code"));

        let fahrenheit = forecast_url(&madrid(), TemperatureUnit::Fahrenheit).unwrap();
        assert!(fahrenheit.contains("temperature_unit=fahrenheit"));

        for bad in [
            WeatherLocation { latitude: f64::NAN, longitude: 0.0, timezone: "UTC".into() },
            WeatherLocation { latitude: 91.0, longitude: 0.0, timezone: "UTC".into() },
            WeatherLocation { latitude: 0.0, longitude: -181.0, timezone: "UTC".into() },
            WeatherLocation { latitude: 0.0, longitude: 0.0, timezone: "Mars/Olympus".into() },
            WeatherLocation { latitude: 0.0, longitude: 0.0, timezone: " ".into() },
        ] {
            assert_eq!(forecast_url(&bad, TemperatureUnit::Celsius), Err(WeatherError::Parse));
        }
    }

    #[test]
    fn wmo_codes_map_to_ui_friendly_conditions() {
        let cases = [
            (0, WeatherCondition::Clear),
            (1, WeatherCondition::MainlyClear),
            (2, WeatherCondition::PartlyCloudy),
            (3, WeatherCondition::Overcast),
            (45, WeatherCondition::Fog),
            (48, WeatherCondition::Fog),
            (51, WeatherCondition::Drizzle),
            (53, WeatherCondition::Drizzle),
            (55, WeatherCondition::Drizzle),
            (56, WeatherCondition::FreezingDrizzle),
            (57, WeatherCondition::FreezingDrizzle),
            (61, WeatherCondition::Rain),
            (63, WeatherCondition::Rain),
            (65, WeatherCondition::Rain),
            (66, WeatherCondition::FreezingRain),
            (67, WeatherCondition::FreezingRain),
            (71, WeatherCondition::Snow),
            (73, WeatherCondition::Snow),
            (75, WeatherCondition::Snow),
            (77, WeatherCondition::Snow),
            (80, WeatherCondition::RainShowers),
            (81, WeatherCondition::RainShowers),
            (82, WeatherCondition::RainShowers),
            (85, WeatherCondition::SnowShowers),
            (86, WeatherCondition::SnowShowers),
            (95, WeatherCondition::Thunderstorm),
            (96, WeatherCondition::Thunderstorm),
            (99, WeatherCondition::Thunderstorm),
            (4, WeatherCondition::Unknown),
            (200, WeatherCondition::Unknown),
        ];
        for (code, expected) in cases {
            assert_eq!(WeatherCondition::from_wmo(code), expected, "WMO {code}");
        }
    }

    #[test]
    fn forecast_filters_to_next_24_hours_and_preserves_location_unit_and_values() {
        let body = forecast_body(NOW);
        let w = parse_forecast(&body, &madrid(), TemperatureUnit::Fahrenheit, NOW).unwrap();
        assert_eq!(w.location, madrid());
        assert_eq!(w.unit, TemperatureUnit::Fahrenheit);
        assert_eq!(w.current, CurrentWeather { time: NOW, temperature: 21.5, condition: WeatherCondition::PartlyCloudy });
        assert_eq!(w.hourly.len(), FORECAST_HOURS);
        assert_eq!(w.hourly[0].time, NOW, "the hour starting now is included");
        assert_eq!(w.hourly[0].temperature, 10.0);
        assert_eq!(w.hourly[0].condition, WeatherCondition::PartlyCloudy);
        assert_eq!(w.hourly[23].time, NOW + 23 * HOUR_SECS);
        assert_eq!(w.hourly[23].temperature, 33.0);
        assert!(w.hourly.windows(2).all(|pair| pair[0].time < pair[1].time));
        assert!(w.hourly.iter().all(|h| h.time >= NOW && h.time < NOW + 24 * HOUR_SECS));
    }

    #[test]
    fn fetch_forecast_bounds_requests_and_maps_transport_errors() {
        let t = MockTransport::new(|url| {
            assert!(url.starts_with(FORECAST_URL));
            Ok(HttpResponse { status: 200, body: forecast_body(NOW) })
        });
        let w = fetch_forecast(&t, &madrid(), TemperatureUnit::Celsius, NOW).unwrap();
        assert_eq!(w.hourly.len(), FORECAST_HOURS);
        let calls = t.calls();
        assert_eq!(calls.len(), 1);
        assert!(calls[0].contains("temperature_unit=celsius"));
        assert!(calls[0].contains("timezone=Europe%2FMadrid"));

        assert_eq!(
            fetch_forecast(&MockTransport::constant(429, "{}"), &madrid(), TemperatureUnit::Celsius, NOW),
            Err(WeatherError::RateLimited)
        );
        assert_eq!(
            fetch_forecast(&MockTransport::constant(503, "{}"), &madrid(), TemperatureUnit::Celsius, NOW),
            Err(WeatherError::Http(503))
        );
        assert_eq!(
            fetch_forecast(&MockTransport::error(TransportError::Offline), &madrid(), TemperatureUnit::Celsius, NOW),
            Err(WeatherError::Offline)
        );
        assert_eq!(
            fetch_forecast(&MockTransport::error(TransportError::ResponseTooLarge), &madrid(), TemperatureUnit::Celsius, NOW),
            Err(WeatherError::Parse)
        );
        let oversized = " ".repeat(MAX_RESPONSE_BYTES + 1);
        assert_eq!(
            fetch_forecast(&MockTransport::constant(200, oversized), &madrid(), TemperatureUnit::Celsius, NOW),
            Err(WeatherError::Parse)
        );
    }

    #[test]
    fn malformed_forecast_payloads_are_safe_and_empty_hourly_is_allowed() {
        let loc = madrid();
        assert_eq!(parse_forecast("", &loc, TemperatureUnit::Celsius, NOW), Err(WeatherError::Parse));
        assert_eq!(parse_forecast("not json", &loc, TemperatureUnit::Celsius, NOW), Err(WeatherError::Parse));
        assert_eq!(parse_forecast("[]", &loc, TemperatureUnit::Celsius, NOW), Err(WeatherError::Parse));
        assert_eq!(parse_forecast("{}", &loc, TemperatureUnit::Celsius, NOW), Err(WeatherError::Parse));
        assert_eq!(
            parse_forecast(
                &json!({
                    "current": { "time": NOW, "temperature_2m": 1.0, "weather_code": 0 },
                    "hourly": { "time": [NOW], "temperature_2m": [1.0, 2.0], "weather_code": [0] }
                })
                .to_string(),
                &loc,
                TemperatureUnit::Celsius,
                NOW
            ),
            Err(WeatherError::Parse),
            "mismatched hourly arrays are malformed"
        );
        assert_eq!(
            parse_forecast(
                &json!({
                    "current": { "time": "soon", "temperature_2m": 1.0, "weather_code": 0 },
                    "hourly": { "time": [], "temperature_2m": [], "weather_code": [] }
                })
                .to_string(),
                &loc,
                TemperatureUnit::Celsius,
                NOW
            ),
            Err(WeatherError::Parse)
        );
        assert_eq!(
            parse_forecast(
                &json!({
                    "current": { "time": NOW, "temperature_2m": 1.0, "weather_code": 0 },
                    "hourly": { "time": [NOW], "temperature_2m": ["hot"], "weather_code": [0] }
                })
                .to_string(),
                &loc,
                TemperatureUnit::Celsius,
                NOW
            ),
            Err(WeatherError::Parse)
        );
        assert_eq!(
            parse_forecast(
                &json!({
                    "current": { "time": NOW, "temperature_2m": 1.0, "weather_code": 0 },
                    "hourly": { "time": [NOW], "temperature_2m": [1.0], "weather_code": [] }
                })
                .to_string(),
                &loc,
                TemperatureUnit::Celsius,
                NOW
            ),
            Err(WeatherError::Parse)
        );
        assert_eq!(
            parse_forecast(
                &json!({
                    "current": { "time": NOW, "temperature_2m": 1.0, "weather_code": -1 },
                    "hourly": { "time": [NOW], "temperature_2m": [1.0], "weather_code": [0] }
                })
                .to_string(),
                &loc,
                TemperatureUnit::Celsius,
                NOW
            ),
            Err(WeatherError::Parse)
        );
        assert_eq!(
            parse_forecast(
                &json!({
                    "current": { "time": NOW, "temperature_2m": 1.0, "weather_code": 0 },
                    "hourly": { "time": [], "temperature_2m": [], "weather_code": [] }
                })
                .to_string(),
                &loc,
                TemperatureUnit::Celsius,
                NOW
            )
            .unwrap()
            .hourly,
            Vec::new(),
            "valid empty hourly arrays do not panic and yield no entries"
        );
        assert_eq!(
            parse_forecast(
                &forecast_body(NOW),
                &WeatherLocation { latitude: 0.0, longitude: 0.0, timezone: "Bad/Zone".into() },
                TemperatureUnit::Celsius,
                NOW
            ),
            Err(WeatherError::Parse)
        );
    }

    #[test]
    fn fetch_weather_uses_resolved_location_or_resolves_manual_city_first() {
        let resolved = WeatherConfig { city: "Madrid".into(), location: Some(madrid()), unit: TemperatureUnit::Fahrenheit };
        let t = MockTransport::constant(200, forecast_body(NOW));
        let w = fetch_weather(&t, &resolved, NOW).unwrap();
        assert_eq!(w.location, madrid());
        assert_eq!(w.unit, TemperatureUnit::Fahrenheit);
        assert_eq!(t.calls().len(), 1);
        assert!(t.calls()[0].starts_with(FORECAST_URL));
        assert!(t.calls()[0].contains("temperature_unit=fahrenheit"));

        let unresolved = WeatherConfig { city: "Madrid".into(), location: None, unit: TemperatureUnit::Celsius };
        let geo = geocoding_body();
        let forecast = forecast_body(NOW);
        let t = MockTransport::new(move |url| {
            if url.starts_with(GEOCODING_URL) {
                Ok(HttpResponse { status: 200, body: geo.clone() })
            } else if url.starts_with(FORECAST_URL) {
                Ok(HttpResponse { status: 200, body: forecast.clone() })
            } else {
                Err(TransportError::Offline)
            }
        });
        let w = fetch_weather(&t, &unresolved, NOW).unwrap();
        assert_eq!(w.location, madrid());
        assert_eq!(w.unit, TemperatureUnit::Celsius);
        let calls = t.calls();
        assert_eq!(calls.len(), 2, "manual city resolves through geocoding then fetches forecast");
        assert!(calls[0].starts_with(GEOCODING_URL));
        assert!(calls[1].starts_with(FORECAST_URL));
        assert!(calls[1].contains("latitude=40.4168"));
        assert!(calls[1].contains("timezone=Europe%2FMadrid"));
    }

    #[test]
    fn geocoding_and_forecast_share_http_error_mapping() {
        for (status, expected) in [(429, WeatherError::RateLimited), (404, WeatherError::Http(404)), (500, WeatherError::Http(500))] {
            let t = MockTransport::constant(status, "{}");
            assert_eq!(resolve_city(&t, "Madrid"), Err(expected));
        }
        let t = MockTransport::error(TransportError::Offline);
        assert_eq!(resolve_city(&t, "Madrid"), Err(WeatherError::Offline));
        let t = MockTransport::error(TransportError::ResponseTooLarge);
        assert_eq!(resolve_city(&t, "Madrid"), Err(WeatherError::Parse));
        let oversized = " ".repeat(MAX_RESPONSE_BYTES + 1);
        let t = MockTransport::constant(200, oversized);
        assert_eq!(resolve_city(&t, "Madrid"), Err(WeatherError::Parse));
    }

    #[test]
    fn hourly_time_label_uses_the_validated_location_timezone() {
        let location = |timezone: &str| WeatherLocation { latitude: 0.0, longitude: 0.0, timezone: timezone.into() };
        let ts = 1_700_000_000; // 2023-11-14 22:13:20 UTC
        assert_eq!(location("UTC").hour_label(ts).as_deref(), Some("22:13"));
        assert_eq!(location("Europe/Madrid").hour_label(ts).as_deref(), Some("23:13"));
        assert_eq!(location("Asia/Tokyo").hour_label(ts).as_deref(), Some("07:13"));
        assert_eq!(location("Pacific/Kiritimati").hour_label(ts).as_deref(), Some("12:13"));
        assert_eq!(location("Pacific/Pago_Pago").hour_label(ts).as_deref(), Some("11:13"));
        assert_eq!(location("Pacific/Kiritimati").hour_label(i64::MAX), None);
        assert_eq!(location("Pacific/Kiritimati").hour_label(i64::MIN), None);
        assert_eq!(location("Bad/Zone").hour_label(ts), None);
        assert_eq!(location("").hour_label(ts), None);
        // DST: July in Madrid is UTC+2 while January is UTC+1.
        let summer = chrono::DateTime::parse_from_rfc3339("2024-07-01T12:00:00Z").unwrap().timestamp();
        assert_eq!(location("Europe/Madrid").hour_label(summer).as_deref(), Some("14:00"));
    }

    #[test]
    fn curl_adapter_is_bounded_and_https_only() {
        let args = curl_args(FORECAST_URL);
        assert!(args.contains(&"-sS".to_string()));
        assert!(args.contains(&"--location".to_string()));
        assert!(args.contains(&"--proto".to_string()));
        assert!(args.contains(&"=https".to_string()));
        let max_time = args.iter().position(|a| a == "--max-time").expect("timeout flag");
        assert_eq!(args.get(max_time + 1).map(String::as_str), Some(REQUEST_TIMEOUT_SECS.to_string().as_str()));
        let max_size = args.iter().position(|a| a == "--max-filesize").expect("size flag");
        assert_eq!(args.get(max_size + 1).map(String::as_str), Some(MAX_RESPONSE_BYTES.to_string().as_str()));
        assert!(args.iter().any(|a| a == FORECAST_URL));
        let _ = CurlTransport;
    }

    #[test]
    fn city_catalog_is_broad_unique_and_resolvable() {
        assert!((50..=70).contains(&CITY_CATALOG.len()), "expected 50..=70 cities, got {}", CITY_CATALOG.len());
        let mut cities = std::collections::BTreeSet::new();
        for entry in CITY_CATALOG {
            assert!(cities.insert(entry.city.to_ascii_lowercase()), "duplicate city {}", entry.city);
            assert_eq!(validate_city(entry.city), Ok(entry.city));
            assert!(entry.city == entry.city.trim(), "city must be trimmed: {:?}", entry.city);
            assert!(!entry.name_en.is_empty());
            assert!(!entry.name_es.is_empty());
            assert!(!entry.country_en.is_empty());
            assert!(!entry.country_es.is_empty());
            assert!(geocoding_url(entry.city).is_ok(), "geocoding url failed for {}", entry.city);
        }
        for expected in [
            "Madrid",
            "Barcelona",
            "Valencia",
            "Sevilla",
            "Ciudad de México",
            "Guadalajara",
            "Monterrey",
            "Buenos Aires",
            "Córdoba",
            "Bogotá",
            "Medellín",
            "Lima",
            "Santiago",
            "Caracas",
            "Quito",
            "New York",
            "Los Angeles",
            "Miami",
            "Chicago",
            "Toronto",
            "London",
            "Paris",
            "Berlin",
            "Roma",
            "Lisboa",
            "Amsterdam",
            "Brussels",
            "Vienna",
            "Zurich",
            "Stockholm",
            "Dublin",
            "Tokyo",
            "Seoul",
            "Beijing",
            "Shanghai",
            "Singapore",
            "Sydney",
            "Mumbai",
            "Dubai",
            "Istanbul",
            "Cairo",
            "Cape Town",
            "São Paulo",
            "Rio de Janeiro",
        ] {
            assert!(city_entry(expected).is_some(), "missing curated city {expected}");
        }
    }

    #[test]
    fn city_search_empty_query_returns_curated_order() {
        let all = search_cities("   ");
        assert_eq!(all.len(), CITY_CATALOG.len());
        assert!(all.iter().zip(CITY_CATALOG).all(|(a, b)| std::ptr::eq(*a, b)));
        assert_eq!(all[0].city, "Madrid");
    }

    #[test]
    fn city_search_is_case_and_accent_insensitive_and_bilingual() {
        assert_eq!(search_cities("  MADRID ")[0].city, "Madrid");
        assert_eq!(search_cities("malaga")[0].city, "Málaga");
        assert_eq!(search_cities("cordoba")[0].city, "Córdoba");
        assert_eq!(search_cities("sao paulo")[0].city, "São Paulo");
        assert_eq!(search_cities("zurich")[0].city, "Zurich");
        assert_eq!(search_cities("seul")[0].city, "Seoul");
        assert_eq!(search_cities("pekin")[0].city, "Beijing");
        assert_eq!(search_cities("londres")[0].city, "London");
        assert_eq!(search_cities("nueva york")[0].city, "New York");
        assert_eq!(search_cities("new york")[0].city, "New York");
        assert_eq!(search_cities("mexico")[0].city, "Ciudad de México");
        assert_eq!(search_cities("ciudad de mexico")[0].city, "Ciudad de México");
        let spanish = search_cities("espana");
        assert!(spanish.len() >= 4);
        assert!(spanish.iter().all(|entry| entry.country_en == "Spain"));
        assert_eq!(spanish[0].city, "Madrid");
        assert!(search_cities("atlantis").is_empty());
    }

    #[test]
    fn city_search_ranks_prefix_matches_before_substring() {
        // Toronto (curated earlier) contains "ro"; Roma starts with it.
        let results = search_cities("ro");
        assert_eq!(results[0].city, "Roma");
        let toronto = results.iter().position(|entry| entry.city == "Toronto").expect("Toronto substring match");
        assert!(toronto > 0);
    }

    #[test]
    fn city_entry_lookup_accepts_canonical_and_localized_names() {
        assert_eq!(city_entry("madrid").map(|entry| entry.country_es), Some("España"));
        assert_eq!(city_entry("London").map(|entry| entry.name_es), Some("Londres"));
        assert_eq!(city_entry("londres").map(|entry| entry.city), Some("London"));
        assert!(city_entry("Atlantis").is_none());
    }
}
