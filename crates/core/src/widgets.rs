//! Launcher widgets: catalog, persisted selection/order and read-only local data for the cards.
//!
//! The persisted preference is [`Widgets`]: at most [`Widgets::MAX`] unique [`WidgetRef`] entries
//! (native cards and extension widgets) in display order, defaulting to [`Widget::DEFAULT`] (recent
//! command, activity, now playing) and allowing an explicit empty list. Legacy persisted `"music"`
//! entries migrate transparently to [`Widget::NowPlaying`]. Extension widgets persist as
//! `{"extension":"<name>","widget":"<widget-name>"}` and stay selected even when the extension is
//! not currently discovered. Per-widget width overrides live in the settings map keyed by
//! [`WidgetRef::key`] and only accept the Raycast 12-unit sizes in [`WIDGET_WIDTHS`].
//! [`WeatherConfig`] holds the persisted weather setup used by the weather widget and
//! [`MarketsConfig`] the persisted stocks/crypto setup used by the markets widget. The data APIs
//! only read the existing stores: [`Frecency`] for the latest usable command and recorded activity
//! days, [`crate::models::Note`] for pinned/recent notes, [`crate::models::Chat`] for recent chats,
//! and [`crate::nowplaying::Ctl::media`] for local media. None of them writes storage or polls.

use crate::models::{Chat, Note};
use crate::nowplaying::Ctl;
use crate::ranking::Frecency;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// One card kind in the launcher widget catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Widget {
    RecentCommand,
    Activity,
    /// Now Playing card; persisted id `"now_playing"`, legacy `"music"` is read transparently.
    #[serde(alias = "music")]
    NowPlaying,
    Notes,
    RecentChats,
    Weather,
    MySchedule,
    NextEvent,
    /// Combined stocks and crypto card; persisted id `"markets"`.
    Markets,
    /// Open pull requests authored by, reviewing for, or assigned to the user.
    #[serde(rename = "github_pull_requests")]
    GitHubPullRequests,
    /// Unread GitHub notifications.
    #[serde(rename = "github_notifications")]
    GitHubNotifications,
    /// Recently updated GitHub repositories.
    #[serde(rename = "github_repositories")]
    GitHubRepositories,
}

impl Widget {
    /// Every supported widget kind, in catalog order.
    pub const ALL: [Widget; 12] = [
        Widget::RecentCommand,
        Widget::Activity,
        Widget::NowPlaying,
        Widget::Notes,
        Widget::RecentChats,
        Widget::Weather,
        Widget::MySchedule,
        Widget::NextEvent,
        Widget::Markets,
        Widget::GitHubPullRequests,
        Widget::GitHubNotifications,
        Widget::GitHubRepositories,
    ];

    /// The original three cards, selected by default and in the default display order.
    pub const DEFAULT: [Widget; 3] = [Widget::RecentCommand, Widget::Activity, Widget::NowPlaying];

    /// Stable persisted id of this widget kind.
    pub const fn id(self) -> &'static str {
        match self {
            Widget::RecentCommand => "recent_command",
            Widget::Activity => "activity",
            Widget::NowPlaying => "now_playing",
            Widget::Notes => "notes",
            Widget::RecentChats => "recent_chats",
            Widget::Weather => "weather",
            Widget::MySchedule => "my_schedule",
            Widget::NextEvent => "next_event",
            Widget::Markets => "markets",
            Widget::GitHubPullRequests => "github_pull_requests",
            Widget::GitHubNotifications => "github_notifications",
            Widget::GitHubRepositories => "github_repositories",
        }
    }

    /// Parse a stable id; legacy `"music"` also resolves to [`Widget::NowPlaying`].
    pub fn from_id(id: &str) -> Option<Widget> {
        match id {
            "recent_command" => Some(Widget::RecentCommand),
            "activity" => Some(Widget::Activity),
            "now_playing" | "music" => Some(Widget::NowPlaying),
            "notes" => Some(Widget::Notes),
            "recent_chats" => Some(Widget::RecentChats),
            "weather" => Some(Widget::Weather),
            "my_schedule" => Some(Widget::MySchedule),
            "next_event" => Some(Widget::NextEvent),
            "markets" => Some(Widget::Markets),
            "github_pull_requests" => Some(Widget::GitHubPullRequests),
            "github_notifications" => Some(Widget::GitHubNotifications),
            "github_repositories" => Some(Widget::GitHubRepositories),
            _ => None,
        }
    }
}

/// Maximum number of displayed launcher widgets.
pub const MAX_WIDGETS: usize = 4;

/// A widget name is a safe, single identifier component (ASCII lowercase letters, digits, `-` or
/// `_`), matching extension command names and never allowing path separators.
pub fn safe_widget_id(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// A selected launcher card: either a native [`Widget`] or a Raycast-compatible extension widget.
///
/// Native references persist as their existing string id; extension references persist as
/// `{"extension":"<name>","widget":"<widget-name>"}`. The stable [`WidgetRef::key`] is the
/// native id or `ext:<extension>:<widget>` and is used as the width override map key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WidgetRef {
    Native(Widget),
    Extension { extension: String, widget: String },
}

impl WidgetRef {
    /// Wrap a native widget card.
    pub const fn native(widget: Widget) -> Self {
        WidgetRef::Native(widget)
    }

    /// Build a validated extension widget reference; empty or unsafe names return `None`.
    pub fn extension(extension: impl AsRef<str>, widget: impl AsRef<str>) -> Option<Self> {
        let extension = extension.as_ref();
        let widget = widget.as_ref();
        (safe_widget_id(extension) && safe_widget_id(widget))
            .then(|| WidgetRef::Extension { extension: extension.to_string(), widget: widget.to_string() })
    }

    /// Stable key used for maps and deduplication: a native id or `ext:<extension>:<widget>`.
    pub fn key(&self) -> String {
        match self {
            WidgetRef::Native(widget) => widget.id().to_string(),
            WidgetRef::Extension { extension, widget } => format!("ext:{extension}:{widget}"),
        }
    }

    /// The native widget kind, or `None` for an extension widget.
    pub fn as_native(&self) -> Option<Widget> {
        match self {
            WidgetRef::Native(widget) => Some(*widget),
            WidgetRef::Extension { .. } => None,
        }
    }

    pub fn is_native(&self) -> bool {
        matches!(self, WidgetRef::Native(_))
    }

    /// The extension and widget names for an extension entry, or `None` for a native card.
    pub fn extension_parts(&self) -> Option<(&str, &str)> {
        match self {
            WidgetRef::Native(_) => None,
            WidgetRef::Extension { extension, widget } => Some((extension.as_str(), widget.as_str())),
        }
    }

    /// Parse a stable [`WidgetRef::key`]. Native `"music"` resolves to now playing.
    pub fn from_key(key: &str) -> Option<Self> {
        if let Some(rest) = key.strip_prefix("ext:") {
            let (extension, widget) = rest.split_once(':')?;
            return WidgetRef::extension(extension, widget);
        }
        Widget::from_id(key).map(WidgetRef::Native)
    }
}

impl From<Widget> for WidgetRef {
    fn from(widget: Widget) -> Self {
        WidgetRef::Native(widget)
    }
}

impl PartialEq<Widget> for WidgetRef {
    fn eq(&self, other: &Widget) -> bool {
        matches!(self, WidgetRef::Native(widget) if widget == other)
    }
}

impl PartialEq<WidgetRef> for Widget {
    fn eq(&self, other: &WidgetRef) -> bool {
        other == self
    }
}

impl Serialize for WidgetRef {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            WidgetRef::Native(widget) => widget.serialize(serializer),
            WidgetRef::Extension { extension, widget } => {
                use serde::ser::SerializeStruct;
                let mut out = serializer.serialize_struct("ExtensionWidgetRef", 2)?;
                out.serialize_field("extension", extension)?;
                out.serialize_field("widget", widget)?;
                out.end()
            }
        }
    }
}

impl<'de> Deserialize<'de> for WidgetRef {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        match value {
            serde_json::Value::String(id) => {
                Widget::from_id(&id).map(WidgetRef::Native).ok_or_else(|| serde::de::Error::custom("unknown native widget id"))
            }
            serde_json::Value::Object(mut map) => {
                if map.len() != 2 {
                    return Err(serde::de::Error::custom("expected an extension widget with exactly extension and widget"));
                }
                let extension = match map.remove("extension") {
                    Some(serde_json::Value::String(s)) => s,
                    _ => return Err(serde::de::Error::custom("extension widget requires a string extension")),
                };
                let widget = match map.remove("widget") {
                    Some(serde_json::Value::String(s)) => s,
                    _ => return Err(serde::de::Error::custom("extension widget requires a string widget")),
                };
                WidgetRef::extension(extension, widget)
                    .ok_or_else(|| serde::de::Error::custom("extension widget names must be safe non-empty ids"))
            }
            _ => Err(serde::de::Error::custom("expected a widget id or extension widget object")),
        }
    }
}

/// The settings key holding the per-widget width override map.
pub const WIDGET_WIDTHS_FIELD: &str = "launcher_widget_widths";

/// The allowed Raycast 12-unit row widths for a widget card.
pub const WIDGET_WIDTHS: [u8; 6] = [3, 4, 6, 8, 9, 12];

/// Whether `width` is one of the allowed Raycast 12-unit row sizes.
pub fn is_valid_widget_width(width: u8) -> bool {
    WIDGET_WIDTHS.contains(&width)
}

/// Legacy contextual width default for a row with `widget_count` cards (1→12, 2→6, 3→4, 4→6).
/// Counts outside 1..=4 fall back to full width.
pub fn default_widget_width(widget_count: usize) -> u8 {
    match widget_count {
        1 => 12,
        2 => 6,
        3 => 4,
        4 => 6,
        _ => 12,
    }
}

/// Drop invalid widths and keys and canonicalize legacy native ids in a width override map.
pub fn normalize_widget_widths<I>(entries: I) -> HashMap<String, u8>
where
    I: IntoIterator<Item = (String, u8)>,
{
    let mut entries: Vec<(String, u8)> = entries.into_iter().collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = HashMap::new();
    for (key, width) in entries {
        if !is_valid_widget_width(width) {
            continue;
        }
        let Some(widget) = WidgetRef::from_key(&key) else { continue };
        out.insert(widget.key(), width);
    }
    out
}

/// Width for `widget`: its persisted override when valid, else the legacy contextual default.
pub fn effective_widget_width(widths: &HashMap<String, u8>, widget: &WidgetRef, widget_count: usize) -> u8 {
    widths.get(&widget.key()).copied().filter(|width| is_valid_widget_width(*width)).unwrap_or_else(|| default_widget_width(widget_count))
}

/// The selected widgets in display order. The list is unique and holds at most
/// [`MAX_WIDGETS`] cards; [`Widgets::add`] rejects cards past the cap and [`Widgets::remove`]
/// allows an explicit empty selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Widgets(Vec<WidgetRef>);

impl Widgets {
    /// Maximum number of displayed launcher widgets.
    pub const MAX: usize = MAX_WIDGETS;

    /// The default selection: recent command, activity and now playing.
    pub fn all() -> Self {
        Widgets::new(Widget::DEFAULT)
    }

    /// No widgets.
    pub fn empty() -> Self {
        Widgets(Vec::new())
    }

    /// De-duplicate while keeping the first occurrence of each widget, capped at [`Widgets::MAX`].
    pub fn new<I, W>(items: I) -> Self
    where
        I: IntoIterator<Item = W>,
        W: Into<WidgetRef>,
    {
        let mut out = Vec::new();
        for widget in items {
            let widget = widget.into();
            if !out.contains(&widget) {
                out.push(widget);
                if out.len() == Self::MAX {
                    break;
                }
            }
        }
        Widgets(out)
    }

    pub fn as_slice(&self) -> &[WidgetRef] {
        &self.0
    }

    pub fn into_vec(self) -> Vec<WidgetRef> {
        self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn contains<W: Into<WidgetRef>>(&self, widget: W) -> bool {
        let widget = widget.into();
        self.0.contains(&widget)
    }

    pub fn iter(&self) -> std::slice::Iter<'_, WidgetRef> {
        self.0.iter()
    }

    /// Whether the list already shows [`Widgets::MAX`] cards.
    pub fn is_full(&self) -> bool {
        self.0.len() >= Self::MAX
    }

    /// Whether [`Widgets::add`] would add `widget`.
    pub fn can_add<W: Into<WidgetRef>>(&self, widget: W) -> bool {
        let widget = widget.into();
        !self.0.contains(&widget) && !self.is_full()
    }

    /// Append a widget at the end if it is not selected yet and the cap allows it.
    /// Returns whether the list changed; a full list rejects new cards without evicting any.
    pub fn add<W: Into<WidgetRef>>(&mut self, widget: W) -> bool {
        let widget = widget.into();
        if self.is_full() || self.0.contains(&widget) {
            return false;
        }
        self.0.push(widget);
        true
    }

    /// Remove a widget if present. Returns whether the list changed.
    pub fn remove<W: Into<WidgetRef>>(&mut self, widget: W) -> bool {
        let widget = widget.into();
        let Some(index) = self.0.iter().position(|w| *w == widget) else { return false };
        self.0.remove(index);
        true
    }

    /// Move a selected widget by `delta` positions, clamping at either edge.
    pub fn move_by<W: Into<WidgetRef>>(&mut self, widget: W, delta: isize) -> bool {
        let widget = widget.into();
        let Some(from) = self.0.iter().position(|w| *w == widget) else { return false };
        let to = (from as isize + delta).clamp(0, self.0.len() as isize - 1) as usize;
        self.move_index(from, to)
    }

    /// Move the widget at `from` to index `to` (drag reorder). Out-of-range indices are ignored.
    pub fn move_to(&mut self, from: usize, to: usize) -> bool {
        if from >= self.0.len() || to >= self.0.len() {
            return false;
        }
        self.move_index(from, to)
    }

    fn move_index(&mut self, from: usize, to: usize) -> bool {
        if from == to {
            return false;
        }
        let widget = self.0.remove(from);
        self.0.insert(to, widget);
        true
    }
}

impl Default for Widgets {
    fn default() -> Self {
        Self::all()
    }
}

impl std::ops::Deref for Widgets {
    type Target = [WidgetRef];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<'a> IntoIterator for &'a Widgets {
    type Item = &'a WidgetRef;
    type IntoIter = std::slice::Iter<'a, WidgetRef>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl IntoIterator for Widgets {
    type Item = WidgetRef;
    type IntoIter = std::vec::IntoIter<WidgetRef>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl Serialize for Widgets {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Widgets {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        let serde_json::Value::Array(items) = value else {
            return Err(serde::de::Error::custom("expected an array of launcher widgets"));
        };
        let known = items.into_iter().filter_map(|item| serde_json::from_value::<WidgetRef>(item).ok());
        Ok(Widgets::new(known))
    }
}

/// Temperature unit shown by the weather widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemperatureUnit {
    #[default]
    Celsius,
    Fahrenheit,
}

/// Resolved forecast location for the weather widget.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeatherLocation {
    /// Latitude in degrees (north positive).
    pub latitude: f64,
    /// Longitude in degrees (east positive).
    pub longitude: f64,
    /// IANA time zone name (for example `"Europe/Madrid"`) used to group the hourly forecast by day.
    pub timezone: String,
}

/// Persisted weather widget configuration.
///
/// An empty configuration (`city == ""` and `location == None`) and a manually entered city that
/// has not been resolved yet (`city != ""` and `location == None`) are both valid; the weather
/// widget shows its unavailable state without fetching until both a city and a resolved location
/// exist. `unit` is always explicit (`celsius` or `fahrenheit`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherConfig {
    /// Manual city label entered by the user; empty means no location is configured.
    pub city: String,
    /// Coordinates and IANA timezone resolved for `city`, or `None` while unresolved.
    pub location: Option<WeatherLocation>,
    /// Temperature unit shown by the weather widget.
    pub unit: TemperatureUnit,
}

/// One stock quote shown by the Markets widget.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StockQuote {
    /// Normalized uppercase ticker symbol (for example `"AAPL"` or `"^GSPC"`).
    pub symbol: String,
    /// Display name (`shortName` or `longName` fallback from the provider).
    pub name: String,
    /// Current regular market price.
    pub price: f64,
    /// Daily change percent (`regularMarketChangePercent`).
    pub change_percent: f64,
    /// Quote currency code (for example `"USD"`).
    pub currency: String,
    /// Trailing non-null close prices for the 5-day sparkline.
    pub sparkline: Vec<f64>,
}

/// One crypto quote shown by the Markets widget.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CryptoQuote {
    /// Canonical CoinGecko id (for example `"bitcoin"`).
    pub id: String,
    /// Provider ticker symbol (for example `"btc"`).
    pub symbol: String,
    /// Display name (for example `"Bitcoin"`).
    pub name: String,
    /// Current price in USD.
    pub price: f64,
    /// 24-hour price change percent.
    pub change_percent_24h: f64,
    /// Optional trailing finite points from the 7-day sparkline.
    pub sparkline: Vec<f64>,
}

/// One combined markets snapshot for the launcher card and detail sheet.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MarketsSnapshot {
    pub stocks: Vec<StockQuote>,
    pub crypto: Vec<CryptoQuote>,
    /// Unix seconds when the snapshot was fetched.
    pub fetched_at: i64,
}

/// Typed markets provider errors; no rendered/localized UI strings live here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarketsError {
    /// Configuration has no symbols, an invalid symbol, or too many symbols in a category.
    InvalidConfig,
    /// Transport could not reach the service or timed out.
    Offline,
    /// Service answered HTTP 429.
    RateLimited,
    /// Service answered a non-200, non-429 HTTP status.
    Http(u16),
    /// Response was missing, malformed, oversized, or had invalid values.
    Parse,
    /// Service returned no result for a requested symbol.
    NoData,
}

/// Persisted markets widget configuration.
///
/// Defaults are stocks `AAPL`, `MSFT`, `NVDA` and crypto `bitcoin`, `ethereum`, `solana`.
/// At most six entries per category and at least one symbol total are allowed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MarketsConfig {
    /// Configured stock symbols, normalized uppercase and deduplicated.
    pub stocks: Vec<String>,
    /// Configured canonical CoinGecko ids, deduplicated.
    pub crypto: Vec<String>,
}

impl Default for MarketsConfig {
    fn default() -> Self {
        MarketsConfig {
            stocks: vec!["AAPL".into(), "MSFT".into(), "NVDA".into()],
            crypto: vec!["bitcoin".into(), "ethereum".into(), "solana".into()],
        }
    }
}

/// The most recent usable command, resolved from [`Frecency`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentCommand {
    pub id: String,
    pub title: String,
    /// Unix seconds of its latest recorded use.
    pub last_used: i64,
}

/// Latest used item that `title_of` still resolves to a non-empty title. Stale ids (removed
/// commands) are skipped; the search changes nothing in `frecency`.
pub fn recent_command(frecency: &Frecency, mut title_of: impl FnMut(&str) -> Option<String>) -> Option<RecentCommand> {
    for (id, last_used) in frecency.recent_used() {
        let Some(title) = title_of(id) else { continue };
        let title = title.trim();
        if !title.is_empty() {
            return Some(RecentCommand { id: id.to_string(), title: title.to_string(), last_used });
        }
    }
    None
}

/// Calendar days shown by the activity card, including today.
pub const ACTIVITY_DAYS: usize = 7;
const DAY_SECS: i64 = 86_400;

/// One calendar day (UTC, days since the Unix epoch) of the activity window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActivityDay {
    pub day: i64,
    /// At least one recorded use timestamp falls on this day.
    pub active: bool,
}

/// Recorded activity in the last [`ACTIVITY_DAYS`] calendar days, oldest first.
///
/// `Frecency` keeps at most a few recent timestamps per item, so this is what the recorded history
/// shows, not a total execution count. Use `recorded_days`, never the total counter, for the card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activity {
    pub days: [ActivityDay; ACTIVITY_DAYS],
    /// Distinct days in the window with a recorded use timestamp.
    pub recorded_days: u8,
}

impl Activity {
    pub fn has_recorded_activity(&self) -> bool {
        self.recorded_days > 0
    }
}

/// Activity of the last seven UTC calendar days ending on `now`'s day, oldest first.
pub fn activity(frecency: &Frecency, now: i64) -> Activity {
    let today = now.div_euclid(DAY_SECS);
    let first = today - (ACTIVITY_DAYS as i64 - 1);
    let mut active = [false; ACTIVITY_DAYS];
    for usage in frecency.items.values() {
        for &timestamp in &usage.recent {
            let day = timestamp.div_euclid(DAY_SECS);
            if (first..=today).contains(&day) {
                active[(day - first) as usize] = true;
            }
        }
    }
    let days = std::array::from_fn(|i| ActivityDay { day: first + i as i64, active: active[i] });
    let recorded_days = active.iter().filter(|&&on| on).count() as u8;
    Activity { days, recorded_days }
}

/// Read-only media data for the music card, if the controller currently has a track.
pub fn media(ctl: &Ctl, now: f64) -> Option<crate::nowplaying::Media> {
    ctl.media(now)
}

/// Upper bound applied to each row list returned by the compact widget summaries.
pub const WIDGET_SUMMARY_LIMIT: usize = 5;

fn summary_limit(limit: usize) -> usize {
    limit.min(WIDGET_SUMMARY_LIMIT)
}

/// One compact, read-only note row for the Notes widget; it never includes the note body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteSummary {
    pub id: String,
    pub title: String,
    pub pinned: bool,
    /// Unix seconds of the last text change (`Note::modified`).
    pub modified: i64,
}

/// Pinned and recent notes for the Notes widget.
///
/// Ordering: `pinned` keeps the existing pin order (`pinned_at` ascending, input order on ties);
/// `recent` is `modified` descending (input order on ties) and excludes pinned and deleted notes.
/// The notes store has no opened-at timestamp, so [`NotesSummary::has_opened_at`] is always `false`
/// and recent order falls back to `modified`; storage is not changed. Each list is bounded to
/// `limit.min(WIDGET_SUMMARY_LIMIT)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotesSummary {
    pub pinned: Vec<NoteSummary>,
    pub recent: Vec<NoteSummary>,
    /// Always `false`: notes persist `created`, `modified` and `pinned_at`, never an opened time.
    pub has_opened_at: bool,
}

/// Bounded read-only summary of the notes store. Uses [`crate::notes::browse`] ordering so the
/// existing pin and modified semantics are preserved; notes with blank ids are skipped because they
/// cannot be opened, and duplicate ids appear once in the first usable position.
pub fn notes_summary(notes: &[Note], limit: usize) -> NotesSummary {
    let limit = summary_limit(limit);
    let mut summary = NotesSummary { pinned: Vec::new(), recent: Vec::new(), has_opened_at: false };
    if limit == 0 {
        return summary;
    }
    let mut seen = std::collections::HashSet::new();
    for note in crate::notes::browse(notes, "") {
        if note.id.trim().is_empty() || !seen.insert(note.id.as_str()) {
            continue;
        }
        let row = NoteSummary {
            id: note.id.clone(),
            title: crate::notes::display_title(note),
            pinned: note.pinned_at.is_some(),
            modified: note.modified,
        };
        if note.pinned_at.is_some() {
            if summary.pinned.len() < limit {
                summary.pinned.push(row);
            }
        } else if summary.recent.len() < limit {
            summary.recent.push(row);
        }
    }
    summary
}

/// One compact, read-only conversation row for the recent chats widget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatSummary {
    /// Stable conversation id for opening it.
    pub id: String,
    pub title: String,
    /// Unix seconds of the last answer (`Chat::updated`).
    pub updated: i64,
}

fn summary_title(raw: &str) -> Option<String> {
    let line = raw.lines().find(|line| !line.trim().is_empty())?;
    let trimmed: String = line.trim().chars().take(80).collect();
    let trimmed = trimmed.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn chat_summary_title(chat: &Chat) -> String {
    summary_title(&chat.title)
        .or_else(|| chat.turns.iter().find_map(|(question, _)| summary_title(question)))
        .unwrap_or_else(|| "Untitled".into())
}

/// Bounded recent conversations from the existing chat list, `updated` descending with stable id
/// ascending tie-break. Blank ids cannot be opened and are skipped; duplicate ids keep the newest
/// entry (first on equal `updated`). Titles are trimmed to one line and at most 80 characters,
/// falling back to the first usable question or `"Untitled"`. The input list is not mutated.
/// At most `limit.min(WIDGET_SUMMARY_LIMIT)` rows are returned.
pub fn chats_summary(chats: &[Chat], limit: usize) -> Vec<ChatSummary> {
    let limit = summary_limit(limit);
    if limit == 0 {
        return Vec::new();
    }
    let mut candidates: Vec<&Chat> = chats.iter().filter(|chat| !chat.id.trim().is_empty()).collect();
    candidates.sort_by(|a, b| b.updated.cmp(&a.updated).then_with(|| a.id.cmp(&b.id)));
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for chat in candidates {
        if !seen.insert(chat.id.as_str()) {
            continue;
        }
        out.push(ChatSummary { id: chat.id.clone(), title: chat_summary_title(chat), updated: chat.updated });
        if out.len() == limit {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Chat, Note};
    use crate::nowplaying::{Ctl, PlayState, Snapshot};
    use crate::ranking::Frecency;

    const DAY: i64 = 86_400;

    // ---------------------------------------------------------------- selection and order

    #[test]
    fn default_has_all_three_in_order() {
        let w = Widgets::default();
        assert_eq!(w.as_slice(), &[Widget::RecentCommand, Widget::Activity, Widget::NowPlaying]);
        assert_eq!(w.as_slice(), &Widget::DEFAULT);
        assert_eq!(w.len(), Widget::DEFAULT.len());
        assert!(!w.is_empty());
        for kind in Widget::DEFAULT {
            assert!(w.contains(kind));
        }
    }

    #[test]
    fn catalog_has_stable_ids_and_default_keeps_the_original_three() {
        let ids: Vec<_> = Widget::ALL.iter().map(|w| w.id()).collect();
        assert_eq!(
            ids,
            [
                "recent_command",
                "activity",
                "now_playing",
                "notes",
                "recent_chats",
                "weather",
                "my_schedule",
                "next_event",
                "markets",
                "github_pull_requests",
                "github_notifications",
                "github_repositories",
            ]
        );
        assert_eq!(Widget::ALL.len(), 12, "the three GitHub widgets follow Markets in the catalog");
        for kind in Widget::ALL {
            assert_eq!(Widget::from_id(kind.id()), Some(kind));
            assert_eq!(serde_json::to_string(&kind).unwrap(), format!(r#""{}""#, kind.id()));
        }
        assert_eq!(Widget::from_id("music"), Some(Widget::NowPlaying), "legacy id is accepted by the parser");
        assert_eq!(Widget::from_id("future_card"), None);
        assert_eq!(Widgets::default().as_slice(), &[Widget::RecentCommand, Widget::Activity, Widget::NowPlaying]);
        assert_eq!(Widgets::all(), Widgets::default(), "all() keeps the original default selection for existing callers");
        assert_eq!(Widgets::MAX, 4);
        assert_eq!(MAX_WIDGETS, 4);
    }

    #[test]
    fn github_widgets_round_trip_ids_without_changing_defaults_cap_or_legacy_arrays() {
        assert_eq!(Widget::GitHubPullRequests.id(), "github_pull_requests");
        assert_eq!(Widget::GitHubNotifications.id(), "github_notifications");
        assert_eq!(Widget::GitHubRepositories.id(), "github_repositories");
        for kind in [Widget::GitHubPullRequests, Widget::GitHubNotifications, Widget::GitHubRepositories] {
            assert_eq!(Widget::from_id(kind.id()), Some(kind));
            assert_eq!(Widget::from_id(&format!("music_{}", kind.id())), None);
            assert_eq!(serde_json::to_string(&kind).unwrap(), format!(r#""{}""#, kind.id()));
            assert_eq!(WidgetRef::from_key(kind.id()), Some(WidgetRef::native(kind)));
            assert_eq!(WidgetRef::native(kind).key(), kind.id());
        }
        assert_eq!(Widget::ALL[9..], [Widget::GitHubPullRequests, Widget::GitHubNotifications, Widget::GitHubRepositories]);
        assert_eq!(Widget::DEFAULT, [Widget::RecentCommand, Widget::Activity, Widget::NowPlaying]);
        assert_eq!(Widgets::default().as_slice(), &Widget::DEFAULT);
        assert_eq!(Widgets::MAX, 4);

        let legacy: Widgets = serde_json::from_str(r#"["music","activity"]"#).unwrap();
        assert_eq!(serde_json::to_string(&legacy).unwrap(), r#"["now_playing","activity"]"#);

        let github: Widgets =
            serde_json::from_str(r#"["markets","github_pull_requests","github_notifications","github_repositories","weather"]"#).unwrap();
        assert_eq!(
            github.as_slice(),
            &[Widget::Markets, Widget::GitHubPullRequests, Widget::GitHubNotifications, Widget::GitHubRepositories,],
            "the four-card cap still keeps unique cards in declared order"
        );
        assert_eq!(
            serde_json::to_string(&github).unwrap(),
            r#"["markets","github_pull_requests","github_notifications","github_repositories"]"#
        );
        assert_eq!(serde_json::to_string(&Widgets::default()).unwrap(), r#"["recent_command","activity","now_playing"]"#);
    }

    #[test]
    fn cap_rejects_adds_reorders_and_keeps_membership_without_eviction() {
        let mut w = Widgets::new(Widget::ALL);
        assert_eq!(w.as_slice(), &Widget::ALL[..4], "constructing from the catalog keeps the first four in order");
        assert!(w.is_full());
        assert!(!w.can_add(Widget::Weather));
        assert!(!w.add(Widget::Weather), "a full selection rejects another card");
        assert_eq!(w.as_slice(), &Widget::ALL[..4], "rejected add changes nothing and evicts nothing");
        assert!(!w.add(Widget::Notes), "duplicate add is still a no-op");
        assert!(!w.can_add(Widget::Notes));

        assert!(w.move_to(0, 3));
        assert_eq!(w.as_slice(), &[Widget::Activity, Widget::NowPlaying, Widget::Notes, Widget::RecentCommand]);
        assert!(w.move_by(Widget::Notes, -2));
        assert_eq!(w.as_slice(), &[Widget::Notes, Widget::Activity, Widget::NowPlaying, Widget::RecentCommand]);
        assert_eq!(w.len(), Widgets::MAX, "reordering preserves the cap and exact membership");

        assert!(w.remove(Widget::Activity));
        assert!(!w.is_full());
        assert!(w.can_add(Widget::Weather));
        assert!(w.add(Widget::Weather));
        assert!(w.is_full());
        assert_eq!(w.as_slice(), &[Widget::Notes, Widget::NowPlaying, Widget::RecentCommand, Widget::Weather]);
        assert!(!w.add(Widget::MySchedule));
        assert_eq!(w.as_slice(), &[Widget::Notes, Widget::NowPlaying, Widget::RecentCommand, Widget::Weather]);
    }

    #[test]
    fn constructor_and_deserialize_deduplicate_before_the_cap() {
        let w = Widgets::new([
            Widget::RecentCommand,
            Widget::RecentCommand,
            Widget::Activity,
            Widget::NowPlaying,
            Widget::Notes,
            Widget::Weather,
        ]);
        assert_eq!(w.as_slice(), &Widget::ALL[..4]);

        let legacy_duplicate: Widgets = serde_json::from_str(r#"["music","now_playing","activity"]"#).unwrap();
        assert_eq!(legacy_duplicate.as_slice(), &[Widget::NowPlaying, Widget::Activity]);

        let oversized: Widgets = serde_json::from_str(r#"["notes","recent_chats","weather","my_schedule","next_event"]"#).unwrap();
        assert_eq!(oversized.as_slice(), &Widget::ALL[3..7]);
        assert_eq!(serde_json::to_string(&oversized).unwrap(), r#"["notes","recent_chats","weather","my_schedule"]"#);
    }

    #[test]
    fn weather_config_defaults_allow_empty_and_unresolved_and_round_trip_explicitly() {
        let empty = WeatherConfig::default();
        assert_eq!(empty.city, "");
        assert_eq!(empty.location, None);
        assert_eq!(empty.unit, TemperatureUnit::Celsius);
        assert_eq!(
            serde_json::to_string(&empty).unwrap(),
            r#"{"city":"","location":null,"unit":"celsius"}"#,
            "an unavailable/empty weather config is valid and serializes explicitly"
        );

        let unresolved: WeatherConfig = serde_json::from_str(r#"{"city":"Nowhere"}"#).unwrap();
        assert_eq!(unresolved.city, "Nowhere");
        assert_eq!(unresolved.location, None);
        assert_eq!(unresolved.unit, TemperatureUnit::Celsius);

        let full_json =
            r#"{"city":"Madrid","location":{"latitude":40.4168,"longitude":-3.7038,"timezone":"Europe/Madrid"},"unit":"fahrenheit"}"#;
        let full: WeatherConfig = serde_json::from_str(full_json).unwrap();
        assert_eq!(full.city, "Madrid");
        assert_eq!(full.location, Some(WeatherLocation { latitude: 40.4168, longitude: -3.7038, timezone: "Europe/Madrid".into() }));
        assert_eq!(full.unit, TemperatureUnit::Fahrenheit);
        assert_eq!(serde_json::to_string(&full).unwrap(), full_json);

        let celsius: WeatherConfig = serde_json::from_str(r#"{"unit":"celsius"}"#).unwrap();
        assert_eq!(celsius.unit, TemperatureUnit::Celsius);
        assert!(serde_json::from_str::<WeatherConfig>(r#"{"unit":"kelvin"}"#).is_err());
        assert!(
            serde_json::from_str::<WeatherConfig>(r#"{"location":{"latitude":1.0,"longitude":2.0}}"#).is_err(),
            "a resolved location requires coordinates and timezone"
        );
    }

    #[test]
    fn empty_is_allowed_and_can_be_filled_again() {
        let mut w = Widgets::empty();
        assert!(w.is_empty());
        assert_eq!(w.len(), 0);
        assert!(w.add(Widget::NowPlaying));
        assert_eq!(w.as_slice(), &[Widget::NowPlaying]);
        let mut all = Widgets::default();
        for kind in Widget::DEFAULT {
            assert!(all.remove(kind));
        }
        assert!(all.is_empty(), "removing every card leaves an explicit empty selection");
        assert_eq!(all, Widgets::empty());
    }

    #[test]
    fn add_appends_once_and_remove_reports_whether_it_was_there() {
        let mut w = Widgets::empty();
        assert!(w.add(Widget::Activity));
        assert!(w.add(Widget::NowPlaying));
        assert!(!w.add(Widget::Activity), "adding an existing card is a no-op");
        assert_eq!(w.as_slice(), &[Widget::Activity, Widget::NowPlaying]);
        assert!(w.remove(Widget::Activity));
        assert!(!w.remove(Widget::Activity));
        assert_eq!(w.as_slice(), &[Widget::NowPlaying]);
    }

    #[test]
    fn move_by_and_move_to_reorder_without_duplicating() {
        let mut w = Widgets::default();
        assert!(w.move_by(Widget::NowPlaying, -2));
        assert_eq!(w.as_slice(), &[Widget::NowPlaying, Widget::RecentCommand, Widget::Activity]);
        assert!(w.move_by(Widget::NowPlaying, 99), "the destination clamps to the end");
        assert_eq!(w.as_slice(), &[Widget::RecentCommand, Widget::Activity, Widget::NowPlaying]);
        assert!(!w.move_by(Widget::NowPlaying, 1), "already at the edge: nothing changed");
        assert!(!w.move_by(Widget::NowPlaying, 0));

        assert!(w.move_to(0, 2));
        assert_eq!(w.as_slice(), &[Widget::Activity, Widget::NowPlaying, Widget::RecentCommand]);
        assert!(!w.move_to(2, 2));
        assert!(!w.move_to(3, 0), "out of range leaves the order alone");
        assert!(!w.move_to(0, 3));
        assert_eq!(w.as_slice(), &[Widget::Activity, Widget::NowPlaying, Widget::RecentCommand]);

        let mut empty = Widgets::empty();
        assert!(!empty.move_by(Widget::NowPlaying, 1));
        assert!(!empty.move_to(0, 1));
        assert!(!Widgets::default().move_by(Widget::NowPlaying, 0), "absent from a custom list");
    }

    #[test]
    fn markets_config_defaults_serialize_and_allow_partial_override() {
        let default = MarketsConfig::default();
        assert_eq!(default.stocks, vec!["AAPL", "MSFT", "NVDA"]);
        assert_eq!(default.crypto, vec!["bitcoin", "ethereum", "solana"]);
        assert_eq!(
            serde_json::to_string(&default).unwrap(),
            r#"{"stocks":["AAPL","MSFT","NVDA"],"crypto":["bitcoin","ethereum","solana"]}"#
        );

        let partial: MarketsConfig = serde_json::from_str(r#"{"stocks":["TSLA"]}"#).unwrap();
        assert_eq!(partial.stocks, vec!["TSLA"]);
        assert_eq!(partial.crypto, default.crypto);

        let crypto_only: MarketsConfig = serde_json::from_str(r#"{"crypto":["bitcoin"]}"#).unwrap();
        assert_eq!(crypto_only.stocks, default.stocks);
        assert_eq!(crypto_only.crypto, vec!["bitcoin"]);

        let round: MarketsConfig = serde_json::from_str(&serde_json::to_string(&partial).unwrap()).unwrap();
        assert_eq!(round, partial);
    }

    #[test]
    fn markets_quote_types_serialize_with_stable_field_names() {
        let stock = StockQuote {
            symbol: "AAPL".into(),
            name: "Apple Inc.".into(),
            price: 193.0,
            change_percent: 1.25,
            currency: "USD".into(),
            sparkline: vec![190.0, 193.0],
        };
        let crypto = CryptoQuote {
            id: "bitcoin".into(),
            symbol: "btc".into(),
            name: "Bitcoin".into(),
            price: 50000.0,
            change_percent_24h: 2.5,
            sparkline: vec![49000.0, 50000.0],
        };
        let snapshot = MarketsSnapshot { stocks: vec![stock.clone()], crypto: vec![crypto.clone()], fetched_at: 123 };
        let value = serde_json::to_value(&snapshot).unwrap();
        assert_eq!(value["fetched_at"], 123);
        assert_eq!(value["stocks"][0]["symbol"], "AAPL");
        assert_eq!(value["stocks"][0]["change_percent"], 1.25);
        assert_eq!(value["crypto"][0]["change_percent_24h"], 2.5);
        let back: MarketsSnapshot = serde_json::from_value(value).unwrap();
        assert_eq!(back, snapshot);
    }

    #[test]
    fn serde_keeps_declared_order_deduplicates_and_ignores_unknown_cards() {
        let w: Widgets = serde_json::from_str(r#"["music","music","future_card","activity"]"#).unwrap();
        assert_eq!(w.as_slice(), &[Widget::NowPlaying, Widget::Activity]);
        assert_eq!(serde_json::to_string(&w).unwrap(), r#"["now_playing","activity"]"#);

        let empty = serde_json::from_str::<Widgets>("[]").unwrap();
        assert_eq!(empty, Widgets::empty());
        assert_eq!(serde_json::to_string(&Widgets::default()).unwrap(), r#"["recent_command","activity","now_playing"]"#);

        assert!(serde_json::from_str::<Widgets>(r#""music""#).is_err(), "a scalar is not a widget list");
    }

    #[test]
    fn serde_migrates_legacy_music_and_canonicalizes_all_catalog_ids() {
        let legacy: Widgets = serde_json::from_str(r#"["music"]"#).unwrap();
        assert_eq!(serde_json::to_string(&legacy).unwrap(), r#"["now_playing"]"#);

        let all_ids =
            r#"["recent_command","activity","now_playing","notes","recent_chats","weather","my_schedule","next_event","markets"]"#;
        let all: Widgets = serde_json::from_str(all_ids).unwrap();
        assert_eq!(
            serde_json::to_string(&all).unwrap(),
            r#"["recent_command","activity","now_playing","notes"]"#,
            "the catalog serializes canonically and keeps at most the first four selected kinds"
        );

        let exact: Widgets = serde_json::from_str(r#"["notes","recent_chats","weather","my_schedule"]"#).unwrap();
        assert_eq!(serde_json::to_string(&exact).unwrap(), r#"["notes","recent_chats","weather","my_schedule"]"#);
        assert_eq!(serde_json::to_string(&Widgets::default()).unwrap(), r#"["recent_command","activity","now_playing"]"#);
    }

    #[test]
    fn serde_cap_counts_unique_known_cards_in_declared_order() {
        let w: Widgets =
            serde_json::from_str(r#"["weather","future_card","notes","weather","recent_chats","my_schedule","next_event"]"#).unwrap();
        assert_eq!(
            serde_json::to_string(&w).unwrap(),
            r#"["weather","notes","recent_chats","my_schedule"]"#,
            "unknown entries are ignored before the four-card cap and duplicates do not take slots"
        );
    }

    // ---------------------------------------------------------------- widget refs and width model

    #[test]
    fn widget_ref_keys_and_serialization_distinguish_native_and_extension() {
        let native = WidgetRef::native(Widget::Notes);
        assert_eq!(native.key(), "notes");
        assert_eq!(native.as_native(), Some(Widget::Notes));
        assert!(native.is_native());
        assert_eq!(serde_json::to_string(&native).unwrap(), r#""notes""#);

        let ext = WidgetRef::extension("github-tools", "pull_requests").expect("valid extension widget");
        assert_eq!(ext.key(), "ext:github-tools:pull_requests");
        assert_eq!(ext.as_native(), None);
        assert!(!ext.is_native());
        assert_eq!(ext.extension_parts(), Some(("github-tools", "pull_requests")));
        assert_eq!(serde_json::to_string(&ext).unwrap(), r#"{"extension":"github-tools","widget":"pull_requests"}"#);
        let back: WidgetRef = serde_json::from_str(r#"{"extension":"github-tools","widget":"pull_requests"}"#).unwrap();
        assert_eq!(back, ext);
        assert_eq!(WidgetRef::from_key(&ext.key()), Some(ext));
        assert_eq!(WidgetRef::from_key("music"), Some(WidgetRef::native(Widget::NowPlaying)));
        assert_eq!(WidgetRef::from_key("future_card"), None);
    }

    #[test]
    fn extension_widget_ids_require_safe_non_empty_names() {
        for bad in ["", "Upper", "has space", "../evil", "a/b", "a\\b", "a.b", "a:b", "á", "x\0y"] {
            assert!(WidgetRef::extension(bad, "ok").is_none(), "extension {bad:?}");
            assert!(WidgetRef::extension("ok", bad).is_none(), "widget {bad:?}");
            assert!(WidgetRef::from_key(&format!("ext:{bad}:ok")).is_none(), "key extension {bad:?}");
        }
        for good in ["a", "github-tools", "widget_2", "x-y_z9"] {
            assert!(WidgetRef::extension(good, good).is_some(), "{good:?} is a safe id");
        }
    }

    #[test]
    fn serde_round_trips_extension_entries_dedupes_and_caps_across_native_and_extension() {
        let json = r#"[
            "notes",
            {"extension":"github-tools","widget":"pull_requests"},
            {"extension":"unknown-not-discovered","widget":"still_here"},
            {"extension":"github-tools","widget":"pull_requests"},
            "music",
            "future_card",
            {"extension":"","widget":"bad"},
            {"extension":"bad/name","widget":"x"},
            {"extension":"x","widget":"y","extra":true},
            "weather",
            "activity"
        ]"#;
        let w: Widgets = serde_json::from_str(json).unwrap();
        assert_eq!(w.len(), 4, "the cap counts native and extension entries together");
        assert_eq!(
            w.as_slice(),
            &[
                WidgetRef::native(Widget::Notes),
                WidgetRef::extension("github-tools", "pull_requests").unwrap(),
                WidgetRef::extension("unknown-not-discovered", "still_here").unwrap(),
                WidgetRef::native(Widget::NowPlaying),
            ]
        );
        let out = serde_json::to_string(&w).unwrap();
        assert_eq!(
            out,
            r#"["notes",{"extension":"github-tools","widget":"pull_requests"},{"extension":"unknown-not-discovered","widget":"still_here"},"now_playing"]"#
        );
        let back: Widgets = serde_json::from_str(&out).unwrap();
        assert_eq!(back, w, "extension entries survive a round trip even without discovery");
    }

    #[test]
    fn extension_widgets_share_add_remove_reorder_and_cap_with_native() {
        let ext = WidgetRef::extension("acme", "board").unwrap();
        let mut w = Widgets::new([Widget::RecentCommand, Widget::Activity, Widget::NowPlaying]);
        assert!(w.can_add(ext.clone()));
        assert!(w.add(ext.clone()));
        assert!(w.is_full());
        assert!(!w.add(Widget::Notes));
        assert!(w.contains(ext.clone()));
        assert!(w.contains(Widget::Activity), "native lookups still work among extension entries");
        assert!(!w.add(ext.clone()), "duplicate extension entry is a no-op");
        assert!(w.move_by(ext.clone(), -3));
        assert_eq!(
            w.as_slice(),
            &[
                ext.clone(),
                WidgetRef::native(Widget::RecentCommand),
                WidgetRef::native(Widget::Activity),
                WidgetRef::native(Widget::NowPlaying),
            ]
        );
        assert!(w.remove(ext.clone()));
        assert!(!w.remove(ext.clone()));
        assert!(w.add(Widget::Notes));
        assert_eq!(serde_json::to_string(&w).unwrap(), r#"["recent_command","activity","now_playing","notes"]"#);
    }

    #[test]
    fn widget_widths_allow_the_raycast_sizes_and_normalize_maps() {
        use std::collections::HashMap;
        assert_eq!(WIDGET_WIDTHS, [3, 4, 6, 8, 9, 12]);
        for w in WIDGET_WIDTHS {
            assert!(is_valid_widget_width(w));
        }
        for w in [0u8, 1, 2, 5, 7, 10, 11, 13, 16, 255] {
            assert!(!is_valid_widget_width(w), "{w}");
        }
        assert_eq!(default_widget_width(1), 12);
        assert_eq!(default_widget_width(2), 6);
        assert_eq!(default_widget_width(3), 4);
        assert_eq!(default_widget_width(4), 6);

        let mut map = HashMap::new();
        map.insert("notes".to_string(), 9);
        map.insert("music".to_string(), 6);
        map.insert("recent_command".to_string(), 5);
        map.insert("unknown_native".to_string(), 4);
        map.insert("../evil".to_string(), 4);
        map.insert("ext:acme:board".to_string(), 12);
        map.insert("ext:Bad:board".to_string(), 4);
        let normalized = normalize_widget_widths(map);
        assert_eq!(
            normalized,
            HashMap::from([("notes".to_string(), 9), ("now_playing".to_string(), 6), ("ext:acme:board".to_string(), 12),])
        );
        let ext = WidgetRef::extension("acme", "board").unwrap();
        assert_eq!(effective_widget_width(&normalized, &WidgetRef::native(Widget::Notes), 3), 9);
        assert_eq!(effective_widget_width(&normalized, &WidgetRef::native(Widget::Weather), 3), 4);
        assert_eq!(effective_widget_width(&normalized, &ext, 1), 12);
        assert_eq!(effective_widget_width(&HashMap::new(), &WidgetRef::native(Widget::Activity), 2), 6);
    }

    // ---------------------------------------------------------------- recent command data

    #[test]
    fn recent_command_picks_the_latest_usable_item() {
        let mut f = Frecency::default();
        f.record("old", "", 100);
        f.record("new", "", 400);
        f.record("gone", "", 450);
        f.record("stale", "", 500);
        let mut asked = Vec::new();
        let got = recent_command(&f, |id| {
            asked.push(id.to_string());
            match id {
                "stale" | "gone" => None,
                "new" => Some("New Command".into()),
                _ => Some("Old Command".into()),
            }
        })
        .expect("a usable command remains");
        assert_eq!(got, RecentCommand { id: "new".into(), title: "New Command".into(), last_used: 400 });
        assert_eq!(asked, ["stale", "gone", "new"], "the first usable one wins and older ones are not needed");
    }

    #[test]
    fn recent_command_skips_stale_ids_and_blank_titles_and_can_be_empty() {
        let mut f = Frecency::default();
        assert_eq!(recent_command(&f, |_| Some("Anything".into())), None);
        f.record("stale", "", 300);
        f.record("blank", "", 200);
        f.record("ok", "", 100);
        let got = recent_command(&f, |id| match id {
            "stale" => None,
            "blank" => Some("   ".into()),
            "ok" => Some("  Clipboard History  ".into()),
            _ => None,
        })
        .unwrap();
        assert_eq!(got, RecentCommand { id: "ok".into(), title: "Clipboard History".into(), last_used: 100 });
        assert_eq!(recent_command(&f, |_| None), None);
    }

    #[test]
    fn recent_command_and_activity_do_not_change_frecency_or_ranking() {
        let mut f = Frecency::default();
        f.record("a", "a", 100);
        f.record("b", "b", 200);
        let before_score = f.score("a", 300);
        let before_choice = f.choice_count("a", "a");
        let before = serde_json::to_value(&f).unwrap();
        let _ = recent_command(&f, |id| Some(id.to_string()));
        let _ = activity(&f, 300);
        let _ = f.recent_used();
        assert_eq!(f.score("a", 300), before_score);
        assert_eq!(f.choice_count("a", "a"), before_choice);
        assert_eq!(serde_json::to_value(&f).unwrap(), before);
        // Recording still stores the same shape and caps the per-item timestamps at ten.
        for i in 0..20 {
            f.record("c", "q", 400 + i);
        }
        let u = f.items.get("c").unwrap();
        assert_eq!(u.count, 20);
        assert_eq!(u.recent.len(), 10);
        assert_eq!(u.recent.last(), Some(&419));
    }

    // ---------------------------------------------------------------- activity data

    #[test]
    fn activity_marks_distinct_recorded_days_in_the_last_seven_including_today() {
        let mut f = Frecency::default();
        // today is day 10, 01:00; the window is days 4..=10
        let now = 10 * DAY + 3_600;
        f.record("a", "", 4 * DAY);
        f.record("a", "", 4 * DAY + 5_000); // same day: still one recorded day
        f.record("b", "", 7 * DAY + 43_200);
        f.record("c", "", 10 * DAY + 1_800);
        f.record("old", "", 3 * DAY + 86_100); // yesterday before the window
        f.record("future", "", 11 * DAY); // outside the window on the other side

        let a = activity(&f, now);
        assert_eq!(a.days.iter().map(|d| d.day).collect::<Vec<_>>(), [4, 5, 6, 7, 8, 9, 10]);
        assert_eq!(
            a.days.iter().map(|d| d.active).collect::<Vec<_>>(),
            [true, false, false, true, false, false, true],
            "one bucket per calendar day, oldest first"
        );
        assert_eq!(a.recorded_days, 3);
        assert!(a.has_recorded_activity());
    }

    #[test]
    fn activity_empty_when_nothing_was_recorded() {
        let a = activity(&Frecency::default(), 20 * DAY + 500);
        assert_eq!(a.days.iter().map(|d| d.day).collect::<Vec<_>>(), [14, 15, 16, 17, 18, 19, 20]);
        assert!(a.days.iter().all(|d| !d.active));
        assert_eq!(a.recorded_days, 0);
        assert!(!a.has_recorded_activity());
    }

    #[test]
    fn activity_labels_recorded_days_not_total_executions_from_capped_history() {
        let mut f = Frecency::default();
        // Day 2 gets 11 uses, then day 3 gets 10: Frecency keeps only the newest 10 timestamps per
        // item, so day 2 has no recorded timestamp left even though its total counter is 21 and
        // day 2 was used. The widget must report the recorded day, never pretend a total.
        for _ in 0..11 {
            f.record("cmd", "", 2 * DAY + 10);
        }
        for _ in 0..10 {
            f.record("cmd", "", 3 * DAY + 10);
        }
        let a = activity(&f, 3 * DAY + 20);
        assert_eq!(a.days.iter().map(|d| d.day).collect::<Vec<_>>(), [-3, -2, -1, 0, 1, 2, 3]);
        let flags: Vec<bool> = a.days.iter().map(|d| d.active).collect();
        assert_eq!(flags, [false, false, false, false, false, false, true]);
        assert_eq!(a.recorded_days, 1, "only the day still present in the recorded history");
        assert_eq!(f.items["cmd"].count, 21, "Frecency's total counter is untouched");
        assert_ne!(a.recorded_days as u32, f.items["cmd"].count);
    }

    // ---------------------------------------------------------------- read-only media data

    fn snapshot(state: PlayState, title: &str) -> Snapshot {
        Snapshot {
            bundle_id: "com.example.player".into(),
            state,
            title: title.into(),
            artist: "Artist".into(),
            album: "Album".into(),
            duration: 200.0,
            position: 10.0,
            artwork: None,
        }
    }

    #[test]
    fn media_view_is_read_only_and_reports_current_position() {
        let mut c = Ctl::new();
        assert_eq!(c.media(0.0), None, "nothing reported yet");
        c.set_enabled(true, 0.0);
        assert_eq!(c.media(0.0), None);

        let track = snapshot(PlayState::Playing, "Song");
        c.on_media(10.0, Some(track.clone()));
        let before_deadline = c.hide_deadline();
        let before_source = c.source_bundle();
        let before_can = c.can_command();
        let a = c.media(15.0).expect("playing track is visible to the widget");
        let b = c.media(13.0).unwrap();
        assert_eq!(a.bundle_id, track.bundle_id);
        assert_eq!((a.state, a.title.as_str(), a.artist.as_str(), a.album.as_str()), (PlayState::Playing, "Song", "Artist", "Album"));
        assert_eq!((a.duration, a.position), (200.0, 15.0));
        assert_eq!(b.position, 13.0, "each call computes its own position without moving the controller");
        assert_eq!(c.hide_deadline(), before_deadline);
        assert_eq!(c.source_bundle(), before_source);
        assert_eq!(c.can_command(), before_can);
        assert_eq!(c.on_media(10.0, Some(track)).render, None, "the state machine did not advance");

        let paused = snapshot(PlayState::Paused, "Paused");
        c.on_media(20.0, Some(paused));
        assert_eq!(c.media(100.0).unwrap().position, 10.0, "paused position stays put");

        let mut ending = snapshot(PlayState::Playing, "Ending");
        ending.position = 10.0;
        ending.duration = 12.0;
        ending.artwork = Some(std::sync::Arc::new(vec![1, 2, 3]));
        c.on_media(30.0, Some(ending));
        let m = c.media(100.0).unwrap();
        assert_eq!(m.position, 12.0, "playing position clamps to a known duration");
        assert_eq!(m.artwork.as_deref().map(|b| b.as_slice()), Some(&[1u8, 2, 3][..]));

        c.on_media(110.0, None);
        assert_eq!(c.media(110.0), None, "nothing playing: no media data");
        c.set_enabled(false, 120.0);
        assert_eq!(c.media(120.0), None, "disabled controller exposes no media data");
    }

    #[test]
    fn media_view_still_reads_the_last_track_when_the_pill_is_hidden() {
        let mut c = Ctl::new();
        c.set_enabled(true, 0.0);
        c.on_media(1.0, Some(snapshot(PlayState::Playing, "Song")));
        c.set_fullscreen(2.0, true);
        assert_eq!(c.media(2.0).unwrap().title, "Song", "fullscreen hides the pill, not the local media data");
        c.set_fullscreen(3.0, false);
        c.on_media(4.0, Some(snapshot(PlayState::Paused, "Paused")));
        let out = c.tick(4.0 + crate::nowplaying::IDLE_HIDE_SECS + 1.0);
        assert!(out.render.is_some_and(|m| !m.visible), "the idle tick hid the pill");
        assert_eq!(c.media(50.0).unwrap().title, "Paused");
    }

    // ---------------------------------------------------------------- notes widget data

    fn note(id: &str, text: &str, modified: i64, pinned_at: Option<i64>, deleted_at: Option<i64>) -> Note {
        Note { id: id.into(), text: text.into(), created: 0, modified, pinned_at, deleted_at }
    }

    #[test]
    fn notes_summary_empty_and_all_deleted_have_no_rows_and_report_no_opened_at() {
        let empty = notes_summary(&[], 10);
        assert_eq!(empty, NotesSummary { pinned: vec![], recent: vec![], has_opened_at: false });
        assert!(!empty.has_opened_at, "the notes store has no opened-at timestamp");

        let deleted = vec![note("p", "Pinned but deleted", 10, Some(1), Some(20)), note("r", "Deleted", 30, None, Some(40))];
        let summary = notes_summary(&deleted, 10);
        assert!(summary.pinned.is_empty() && summary.recent.is_empty());
        assert!(!summary.has_opened_at);
    }

    #[test]
    fn notes_summary_orders_pinned_first_by_pin_time_then_recent_by_modified_without_bodies() {
        let notes = vec![
            note("p-late", "Late pin\nprivate body one", 10, Some(20), None),
            note("p-early", "# Early pin\nprivate body two", 5, Some(10), None),
            note("r-old", "Older recent", 100, None, None),
            note("r-new", "###\nNewer recent\nprivate body three", 300, None, None),
            note("gone", "Deleted body", 999, None, Some(500)),
            note("p-deleted", "Deleted pin", 998, Some(1), Some(600)),
        ];
        let before = notes.clone();
        let summary = notes_summary(&notes, 10);
        assert_eq!(notes, before, "summarizing does not mutate the notes store");
        assert!(!summary.has_opened_at);

        let pinned_ids: Vec<&str> = summary.pinned.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(pinned_ids, ["p-early", "p-late"], "pinned notes keep the existing pin-time order");
        assert_eq!(summary.pinned[0].title, "Early pin");
        assert!(summary.pinned.iter().all(|n| n.pinned));

        let recent_ids: Vec<&str> = summary.recent.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(recent_ids, ["r-new", "r-old"], "recent uses modified descending because opened-at is absent");
        assert_eq!(summary.recent[0].title, "Untitled", "blank note content still has a usable title");
        assert_eq!((summary.recent[0].modified, summary.recent[0].pinned), (300, false));
        assert_eq!(summary.recent[1].title, "Older recent");
        assert!(summary.recent.iter().all(|n| !n.pinned));

        let debug = format!("{summary:?}");
        assert!(!debug.contains("private body"), "note body text is not part of the compact summary");
        assert!(!debug.contains("Deleted body") && !debug.contains("Deleted pin"), "deleted notes are excluded");
        let all_recent_ids: Vec<&str> = summary.recent.iter().map(|n| n.id.as_str()).collect();
        assert!(!all_recent_ids.contains(&"p-late") && !all_recent_ids.contains(&"p-early"), "pinned notes are not repeated in recent");
    }

    #[test]
    fn notes_summary_deduplicates_stable_ids_and_skips_blank_ids() {
        let notes = vec![
            note("dup", "Pinned copy\nbody", 1, Some(5), None),
            note("dup", "Unpinned duplicate\nbody", 900, None, None),
            note("", "Blank id", 950, None, None),
            note("keep", "Keep", 100, None, None),
            note("keep", "Older duplicate", 50, None, None),
        ];
        let before = notes.clone();
        let summary = notes_summary(&notes, 10);
        assert_eq!(notes, before);
        let pinned_ids: Vec<&str> = summary.pinned.iter().map(|n| n.id.as_str()).collect();
        let recent_ids: Vec<&str> = summary.recent.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(pinned_ids, ["dup"]);
        assert_eq!(recent_ids, ["keep"], "the newer version of a stable id wins and pinned ids do not duplicate");
        assert_eq!(summary.pinned[0].title, "Pinned copy");
        assert_eq!(summary.recent[0].title, "Keep");
        assert!(summary.pinned.iter().chain(&summary.recent).all(|n| !n.id.is_empty()));
    }

    #[test]
    fn notes_summary_bounds_zero_short_and_oversized_limits_per_section() {
        let mut notes = Vec::new();
        for i in 0..8 {
            notes.push(note(&format!("p{i}"), &format!("Pinned {i}"), i, Some(100 + i), None));
        }
        for i in 0..8 {
            notes.push(note(&format!("r{i}"), &format!("Recent {i}"), 1000 + i as i64, None, None));
        }
        let zero = notes_summary(&notes, 0);
        assert!(zero.pinned.is_empty() && zero.recent.is_empty(), "a zero limit returns no rows");

        let short = notes_summary(&notes, 2);
        let pinned: Vec<&str> = short.pinned.iter().map(|n| n.id.as_str()).collect();
        let recent: Vec<&str> = short.recent.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(pinned, ["p0", "p1"]);
        assert_eq!(recent, ["r7", "r6"]);

        let capped = notes_summary(&notes, usize::MAX);
        assert_eq!(capped.pinned.len(), WIDGET_SUMMARY_LIMIT);
        assert_eq!(capped.recent.len(), WIDGET_SUMMARY_LIMIT);
        let pinned: Vec<&str> = capped.pinned.iter().map(|n| n.id.as_str()).collect();
        let recent: Vec<&str> = capped.recent.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(pinned, ["p0", "p1", "p2", "p3", "p4"]);
        assert_eq!(recent, ["r7", "r6", "r5", "r4", "r3"]);
    }

    // ---------------------------------------------------------------- recent chat widget data

    fn chat(id: &str, title: &str, turns: &[(&str, &str)], updated: i64) -> Chat {
        Chat { id: id.into(), title: title.into(), turns: turns.iter().map(|(q, a)| (q.to_string(), a.to_string())).collect(), updated }
    }

    #[test]
    fn chats_summary_empty_and_usable_title_fallbacks() {
        assert_eq!(chats_summary(&[], 10), Vec::<ChatSummary>::new());

        let chats = vec![
            chat("stored", "  Stored title  ", &[("question", "answer")], 50),
            chat("turn", "   ", &[("", "answer"), ("  Real question\nsecond line  ", "answer")], 40),
            chat("untitled", " \n ", &[], 30),
            chat("", "Blank id", &[("q", "a")], 20),
            chat("long", &"t".repeat(200), &[], 10),
        ];
        let before = chats.clone();
        let summary = chats_summary(&chats, 10);
        assert_eq!(chats, before, "summarizing does not reorder or mutate the chats store");
        let rows: Vec<(&str, &str)> = summary.iter().map(|c| (c.id.as_str(), c.title.as_str())).collect();
        assert_eq!(
            rows,
            [("stored", "Stored title"), ("turn", "Real question"), ("untitled", "Untitled"), ("long", &"t".repeat(80)),],
            "stored titles win, trimmed; blank titles fall back to a usable turn or Untitled; blank ids are skipped"
        );
        assert!(summary.iter().all(|c| !c.id.is_empty() && !c.title.is_empty()));
    }

    #[test]
    fn chats_summary_sorts_updated_desc_deduplicates_ties_and_preserves_ids() {
        let chats = vec![
            chat("old", "Old", &[], 10),
            chat("b", "Tie B", &[], 40),
            chat("a", "Tie A", &[], 40),
            chat("dup", "Old duplicate", &[], 20),
            chat("dup", "New duplicate", &[], 60),
            chat("newest", "Newest", &[], 90),
        ];
        let before = chats.clone();
        let summary = chats_summary(&chats, 10);
        assert_eq!(chats, before);
        let ids: Vec<&str> = summary.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["newest", "dup", "a", "b", "old"], "updated descending with deterministic id tie-break and newest duplicate");
        assert_eq!(summary.iter().map(|c| c.updated).collect::<Vec<_>>(), [90, 60, 40, 40, 10]);
        assert_eq!(summary[1].title, "New duplicate");
    }

    #[test]
    fn chats_summary_bounds_zero_short_and_oversized_limits() {
        let chats: Vec<Chat> = (0..9).map(|i| chat(&format!("c{i}"), &format!("Chat {i}"), &[], i as i64)).collect();
        assert!(chats_summary(&chats, 0).is_empty(), "a zero limit returns no chats");
        let short = chats_summary(&chats, 2);
        assert_eq!(short.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["c8", "c7"]);
        let capped = chats_summary(&chats, usize::MAX);
        assert_eq!(capped.len(), WIDGET_SUMMARY_LIMIT);
        assert_eq!(capped.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["c8", "c7", "c6", "c5", "c4"]);
        assert!(capped.iter().all(|c| c.updated > 0));
    }
}
