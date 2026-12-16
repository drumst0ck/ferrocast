//! Compact launcher home: branded search header geometry and the local widget tiles.
//!
//! The persisted selection and order and every piece of data come from
//! `ferrocast_core::widgets`; media playback goes through the existing notch player command
//! effect. Nothing here polls, spawns threads or runs a command on its own.

use crate::ui::Palette;
use egui::{Align2, Color32, Context, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2};
use ferrocast_core::calendar::{AccessStatus, CalendarError, CalendarEvent};
use ferrocast_core::i18n::{tr, trf};
use ferrocast_core::nowplaying::{Media, PlayState};
use ferrocast_core::weather::{Weather, WeatherCondition, WeatherError};
use ferrocast_core::widgets::{Activity, ChatSummary, NotesSummary, TemperatureUnit, WeatherConfig, Widget};
use std::sync::Arc;
use std::time::Instant;

pub const SHELL_RADIUS: f32 = 22.0;
pub const HEADER_H: f32 = crate::ui::COMPACT_HEIGHT;
pub const TILE_H: f32 = 65.0;
pub const GAP: f32 = 8.0;
pub const INSET: f32 = 8.0;
pub const TILE_RADIUS: f32 = 14.0;
const DOTS_SIZE: f32 = 24.0;
const ART_SIZE: f32 = 44.0;
const PLAY_SIZE: f32 = 28.0;

#[derive(Clone, Debug)]
pub struct TileSlot {
    pub widget: Widget,
    pub rect: Rect,
    pub dots: Rect,
}

#[derive(Clone, Debug)]
pub struct HomeLayout {
    pub header: Rect,
    pub tiles: Vec<TileSlot>,
}

/// Runtime state of the weather and calendar widgets; kept out of `Settings` (only the weather
/// configuration is persisted) and off the UI thread (fetches arrive as bus messages).
#[derive(Clone, Debug, Default)]
pub struct WidgetRuntime {
    /// Widget whose detail panel is open on the compact home, if any.
    pub detail: Option<Widget>,
    pub weather: WeatherRuntime,
    pub calendar: CalendarRuntime,
    /// Unsaved text in the Settings → Weather city field (`None`: show the persisted city).
    pub city_draft: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct WeatherRuntime {
    pub loading: bool,
    pub weather: Option<Weather>,
    pub error: Option<WeatherError>,
    pub config_seen: Option<WeatherConfig>,
    pub request: u64,
    pub last_attempt: Option<Instant>,
    pub resolving: bool,
    pub resolve_error: Option<WeatherError>,
    pub resolve_request: u64,
}

#[derive(Clone, Debug, Default)]
pub struct CalendarRuntime {
    pub started: bool,
    pub status: Option<AccessStatus>,
    pub status_loading: bool,
    pub status_request: u64,
    pub events: Vec<CalendarEvent>,
    pub events_loading: bool,
    pub events_loaded: bool,
    pub events_last: Option<Instant>,
    pub events_request: u64,
    pub error: Option<CalendarError>,
    /// Set by an explicit retry to force a fresh status/events cycle.
    pub trigger: bool,
}

#[derive(Clone, Debug, Default)]
pub struct WeatherCard {
    pub city: String,
    pub configured: bool,
    pub loading: bool,
    pub weather: Option<Weather>,
    pub error: Option<WeatherError>,
}

#[derive(Clone, Debug, Default)]
pub struct CalendarCard {
    pub status: Option<AccessStatus>,
    pub status_loading: bool,
    pub events: Vec<CalendarEvent>,
    pub events_loading: bool,
    pub events_loaded: bool,
    pub error: Option<CalendarError>,
}

#[derive(Clone, Debug)]
pub struct HomeState {
    pub widgets: Vec<Widget>,
    pub recent_id: Option<String>,
    pub recent_title: Option<String>,
    pub activity: Activity,
    pub media_enabled: bool,
    pub media: Option<Media>,
    pub notes: NotesSummary,
    pub chats: Vec<ChatSummary>,
    pub weather: WeatherCard,
    pub calendar: CalendarCard,
    pub detail: Option<Widget>,
    pub now: i64,
    pub dark: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HomeAction {
    RunRecent(String),
    OpenDetail(Widget),
    CloseDetail,
    PlayPause,
    PreviousTrack,
    NextTrack,
    OpenMediaSettings,
    OpenWidgetsSettings,
    OpenWeatherSettings,
    RetryWeather,
    ConnectCalendar,
    RetryCalendar,
    OpenCalendarSettings,
    OpenMeetingUrl(String),
    OpenNote(String),
    OpenChat(String),
    OpenNotes,
    MoveWidget(Widget, isize),
    RemoveWidget(Widget),
}

/// Number of tile rows: one for up to three widgets, two for the four-widget 2x2 grid.
pub fn row_count(widget_count: usize) -> usize {
    match widget_count {
        0 => 0,
        1..=3 => 1,
        _ => 2,
    }
}

/// Height of the compact shell: the branded header, plus the tile rows, gaps and bottom inset.
pub fn shell_height(widget_count: usize) -> f32 {
    let rows = row_count(widget_count);
    if rows == 0 {
        HEADER_H
    } else {
        HEADER_H + GAP + rows as f32 * TILE_H + (rows.saturating_sub(1)) as f32 * GAP + INSET
    }
}

/// Header and tile rectangles inside `shell`, in the selected order. One to three tiles sit in one
/// equal-width row; four tiles sit in a 2x2 equal grid. `GAP` separates tiles and `INSET` lines the
/// sides and bottom.
pub fn layout(shell: Rect, widgets: &[Widget]) -> HomeLayout {
    let count = widgets.len();
    let header = Rect::from_min_size(shell.min, Vec2::new(shell.width(), HEADER_H));
    if count == 0 {
        return HomeLayout { header, tiles: vec![] };
    }
    let rows = row_count(count);
    let cols = if rows == 1 { count } else { 2 };
    let row_w = (shell.width() - 2.0 * INSET).max(0.0);
    let w = (row_w - GAP * (cols.saturating_sub(1)) as f32) / cols as f32;
    let top = shell.min.y + HEADER_H + GAP;
    let tiles = widgets
        .iter()
        .enumerate()
        .map(|(i, widget)| {
            let col = i % cols;
            let row = i / cols;
            let rect = Rect::from_min_size(
                Pos2::new(shell.min.x + INSET + col as f32 * (w + GAP), top + row as f32 * (TILE_H + GAP)),
                Vec2::new(w, TILE_H),
            );
            let dots = Rect::from_center_size(Pos2::new(rect.max.x - 20.0, rect.min.y + 20.0), Vec2::splat(DOTS_SIZE));
            TileSlot { widget: *widget, rect, dots }
        })
        .collect();
    HomeLayout { header, tiles }
}

pub fn draw_home(ui: &mut Ui, pal: &Palette, shell: Rect, state: &HomeState) -> Option<HomeAction> {
    let layout = layout(shell, &state.widgets);
    let mut action = None;
    let mut tiles = Vec::new();
    let mut dots = Vec::new();
    let mut ring = None;
    let mut artwork = None;
    let mut play = None;
    let mut playing = None;
    let mut detail_rows = Vec::new();
    if let Some(detail) = state.detail {
        action = draw_detail(ui, pal, shell, state, detail, &mut detail_rows);
    } else {
        for (index, slot) in layout.tiles.iter().enumerate() {
            if let Some(next) = draw_tile(ui, pal, index, slot, state, &mut ring, &mut artwork, &mut play, &mut playing) {
                if action.is_none() {
                    action = Some(next);
                }
            }
            tiles.push((slot.widget, slot.rect));
            dots.push((slot.widget, slot.dots));
        }
    }
    #[cfg(test)]
    {
        let mut hook = hook(&ui.ctx()).unwrap_or_else(|| HomeHook {
            shell,
            header: layout.header,
            logo: Rect::NOTHING,
            quick_ai: Rect::NOTHING,
            tiles: vec![],
            dots: vec![],
            ring: None,
            artwork: None,
            play: None,
            playing: None,
            detail: None,
            detail_rows: vec![],
        });
        hook.shell = shell;
        hook.header = layout.header;
        hook.tiles = tiles;
        hook.dots = dots;
        hook.ring = ring;
        hook.artwork = artwork;
        hook.play = play;
        hook.playing = playing;
        hook.detail = state.detail;
        hook.detail_rows = detail_rows;
        ui.ctx().data_mut(|d| d.insert_temp(Id::new("widget-home-hook"), hook));
    }
    #[cfg(not(test))]
    let _ = (layout.header, tiles, dots, ring, artwork, play, playing, detail_rows);
    action
}

#[allow(clippy::too_many_arguments)]
fn draw_tile(
    ui: &mut Ui,
    pal: &Palette,
    index: usize,
    slot: &TileSlot,
    state: &HomeState,
    ring: &mut Option<(Rect, f32)>,
    artwork: &mut Option<Rect>,
    play: &mut Option<Rect>,
    playing: &mut Option<bool>,
) -> Option<HomeAction> {
    let rect = slot.rect;
    let mut action = None;
    match slot.widget {
        Widget::RecentCommand => {
            let actionable = state.recent_id.is_some() && state.recent_title.is_some();
            let resp = actionable.then(|| {
                ui.interact(rect, Id::new(("widget-tile", index, slot.widget)), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
            });
            if let Some(r) = &resp {
                if r.clicked() {
                    if let Some(id) = &state.recent_id {
                        action = Some(HomeAction::RunRecent(id.clone()));
                    }
                }
            }
            let hot = resp.as_ref().is_some_and(|r| r.hovered() || r.is_pointer_button_down_on());
            draw_surface(ui, rect, pal, state.dark, hot);
            let p = ui.painter();
            let tx = rect.min.x + 14.0;
            let max_w = (rect.max.x - 36.0 - tx).max(20.0);
            p.text(
                Pos2::new(tx, rect.center().y - 10.0),
                Align2::LEFT_CENTER,
                tr("Recent command"),
                FontId::proportional(11.0),
                pal.sub_strong,
            );
            if let Some(title) = &state.recent_title {
                let shown = elide_text(p, title, FontId::proportional(14.0), max_w);
                p.text(Pos2::new(tx, rect.center().y + 10.0), Align2::LEFT_CENTER, shown, FontId::proportional(14.0), pal.text);
            } else {
                let shown = elide_text(p, &tr("No recent command"), FontId::proportional(12.5), max_w);
                p.text(Pos2::new(tx, rect.center().y + 10.0), Align2::LEFT_CENTER, shown, FontId::proportional(12.5), pal.sub);
            }
        }
        Widget::Activity => {
            draw_surface(ui, rect, pal, state.dark, false);
            let center = Pos2::new(rect.min.x + 28.0, rect.center().y);
            let radius = 14.0;
            let fraction = (state.activity.recorded_days as f32 / ferrocast_core::widgets::ACTIVITY_DAYS as f32).clamp(0.0, 1.0);
            {
                let p = ui.painter();
                let tx = center.x + radius + 12.0;
                let max_w = (rect.max.x - 40.0 - tx).max(20.0);
                p.text(
                    Pos2::new(tx, rect.center().y - 10.0),
                    Align2::LEFT_CENTER,
                    tr("Activity"),
                    FontId::proportional(11.0),
                    pal.sub_strong,
                );
                let label = trf("{n} of 7 days", &[("n", &state.activity.recorded_days.to_string())]);
                let shown = elide_text(p, &label, FontId::proportional(13.0), max_w);
                p.text(Pos2::new(tx, rect.center().y + 10.0), Align2::LEFT_CENTER, shown, FontId::proportional(13.0), pal.text);
                p.circle_stroke(center, radius, Stroke::new(3.0, pal.field.gamma_multiply(2.4)));
                if fraction >= 1.0 {
                    p.circle_stroke(center, radius, Stroke::new(3.0, pal.accent));
                } else if fraction > 0.0 {
                    let points = arc_points(center, radius, -std::f32::consts::FRAC_PI_2, fraction * std::f32::consts::TAU, 28);
                    p.add(egui::Shape::line(points, Stroke::new(3.0, pal.accent)));
                }
            }
            *ring = Some((Rect::from_center_size(center, Vec2::splat(radius * 2.0)), fraction));
        }
        Widget::NowPlaying => {
            let media = state.media.as_ref();
            let disabled = !state.media_enabled;
            let tile_resp = if disabled {
                Some(
                    ui.interact(rect, Id::new(("widget-tile", index, slot.widget)), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(tr("Open Settings")),
                )
            } else {
                Some(
                    ui.interact(rect, Id::new(("widget-tile", index, slot.widget)), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand),
                )
            };
            if tile_resp.as_ref().is_some_and(|r| r.clicked()) {
                action = Some(if disabled { HomeAction::OpenMediaSettings } else { HomeAction::OpenDetail(Widget::NowPlaying) });
            }
            let hot = tile_resp.as_ref().is_some_and(|r| r.hovered() || r.is_pointer_button_down_on());
            draw_surface(ui, rect, pal, state.dark, hot);
            let art_rect =
                Rect::from_min_size(Pos2::new(slot.dots.min.x - 8.0 - ART_SIZE, rect.center().y - ART_SIZE / 2.0), Vec2::splat(ART_SIZE));
            let play_rect = Rect::from_min_size(Pos2::new(rect.min.x + 14.0, rect.center().y - PLAY_SIZE / 2.0), Vec2::splat(PLAY_SIZE));
            let (text_x, text_max) =
                if media.is_some() { (play_rect.max.x + 10.0, art_rect.min.x - 8.0) } else { (rect.min.x + 14.0, art_rect.min.x - 8.0) };
            let max_w = (text_max - text_x).max(20.0);
            let texture = media.and_then(|m| artwork_texture(ui, m));
            {
                let p = ui.painter();
                p.rect_filled(art_rect, 10.0, if state.dark { pal.lift(1.9) } else { pal.lift(1.4) });
                p.rect_stroke(art_rect, 10.0, Stroke::new(1.0, tile_stroke(pal, state.dark)), StrokeKind::Inside);
                if let Some(tex) = &texture {
                    let r = crate::ui::fit(art_rect.shrink(1.0), tex.size_vec2());
                    p.image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                } else {
                    p.text(art_rect.center(), Align2::CENTER_CENTER, "♪", FontId::proportional(20.0), pal.sub_strong);
                }
                if let Some(m) = media {
                    let title = if m.title.trim().is_empty() { tr("Now playing").into_owned() } else { m.title.clone() };
                    let sub = if !m.artist.trim().is_empty() {
                        m.artist.clone()
                    } else if !m.album.trim().is_empty() {
                        m.album.clone()
                    } else {
                        tr("Now playing").into_owned()
                    };
                    let shown_title = elide_text(p, &title, FontId::proportional(13.5), max_w);
                    p.text(
                        Pos2::new(text_x, rect.center().y - 10.0),
                        Align2::LEFT_CENTER,
                        shown_title,
                        FontId::proportional(13.5),
                        pal.text,
                    );
                    let shown_sub = elide_text(p, &sub, FontId::proportional(11.5), max_w);
                    p.text(
                        Pos2::new(text_x, rect.center().y + 10.0),
                        Align2::LEFT_CENTER,
                        shown_sub,
                        FontId::proportional(11.5),
                        pal.sub_strong,
                    );
                } else if state.media_enabled {
                    p.text(
                        Pos2::new(text_x, rect.center().y - 10.0),
                        Align2::LEFT_CENTER,
                        tr("Now Playing"),
                        FontId::proportional(11.0),
                        pal.sub_strong,
                    );
                    let shown = elide_text(p, &tr("Nothing playing"), FontId::proportional(13.0), max_w);
                    p.text(Pos2::new(text_x, rect.center().y + 10.0), Align2::LEFT_CENTER, shown, FontId::proportional(13.0), pal.text);
                } else {
                    p.text(
                        Pos2::new(text_x, rect.center().y - 10.0),
                        Align2::LEFT_CENTER,
                        tr("Now Playing"),
                        FontId::proportional(11.0),
                        pal.sub_strong,
                    );
                    let shown = elide_text(p, &tr("Enable in Settings"), FontId::proportional(12.5), max_w);
                    p.text(
                        Pos2::new(text_x, rect.center().y + 10.0),
                        Align2::LEFT_CENTER,
                        shown,
                        FontId::proportional(12.5),
                        pal.accent_text,
                    );
                }
            }
            *artwork = Some(art_rect);
            if let Some(m) = media {
                let is_playing = m.state == PlayState::Playing;
                *playing = Some(is_playing);
                *play = Some(play_rect);
                let resp = ui
                    .interact(play_rect, Id::new(("widget-play", index)), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(tr(if is_playing { "Pause" } else { "Play" }));
                {
                    let p = ui.painter();
                    let c = play_rect.center();
                    let radius = PLAY_SIZE / 2.0;
                    let fill = if resp.hovered() || resp.is_pointer_button_down_on() {
                        pal.sel
                    } else if state.dark {
                        pal.lift(1.9)
                    } else {
                        pal.lift(1.35)
                    };
                    p.circle_filled(c, radius, fill);
                    p.circle_stroke(c, radius, Stroke::new(1.0, tile_stroke(pal, state.dark)));
                    if is_playing {
                        for dx in [-2.75, 0.75] {
                            p.rect_filled(Rect::from_min_size(Pos2::new(c.x + dx, c.y - 5.5), Vec2::new(3.0, 11.0)), 1.0, pal.text);
                        }
                    } else {
                        p.add(egui::Shape::convex_polygon(
                            vec![Pos2::new(c.x - 4.0, c.y - 6.0), Pos2::new(c.x - 4.0, c.y + 6.0), Pos2::new(c.x + 6.0, c.y)],
                            pal.text,
                            Stroke::NONE,
                        ));
                    }
                }
                if resp.clicked() {
                    action = Some(HomeAction::PlayPause);
                }
            }
        }
        Widget::Notes => {
            let title = state
                .notes
                .pinned
                .first()
                .or_else(|| state.notes.recent.first())
                .map(|n| n.title.clone())
                .unwrap_or_else(|| tr("No notes yet").into_owned());
            if let Some(a) = draw_simple_tile(ui, pal, state, index, slot, tr("Notes").as_ref(), &title, false) {
                action = Some(a);
            }
        }
        Widget::RecentChats => {
            let title = state.chats.first().map(|c| c.title.clone()).unwrap_or_else(|| tr("No recent chats").into_owned());
            if let Some(a) = draw_simple_tile(ui, pal, state, index, slot, tr("Recent chats").as_ref(), &title, false) {
                action = Some(a);
            }
        }
        Widget::Weather => {
            let w = &state.weather;
            let label = if w.weather.is_some() && !w.city.trim().is_empty() {
                format!("{} · {}", tr("Weather"), w.city.trim())
            } else {
                tr("Weather").into_owned()
            };
            let (sub, actionable_color) = if let Some(weather) = &w.weather {
                let deg = format!("{}°", weather.current.temperature.round() as i32);
                (format!("{deg} · {}", tr(condition_key(weather.current.condition))), false)
            } else if w.loading {
                (tr("Loading…").into_owned(), false)
            } else if let Some(e) = w.error {
                (weather_error_text(e), true)
            } else if !w.city.trim().is_empty() && !w.configured {
                (tr("Save the city in Settings").into_owned(), true)
            } else {
                (tr("Set a city in Settings").into_owned(), true)
            };
            let click = if !w.configured && w.weather.is_none() && !w.loading {
                HomeAction::OpenWeatherSettings
            } else {
                HomeAction::OpenDetail(Widget::Weather)
            };
            if let Some(a) = draw_simple_tile_action(ui, pal, state, index, slot, &label, &sub, actionable_color, click) {
                action = Some(a);
            }
        }
        Widget::MySchedule => {
            let sub = schedule_tile_sub(state);
            if let Some(a) = draw_simple_tile_action(
                ui,
                pal,
                state,
                index,
                slot,
                tr("My Schedule").as_ref(),
                &sub.text,
                sub.actionable,
                HomeAction::OpenDetail(Widget::MySchedule),
            ) {
                action = Some(a);
            }
        }
        Widget::NextEvent => {
            let sub = next_event_tile_sub(state);
            if let Some(a) = draw_simple_tile_action(
                ui,
                pal,
                state,
                index,
                slot,
                tr("Next Event").as_ref(),
                &sub.text,
                sub.actionable,
                HomeAction::OpenDetail(Widget::NextEvent),
            ) {
                action = Some(a);
            }
        }
    }

    // Management dots sit above the tile's own click area so they never run the tile.
    let dots_resp = ui
        .interact(slot.dots, Id::new(("widget-dots", index, slot.widget)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tr("Widget options"));
    {
        let p = ui.painter();
        if dots_resp.hovered() || dots_resp.is_pointer_button_down_on() {
            p.rect_filled(slot.dots, 6.0, pal.sel);
        }
        let c = slot.dots.center();
        for dy in [-4.0f32, 0.0, 4.0] {
            p.circle_filled(Pos2::new(c.x, c.y + dy), 1.4, pal.sub_strong);
        }
    }
    let mut chosen = None;
    egui::Popup::menu(&dots_resp).show(|ui| {
        if index > 0 && ui.selectable_label(false, tr("Move left")).clicked() {
            chosen = Some(HomeAction::MoveWidget(slot.widget, -1));
            ui.close();
        }
        if index + 1 < state.widgets.len() && ui.selectable_label(false, tr("Move right")).clicked() {
            chosen = Some(HomeAction::MoveWidget(slot.widget, 1));
            ui.close();
        }
        if ui.selectable_label(false, tr("Remove from launcher")).clicked() {
            chosen = Some(HomeAction::RemoveWidget(slot.widget));
            ui.close();
        }
        ui.separator();
        if ui.selectable_label(false, tr("Manage widgets…")).clicked() {
            chosen = Some(HomeAction::OpenWidgetsSettings);
            ui.close();
        }
    });
    if action.is_none() {
        action = chosen;
    }
    action
}

fn draw_simple_tile(
    ui: &mut Ui,
    pal: &Palette,
    state: &HomeState,
    index: usize,
    slot: &TileSlot,
    title: &str,
    sub: &str,
    actionable_color: bool,
) -> Option<HomeAction> {
    draw_simple_tile_action(ui, pal, state, index, slot, title, sub, actionable_color, HomeAction::OpenDetail(slot.widget))
}

#[allow(clippy::too_many_arguments)]
fn draw_simple_tile_action(
    ui: &mut Ui,
    pal: &Palette,
    state: &HomeState,
    index: usize,
    slot: &TileSlot,
    title: &str,
    sub: &str,
    actionable_color: bool,
    click: HomeAction,
) -> Option<HomeAction> {
    let rect = slot.rect;
    let resp =
        ui.interact(rect, Id::new(("widget-tile", index, slot.widget)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let hot = resp.hovered() || resp.is_pointer_button_down_on();
    draw_surface(ui, rect, pal, state.dark, hot);
    let p = ui.painter();
    let tx = rect.min.x + 14.0;
    let max_w = (rect.max.x - 36.0 - tx).max(20.0);
    p.text(
        Pos2::new(tx, rect.center().y - 10.0),
        Align2::LEFT_CENTER,
        elide_text(p, title, FontId::proportional(11.0), max_w),
        FontId::proportional(11.0),
        pal.sub_strong,
    );
    let shown = elide_text(p, sub, FontId::proportional(13.0), max_w);
    p.text(
        Pos2::new(tx, rect.center().y + 10.0),
        Align2::LEFT_CENTER,
        shown,
        FontId::proportional(13.0),
        if actionable_color { pal.accent_text } else { pal.text },
    );
    resp.clicked().then_some(click)
}

fn draw_detail(
    ui: &mut Ui,
    pal: &Palette,
    shell: Rect,
    state: &HomeState,
    detail: Widget,
    rows: &mut Vec<(String, Rect)>,
) -> Option<HomeAction> {
    let content = Rect::from_min_max(
        Pos2::new(shell.min.x + INSET + 4.0, shell.min.y + HEADER_H + 4.0),
        Pos2::new(shell.max.x - INSET - 4.0, shell.max.y - INSET),
    );
    let mut action = None;
    ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
        let width = content.width();
        ui.set_width(width);
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
        // Back / close control and the panel title
        ui.horizontal(|ui| {
            if detail_button(ui, pal, state.dark, &tr("Back"), "back", rows, false) {
                action = Some(HomeAction::CloseDetail);
            }
            ui.add_space(2.0);
            ui.label(egui::RichText::new(tr(widget_label(detail))).size(17.0).strong().color(pal.text));
        });
        ui.add_space(2.0);
        egui::ScrollArea::vertical().id_salt(("widget-detail-scroll", detail.id())).auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
            match detail {
                Widget::Notes => draw_notes_detail(ui, pal, state, rows, &mut action),
                Widget::RecentChats => draw_chats_detail(ui, pal, state, rows, &mut action),
                Widget::Weather => draw_weather_detail(ui, pal, state, rows, &mut action),
                Widget::MySchedule => draw_schedule_detail(ui, pal, state, rows, &mut action),
                Widget::NextEvent => draw_next_event_detail(ui, pal, state, rows, &mut action),
                Widget::NowPlaying => draw_now_playing_detail(ui, pal, state, rows, &mut action),
                Widget::RecentCommand | Widget::Activity => {}
            }
        });
    });
    action
}

fn draw_notes_detail(ui: &mut Ui, pal: &Palette, state: &HomeState, rows: &mut Vec<(String, Rect)>, action: &mut Option<HomeAction>) {
    if state.notes.pinned.is_empty() && state.notes.recent.is_empty() {
        detail_note(ui, pal, &tr("No notes yet"));
        if detail_button(ui, pal, state.dark, &tr("Open Notes"), "open-notes", rows, true) {
            *action = Some(HomeAction::OpenNotes);
        }
        return;
    }
    if !state.notes.pinned.is_empty() {
        detail_section(ui, pal, &tr("Pinned"));
        for note in &state.notes.pinned {
            if detail_list_row(ui, pal, state.dark, &note.title, "", &format!("note:{}", note.id), rows) {
                *action = Some(HomeAction::OpenNote(note.id.clone()));
            }
        }
    }
    if !state.notes.recent.is_empty() {
        detail_section(ui, pal, &tr("Recent"));
        for note in &state.notes.recent {
            if detail_list_row(ui, pal, state.dark, &note.title, "", &format!("note:{}", note.id), rows) {
                *action = Some(HomeAction::OpenNote(note.id.clone()));
            }
        }
    }
}

fn draw_chats_detail(ui: &mut Ui, pal: &Palette, state: &HomeState, rows: &mut Vec<(String, Rect)>, action: &mut Option<HomeAction>) {
    detail_section(ui, pal, &tr("Recent chats"));
    if state.chats.is_empty() {
        detail_note(ui, pal, &tr("No recent chats"));
        return;
    }
    for chat in &state.chats {
        if detail_list_row(ui, pal, state.dark, &chat.title, "", &format!("chat:{}", chat.id), rows) {
            *action = Some(HomeAction::OpenChat(chat.id.clone()));
        }
    }
}

fn draw_weather_detail(ui: &mut Ui, pal: &Palette, state: &HomeState, rows: &mut Vec<(String, Rect)>, action: &mut Option<HomeAction>) {
    let w = &state.weather;
    if let Some(weather) = &w.weather {
        let unit = match weather.unit {
            TemperatureUnit::Celsius => "°C",
            TemperatureUnit::Fahrenheit => "°F",
        };
        ui.label(
            egui::RichText::new(format!(
                "{}{} · {}",
                weather.current.temperature.round() as i32,
                unit,
                tr(condition_key(weather.current.condition))
            ))
            .size(24.0)
            .strong()
            .color(pal.text),
        );
        if !w.city.trim().is_empty() {
            ui.label(egui::RichText::new(w.city.trim()).size(13.0).color(pal.sub_strong));
        }
        if w.error.is_some() {
            ui.label(egui::RichText::new(tr("Could not refresh · showing cached weather")).size(12.0).color(pal.accent_text));
        }
        ui.add_space(4.0);
        detail_section(ui, pal, &tr("Next 24 hours"));
        if weather.hourly.is_empty() {
            detail_note(ui, pal, &tr("No hourly forecast"));
        } else {
            let col_w = (ui.available_width() - 16.0) / 2.0;
            for chunk in weather.hourly.chunks(2) {
                ui.horizontal(|ui| {
                    for hour in chunk {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(col_w, 20.0), Sense::hover());
                        let p = ui.painter();
                        let label = format!(
                            "{}  ·  {}°  ·  {}",
                            hour_label(weather, hour.time),
                            hour.temperature.round() as i32,
                            tr(condition_key(hour.condition))
                        );
                        p.text(
                            Pos2::new(r.min.x + 2.0, r.center().y),
                            Align2::LEFT_CENTER,
                            elide_text(p, &label, FontId::proportional(12.0), r.width() - 4.0),
                            FontId::proportional(12.0),
                            pal.text,
                        );
                    }
                });
            }
        }
        if detail_button(ui, pal, state.dark, &tr("Weather settings"), "weather-settings", rows, false) {
            *action = Some(HomeAction::OpenWeatherSettings);
        }
        return;
    }
    if w.loading {
        detail_note(ui, pal, &tr("Loading weather…"));
    } else if let Some(e) = w.error {
        detail_note(ui, pal, &weather_error_text(e));
        if detail_button(ui, pal, state.dark, &tr("Retry"), "weather-retry", rows, true) {
            *action = Some(HomeAction::RetryWeather);
        }
    } else if !w.city.trim().is_empty() && !w.configured {
        detail_note(ui, pal, &tr("Save the city in Settings to load the weather"));
    } else {
        detail_note(ui, pal, &tr("Set a city in Settings to see the weather"));
    }
    if detail_button(ui, pal, state.dark, &tr("Weather settings"), "weather-settings", rows, false) {
        *action = Some(HomeAction::OpenWeatherSettings);
    }
}

fn draw_schedule_detail(ui: &mut Ui, pal: &Palette, state: &HomeState, rows: &mut Vec<(String, Rect)>, action: &mut Option<HomeAction>) {
    if draw_calendar_gate(ui, pal, state, rows, action) {
        return;
    }
    if state.calendar.events_loading && !state.calendar.events_loaded {
        detail_note(ui, pal, &tr("Loading…"));
        return;
    }
    let upcoming: Vec<CalendarEvent> = state.calendar.events.iter().filter(|e| e.end > state.now).cloned().collect();
    if upcoming.is_empty() {
        detail_note(ui, pal, &tr("No upcoming events"));
        return;
    }
    let today = chrono::Local::now().date_naive();
    let tomorrow = today.succ_opt();
    for day in ferrocast_core::calendar::group_by_local_day(&upcoming) {
        let heading = if day.date == today {
            tr("Today").into_owned()
        } else if Some(day.date) == tomorrow {
            tr("Tomorrow").into_owned()
        } else {
            day.date.format("%Y-%m-%d").to_string()
        };
        detail_section(ui, pal, &heading);
        for event in &day.events {
            draw_event_row(ui, pal, state, event, rows, action);
        }
    }
}

fn draw_next_event_detail(ui: &mut Ui, pal: &Palette, state: &HomeState, rows: &mut Vec<(String, Rect)>, action: &mut Option<HomeAction>) {
    if draw_calendar_gate(ui, pal, state, rows, action) {
        return;
    }
    match ferrocast_core::calendar::next_event(&state.calendar.events, state.now) {
        Some(event) => draw_event_row(ui, pal, state, event, rows, action),
        None => detail_note(ui, pal, &tr("No upcoming events")),
    }
}

/// Returns true when access is not granted and the gate drew its state/action.
fn draw_calendar_gate(
    ui: &mut Ui,
    pal: &Palette,
    state: &HomeState,
    rows: &mut Vec<(String, Rect)>,
    action: &mut Option<HomeAction>,
) -> bool {
    let c = &state.calendar;
    if let Some(e) = &c.error {
        let msg = match e {
            CalendarError::Unavailable => tr("Calendar is not available on this Mac").into_owned(),
            CalendarError::Other(_) => tr("Could not read calendars").into_owned(),
        };
        detail_note(ui, pal, &msg);
        if detail_button(ui, pal, state.dark, &tr("Retry"), "calendar-retry", rows, true) {
            *action = Some(HomeAction::RetryCalendar);
        }
        return true;
    }
    if c.status.is_none() || c.status_loading {
        detail_note(ui, pal, &tr("Loading…"));
        return true;
    }
    match c.status {
        Some(AccessStatus::Authorized) => false,
        Some(AccessStatus::NotDetermined) => {
            detail_note(ui, pal, &tr("Allow Ferrocast to read your calendars to show upcoming events"));
            if detail_button(ui, pal, state.dark, &tr("Connect Calendar"), "calendar-connect", rows, true) {
                *action = Some(HomeAction::ConnectCalendar);
            }
            true
        }
        Some(AccessStatus::Denied) => {
            detail_note(ui, pal, &tr("Calendar access is denied"));
            ui.horizontal(|ui| {
                if detail_button(ui, pal, state.dark, &tr("Open System Settings"), "calendar-settings", rows, false) {
                    *action = Some(HomeAction::OpenCalendarSettings);
                }
                if detail_button(ui, pal, state.dark, &tr("Retry"), "calendar-retry", rows, true) {
                    *action = Some(HomeAction::RetryCalendar);
                }
            });
            true
        }
        Some(AccessStatus::Restricted) => {
            detail_note(ui, pal, &tr("Calendar access is restricted on this Mac"));
            true
        }
        Some(AccessStatus::Unavailable) => {
            detail_note(ui, pal, &tr("Calendar is not available on this Mac"));
            true
        }
        Some(AccessStatus::Error) | None => {
            detail_note(ui, pal, &tr("Could not read calendars"));
            if detail_button(ui, pal, state.dark, &tr("Retry"), "calendar-retry", rows, true) {
                *action = Some(HomeAction::RetryCalendar);
            }
            true
        }
    }
}

fn draw_event_row(
    ui: &mut Ui,
    pal: &Palette,
    state: &HomeState,
    event: &CalendarEvent,
    rows: &mut Vec<(String, Rect)>,
    action: &mut Option<HomeAction>,
) {
    let time = event_time_text(event, state.now);
    let mut sub = time;
    if let Some(location) = &event.location {
        sub.push_str(" · ");
        sub.push_str(location);
    }
    detail_list_row(ui, pal, state.dark, &event.title, &sub, &format!("event:{}", event.id), rows);
    if let Some(url) = event.meeting_url.as_deref().and_then(ferrocast_core::calendar::eligible_meeting_url) {
        ui.horizontal(|ui| {
            if detail_button(ui, pal, state.dark, &tr("Join meeting"), &format!("meeting:{}", event.id), rows, true) {
                *action = Some(HomeAction::OpenMeetingUrl(url));
            }
        });
    }
}

fn draw_now_playing_detail(ui: &mut Ui, pal: &Palette, state: &HomeState, rows: &mut Vec<(String, Rect)>, action: &mut Option<HomeAction>) {
    if !state.media_enabled {
        detail_note(ui, pal, &tr("Enable Now playing in Settings to control the track here"));
        if detail_button(ui, pal, state.dark, &tr("Open Settings"), "media-settings", rows, true) {
            *action = Some(HomeAction::OpenMediaSettings);
        }
        return;
    }
    let Some(m) = &state.media else {
        detail_note(ui, pal, &tr("Nothing playing"));
        return;
    };
    let title = if m.title.trim().is_empty() { tr("Now playing").into_owned() } else { m.title.clone() };
    ui.label(egui::RichText::new(title).size(19.0).strong().color(pal.text));
    let sub = if !m.artist.trim().is_empty() { m.artist.clone() } else { m.album.clone() };
    if !sub.trim().is_empty() {
        ui.label(egui::RichText::new(sub).size(13.0).color(pal.sub_strong));
    }
    if m.duration > 0.0 {
        let frac = (m.position / m.duration).clamp(0.0, 1.0) as f32;
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 8.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r.shrink2(Vec2::new(0.0, 2.0)), 2.0, pal.field.gamma_multiply(2.2));
        let fill = Rect::from_min_size(r.min + Vec2::new(0.0, 2.0), Vec2::new(r.width() * frac, 4.0));
        p.rect_filled(fill, 2.0, pal.accent);
        ui.label(egui::RichText::new(format!("{} / {}", clock(m.position), clock(m.duration))).size(11.5).color(pal.sub_strong));
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if detail_button(ui, pal, state.dark, &tr("Previous Track"), "play-prev", rows, false) {
            *action = Some(HomeAction::PreviousTrack);
        }
        let label = if m.state == PlayState::Playing { tr("Pause") } else { tr("Play") };
        if detail_button(ui, pal, state.dark, &label, "play-pause", rows, true) {
            *action = Some(HomeAction::PlayPause);
        }
        if detail_button(ui, pal, state.dark, &tr("Next Track"), "play-next", rows, false) {
            *action = Some(HomeAction::NextTrack);
        }
    });
}

fn detail_section(ui: &mut Ui, pal: &Palette, text: &str) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
    ui.painter().text(Pos2::new(r.min.x + 2.0, r.center().y), Align2::LEFT_CENTER, text, FontId::proportional(12.0), pal.sub_strong);
}

fn detail_note(ui: &mut Ui, pal: &Palette, text: &str) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
    ui.painter().text(Pos2::new(r.min.x + 2.0, r.center().y), Align2::LEFT_CENTER, text, FontId::proportional(13.0), pal.sub_strong);
}

fn detail_button(ui: &mut Ui, pal: &Palette, dark: bool, label: &str, key: &str, rows: &mut Vec<(String, Rect)>, accent: bool) -> bool {
    let font = FontId::proportional(12.5);
    let text_w = ui.painter().layout_no_wrap(label.to_string(), font.clone(), pal.text).size().x;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(text_w + 24.0, 28.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let fill = if accent {
        if resp.hovered() {
            pal.accent.gamma_multiply(1.15)
        } else {
            pal.accent
        }
    } else if resp.hovered() || resp.is_pointer_button_down_on() {
        pal.sel
    } else if dark {
        pal.lift(1.9)
    } else {
        pal.lift(1.35)
    };
    if accent {
        p.rect_filled(r, 7.0, fill);
    } else {
        p.rect_filled(r, 7.0, fill);
        p.rect_stroke(r, 7.0, Stroke::new(1.0, tile_stroke(pal, dark)), StrokeKind::Inside);
    }
    p.text(r.center(), Align2::CENTER_CENTER, label, font, if accent { pal.on_accent } else { pal.text });
    rows.push((key.to_string(), r));
    resp.clicked()
}

fn detail_list_row(ui: &mut Ui, pal: &Palette, dark: bool, title: &str, sub: &str, key: &str, rows: &mut Vec<(String, Rect)>) -> bool {
    let h = if sub.is_empty() { 34.0 } else { 46.0 };
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let fill = if resp.hovered() || resp.is_pointer_button_down_on() {
        if dark {
            pal.lift(1.95)
        } else {
            pal.lift(1.35)
        }
    } else if dark {
        pal.lift(1.45)
    } else {
        pal.field
    };
    p.rect_filled(r, 10.0, fill);
    p.rect_stroke(r, 10.0, Stroke::new(1.0, tile_stroke(pal, dark)), StrokeKind::Inside);
    let tx = r.min.x + 12.0;
    let max_w = (r.max.x - 12.0 - tx).max(20.0);
    if sub.is_empty() {
        p.text(
            Pos2::new(tx, r.center().y),
            Align2::LEFT_CENTER,
            elide_text(p, title, FontId::proportional(13.0), max_w),
            FontId::proportional(13.0),
            pal.text,
        );
    } else {
        p.text(
            Pos2::new(tx, r.center().y - 9.0),
            Align2::LEFT_CENTER,
            elide_text(p, title, FontId::proportional(13.0), max_w),
            FontId::proportional(13.0),
            pal.text,
        );
        p.text(
            Pos2::new(tx, r.center().y + 9.0),
            Align2::LEFT_CENTER,
            elide_text(p, sub, FontId::proportional(11.5), max_w),
            FontId::proportional(11.5),
            pal.sub_strong,
        );
    }
    rows.push((key.to_string(), r));
    resp.clicked()
}

pub fn widget_label(widget: Widget) -> &'static str {
    use ferrocast_core::widgets::Widget as W;
    match widget {
        W::RecentCommand => "Recent command",
        W::Activity => "Activity",
        W::NowPlaying => "Now Playing",
        W::Notes => "Notes",
        W::RecentChats => "Recent chats",
        W::Weather => "Weather",
        W::MySchedule => "My Schedule",
        W::NextEvent => "Next Event",
    }
}

pub fn condition_key(c: WeatherCondition) -> &'static str {
    use WeatherCondition as C;
    match c {
        C::Clear => "Clear sky",
        C::MainlyClear => "Mainly clear",
        C::PartlyCloudy => "Partly cloudy",
        C::Overcast => "Overcast",
        C::Fog => "Fog",
        C::Drizzle => "Drizzle",
        C::FreezingDrizzle => "Freezing drizzle",
        C::Rain => "Rain",
        C::FreezingRain => "Freezing rain",
        C::Snow => "Snow",
        C::RainShowers => "Rain showers",
        C::SnowShowers => "Snow showers",
        C::Thunderstorm => "Thunderstorm",
        C::Unknown => "Unknown conditions",
    }
}

pub fn weather_error_key(e: WeatherError) -> &'static str {
    match e {
        WeatherError::EmptyCity => "Enter a city",
        WeatherError::InvalidCity => "That city name is not valid",
        WeatherError::NoMatches => "City not found",
        WeatherError::Offline => "Weather service unreachable",
        WeatherError::RateLimited => "Weather service busy, try again later",
        WeatherError::Http(_) => "Weather service error",
        WeatherError::Parse => "Could not read the weather data",
    }
}

pub fn weather_error_text(e: WeatherError) -> String {
    tr(weather_error_key(e)).into_owned()
}

fn schedule_tile_sub(state: &HomeState) -> TileSub {
    if let Some(e) = &state.calendar.error {
        return TileSub {
            text: if matches!(e, CalendarError::Unavailable) {
                tr("Calendar not available").into_owned()
            } else {
                tr("Could not read calendars").into_owned()
            },
            actionable: true,
        };
    }
    if state.calendar.status_loading || state.calendar.status.is_none() {
        return TileSub { text: tr("Loading…").into_owned(), actionable: false };
    }
    match state.calendar.status {
        Some(AccessStatus::Authorized) => {
            if state.calendar.events_loading && !state.calendar.events_loaded {
                return TileSub { text: tr("Loading…").into_owned(), actionable: false };
            }
            let n = state.calendar.events.iter().filter(|e| e.end > state.now).count();
            if n == 0 {
                TileSub { text: tr("No upcoming events").into_owned(), actionable: false }
            } else {
                TileSub { text: trf("{n} upcoming events", &[("n", &n.to_string())]), actionable: false }
            }
        }
        Some(AccessStatus::NotDetermined) => TileSub { text: tr("Connect calendar").into_owned(), actionable: true },
        Some(AccessStatus::Denied) => TileSub { text: tr("Calendar access denied").into_owned(), actionable: true },
        Some(AccessStatus::Restricted) => TileSub { text: tr("Calendar access restricted").into_owned(), actionable: true },
        Some(AccessStatus::Unavailable) => TileSub { text: tr("Calendar not available").into_owned(), actionable: true },
        Some(AccessStatus::Error) | None => TileSub { text: tr("Could not read calendars").into_owned(), actionable: true },
    }
}

fn next_event_tile_sub(state: &HomeState) -> TileSub {
    if let Some(e) = &state.calendar.error {
        return TileSub {
            text: if matches!(e, CalendarError::Unavailable) {
                tr("Calendar not available").into_owned()
            } else {
                tr("Could not read calendars").into_owned()
            },
            actionable: true,
        };
    }
    if state.calendar.status_loading || state.calendar.status.is_none() {
        return TileSub { text: tr("Loading…").into_owned(), actionable: false };
    }
    match state.calendar.status {
        Some(AccessStatus::Authorized) => {
            if state.calendar.events_loading && !state.calendar.events_loaded {
                return TileSub { text: tr("Loading…").into_owned(), actionable: false };
            }
            match ferrocast_core::calendar::next_event(&state.calendar.events, state.now) {
                Some(event) => TileSub { text: format!("{} · {}", event.title, event_time_text(event, state.now)), actionable: false },
                None => TileSub { text: tr("No upcoming events").into_owned(), actionable: false },
            }
        }
        Some(AccessStatus::NotDetermined) => TileSub { text: tr("Connect calendar").into_owned(), actionable: true },
        Some(AccessStatus::Denied) => TileSub { text: tr("Calendar access denied").into_owned(), actionable: true },
        Some(AccessStatus::Restricted) => TileSub { text: tr("Calendar access restricted").into_owned(), actionable: true },
        Some(AccessStatus::Unavailable) => TileSub { text: tr("Calendar not available").into_owned(), actionable: true },
        Some(AccessStatus::Error) | None => TileSub { text: tr("Could not read calendars").into_owned(), actionable: true },
    }
}

struct TileSub {
    text: String,
    actionable: bool,
}

fn event_time_text(event: &CalendarEvent, now: i64) -> String {
    if event.all_day {
        return tr("All day").into_owned();
    }
    let local = |ts: i64| {
        chrono::DateTime::<chrono::Utc>::from_timestamp(ts, 0)
            .map(|d| d.with_timezone(&chrono::Local).format("%H:%M").to_string())
            .unwrap_or_default()
    };
    let range = format!("{}–{}", local(event.start), local(event.end));
    if event.start <= now && event.end > now {
        format!("{} · {}", tr("Now"), range)
    } else {
        range
    }
}

fn hour_label(weather: &Weather, ts: i64) -> String {
    weather.location.hour_label(ts).unwrap_or_default()
}

fn clock(secs: f64) -> String {
    let total = secs.max(0.0).floor() as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

/// Subtle tile outline: softer than the window border in both themes.
fn tile_stroke(pal: &Palette, dark: bool) -> Color32 {
    pal.border.gamma_multiply(if dark { 0.55 } else { 0.65 })
}

fn draw_surface(ui: &Ui, rect: Rect, pal: &Palette, dark: bool, hot: bool) {
    let p = ui.painter();
    let fill = if hot {
        if dark {
            pal.lift(1.95)
        } else {
            pal.lift(1.35)
        }
    } else if dark {
        pal.lift(1.45)
    } else {
        pal.field
    };
    p.rect_filled(rect, TILE_RADIUS, fill);
    p.rect_stroke(rect, TILE_RADIUS, Stroke::new(1.0, tile_stroke(pal, dark)), StrokeKind::Inside);
}

fn arc_points(center: Pos2, radius: f32, start: f32, sweep: f32, steps: usize) -> Vec<Pos2> {
    (0..=steps)
        .map(|i| {
            let a = start + sweep * (i as f32 / steps as f32);
            Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin())
        })
        .collect()
}

fn elide_text(p: &egui::Painter, text: &str, font: FontId, max_w: f32) -> String {
    let width = |t: &str| p.layout_no_wrap(t.to_string(), font.clone(), Color32::WHITE).size().x;
    if width(text) <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let cand: String = chars[..mid].iter().collect::<String>() + "…";
        if width(&cand) <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    chars[..lo].iter().collect::<String>().trim_end().to_string() + "…"
}

fn artwork_texture(ui: &Ui, media: &Media) -> Option<egui::TextureHandle> {
    let art: &Arc<Vec<u8>> = media.artwork.as_ref()?;
    let id = Id::new("widget-artwork");
    if let Some((cached, tex)) = ui.ctx().data(|d| d.get_temp::<(Arc<Vec<u8>>, egui::TextureHandle)>(id)) {
        if Arc::ptr_eq(&cached, art) {
            return Some(tex);
        }
    }
    let img = crate::services::decode_png(art).or_else(|| {
        let look = ferrocast_macos::nowplaying_art::lookup(Some(art));
        let side = ferrocast_core::nowplaying_art::DISC_PX;
        (look.disc.len() == side * side * 4).then(|| egui::ColorImage::from_rgba_premultiplied([side, side], &look.disc))
    })?;
    let tex = ui.ctx().load_texture("widget-artwork", img, egui::TextureOptions::LINEAR);
    ui.ctx().data_mut(|d| d.insert_temp(id, (art.clone(), tex.clone())));
    Some(tex)
}

pub fn record_chrome(ctx: &Context, shell: Rect, header: Rect, logo: Rect, quick_ai: Rect) {
    #[cfg(test)]
    ctx.data_mut(|d| {
        d.insert_temp(
            Id::new("widget-home-hook"),
            HomeHook {
                shell,
                header,
                logo,
                quick_ai,
                tiles: vec![],
                dots: vec![],
                ring: None,
                artwork: None,
                play: None,
                playing: None,
                detail: None,
                detail_rows: vec![],
            },
        )
    });
    #[cfg(not(test))]
    let _ = (ctx, shell, header, logo, quick_ai);
}

pub fn clear_records(ctx: &Context) {
    #[cfg(test)]
    ctx.data_mut(|d| d.remove::<HomeHook>(Id::new("widget-home-hook")));
    #[cfg(not(test))]
    let _ = ctx;
}

#[cfg(test)]
#[derive(Clone, Debug)]
pub struct HomeHook {
    pub shell: Rect,
    pub header: Rect,
    pub logo: Rect,
    pub quick_ai: Rect,
    pub tiles: Vec<(Widget, Rect)>,
    pub dots: Vec<(Widget, Rect)>,
    pub ring: Option<(Rect, f32)>,
    pub artwork: Option<Rect>,
    pub play: Option<Rect>,
    pub playing: Option<bool>,
    pub detail: Option<Widget>,
    pub detail_rows: Vec<(String, Rect)>,
}

#[cfg(test)]
pub fn hook(ctx: &Context) -> Option<HomeHook> {
    ctx.data(|d| d.get_temp(Id::new("widget-home-hook")))
}
