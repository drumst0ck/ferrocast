//! Launcher markets provider: Yahoo Finance stock quotes and CoinGecko crypto quotes through an
//! injectable transport.
//!
//! - [`normalize_stock_symbol`], [`validate_stock_symbol`], [`normalize_crypto_id`] and
//!   [`validate_crypto_id`] normalize and validate configured symbols.
//! - [`parse_stock_symbols`] and [`parse_crypto_ids`] parse comma/whitespace separated settings
//!   text fields, preserving order and deduplicating.
//! - [`normalize_markets_config`] and [`validate_markets_config`] apply the category caps and the
//!   at-least-one-symbol rule without touching the network.
//! - [`yahoo_chart_url`] and [`coingecko_markets_url`] expose the exact request URLs.
//! - [`parse_stock_quote`] and [`parse_crypto_quotes`] are the pure response parsers.
//! - [`fetch_markets`] fetches each configured stock and batches all configured crypto ids in one
//!   request, returning a [`MarketsSnapshot`] stamped with `fetched_at`. Any failed request fails
//!   the refresh.
//! - [`CurlTransport`] is the bounded production GET adapter (`/usr/bin/curl`, HTTPS only);
//!   tests inject a mock [`Transport`].
//!
//! This module adds no UI strings, API keys, polls or app state.

use crate::placeholders::percent_encode;
use crate::widgets::{CryptoQuote, MarketsConfig, MarketsError, MarketsSnapshot, StockQuote};
use serde_json::Value;

/// Yahoo Finance v8 chart endpoint base; the symbol is appended as a percent-encoded path segment.
pub const YAHOO_CHART_URL: &str = "https://query1.finance.yahoo.com/v8/finance/chart";
/// CoinGecko markets endpoint, batching all configured crypto ids in one request.
pub const COINGECKO_MARKETS_URL: &str = "https://api.coingecko.com/api/v3/coins/markets";
/// Maximum number of configured stock symbols.
pub const MAX_STOCKS_PER_CATEGORY: usize = 6;
/// Maximum number of configured crypto ids.
pub const MAX_CRYPTO_PER_CATEGORY: usize = 6;
/// Maximum stock symbol length in characters.
pub const MAX_STOCK_SYMBOL_CHARS: usize = 12;
/// Maximum crypto id length in characters.
pub const MAX_CRYPTO_ID_CHARS: usize = 40;
/// Production curl timeout in seconds.
pub const REQUEST_TIMEOUT_SECS: u64 = 10;
/// Maximum accepted response body size in bytes.
pub const MAX_RESPONSE_BYTES: usize = 256 * 1024;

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

/// Injectable GET transport used by the markets provider.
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
        "--user-agent".into(),
        format!("Ferrocast/{}", env!("CARGO_PKG_VERSION")),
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

fn valid_stock_symbol(symbol: &str) -> bool {
    !symbol.is_empty()
        && symbol.chars().count() <= MAX_STOCK_SYMBOL_CHARS
        && symbol.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || matches!(b, b'.' | b'^' | b'=' | b'-'))
}

fn valid_crypto_id(id: &str) -> bool {
    !id.is_empty()
        && id.chars().count() <= MAX_CRYPTO_ID_CHARS
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Canonicalize a common crypto ticker alias to its CoinGecko id; raw ids are returned unchanged.
pub fn canonical_crypto_id(id: &str) -> &str {
    match id {
        "btc" => "bitcoin",
        "eth" => "ethereum",
        "sol" => "solana",
        "bnb" => "binancecoin",
        "xrp" => "ripple",
        "ada" => "cardano",
        "doge" => "dogecoin",
        "dot" => "polkadot",
        "avax" => "avalanche-2",
        "link" => "chainlink",
        "ltc" => "litecoin",
        "usdt" => "tether",
        "usdc" => "usd-coin",
        _ => id,
    }
}

/// Validate an already-normalized uppercase stock symbol.
pub fn validate_stock_symbol(symbol: &str) -> Result<&str, MarketsError> {
    if valid_stock_symbol(symbol) {
        Ok(symbol)
    } else {
        Err(MarketsError::InvalidConfig)
    }
}

/// Trim and uppercase a stock symbol, then validate `[A-Z0-9.^=-]{1,12}`.
pub fn normalize_stock_symbol(raw: &str) -> Result<String, MarketsError> {
    let upper = raw.trim().to_ascii_uppercase();
    if !valid_stock_symbol(&upper) {
        return Err(MarketsError::InvalidConfig);
    }
    Ok(upper)
}

/// Validate an already-normalized lowercase crypto id.
pub fn validate_crypto_id(id: &str) -> Result<&str, MarketsError> {
    if valid_crypto_id(id) {
        Ok(id)
    } else {
        Err(MarketsError::InvalidConfig)
    }
}

/// Trim and lowercase a crypto id or common ticker alias, canonicalize aliases, and validate
/// `[a-z0-9-]{1,40}`.
pub fn normalize_crypto_id(raw: &str) -> Result<String, MarketsError> {
    let lower = raw.trim().to_ascii_lowercase();
    let canonical = canonical_crypto_id(&lower);
    if !valid_crypto_id(canonical) {
        return Err(MarketsError::InvalidConfig);
    }
    Ok(canonical.to_string())
}

/// Normalize and deduplicate stock symbols, preserving first-seen order.
pub fn normalize_stocks(items: &[String]) -> Result<Vec<String>, MarketsError> {
    let mut out = Vec::new();
    for item in items {
        let symbol = normalize_stock_symbol(item)?;
        if !out.contains(&symbol) {
            out.push(symbol);
            if out.len() > MAX_STOCKS_PER_CATEGORY {
                return Err(MarketsError::InvalidConfig);
            }
        }
    }
    Ok(out)
}

/// Normalize, canonicalize and deduplicate crypto ids, preserving first-seen order.
pub fn normalize_crypto_ids(items: &[String]) -> Result<Vec<String>, MarketsError> {
    let mut out = Vec::new();
    for item in items {
        let id = normalize_crypto_id(item)?;
        if !out.contains(&id) {
            out.push(id);
            if out.len() > MAX_CRYPTO_PER_CATEGORY {
                return Err(MarketsError::InvalidConfig);
            }
        }
    }
    Ok(out)
}

fn parse_symbol_list(input: &str) -> Vec<&str> {
    input.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).map(str::trim).filter(|part| !part.is_empty()).collect()
}

/// Parse a settings text field of stock symbols separated by commas or whitespace.
pub fn parse_stock_symbols(input: &str) -> Result<Vec<String>, MarketsError> {
    let items: Vec<String> = parse_symbol_list(input).into_iter().map(str::to_string).collect();
    normalize_stocks(&items)
}

/// Parse a settings text field of crypto tickers/ids separated by commas or whitespace.
pub fn parse_crypto_ids(input: &str) -> Result<Vec<String>, MarketsError> {
    let items: Vec<String> = parse_symbol_list(input).into_iter().map(str::to_string).collect();
    normalize_crypto_ids(&items)
}

/// Normalize a full markets configuration, applying aliases, deduplication, the per-category cap
/// and the at-least-one-symbol rule.
pub fn normalize_markets_config(config: &MarketsConfig) -> Result<MarketsConfig, MarketsError> {
    let stocks = normalize_stocks(&config.stocks)?;
    let crypto = normalize_crypto_ids(&config.crypto)?;
    if stocks.is_empty() && crypto.is_empty() {
        return Err(MarketsError::InvalidConfig);
    }
    Ok(MarketsConfig { stocks, crypto })
}

/// Validate a markets configuration using the same normalization rules as [`normalize_markets_config`].
pub fn validate_markets_config(config: &MarketsConfig) -> Result<(), MarketsError> {
    normalize_markets_config(config).map(|_| ())
}

/// Build the Yahoo Finance v8 chart request URL for a stock symbol.
pub fn yahoo_chart_url(symbol: &str) -> Result<String, MarketsError> {
    let symbol = normalize_stock_symbol(symbol)?;
    Ok(format!("{YAHOO_CHART_URL}/{}?interval=1d&range=5d", percent_encode(&symbol)))
}

/// Alias for [`yahoo_chart_url`].
pub fn stock_chart_url(symbol: &str) -> Result<String, MarketsError> {
    yahoo_chart_url(symbol)
}

/// Build the batched CoinGecko markets request URL for the configured crypto ids.
pub fn coingecko_markets_url(ids: &[String]) -> Result<String, MarketsError> {
    let ids = normalize_crypto_ids(ids)?;
    if ids.is_empty() {
        return Err(MarketsError::InvalidConfig);
    }
    Ok(format!(
        "{COINGECKO_MARKETS_URL}?vs_currency=usd&ids={}&order=market_cap_desc&sparkline=true&price_change_percentage=24h",
        ids.join(",")
    ))
}

/// Alias for [`coingecko_markets_url`].
pub fn crypto_markets_url(ids: &[String]) -> Result<String, MarketsError> {
    coingecko_markets_url(ids)
}

fn get_json(transport: &dyn Transport, url: &str) -> Result<String, MarketsError> {
    let response = transport.get(url).map_err(|error| match error {
        TransportError::Offline => MarketsError::Offline,
        TransportError::ResponseTooLarge => MarketsError::Parse,
    })?;
    match response.status {
        200 => {
            if response.body.len() > MAX_RESPONSE_BYTES {
                Err(MarketsError::Parse)
            } else {
                Ok(response.body)
            }
        }
        429 => Err(MarketsError::RateLimited),
        status => Err(MarketsError::Http(status)),
    }
}

fn finite_points(value: Option<&Value>) -> Result<Vec<f64>, MarketsError> {
    match value {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => Ok(items.iter().filter_map(Value::as_f64).filter(|v| v.is_finite()).collect()),
        Some(_) => Err(MarketsError::Parse),
    }
}

/// Parse a Yahoo Finance v8 chart response into a [`StockQuote`].
pub fn parse_stock_quote(json: &str, requested_symbol: &str) -> Result<StockQuote, MarketsError> {
    let root: Value = serde_json::from_str(json).map_err(|_| MarketsError::Parse)?;
    let chart = root.get("chart").and_then(Value::as_object).ok_or(MarketsError::Parse)?;
    if chart.get("error").is_some_and(|error| !error.is_null()) {
        return Err(MarketsError::NoData);
    }
    let result = match chart.get("result") {
        Some(Value::Array(items)) if !items.is_empty() => items,
        Some(Value::Array(_)) | Some(Value::Null) | None => return Err(MarketsError::NoData),
        Some(_) => return Err(MarketsError::Parse),
    };
    let first = result[0].as_object().ok_or(MarketsError::Parse)?;
    let meta = first.get("meta").and_then(Value::as_object).ok_or(MarketsError::Parse)?;
    let price = meta.get("regularMarketPrice").and_then(Value::as_f64).filter(|v| v.is_finite()).ok_or(MarketsError::Parse)?;
    let change_percent =
        meta.get("regularMarketChangePercent").and_then(Value::as_f64).filter(|v| v.is_finite()).ok_or(MarketsError::Parse)?;
    let currency =
        meta.get("currency").and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty()).ok_or(MarketsError::Parse)?.to_string();
    let symbol = meta
        .get("symbol")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| requested_symbol.trim().to_ascii_uppercase());
    let name = meta
        .get("shortName")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .or_else(|| meta.get("longName").and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty()))
        .map(str::to_string)
        .unwrap_or_else(|| symbol.clone());

    let close = first
        .get("indicators")
        .and_then(Value::as_object)
        .and_then(|indicators| indicators.get("quote"))
        .and_then(Value::as_array)
        .and_then(|quote| quote.first())
        .and_then(Value::as_object)
        .and_then(|quote| quote.get("close"));
    let sparkline = finite_points(close)?;

    Ok(StockQuote { symbol, name, price, change_percent, currency, sparkline })
}

fn parse_crypto_quote(obj: &serde_json::Map<String, Value>) -> Result<CryptoQuote, MarketsError> {
    let id = obj.get("id").and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty()).ok_or(MarketsError::Parse)?.to_string();
    let symbol = obj.get("symbol").and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty()).ok_or(MarketsError::Parse)?.to_string();
    let name = obj.get("name").and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty()).ok_or(MarketsError::Parse)?.to_string();
    let price = obj.get("current_price").and_then(Value::as_f64).filter(|v| v.is_finite()).ok_or(MarketsError::Parse)?;
    let change_percent_24h =
        obj.get("price_change_percentage_24h").and_then(Value::as_f64).filter(|v| v.is_finite()).ok_or(MarketsError::Parse)?;
    let sparkline = match obj.get("sparkline_in_7d") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Object(spark)) => finite_points(spark.get("price"))?,
        Some(_) => return Err(MarketsError::Parse),
    };
    Ok(CryptoQuote { id, symbol, name, price, change_percent_24h, sparkline })
}

/// Parse a CoinGecko markets response into crypto quotes in response order.
pub fn parse_crypto_quotes(json: &str) -> Result<Vec<CryptoQuote>, MarketsError> {
    let root: Value = serde_json::from_str(json).map_err(|_| MarketsError::Parse)?;
    let items = root.as_array().ok_or(MarketsError::Parse)?;
    if items.is_empty() {
        return Err(MarketsError::NoData);
    }
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let obj = item.as_object().ok_or(MarketsError::Parse)?;
        out.push(parse_crypto_quote(obj)?);
    }
    Ok(out)
}

/// Parse a CoinGecko markets response and return quotes in the requested configured id order.
pub fn parse_crypto_markets(json: &str, ids: &[String]) -> Result<Vec<CryptoQuote>, MarketsError> {
    let quotes = parse_crypto_quotes(json)?;
    let mut out = Vec::with_capacity(ids.len());
    for wanted in normalize_crypto_ids(ids)? {
        let found = quotes.iter().find(|quote| quote.id == wanted).cloned().ok_or(MarketsError::NoData)?;
        out.push(found);
    }
    if out.is_empty() {
        return Err(MarketsError::NoData);
    }
    Ok(out)
}

/// Fetch one stock quote from Yahoo Finance.
pub fn fetch_stock_quote(transport: &dyn Transport, symbol: &str) -> Result<StockQuote, MarketsError> {
    let symbol = normalize_stock_symbol(symbol)?;
    let url = yahoo_chart_url(&symbol)?;
    let body = get_json(transport, &url)?;
    parse_stock_quote(&body, &symbol)
}

/// Fetch all configured crypto quotes from CoinGecko in one batched request.
pub fn fetch_crypto_quotes(transport: &dyn Transport, ids: &[String]) -> Result<Vec<CryptoQuote>, MarketsError> {
    let ids = normalize_crypto_ids(ids)?;
    if ids.is_empty() {
        return Err(MarketsError::InvalidConfig);
    }
    let url = coingecko_markets_url(&ids)?;
    let body = get_json(transport, &url)?;
    parse_crypto_markets(&body, &ids)
}

/// Fetch a combined markets snapshot for a persisted configuration without mutating it.
pub fn fetch_markets(transport: &dyn Transport, config: &MarketsConfig, now: i64) -> Result<MarketsSnapshot, MarketsError> {
    let config = normalize_markets_config(config)?;
    let mut stocks = Vec::with_capacity(config.stocks.len());
    for symbol in &config.stocks {
        stocks.push(fetch_stock_quote(transport, symbol)?);
    }
    let crypto = if config.crypto.is_empty() { Vec::new() } else { fetch_crypto_quotes(transport, &config.crypto)? };
    Ok(MarketsSnapshot { stocks, crypto, fetched_at: now })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::MarketsConfig;
    use serde_json::json;
    use std::cell::RefCell;
    use std::rc::Rc;

    const NOW: i64 = 1_700_000_000;

    type Reply = Box<dyn Fn(&str) -> Result<HttpResponse, TransportError>>;
    type CryptoCoin<'a> = (&'a str, &'a str, &'a str, f64, f64, Vec<f64>);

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

    fn chart_body(symbol: &str, price: f64, change: f64) -> String {
        json!({
            "chart": {
                "result": [{
                    "meta": {
                        "currency": "USD",
                        "symbol": symbol,
                        "regularMarketPrice": price,
                        "regularMarketChangePercent": change,
                        "shortName": "Apple Inc.",
                        "longName": "Apple Incorporated"
                    },
                    "timestamp": [1, 2, 3, 4, 5],
                    "indicators": { "quote": [{ "close": [190.0, null, 191.5, 192.0, 193.0] }] }
                }],
                "error": null
            }
        })
        .to_string()
    }

    fn crypto_body(ids: &[CryptoCoin<'_>]) -> String {
        let coins: Vec<_> = ids
            .iter()
            .map(|(id, symbol, name, price, change, spark)| {
                json!({
                    "id": id,
                    "symbol": symbol,
                    "name": name,
                    "current_price": price,
                    "price_change_percentage_24h": change,
                    "sparkline_in_7d": { "price": spark }
                })
            })
            .collect();
        serde_json::Value::Array(coins).to_string()
    }

    #[test]
    fn config_defaults_match_l3() {
        let config = MarketsConfig::default();
        assert_eq!(config.stocks, vec!["AAPL", "MSFT", "NVDA"]);
        assert_eq!(config.crypto, vec!["bitcoin", "ethereum", "solana"]);
        assert_eq!(validate_markets_config(&config), Ok(()));
        assert_eq!(normalize_markets_config(&config).unwrap(), config);
        assert_eq!(
            serde_json::to_string(&config).unwrap(),
            r#"{"stocks":["AAPL","MSFT","NVDA"],"crypto":["bitcoin","ethereum","solana"]}"#
        );
        let partial: MarketsConfig = serde_json::from_str(r#"{"stocks":["TSLA"]}"#).unwrap();
        assert_eq!(partial.stocks, vec!["TSLA"]);
        assert_eq!(partial.crypto, vec!["bitcoin", "ethereum", "solana"], "missing fields fall back to defaults");
    }

    #[test]
    fn stock_symbols_normalize_uppercase_validate_and_deduplicate() {
        assert_eq!(normalize_stock_symbol("  aapl "), Ok("AAPL".into()));
        assert_eq!(normalize_stock_symbol("^gspc"), Ok("^GSPC".into()));
        assert_eq!(normalize_stock_symbol("brk-b"), Ok("BRK-B".into()));
        assert_eq!(normalize_stock_symbol("bf=1"), Ok("BF=1".into()));
        assert_eq!(normalize_stock_symbol(""), Err(MarketsError::InvalidConfig));
        assert_eq!(normalize_stock_symbol("   "), Err(MarketsError::InvalidConfig));
        assert_eq!(normalize_stock_symbol("AAPL!"), Err(MarketsError::InvalidConfig));
        assert_eq!(normalize_stock_symbol("A B"), Err(MarketsError::InvalidConfig));
        assert_eq!(normalize_stock_symbol(&"A".repeat(13)), Err(MarketsError::InvalidConfig));
        assert_eq!(normalize_stock_symbol(&"A".repeat(12)), Ok("A".repeat(12)));

        let normalized = normalize_stocks(&["aapl".into(), "MSFT".into(), "AAPL".into(), " msft ".into()]).unwrap();
        assert_eq!(normalized, vec!["AAPL", "MSFT"], "order is preserved after deduplication");
        assert_eq!(
            parse_stock_symbols("aapl, MSFT\nNVDA aapl").unwrap(),
            vec!["AAPL", "MSFT", "NVDA"],
            "settings text fields accept commas, whitespace and newlines"
        );
        assert_eq!(parse_stock_symbols("  , \n ").unwrap(), Vec::<String>::new());
    }

    #[test]
    fn crypto_ids_canonicalize_aliases_and_validate() {
        for (alias, expected) in [
            ("btc", "bitcoin"),
            ("eth", "ethereum"),
            ("sol", "solana"),
            ("bnb", "binancecoin"),
            ("xrp", "ripple"),
            ("ada", "cardano"),
            ("doge", "dogecoin"),
            ("dot", "polkadot"),
            ("avax", "avalanche-2"),
            ("link", "chainlink"),
            ("ltc", "litecoin"),
            ("usdt", "tether"),
            ("usdc", "usd-coin"),
        ] {
            assert_eq!(normalize_crypto_id(alias), Ok(expected.into()), "{alias}");
            assert_eq!(normalize_crypto_id(&alias.to_uppercase()), Ok(expected.into()), "uppercase {alias}");
        }
        assert_eq!(normalize_crypto_id("  Ethereum "), Ok("ethereum".into()));
        assert_eq!(normalize_crypto_id("avalanche-2"), Ok("avalanche-2".into()));
        assert_eq!(normalize_crypto_id(""), Err(MarketsError::InvalidConfig));
        assert_eq!(normalize_crypto_id("bad_id"), Err(MarketsError::InvalidConfig));
        assert_eq!(normalize_crypto_id("bad id"), Err(MarketsError::InvalidConfig));
        assert_eq!(normalize_crypto_id(&"a".repeat(41)), Err(MarketsError::InvalidConfig));
        assert_eq!(normalize_crypto_id(&"a".repeat(40)), Ok("a".repeat(40)));

        let normalized = normalize_crypto_ids(&["BTC".into(), "ethereum".into(), "btc".into(), "eth".into()]).unwrap();
        assert_eq!(normalized, vec!["bitcoin", "ethereum"], "deduplicates after alias canonicalization");
        assert_eq!(
            parse_crypto_ids("btc, ETH\nsol btc").unwrap(),
            vec!["bitcoin", "ethereum", "solana"],
            "settings text fields accept commas, whitespace and newlines"
        );
        assert_eq!(parse_crypto_ids(" , ").unwrap(), Vec::<String>::new());
    }

    #[test]
    fn config_enforces_category_caps_and_requires_a_symbol() {
        let six_stocks: Vec<String> = ["A", "B", "C", "D", "E", "F"].iter().map(|s| s.to_string()).collect();
        let config = MarketsConfig { stocks: six_stocks.clone(), crypto: vec![] };
        assert_eq!(validate_markets_config(&config), Ok(()));
        let seven_stocks: Vec<String> = ["A", "B", "C", "D", "E", "F", "G"].iter().map(|s| s.to_string()).collect();
        assert_eq!(normalize_markets_config(&MarketsConfig { stocks: seven_stocks, crypto: vec![] }), Err(MarketsError::InvalidConfig));

        let seven_crypto: Vec<String> =
            ["bitcoin", "ethereum", "solana", "cardano", "dogecoin", "ripple", "polkadot"].iter().map(|s| s.to_string()).collect();
        assert_eq!(normalize_markets_config(&MarketsConfig { stocks: vec![], crypto: seven_crypto }), Err(MarketsError::InvalidConfig));

        let empty = MarketsConfig { stocks: vec![], crypto: vec![] };
        assert_eq!(validate_markets_config(&empty), Err(MarketsError::InvalidConfig));
        assert_eq!(normalize_markets_config(&empty), Err(MarketsError::InvalidConfig));

        let crypto_only = MarketsConfig { stocks: vec![], crypto: vec!["btc".into()] };
        assert_eq!(normalize_markets_config(&crypto_only).unwrap().crypto, vec!["bitcoin"]);
        let stocks_only = MarketsConfig { stocks: vec!["aapl".into()], crypto: vec![] };
        assert_eq!(normalize_markets_config(&stocks_only).unwrap().stocks, vec!["AAPL"]);

        let invalid_stock = MarketsConfig { stocks: vec!["BAD!".into()], crypto: vec![] };
        assert_eq!(validate_markets_config(&invalid_stock), Err(MarketsError::InvalidConfig));
        assert_eq!(
            normalize_markets_config(&MarketsConfig { stocks: vec![], crypto: vec!["bad_id".into()] }),
            Err(MarketsError::InvalidConfig)
        );
    }

    #[test]
    fn url_builders_encode_symbols_and_batch_crypto_ids() {
        assert_eq!(yahoo_chart_url("^GSPC").unwrap(), "https://query1.finance.yahoo.com/v8/finance/chart/%5EGSPC?interval=1d&range=5d");
        assert_eq!(yahoo_chart_url("aapl").unwrap(), "https://query1.finance.yahoo.com/v8/finance/chart/AAPL?interval=1d&range=5d");
        assert_eq!(yahoo_chart_url("BAD!"), Err(MarketsError::InvalidConfig));

        let ids = vec!["bitcoin".to_string(), "ethereum".to_string(), "solana".to_string()];
        assert_eq!(
            coingecko_markets_url(&ids).unwrap(),
            "https://api.coingecko.com/api/v3/coins/markets?vs_currency=usd&ids=bitcoin,ethereum,solana&order=market_cap_desc&sparkline=true&price_change_percentage=24h"
        );
        assert_eq!(coingecko_markets_url(&[]), Err(MarketsError::InvalidConfig));
        assert!(coingecko_markets_url(&["BTC".into()]).unwrap().contains("ids=bitcoin"));
    }

    #[test]
    fn parses_yahoo_chart_quote_name_currency_and_sparkline() {
        let quote = parse_stock_quote(&chart_body("AAPL", 193.0, 1.25), "AAPL").unwrap();
        assert_eq!(quote.symbol, "AAPL");
        assert_eq!(quote.name, "Apple Inc.");
        assert_eq!(quote.price, 193.0);
        assert_eq!(quote.change_percent, 1.25);
        assert_eq!(quote.currency, "USD");
        assert_eq!(quote.sparkline, vec![190.0, 191.5, 192.0, 193.0], "null closes are skipped");

        let long_only = json!({
            "chart": { "result": [{
                "meta": {
                    "currency": "USD", "symbol": "MSFT",
                    "regularMarketPrice": 400.0, "regularMarketChangePercent": -0.5,
                    "longName": "Microsoft Corporation"
                },
                "indicators": { "quote": [{ "close": [399.0] }] }
            }] }
        })
        .to_string();
        let quote = parse_stock_quote(&long_only, "MSFT").unwrap();
        assert_eq!(quote.name, "Microsoft Corporation");
        assert_eq!(quote.sparkline, vec![399.0]);

        let no_indicators = json!({
            "chart": { "result": [{
                "meta": {
                    "currency": "USD", "symbol": "NVDA",
                    "regularMarketPrice": 100.0, "regularMarketChangePercent": 0.0,
                    "shortName": "NVIDIA"
                }
            }] }
        })
        .to_string();
        let quote = parse_stock_quote(&no_indicators, "NVDA").unwrap();
        assert_eq!(quote.sparkline, Vec::<f64>::new(), "missing sparkline data is allowed");
    }

    #[test]
    fn malformed_yahoo_chart_payloads_are_typed_errors() {
        assert_eq!(parse_stock_quote("not json", "AAPL"), Err(MarketsError::Parse));
        assert_eq!(parse_stock_quote("{}", "AAPL"), Err(MarketsError::Parse));
        assert_eq!(parse_stock_quote(r#"{"chart":{"result":[]}}"#, "AAPL"), Err(MarketsError::NoData));
        assert_eq!(parse_stock_quote(r#"{"chart":{"result":null,"error":{"code":"Not Found"}}}"#, "AAPL"), Err(MarketsError::NoData));
        assert_eq!(
            parse_stock_quote(
                &json!({"chart":{"result":[{"meta":{"currency":"USD","symbol":"AAPL","regularMarketPrice":"x","regularMarketChangePercent":1.0}}]}}).to_string(),
                "AAPL"
            ),
            Err(MarketsError::Parse)
        );
        assert_eq!(
            parse_stock_quote(
                &json!({"chart":{"result":[{"meta":{"currency":"USD","symbol":"AAPL","regularMarketPrice":1.0}}]}}).to_string(),
                "AAPL"
            ),
            Err(MarketsError::Parse),
            "missing change percent is malformed"
        );
        assert_eq!(
            parse_stock_quote(
                &json!({"chart":{"result":[{"meta":{"symbol":"AAPL","regularMarketPrice":1.0,"regularMarketChangePercent":0.0}}]}})
                    .to_string(),
                "AAPL"
            ),
            Err(MarketsError::Parse),
            "missing currency is malformed"
        );
    }

    #[test]
    fn parses_coingecko_markets_batch_and_optional_sparklines() {
        let body = crypto_body(&[
            ("bitcoin", "btc", "Bitcoin", 50000.0, 2.5, vec![1.0, 2.0, 3.0]),
            ("ethereum", "eth", "Ethereum", 3000.0, -1.2, vec![]),
        ]);
        let quotes = parse_crypto_quotes(&body).unwrap();
        assert_eq!(quotes.len(), 2);
        assert_eq!(quotes[0].id, "bitcoin");
        assert_eq!(quotes[0].symbol, "btc");
        assert_eq!(quotes[0].name, "Bitcoin");
        assert_eq!(quotes[0].price, 50000.0);
        assert_eq!(quotes[0].change_percent_24h, 2.5);
        assert_eq!(quotes[0].sparkline, vec![1.0, 2.0, 3.0]);
        assert_eq!(quotes[1].id, "ethereum");
        assert_eq!(quotes[1].change_percent_24h, -1.2);
        assert_eq!(quotes[1].sparkline, Vec::<f64>::new());

        let missing_sparkline = json!([
            {"id":"solana","symbol":"sol","name":"Solana","current_price":100.0,"price_change_percentage_24h":1.0}
        ])
        .to_string();
        assert_eq!(parse_crypto_quotes(&missing_sparkline).unwrap()[0].sparkline, Vec::<f64>::new());

        let mixed = json!([
            {"id":"solana","symbol":"sol","name":"Solana","current_price":100.0,"price_change_percentage_24h":1.0,
             "sparkline_in_7d":{"price":[1.0, null, "bad", 2.0, 3.5]}}
        ])
        .to_string();
        assert_eq!(parse_crypto_quotes(&mixed).unwrap()[0].sparkline, vec![1.0, 2.0, 3.5], "non-finite/null points are skipped");
    }

    #[test]
    fn malformed_coingecko_payloads_are_typed_errors() {
        assert_eq!(parse_crypto_quotes("not json"), Err(MarketsError::Parse));
        assert_eq!(parse_crypto_quotes("{}"), Err(MarketsError::Parse));
        assert_eq!(parse_crypto_quotes("[]"), Err(MarketsError::NoData));
        assert_eq!(
            parse_crypto_quotes(r#"[{"id":"bitcoin","symbol":"btc","name":"Bitcoin","current_price":1.0}]"#),
            Err(MarketsError::Parse),
            "missing 24h change is malformed"
        );
        assert_eq!(
            parse_crypto_quotes(
                r#"[{"id":"bitcoin","symbol":"btc","name":"Bitcoin","current_price":null,"price_change_percentage_24h":1.0}]"#
            ),
            Err(MarketsError::Parse)
        );
        assert_eq!(parse_crypto_quotes(r#"[{"id":"bitcoin"}]"#), Err(MarketsError::Parse));
    }

    #[test]
    fn fetch_markets_batches_crypto_and_fetches_each_stock() {
        let config = MarketsConfig { stocks: vec!["aapl".into(), "^gspc".into()], crypto: vec!["btc".into(), "eth".into()] };
        let calls = Rc::new(RefCell::new(Vec::new()));
        let calls_clone = Rc::clone(&calls);
        let t = MockTransport::new(move |url| {
            calls_clone.borrow_mut().push(url.to_string());
            if url.starts_with(YAHOO_CHART_URL) {
                let symbol = if url.contains("%5EGSPC") { "^GSPC" } else { "AAPL" };
                Ok(HttpResponse { status: 200, body: chart_body(symbol, 100.0, 1.0) })
            } else {
                Ok(HttpResponse {
                    status: 200,
                    body: crypto_body(&[
                        ("ethereum", "eth", "Ethereum", 3000.0, -1.0, vec![1.0, 2.0]),
                        ("bitcoin", "btc", "Bitcoin", 50000.0, 2.0, vec![3.0, 4.0]),
                    ]),
                })
            }
        });
        let snapshot = fetch_markets(&t, &config, NOW).unwrap();
        assert_eq!(snapshot.fetched_at, NOW);
        assert_eq!(snapshot.stocks.iter().map(|s| s.symbol.as_str()).collect::<Vec<_>>(), vec!["AAPL", "^GSPC"]);
        assert_eq!(snapshot.stocks[0].sparkline, vec![190.0, 191.5, 192.0, 193.0]);
        assert_eq!(
            snapshot.crypto.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
            vec!["bitcoin", "ethereum"],
            "crypto keeps configured order regardless of API response order"
        );
        let calls = calls.borrow();
        assert_eq!(calls.len(), 3, "two stock chart requests plus one batched crypto request");
        assert_eq!(calls[0], "https://query1.finance.yahoo.com/v8/finance/chart/AAPL?interval=1d&range=5d");
        assert_eq!(calls[1], "https://query1.finance.yahoo.com/v8/finance/chart/%5EGSPC?interval=1d&range=5d");
        assert_eq!(
            calls[2],
            "https://api.coingecko.com/api/v3/coins/markets?vs_currency=usd&ids=bitcoin,ethereum&order=market_cap_desc&sparkline=true&price_change_percentage=24h"
        );
    }

    #[test]
    fn fetch_markets_skips_unconfigured_categories_and_rejects_invalid_config_without_network() {
        let t = MockTransport::new(|url| {
            if url.starts_with(YAHOO_CHART_URL) {
                Ok(HttpResponse { status: 200, body: chart_body("AAPL", 1.0, 0.0) })
            } else {
                Ok(HttpResponse { status: 200, body: crypto_body(&[("bitcoin", "btc", "Bitcoin", 1.0, 0.0, vec![1.0])]) })
            }
        });
        let stock_only = MarketsConfig { stocks: vec!["AAPL".into()], crypto: vec![] };
        let snapshot = fetch_markets(&t, &stock_only, NOW).unwrap();
        assert_eq!(snapshot.stocks.len(), 1);
        assert!(snapshot.crypto.is_empty());
        assert_eq!(t.calls().len(), 1, "no crypto request when no crypto ids are configured");

        let t = MockTransport::new(|_| {
            Ok(HttpResponse { status: 200, body: crypto_body(&[("bitcoin", "btc", "Bitcoin", 1.0, 0.0, vec![1.0])]) })
        });
        let crypto_only = MarketsConfig { stocks: vec![], crypto: vec!["bitcoin".into()] };
        let snapshot = fetch_markets(&t, &crypto_only, NOW).unwrap();
        assert!(snapshot.stocks.is_empty());
        assert_eq!(snapshot.crypto.len(), 1);
        assert_eq!(t.calls().len(), 1, "no stock requests when no stocks are configured");

        for bad in [
            MarketsConfig { stocks: vec![], crypto: vec![] },
            MarketsConfig { stocks: vec!["BAD!".into()], crypto: vec![] },
            MarketsConfig {
                stocks: vec!["A".into(), "B".into(), "C".into(), "D".into(), "E".into(), "F".into(), "G".into()],
                crypto: vec![],
            },
        ] {
            let t = MockTransport::constant(200, "{}");
            assert_eq!(fetch_markets(&t, &bad, NOW), Err(MarketsError::InvalidConfig));
            assert!(t.calls().is_empty(), "invalid config must not call the transport");
        }
    }

    #[test]
    fn fetch_markets_fails_whole_refresh_on_any_request_error() {
        let config = MarketsConfig { stocks: vec!["AAPL".into(), "MSFT".into()], crypto: vec!["bitcoin".into()] };
        let failing_second = MockTransport::new(|url| {
            if url.contains("MSFT") {
                Ok(HttpResponse { status: 503, body: "{}".into() })
            } else if url.starts_with(YAHOO_CHART_URL) {
                Ok(HttpResponse { status: 200, body: chart_body("AAPL", 1.0, 0.0) })
            } else {
                Ok(HttpResponse { status: 200, body: crypto_body(&[("bitcoin", "btc", "Bitcoin", 1.0, 0.0, vec![1.0])]) })
            }
        });
        assert_eq!(fetch_markets(&failing_second, &config, NOW), Err(MarketsError::Http(503)));

        let crypto_fails = MockTransport::new(|url| {
            if url.starts_with(YAHOO_CHART_URL) {
                Ok(HttpResponse { status: 200, body: chart_body("AAPL", 1.0, 0.0) })
            } else {
                Ok(HttpResponse { status: 429, body: "{}".into() })
            }
        });
        let c = MarketsConfig { stocks: vec!["AAPL".into()], crypto: vec!["bitcoin".into()] };
        assert_eq!(fetch_markets(&crypto_fails, &c, NOW), Err(MarketsError::RateLimited));

        let offline = MockTransport::error(TransportError::Offline);
        assert_eq!(
            fetch_markets(&offline, &MarketsConfig { stocks: vec!["AAPL".into()], crypto: vec![] }, NOW),
            Err(MarketsError::Offline)
        );

        let too_large = MockTransport::error(TransportError::ResponseTooLarge);
        assert_eq!(
            fetch_markets(&too_large, &MarketsConfig { stocks: vec!["AAPL".into()], crypto: vec![] }, NOW),
            Err(MarketsError::Parse)
        );

        let oversized_body = " ".repeat(MAX_RESPONSE_BYTES + 1);
        let oversized = MockTransport::constant(200, oversized_body);
        assert_eq!(
            fetch_markets(&oversized, &MarketsConfig { stocks: vec!["AAPL".into()], crypto: vec![] }, NOW),
            Err(MarketsError::Parse)
        );
    }

    #[test]
    fn fetch_crypto_requires_every_configured_id() {
        let body = crypto_body(&[("bitcoin", "btc", "Bitcoin", 1.0, 0.0, vec![1.0])]);
        let t = MockTransport::constant(200, body);
        let ids = vec!["bitcoin".to_string(), "ethereum".to_string()];
        assert_eq!(fetch_crypto_quotes(&t, &ids), Err(MarketsError::NoData));
    }

    #[test]
    fn curl_adapter_is_bounded_and_https_only() {
        let args = curl_args(YAHOO_CHART_URL);
        assert!(args.contains(&"-sS".to_string()));
        assert!(args.contains(&"--location".to_string()));
        assert!(args.contains(&"--proto".to_string()));
        assert!(args.contains(&"=https".to_string()));
        let max_time = args.iter().position(|a| a == "--max-time").expect("timeout flag");
        assert_eq!(args.get(max_time + 1).map(String::as_str), Some(REQUEST_TIMEOUT_SECS.to_string().as_str()));
        let max_size = args.iter().position(|a| a == "--max-filesize").expect("size flag");
        assert_eq!(args.get(max_size + 1).map(String::as_str), Some(MAX_RESPONSE_BYTES.to_string().as_str()));
        let _ = CurlTransport;
    }

    #[test]
    fn curl_args_send_a_bounded_ferrocast_user_agent() {
        let args = curl_args(YAHOO_CHART_URL);
        let user_agent = args.iter().position(|a| a == "--user-agent").expect("user-agent flag");
        assert_eq!(
            args.get(user_agent + 1).map(String::as_str),
            Some(format!("Ferrocast/{}", env!("CARGO_PKG_VERSION")).as_str()),
            "market requests must identify as Ferrocast to avoid anonymous rate limiting"
        );
    }
}
