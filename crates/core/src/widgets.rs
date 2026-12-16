//! Launcher widgets: catalog, persisted selection/order and read-only local data for the cards.
//!
//! The persisted preference is [`Widgets`]: at most [`Widgets::MAX`] unique kinds in display order,
//! defaulting to [`Widget::DEFAULT`] (recent command, activity, now playing) and allowing an explicit
//! empty list. Legacy persisted `"music"` entries migrate transparently to [`Widget::NowPlaying`].
//! [`WeatherConfig`] holds the persisted weather setup used by the weather widget. The data APIs
//! only read the existing stores: [`Frecency`] for the latest usable command and recorded activity
//! days, and [`crate::nowplaying::Ctl::media`] for local media.

use crate::nowplaying::Ctl;
use crate::ranking::Frecency;
use serde::{Deserialize, Serialize};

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
}

impl Widget {
    /// Every supported widget kind, in catalog order.
    pub const ALL: [Widget; 8] = [
        Widget::RecentCommand,
        Widget::Activity,
        Widget::NowPlaying,
        Widget::Notes,
        Widget::RecentChats,
        Widget::Weather,
        Widget::MySchedule,
        Widget::NextEvent,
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
            _ => None,
        }
    }
}

/// Maximum number of displayed launcher widgets.
pub const MAX_WIDGETS: usize = 4;

/// The selected widgets in display order. The list is unique and holds at most
/// [`MAX_WIDGETS`] cards; [`Widgets::add`] rejects cards past the cap and [`Widgets::remove`]
/// allows an explicit empty selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Widgets(Vec<Widget>);

impl Widgets {
    /// Maximum number of displayed launcher widgets.
    pub const MAX: usize = MAX_WIDGETS;

    /// The default selection: recent command, activity and now playing.
    pub fn all() -> Self {
        Widgets(Widget::DEFAULT.to_vec())
    }

    /// No widgets.
    pub fn empty() -> Self {
        Widgets(Vec::new())
    }

    /// De-duplicate while keeping the first occurrence of each widget, capped at [`Widgets::MAX`].
    pub fn new(items: impl IntoIterator<Item = Widget>) -> Self {
        let mut out = Vec::new();
        for widget in items {
            if !out.contains(&widget) {
                out.push(widget);
                if out.len() == Self::MAX {
                    break;
                }
            }
        }
        Widgets(out)
    }

    pub fn as_slice(&self) -> &[Widget] {
        &self.0
    }

    pub fn into_vec(self) -> Vec<Widget> {
        self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn contains(&self, widget: Widget) -> bool {
        self.0.contains(&widget)
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Widget> {
        self.0.iter()
    }

    /// Whether the list already shows [`Widgets::MAX`] cards.
    pub fn is_full(&self) -> bool {
        self.0.len() >= Self::MAX
    }

    /// Whether [`Widgets::add`] would add `widget`.
    pub fn can_add(&self, widget: Widget) -> bool {
        !self.contains(widget) && !self.is_full()
    }

    /// Append a widget at the end if it is not selected yet and the cap allows it.
    /// Returns whether the list changed; a full list rejects new cards without evicting any.
    pub fn add(&mut self, widget: Widget) -> bool {
        if !self.can_add(widget) {
            return false;
        }
        self.0.push(widget);
        true
    }

    /// Remove a widget if present. Returns whether the list changed.
    pub fn remove(&mut self, widget: Widget) -> bool {
        let Some(index) = self.0.iter().position(|w| *w == widget) else { return false };
        self.0.remove(index);
        true
    }

    /// Move a selected widget by `delta` positions, clamping at either edge.
    pub fn move_by(&mut self, widget: Widget, delta: isize) -> bool {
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
    type Target = [Widget];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<'a> IntoIterator for &'a Widgets {
    type Item = &'a Widget;
    type IntoIter = std::slice::Iter<'a, Widget>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl IntoIterator for Widgets {
    type Item = Widget;
    type IntoIter = std::vec::IntoIter<Widget>;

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
        let known = items.into_iter().filter_map(|item| serde_json::from_value::<Widget>(item).ok());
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

#[cfg(test)]
mod tests {
    use super::*;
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
        assert_eq!(ids, ["recent_command", "activity", "now_playing", "notes", "recent_chats", "weather", "my_schedule", "next_event"]);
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

        let all_ids = r#"["recent_command","activity","now_playing","notes","recent_chats","weather","my_schedule","next_event"]"#;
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
}
