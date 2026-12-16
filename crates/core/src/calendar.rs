//! Native macOS calendar backend for the My Schedule and Next Event widgets.
//!
//! The Swift helper `ferrocast-calendar` (in `crates/macos/swift/calendar`) talks to EventKit
//! through one JSON request on stdin and one JSON response on stdout:
//! - `{"cmd":"status"}` -> `{"status":"authorized|denied|restricted|not_determined|unavailable|error"}`
//! - `{"cmd":"events","days":7}` -> `{"status":"...","events":[...]}` for at most the next 7 days.
//!
//! Only the event id, title, start/end Unix seconds, all-day flag, optional location, optional safe
//! http/https meeting URL and optional calendar title cross the boundary. Event notes, attendees
//! and unrelated calendar metadata are never read, logged or returned. This module is pure: the
//! process wrapper lives in `ferrocast_macos::calendar`.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Maximum number of events returned/accepted from one calendar query.
pub const MAX_EVENTS: usize = 100;
/// Maximum number of days requested by the calendar helper.
pub const MAX_RANGE_DAYS: u32 = 7;

/// Calendar access state reported by EventKit (never triggers a permission prompt for status).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessStatus {
    Authorized,
    Denied,
    Restricted,
    NotDetermined,
    Unavailable,
    Error,
}

impl AccessStatus {
    /// Wire name used by the helper protocol.
    pub const fn as_str(self) -> &'static str {
        match self {
            AccessStatus::Authorized => "authorized",
            AccessStatus::Denied => "denied",
            AccessStatus::Restricted => "restricted",
            AccessStatus::NotDetermined => "not_determined",
            AccessStatus::Unavailable => "unavailable",
            AccessStatus::Error => "error",
        }
    }

    fn from_wire(value: &str) -> Option<Self> {
        match value {
            "authorized" => Some(AccessStatus::Authorized),
            "denied" => Some(AccessStatus::Denied),
            "restricted" => Some(AccessStatus::Restricted),
            "not_determined" => Some(AccessStatus::NotDetermined),
            "unavailable" => Some(AccessStatus::Unavailable),
            "error" => Some(AccessStatus::Error),
            _ => None,
        }
    }
}

/// Why the helper or its answer could not be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalendarError {
    /// The helper is missing or EventKit is unavailable on this Mac.
    Unavailable,
    /// A process failure or unreadable helper response, as a short message.
    Other(String),
}

/// One calendar event exposed to the widgets; sensitive fields are deliberately absent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarEvent {
    pub id: String,
    pub title: String,
    /// Unix seconds.
    pub start: i64,
    /// Unix seconds.
    pub end: i64,
    pub all_day: bool,
    pub location: Option<String>,
    /// Validated http/https meeting URL from the event's URL.
    pub meeting_url: Option<String>,
    pub calendar: Option<String>,
}

/// Access status and the bounded events returned by an events request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarEvents {
    pub status: AccessStatus,
    pub events: Vec<CalendarEvent>,
}

/// One local calendar day of events, in chronological order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleDay {
    pub date: chrono::NaiveDate,
    pub events: Vec<CalendarEvent>,
}

/// Request asking for the current EventKit authorization status without prompting.
pub fn status_request() -> String {
    json!({ "cmd": "status" }).to_string()
}

/// Request asking for events for the next [`MAX_RANGE_DAYS`] days.
pub fn events_request() -> String {
    json!({ "cmd": "events", "days": MAX_RANGE_DAYS }).to_string()
}

fn other(message: &str) -> CalendarError {
    CalendarError::Other(message.chars().take(160).collect())
}

fn answer_object(out: &str) -> Result<serde_json::Map<String, Value>, CalendarError> {
    let value: Value = serde_json::from_str(out.trim()).map_err(|_| other("the calendar helper answered something unreadable"))?;
    value.as_object().cloned().ok_or_else(|| other("the calendar helper answered something unreadable"))
}

/// Parse the helper's answer to a status request.
pub fn parse_status(out: &str) -> Result<AccessStatus, CalendarError> {
    let answer = answer_object(out)?;
    if let Some(raw) = answer.get("status").and_then(Value::as_str) {
        return AccessStatus::from_wire(raw).ok_or_else(|| other("the calendar helper sent an unknown status"));
    }
    if let Some(message) = answer.get("error").and_then(Value::as_str) {
        return Err(other(message));
    }
    Err(other("the calendar helper sent no status"))
}

fn parse_event(value: &Value) -> Option<CalendarEvent> {
    let object = value.as_object()?;
    let id = object.get("id")?.as_str()?.trim();
    if id.is_empty() {
        return None;
    }
    let title = object.get("title")?.as_str()?.trim().to_string();
    let start = object.get("start")?.as_i64()?;
    let end = object.get("end")?.as_i64()?;
    let all_day = object.get("all_day")?.as_bool()?;
    if end < start {
        return None;
    }
    if chrono::DateTime::<chrono::Utc>::from_timestamp(start, 0).is_none()
        || chrono::DateTime::<chrono::Utc>::from_timestamp(end, 0).is_none()
    {
        return None;
    }
    let location = object.get("location").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let meeting_url = object.get("meeting_url").or_else(|| object.get("url")).and_then(Value::as_str).and_then(eligible_meeting_url);
    let calendar = object
        .get("calendar")
        .or_else(|| object.get("calendar_title"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    Some(CalendarEvent { id: id.to_string(), title, start, end, all_day, location, meeting_url, calendar })
}

/// Parse the helper's answer to an events request, skipping malformed events and bounding the list.
pub fn parse_events(out: &str) -> Result<CalendarEvents, CalendarError> {
    let answer = answer_object(out)?;
    let raw_status = answer.get("status").and_then(Value::as_str).ok_or_else(|| other("the calendar helper sent no status"))?;
    let status = AccessStatus::from_wire(raw_status).ok_or_else(|| other("the calendar helper sent an unknown status"))?;
    if status != AccessStatus::Authorized {
        return Ok(CalendarEvents { status, events: Vec::new() });
    }
    let items = answer.get("events").and_then(Value::as_array).ok_or_else(|| other("the calendar helper sent no event list"))?;
    let mut events = Vec::new();
    for item in items {
        if events.len() >= MAX_EVENTS {
            break;
        }
        if let Some(event) = parse_event(item) {
            events.push(event);
        }
    }
    Ok(CalendarEvents { status, events })
}

fn valid_port(port: &str) -> bool {
    !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok()
}

/// Return a safe http/https meeting URL, or `None` for other schemes or malformed values.
pub fn eligible_meeting_url(raw: &str) -> Option<String> {
    let url = raw.trim();
    if url.is_empty() || url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\') {
        return None;
    }
    let rest = if url.get(..7).is_some_and(|prefix| prefix.eq_ignore_ascii_case("http://")) {
        &url[7..]
    } else if url.get(..8).is_some_and(|prefix| prefix.eq_ignore_ascii_case("https://")) {
        &url[8..]
    } else {
        return None;
    };
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    if authority.is_empty() {
        return None;
    }
    let host_port = match authority.rsplit_once('@') {
        Some((_, host_port)) => host_port,
        None => authority,
    };
    if host_port.is_empty() {
        return None;
    }
    if host_port.starts_with('[') {
        let close = host_port.find(']')?;
        if close <= 1 {
            return None;
        }
        let after = &host_port[close + 1..];
        if !after.is_empty() {
            let port = after.strip_prefix(':')?;
            if !valid_port(port) {
                return None;
            }
        }
    } else {
        let (host, port) = match host_port.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (host_port, None),
        };
        if host.is_empty() || host.contains([':', '[', ']']) {
            return None;
        }
        if let Some(port) = port {
            if !valid_port(port) {
                return None;
            }
        }
    }
    Some(url.to_string())
}

fn group_events(events: &[CalendarEvent], mut day_of: impl FnMut(chrono::DateTime<chrono::Utc>) -> chrono::NaiveDate) -> Vec<ScheduleDay> {
    let mut grouped: std::collections::BTreeMap<chrono::NaiveDate, Vec<CalendarEvent>> = std::collections::BTreeMap::new();
    for event in events {
        let Some(instant) = chrono::DateTime::<chrono::Utc>::from_timestamp(event.start, 0) else { continue };
        grouped.entry(day_of(instant)).or_default().push(event.clone());
    }
    grouped
        .into_iter()
        .map(|(date, mut events)| {
            events.sort_by(|a, b| {
                a.start.cmp(&b.start).then_with(|| a.end.cmp(&b.end)).then_with(|| a.id.cmp(&b.id)).then_with(|| a.title.cmp(&b.title))
            });
            ScheduleDay { date, events }
        })
        .collect()
}

/// Group events by calendar day in an explicit IANA time zone, sorted chronologically.
pub fn group_by_day(events: &[CalendarEvent], tz: chrono_tz::Tz) -> Vec<ScheduleDay> {
    group_events(events, |instant| instant.with_timezone(&tz).date_naive())
}

/// Group events by the system's local calendar day, sorted chronologically.
pub fn group_by_local_day(events: &[CalendarEvent]) -> Vec<ScheduleDay> {
    group_events(events, |instant| instant.with_timezone(&chrono::Local).date_naive())
}

/// Earliest event that has not ended at `now` (an in-progress event wins over later ones).
pub fn next_event<'a>(events: &'a [CalendarEvent], now: i64) -> Option<&'a CalendarEvent> {
    events.iter().filter(|event| event.end > now).min_by(|a, b| {
        a.start.cmp(&b.start).then_with(|| a.end.cmp(&b.end)).then_with(|| a.id.cmp(&b.id)).then_with(|| a.title.cmp(&b.title))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, TimeZone, Utc};

    fn event(id: &str, start: i64, end: i64) -> CalendarEvent {
        CalendarEvent {
            id: id.into(),
            title: format!("Event {id}"),
            start,
            end,
            all_day: false,
            location: None,
            meeting_url: None,
            calendar: None,
        }
    }

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn requests_are_single_json_objects_matching_the_helper_protocol() {
        let status: Value = serde_json::from_str(&status_request()).unwrap();
        assert_eq!(status, json!({ "cmd": "status" }));
        let events: Value = serde_json::from_str(&events_request()).unwrap();
        assert_eq!(events, json!({ "cmd": "events", "days": MAX_RANGE_DAYS }));
        assert_eq!(MAX_RANGE_DAYS, 7);
    }

    #[test]
    fn statuses_decode_all_six_wire_states_and_reject_malformed_answers() {
        for (wire, status) in [
            ("authorized", AccessStatus::Authorized),
            ("denied", AccessStatus::Denied),
            ("restricted", AccessStatus::Restricted),
            ("not_determined", AccessStatus::NotDetermined),
            ("unavailable", AccessStatus::Unavailable),
            ("error", AccessStatus::Error),
        ] {
            assert_eq!(status.as_str(), wire);
            assert_eq!(parse_status(&format!(r#"{{"status":"{wire}"}}"#)), Ok(status));
        }
        assert_eq!(parse_status("{\"status\":\"error\",\"error\":\"bad request\"}\n"), Ok(AccessStatus::Error));
        assert_eq!(parse_status(r#"{"error":"bad request"}"#), Err(CalendarError::Other("bad request".into())));
        assert!(matches!(parse_status(r#"{"status":"maybe"}"#), Err(CalendarError::Other(_))));
        assert!(matches!(parse_status("not json"), Err(CalendarError::Other(_))));
        assert!(matches!(parse_status(""), Err(CalendarError::Other(_))));
        let long = format!(r#"{{"error":"{}"}}"#, "x".repeat(500));
        match parse_status(&long) {
            Err(CalendarError::Other(m)) => assert_eq!(m.len(), 160),
            other => panic!("{other:?}"),
        }
        assert_eq!(parse_status(r#"{"status":"unavailable"}"#), Ok(AccessStatus::Unavailable));
    }

    #[test]
    fn events_parse_returns_only_the_needed_fields_and_skips_malformed_entries() {
        let body = json!({
            "status": "authorized",
            "events": [
                {
                    "id": "e1",
                    "title": "Standup",
                    "start": 1_700_000_000_i64,
                    "end": 1_700_001_800_i64,
                    "all_day": false,
                    "location": "  Room 1  ",
                    "meeting_url": "https://meet.example/x",
                    "calendar": "Work",
                    "notes": "private notes",
                    "attendees": [{"name": "Alice"}],
                    "calendar_identifier": "secret-calendar-id"
                },
                {
                    "id": "e2",
                    "title": "All day",
                    "start": 1_700_000_000_i64,
                    "end": 1_700_086_400_i64,
                    "all_day": true,
                    "meeting_url": "javascript:alert(1)"
                },
                {"id": "bad1", "title": "missing end", "start": 1, "all_day": false},
                {"id": "bad2", "title": "backwards", "start": 20, "end": 10, "all_day": false},
                {"id": "bad3", "title": "bad all day", "start": 1, "end": 2, "all_day": "no"},
                {"id": "bad4", "title": "bad start", "start": "1", "end": 2, "all_day": false},
                {"id": "bad5", "title": "out of range", "start": i64::MAX, "end": i64::MAX, "all_day": false},
                {"id": "", "title": "empty id", "start": 1, "end": 2, "all_day": false},
                "not an object",
                null
            ]
        })
        .to_string();
        let parsed = parse_events(&body).unwrap();
        assert_eq!(parsed.status, AccessStatus::Authorized);
        assert_eq!(parsed.events.len(), 2);
        assert_eq!(
            parsed.events[0],
            CalendarEvent {
                id: "e1".into(),
                title: "Standup".into(),
                start: 1_700_000_000,
                end: 1_700_001_800,
                all_day: false,
                location: Some("Room 1".into()),
                meeting_url: Some("https://meet.example/x".into()),
                calendar: Some("Work".into()),
            }
        );
        assert_eq!(parsed.events[1].id, "e2");
        assert!(parsed.events[1].all_day);
        assert_eq!(parsed.events[1].meeting_url, None, "unsafe schemes are dropped, event kept");
        assert_eq!(parsed.events[1].location, None);
        assert_eq!(parsed.events[1].calendar, None);
        let rendered = serde_json::to_string(&parsed.events).unwrap();
        assert!(!rendered.contains("private notes"));
        assert!(!rendered.contains("Alice"));
        assert!(!rendered.contains("secret-calendar-id"));
    }

    #[test]
    fn events_parse_bounds_the_list_and_accepts_optional_aliases() {
        let mut items: Vec<Value> = vec![json!({"id": "malformed"})];
        for i in 0..(MAX_EVENTS + 5) {
            items.push(json!({
                "id": format!("e{i}"),
                "title": format!("Event {i}"),
                "start": 1_700_000_000_i64 + i as i64 * 60,
                "end": 1_700_000_050_i64 + i as i64 * 60,
                "all_day": false,
                "url": "http://example.com/join",
                "calendar_title": "Personal"
            }));
        }
        let body = json!({ "status": "authorized", "events": items }).to_string();
        let parsed = parse_events(&body).unwrap();
        assert_eq!(parsed.events.len(), MAX_EVENTS);
        assert_eq!(parsed.events[0].id, "e0");
        assert_eq!(parsed.events[MAX_EVENTS - 1].id, format!("e{}", MAX_EVENTS - 1));
        assert_eq!(parsed.events[0].meeting_url.as_deref(), Some("http://example.com/join"));
        assert_eq!(parsed.events[0].calendar.as_deref(), Some("Personal"));
    }

    #[test]
    fn non_authorized_responses_never_expose_event_payloads_and_bad_responses_are_errors() {
        for status in ["denied", "restricted", "not_determined", "unavailable", "error"] {
            let body = json!({
                "status": status,
                "events": [{
                    "id": "secret", "title": "Private", "start": 1, "end": 2, "all_day": false
                }]
            })
            .to_string();
            let parsed = parse_events(&body).unwrap();
            assert_eq!(parsed.status.as_str(), status);
            assert!(parsed.events.is_empty(), "events hidden for {status}");
        }
        let error = parse_events(r#"{"status":"error","error":"bad request"}"#).unwrap();
        assert_eq!(error.status, AccessStatus::Error);
        assert!(error.events.is_empty());

        assert!(matches!(parse_events(""), Err(CalendarError::Other(_))));
        assert!(matches!(parse_events("not json"), Err(CalendarError::Other(_))));
        assert!(matches!(parse_events("[]"), Err(CalendarError::Other(_))));
        assert!(matches!(parse_events(r#"{"status":"authorized"}"#), Err(CalendarError::Other(_))));
        assert!(matches!(parse_events(r#"{"status":"authorized","events":"nope"}"#), Err(CalendarError::Other(_))));
        assert!(matches!(parse_events(r#"{"status":"maybe","events":[]}"#), Err(CalendarError::Other(_))));
        assert_eq!(
            parse_events(r#"{"status":"authorized","events":[]}"#).unwrap(),
            CalendarEvents { status: AccessStatus::Authorized, events: Vec::new() }
        );
    }

    #[test]
    fn meeting_urls_only_accept_safe_http_or_https_urls_with_a_host() {
        for good in [
            "https://meet.google.com/abc-defg-hij",
            "http://example.com/join?x=1#top",
            "  https://zoom.us/j/12345  ",
            "HTTPS://Teams.Example.COM/l/meetup",
            "https://user:pass@example.com/path",
            "https://[::1]:8443/meeting",
        ] {
            let normalized = good.trim();
            assert_eq!(eligible_meeting_url(good).as_deref(), Some(normalized), "{good}");
        }
        for bad in [
            "",
            "   ",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "ftp://example.com/file",
            "data:text/html,<script>alert(1)</script>",
            "mailto:someone@example.com",
            "//example.com/meeting",
            "https://",
            "https:///path",
            "https://?q=1",
            "https://#frag",
            "https://:443/path",
            "https://exa mple.com/meeting",
            "https://example.com/meeting\nx",
            "https://[::1/meeting",
            "https://example.com:port/meeting",
            "http://example.com\\meeting",
        ] {
            assert_eq!(eligible_meeting_url(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn grouping_uses_the_local_timezone_and_sorts_days_and_events() {
        let la: chrono_tz::Tz = "America/Los_Angeles".parse().unwrap();
        // 07:30 UTC on Jan 1 is 23:30 on Dec 31 in Los Angeles; 08:30 UTC is 00:30 on Jan 1.
        let late = Utc.with_ymd_and_hms(2024, 1, 1, 7, 30, 0).unwrap().timestamp();
        let early_next = Utc.with_ymd_and_hms(2024, 1, 1, 8, 30, 0).unwrap().timestamp();
        let later = Utc.with_ymd_and_hms(2024, 1, 1, 18, 0, 0).unwrap().timestamp();
        let mut a = event("b", early_next, early_next + 60);
        a.title = "B".into();
        let mut b = event("a", early_next, early_next + 60);
        b.title = "A".into();
        let mut c = event("c", later, later + 60);
        c.title = "C".into();
        let events = vec![c.clone(), a.clone(), event("late", late, late + 60), b.clone()];

        let days = group_by_day(&events, la);
        assert_eq!(days.len(), 2);
        assert_eq!(days[0].date, date(2023, 12, 31));
        assert_eq!(days[0].events.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["late"]);
        assert_eq!(days[1].date, date(2024, 1, 1));
        assert_eq!(days[1].events.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);

        let tokyo: chrono_tz::Tz = "Asia/Tokyo".parse().unwrap();
        let days = group_by_day(&events, tokyo);
        assert_eq!(days.len(), 2);
        assert_eq!(days[0].date, date(2024, 1, 1));
        assert_eq!(days[0].events.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["late", "a", "b"]);
        assert_eq!(days[1].date, date(2024, 1, 2));
        assert_eq!(days[1].events.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["c"]);
    }

    #[test]
    fn grouping_by_local_day_uses_the_system_offset() {
        let ts = Utc.with_ymd_and_hms(2024, 6, 15, 12, 0, 0).unwrap().timestamp();
        let expected = chrono::DateTime::<Utc>::from_timestamp(ts, 0).unwrap().with_timezone(&chrono::Local).date_naive();
        let days = group_by_local_day(&[event("a", ts, ts + 60), event("b", ts + 3600, ts + 3660)]);
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].date, expected);
        assert_eq!(days[0].events.len(), 2);
    }

    #[test]
    fn grouping_handles_dst_boundaries_and_invalid_timestamps_safely() {
        let ny: chrono_tz::Tz = "America/New_York".parse().unwrap();
        // 2024-03-10 06:59 UTC is 01:59 EST; 07:01 UTC is 03:01 EDT (same local day).
        let before = Utc.with_ymd_and_hms(2024, 3, 10, 6, 59, 0).unwrap().timestamp();
        let after = Utc.with_ymd_and_hms(2024, 3, 10, 7, 1, 0).unwrap().timestamp();
        let events = vec![event("a", before, before + 60), event("b", after, after + 60), event("bad", i64::MAX, i64::MAX)];
        let days = group_by_day(&events, ny);
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].date, date(2024, 3, 10));
        assert_eq!(days[0].events.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert!(group_by_day(&[], ny).is_empty());
    }

    #[test]
    fn next_event_prefers_an_ongoing_event_then_the_earliest_future_one() {
        let events = vec![
            event("ended", 100, 200),
            event("ongoing", 150, 300),
            event("future-late", 500, 600),
            event("future-soon-b", 400, 450),
            event("future-soon-a", 400, 450),
        ];
        assert_eq!(next_event(&events, 250).unwrap().id, "ongoing");
        assert_eq!(next_event(&events, 300).unwrap().id, "future-soon-a", "end == now is already over; tie by id");
        assert_eq!(next_event(&events, 399).unwrap().id, "future-soon-a");
        assert_eq!(next_event(&events, 700), None);
        assert_eq!(next_event(&[], 0), None);
        let single = vec![event("only", 10, 20)];
        assert_eq!(next_event(&single, 10).unwrap().id, "only");
        assert_eq!(next_event(&single, 20), None);
    }
}
