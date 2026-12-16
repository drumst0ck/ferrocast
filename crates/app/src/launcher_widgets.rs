//! Compact launcher home: Obsidian Glass shell geometry, rich local widget tiles and detail sheets.
//!
//! The persisted selection and order and every piece of data come from
//! `ferrocast_core::widgets`; media playback goes through the existing notch player command
//! effect. Nothing here polls, spawns threads or runs a command on its own.

use crate::ui::Palette;
use egui::epaint::{RectShape, Vertex};
use egui::{Align2, Color32, Context, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2};
use ferrocast_core::calendar::{AccessStatus, CalendarError, CalendarEvent};
use ferrocast_core::i18n::{tr, trf};
use ferrocast_core::nowplaying::{Media, PlayState};
use ferrocast_core::placeholders::format_unicode;
use ferrocast_core::weather::{Weather, WeatherCondition, WeatherError};
use ferrocast_core::widgets::{Activity, ChatSummary, NoteSummary, NotesSummary, TemperatureUnit, WeatherConfig, Widget};
use std::sync::Arc;
use std::time::Instant;

pub const SHELL_RADIUS: f32 = 24.0;
pub const HEADER_H: f32 = 96.0;
pub const TILE_H: f32 = 160.0;
pub const GAP: f32 = 12.0;
pub const INSET: f32 = 18.0;
pub const BOTTOM_INSET: f32 = 13.0;
pub const TILE_RADIUS: f32 = 16.0;
pub const HINT_GAP: f32 = 9.0;
pub const HINT_H: f32 = 16.0;
pub const TOP_PAD: f32 = 14.0;
pub const UTILITY_H: f32 = 28.0;
pub const SEARCH_GAP: f32 = 10.0;
pub const SEARCH_H: f32 = 44.0;
const DOTS_SIZE: f32 = 26.0;
const DRAG_THRESHOLD: f32 = 4.0;
const MENU_W: f32 = 236.0;
const MENU_PAD: f32 = 6.0;
const MENU_ITEM_H: f32 = 33.0;
const MENU_SEP_H: f32 = 11.0;
const MENU_MARGIN: f32 = 8.0;
const MENU_GAP: f32 = 8.0;
const ART_SIZE: f32 = 46.0;
const PLAY_SIZE: f32 = 24.0;
const TILE_PAD_X: f32 = 13.0;
const TILE_PAD_TOP: f32 = 11.0;
const TILE_HEAD_H: f32 = 20.0;
const CONTENT_TOP: f32 = TILE_PAD_TOP + TILE_HEAD_H + 5.0;
const CONTENT_BOTTOM_PAD: f32 = 11.0;
const WORK_START_HOUR: u32 = 9;
const WORK_END_HOUR: u32 = 18;

/// Utility row, vector mark and search box of the compact two-row header.
#[derive(Clone, Copy, Debug)]
pub struct HeaderLayout {
    pub utility: Rect,
    pub mark: Rect,
    pub search: Rect,
}

/// Header geometry inside `shell`: a utility row (mark, wordmark, usage, edit toggle) above a
/// search row.
pub fn header_layout(shell: Rect) -> HeaderLayout {
    let utility = Rect::from_min_size(
        Pos2::new(shell.min.x + INSET, shell.min.y + TOP_PAD),
        Vec2::new((shell.width() - 2.0 * INSET).max(0.0), UTILITY_H),
    );
    let mark = Rect::from_center_size(Pos2::new(utility.min.x + 13.0, utility.center().y), Vec2::splat(26.0));
    let search = Rect::from_min_size(
        Pos2::new(shell.min.x + INSET, shell.min.y + TOP_PAD + UTILITY_H + SEARCH_GAP),
        Vec2::new((shell.width() - 2.0 * INSET).max(0.0), SEARCH_H),
    );
    HeaderLayout { utility, mark, search }
}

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
    /// Edit widgets mode: grips and move buttons instead of dragging (no drag in T2 yet).
    pub edit: bool,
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
    pub recent_last_used: Option<i64>,
    pub activity: Activity,
    pub media_enabled: bool,
    pub media: Option<Media>,
    pub notes: NotesSummary,
    pub chats: Vec<ChatSummary>,
    pub weather: WeatherCard,
    pub calendar: CalendarCard,
    pub detail: Option<Widget>,
    pub edit: bool,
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
    /// Absolute reorder from one visible slot to another (pointer drag).
    MoveWidgetTo(usize, usize),
    RemoveWidget(Widget),
}

#[derive(Clone, Debug)]
struct WidgetDragState {
    widget: Widget,
    from: usize,
    start_pointer: Pos2,
    grab_offset: Vec2,
    pointer: Pos2,
    active: bool,
    target: Option<usize>,
    /// Test/screenshot preview: keep the drag active without live pointer events.
    preview: bool,
}

fn drag_state_id() -> Id {
    Id::new("widget-drag-state")
}
fn menu_open_id() -> Id {
    Id::new("widget-menu-open")
}
fn menu_focus_pending_id() -> Id {
    Id::new("widget-menu-focus-pending")
}
fn menu_focus_return_id() -> Id {
    Id::new("widget-menu-focus-return")
}
fn focus_owner_id() -> Id {
    Id::new("widget-focus-owner")
}

fn take_widget_temp(ctx: &Context, id: Id) -> Option<Widget> {
    let value = ctx.data(|d| d.get_temp::<Widget>(id));
    if value.is_some() {
        ctx.data_mut(|d| d.remove::<Widget>(id));
    }
    value
}

fn take_drag_temp(ctx: &Context) -> Option<WidgetDragState> {
    let value = ctx.data(|d| d.get_temp::<WidgetDragState>(drag_state_id()));
    if value.is_some() {
        ctx.data_mut(|d| d.remove::<WidgetDragState>(drag_state_id()));
    }
    value
}

/// Remove transient widget-home interaction state (open menu, pending focus, active drag).
/// Called whenever the launcher leaves the compact home, hides, changes query or changes widgets.
pub fn clear_widget_interaction(ctx: &Context) {
    ctx.data_mut(|d| {
        d.remove::<WidgetDragState>(drag_state_id());
        d.remove::<Widget>(menu_open_id());
        d.remove::<bool>(menu_focus_pending_id());
        d.remove::<Widget>(menu_focus_return_id());
        d.remove::<bool>(focus_owner_id());
    });
}

/// True while the widget dots/menu own keyboard focus so the background search field does not
/// immediately steal it back every frame. Cleared when the search field itself gains focus.
pub fn widget_focus_holds(ctx: &Context) -> bool {
    ctx.data(|d| {
        d.get_temp::<bool>(focus_owner_id()).unwrap_or(false)
            || d.get_temp::<Widget>(menu_open_id()).is_some()
            || d.get_temp::<Widget>(menu_focus_return_id()).is_some()
    })
}

pub fn clear_widget_focus_owner(ctx: &Context) {
    ctx.data_mut(|d| d.remove::<bool>(focus_owner_id()));
}

/// Clear only an active drag (for example when edit mode ends).
pub fn clear_widget_drag(ctx: &Context) {
    ctx.data_mut(|d| {
        d.remove::<WidgetDragState>(drag_state_id());
    });
}

/// Close an open widget menu if any and return focus to its dots button next frame.
pub fn close_widget_menu(ctx: &Context) -> bool {
    let open = take_widget_temp(ctx, menu_open_id());
    if let Some(widget) = open {
        ctx.data_mut(|d| {
            d.remove_temp::<bool>(menu_focus_pending_id());
            d.insert_temp(menu_focus_return_id(), widget);
        });
        true
    } else {
        false
    }
}

/// Cancel an active drag without persisting any order change.
pub fn cancel_widget_drag(ctx: &Context) -> bool {
    take_drag_temp(ctx).is_some()
}

/// True while the widget menu is open or a drag gesture is in progress.
#[cfg(test)]
pub fn widget_interaction_active(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp::<Widget>(menu_open_id()).is_some() || d.get_temp::<WidgetDragState>(drag_state_id()).is_some())
}

#[cfg(test)]
pub fn test_open_widget_menu(ctx: &Context, widget: Widget) {
    ctx.data_mut(|d| {
        d.insert_temp(menu_open_id(), widget);
        d.insert_temp(menu_focus_pending_id(), true);
        d.remove::<Widget>(menu_focus_return_id());
    });
}

#[cfg(test)]
pub fn test_drag_preview(ctx: &Context, widget: Widget, from: usize, grab_offset: Vec2, pointer: Pos2, target: usize) {
    ctx.data_mut(|d| {
        d.insert_temp(
            drag_state_id(),
            WidgetDragState {
                widget,
                from,
                start_pointer: pointer,
                grab_offset,
                pointer,
                active: true,
                target: Some(target),
                preview: true,
            },
        );
    });
}

/// Number of tile rows: one for up to three widgets, two for the four-widget 2x2 grid.
pub fn row_count(widget_count: usize) -> usize {
    match widget_count {
        0 => 0,
        1..=3 => 1,
        _ => 2,
    }
}

/// Height of the compact shell: the two-row header, the tile rows, the footer hint and insets.
pub fn shell_height(widget_count: usize) -> f32 {
    let rows = row_count(widget_count);
    if rows == 0 {
        HEADER_H
    } else {
        HEADER_H + GAP + rows as f32 * TILE_H + (rows.saturating_sub(1)) as f32 * GAP + HINT_GAP + HINT_H + BOTTOM_INSET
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
            let dots = Rect::from_min_size(Pos2::new(rect.max.x - 35.0, rect.min.y + 8.0), Vec2::splat(DOTS_SIZE));
            TileSlot { widget: *widget, rect, dots }
        })
        .collect();
    HomeLayout { header, tiles }
}

/// Chrome rectangles recorded for the headless test hook (header lives in draw.rs).
#[derive(Clone, Copy, Debug)]
pub struct ChromeRects {
    pub shell: Rect,
    pub header: Rect,
    pub logo: Rect,
    pub quick_ai: Rect,
    pub search: Rect,
    pub search_icon: Rect,
    pub usage: Rect,
    pub edit_toggle: Rect,
}

/// Obsidian Glass colours derived for the compact home only (Settings and other chrome keep the
/// regular palette).
#[derive(Clone, Copy)]
struct Glass {
    text: Color32,
    text2: Color32,
    text3: Color32,
    accent: Color32,
    accent_text: Color32,
    accent_soft: Color32,
    accent_line: Color32,
    accent_ink: Color32,
    shell_base: Color32,
    sheen_top: Color32,
    rim: Color32,
    inner_rim: Color32,
    accent_glow: Color32,
    tile_base: Color32,
    tile_top: Color32,
    tile_bottom: Color32,
    tile_top_hot: Color32,
    tile_bottom_hot: Color32,
    tile_border: Color32,
    tile_border_hot: Color32,
    chrome: Color32,
    chrome_hover: Color32,
    track: Color32,
    kbd: Color32,
    panel: Color32,
    panel_border: Color32,
    row: Color32,
    row_hover: Color32,
    play_fill: Color32,
    play_icon: Color32,
    purple: Color32,
    cloud: Color32,
    sun: Color32,
    rain: Color32,
    dark: bool,
}

fn glass(pal: &Palette, dark: bool) -> Glass {
    let accent = if pal.custom { pal.accent } else { Color32::from_rgb(240, 83, 95) };
    if dark {
        Glass {
            text: Color32::from_rgb(243, 244, 247),
            text2: Color32::from_rgb(184, 188, 199),
            text3: Color32::from_rgb(144, 150, 164),
            accent,
            accent_text: Color32::from_rgb(255, 201, 205),
            accent_soft: Color32::from_rgba_unmultiplied(240, 83, 95, 38),
            accent_line: Color32::from_rgba_unmultiplied(240, 83, 95, 98),
            accent_ink: Color32::from_rgb(24, 6, 9),
            shell_base: Color32::from_rgba_unmultiplied(10, 11, 16, 240),
            sheen_top: Color32::from_rgba_unmultiplied(255, 255, 255, 30),
            rim: Color32::from_white_alpha(34),
            inner_rim: Color32::from_white_alpha(12),
            accent_glow: Color32::from_rgba_unmultiplied(240, 83, 95, 14),
            tile_base: Color32::from_white_alpha(18),
            tile_top: Color32::from_white_alpha(30),
            tile_bottom: Color32::from_white_alpha(6),
            tile_top_hot: Color32::from_white_alpha(46),
            tile_bottom_hot: Color32::from_white_alpha(12),
            tile_border: Color32::from_white_alpha(22),
            tile_border_hot: Color32::from_white_alpha(48),
            chrome: Color32::from_white_alpha(20),
            chrome_hover: Color32::from_white_alpha(34),
            track: Color32::from_white_alpha(30),
            kbd: Color32::from_white_alpha(22),
            panel: Color32::from_rgba_unmultiplied(22, 23, 29, 246),
            panel_border: Color32::from_white_alpha(36),
            row: Color32::from_white_alpha(12),
            row_hover: Color32::from_white_alpha(24),
            play_fill: Color32::from_rgb(243, 244, 247),
            play_icon: Color32::from_rgb(10, 11, 16),
            purple: Color32::from_rgb(201, 182, 255),
            cloud: Color32::from_rgb(233, 237, 245),
            sun: Color32::from_rgb(255, 211, 138),
            rain: Color32::from_rgb(142, 197, 255),
            dark,
        }
    } else {
        Glass {
            text: Color32::from_rgb(23, 24, 28),
            text2: Color32::from_rgb(74, 77, 86),
            text3: Color32::from_rgb(104, 108, 118),
            accent,
            accent_text: Color32::from_rgb(163, 36, 48),
            accent_soft: Color32::from_rgba_unmultiplied(240, 83, 95, 30),
            accent_line: Color32::from_rgba_unmultiplied(216, 58, 72, 90),
            accent_ink: Color32::from_rgb(24, 6, 9),
            shell_base: Color32::from_rgba_unmultiplied(250, 249, 246, 248),
            sheen_top: Color32::from_rgba_unmultiplied(255, 255, 255, 150),
            rim: Color32::from_black_alpha(34),
            inner_rim: Color32::from_white_alpha(160),
            accent_glow: Color32::from_rgba_unmultiplied(240, 83, 95, 8),
            tile_base: Color32::from_rgba_unmultiplied(255, 255, 252, 232),
            tile_top: Color32::from_rgba_unmultiplied(255, 255, 255, 90),
            tile_bottom: Color32::from_rgba_unmultiplied(255, 255, 255, 12),
            tile_top_hot: Color32::from_rgba_unmultiplied(255, 255, 255, 130),
            tile_bottom_hot: Color32::from_rgba_unmultiplied(255, 255, 255, 24),
            tile_border: Color32::from_black_alpha(22),
            tile_border_hot: Color32::from_black_alpha(48),
            chrome: Color32::from_black_alpha(14),
            chrome_hover: Color32::from_black_alpha(24),
            track: Color32::from_black_alpha(24),
            kbd: Color32::from_black_alpha(14),
            panel: Color32::from_rgba_unmultiplied(255, 255, 252, 248),
            panel_border: Color32::from_black_alpha(32),
            row: Color32::from_black_alpha(10),
            row_hover: Color32::from_black_alpha(20),
            play_fill: Color32::from_rgb(23, 24, 28),
            play_icon: Color32::from_rgb(255, 255, 252),
            purple: Color32::from_rgb(142, 111, 224),
            cloud: Color32::from_rgb(90, 96, 110),
            sun: Color32::from_rgb(224, 145, 32),
            rain: Color32::from_rgb(54, 118, 196),
            dark,
        }
    }
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// Vertical gradient inside a rounded rectangle, built as a small triangle mesh. Used to
/// approximate the glass sheen, tile surfaces and gradient bars without extra dependencies.
fn paint_gradient_rect(p: &egui::Painter, rect: Rect, rounding: f32, top: Color32, bottom: Color32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    if top == bottom {
        p.rect_filled(rect, rounding, top);
        return;
    }
    let r = rounding.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    let bands = ((rect.height() / 4.0).ceil() as usize).clamp(6, 40);
    let mut mesh = egui::Mesh::default();
    let inset_at = |y: f32| -> f32 {
        if r <= 0.0 {
            return 0.0;
        }
        let dy = if y < rect.min.y + r {
            (rect.min.y + r) - y
        } else if y > rect.max.y - r {
            y - (rect.max.y - r)
        } else {
            0.0
        };
        if dy <= 0.0 {
            0.0
        } else if dy >= r {
            r
        } else {
            r - (r * r - dy * dy).max(0.0).sqrt()
        }
    };
    for i in 0..bands {
        let t0 = i as f32 / bands as f32;
        let t1 = (i + 1) as f32 / bands as f32;
        let y0 = rect.min.y + rect.height() * t0;
        let y1 = rect.min.y + rect.height() * t1;
        let in0 = inset_at(y0);
        let in1 = inset_at(y1);
        let c0 = lerp_color(top, bottom, t0);
        let c1 = lerp_color(top, bottom, t1);
        let base = mesh.vertices.len() as u32;
        mesh.vertices.push(Vertex { pos: Pos2::new(rect.min.x + in0, y0), uv: Pos2::ZERO, color: c0 });
        mesh.vertices.push(Vertex { pos: Pos2::new(rect.max.x - in0, y0), uv: Pos2::ZERO, color: c0 });
        mesh.vertices.push(Vertex { pos: Pos2::new(rect.max.x - in1, y1), uv: Pos2::ZERO, color: c1 });
        mesh.vertices.push(Vertex { pos: Pos2::new(rect.min.x + in1, y1), uv: Pos2::ZERO, color: c1 });
        mesh.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    p.add(egui::Shape::mesh(mesh));
}

/// Layered rounded shell: dark/light translucent base, top sheen, bottom accent glow and rim
/// highlights.
pub fn paint_shell(ui: &Ui, pal: &Palette, shell: Rect, radius: f32, dark: bool) {
    let g = glass(pal, dark);
    let p = ui.painter();
    p.rect_filled(shell, radius, g.shell_base);
    let sheen = Rect::from_min_max(shell.min, Pos2::new(shell.max.x, shell.min.y + shell.height() * 0.58));
    paint_gradient_rect(p, sheen, radius, g.sheen_top, Color32::TRANSPARENT);
    paint_gradient_rect(p, shell, radius, Color32::TRANSPARENT, g.accent_glow);
    p.rect_stroke(shell, radius, Stroke::new(1.0, g.rim), StrokeKind::Inside);
    p.rect_stroke(shell.shrink(1.5), (radius - 1.5).max(0.0), Stroke::new(1.0, g.inner_rim), StrokeKind::Inside);
}

fn draw_tile_surface(p: &egui::Painter, rect: Rect, g: &Glass, hot: bool) {
    p.rect_filled(rect, TILE_RADIUS, g.tile_base);
    let (top, bottom) = if hot { (g.tile_top_hot, g.tile_bottom_hot) } else { (g.tile_top, g.tile_bottom) };
    paint_gradient_rect(p, rect, TILE_RADIUS, top, bottom);
    let border = if hot { g.tile_border_hot } else { g.tile_border };
    p.rect_stroke(rect, TILE_RADIUS, Stroke::new(1.0, border), StrokeKind::Inside);
    // top rim highlight
    let inner = rect.shrink(1.0);
    p.rect_stroke(
        inner,
        (TILE_RADIUS - 1.0).max(0.0),
        Stroke::new(1.0, if g.dark { Color32::from_white_alpha(14) } else { Color32::from_white_alpha(120) }),
        StrokeKind::Inside,
    );
}

fn content_rect(rect: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(rect.min.x + TILE_PAD_X, rect.min.y + CONTENT_TOP),
        Pos2::new(rect.max.x - TILE_PAD_X, rect.max.y - CONTENT_BOTTOM_PAD),
    )
}

fn tile_dots_rect(rect: Rect) -> Rect {
    Rect::from_min_size(Pos2::new(rect.max.x - 35.0, rect.min.y + 8.0), Vec2::splat(DOTS_SIZE))
}

fn move_button_rects(rect: Rect) -> (Rect, Rect) {
    let head_y = rect.min.y + TILE_PAD_TOP + TILE_HEAD_H / 2.0;
    let right_rect = Rect::from_center_size(Pos2::new(rect.max.x - 35.0 - 2.0 - 12.0, head_y), Vec2::splat(24.0));
    let left_rect = Rect::from_center_size(Pos2::new(right_rect.min.x - 2.0 - 12.0, head_y), Vec2::splat(24.0));
    (left_rect, right_rect)
}

fn now_playing_play_rect(rect: Rect) -> Rect {
    let c = content_rect(rect);
    Rect::from_min_size(Pos2::new(c.min.x + ART_SIZE + 10.0, c.min.y + 40.0), Vec2::splat(PLAY_SIZE))
}

fn tile_control_rects(rect: Rect, widget: Widget, state: &HomeState) -> Vec<Rect> {
    let mut controls = vec![tile_dots_rect(rect)];
    if state.edit {
        let (left, right) = move_button_rects(rect);
        controls.push(left);
        controls.push(right);
    }
    if widget == Widget::NowPlaying && state.media_enabled && state.media.is_some() {
        controls.push(now_playing_play_rect(rect));
    }
    controls
}

fn clamp_rect_inside(rect: Rect, bounds: Rect) -> Rect {
    let max_x = (bounds.max.x - rect.width()).max(bounds.min.x);
    let max_y = (bounds.max.y - rect.height()).max(bounds.min.y);
    let x = rect.min.x.clamp(bounds.min.x, max_x);
    let y = rect.min.y.clamp(bounds.min.y, max_y);
    Rect::from_min_size(Pos2::new(x, y), rect.size())
}

/// Slot under the pointer that can receive a drag release; the source slot and gaps cancel.
pub fn drag_target_index(slots: &[TileSlot], pointer: Pos2, from: usize, bounds: Rect) -> Option<usize> {
    if !bounds.contains(pointer) {
        return None;
    }
    slots.iter().enumerate().find(|(i, slot)| *i != from && slot.rect.contains(pointer)).map(|(i, _)| i)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuAction {
    Open,
    MoveLeft,
    MoveRight,
    WidgetSettings,
    Hide,
    Manage,
}

impl MenuAction {
    fn key(self) -> &'static str {
        match self {
            MenuAction::Open => "open",
            MenuAction::MoveLeft => "move_left",
            MenuAction::MoveRight => "move_right",
            MenuAction::WidgetSettings => "widget_settings",
            MenuAction::Hide => "hide",
            MenuAction::Manage => "manage",
        }
    }
}

enum MenuEntry {
    Item { action: MenuAction, label: String, enabled: bool, home: Option<HomeAction> },
    Separator,
}

fn widget_settings_action(widget: Widget, state: &HomeState) -> Option<HomeAction> {
    match widget {
        Widget::Weather => Some(HomeAction::OpenWeatherSettings),
        Widget::NowPlaying => Some(HomeAction::OpenMediaSettings),
        Widget::MySchedule | Widget::NextEvent if state.calendar.status != Some(AccessStatus::Authorized) => {
            Some(HomeAction::OpenCalendarSettings)
        }
        _ => None,
    }
}

fn widget_menu_entries(index: usize, slot: &TileSlot, state: &HomeState) -> Vec<MenuEntry> {
    let widget = slot.widget;
    let open = body_action(widget, state);
    let mut entries =
        vec![MenuEntry::Item { action: MenuAction::Open, label: tr("Open").into_owned(), enabled: open.is_some(), home: open }];
    entries.push(MenuEntry::Separator);
    entries.push(MenuEntry::Item {
        action: MenuAction::MoveLeft,
        label: tr("Move left").into_owned(),
        enabled: index > 0,
        home: Some(HomeAction::MoveWidget(widget, -1)),
    });
    entries.push(MenuEntry::Item {
        action: MenuAction::MoveRight,
        label: tr("Move right").into_owned(),
        enabled: index + 1 < state.widgets.len(),
        home: Some(HomeAction::MoveWidget(widget, 1)),
    });
    if let Some(home) = widget_settings_action(widget, state) {
        entries.push(MenuEntry::Item {
            action: MenuAction::WidgetSettings,
            label: tr("Widget settings…").into_owned(),
            enabled: true,
            home: Some(home),
        });
    }
    entries.push(MenuEntry::Separator);
    entries.push(MenuEntry::Item {
        action: MenuAction::Hide,
        label: tr("Hide widget").into_owned(),
        enabled: true,
        home: Some(HomeAction::RemoveWidget(widget)),
    });
    entries.push(MenuEntry::Item {
        action: MenuAction::Manage,
        label: tr("Manage widgets…").into_owned(),
        enabled: true,
        home: Some(HomeAction::OpenWidgetsSettings),
    });
    entries
}

fn menu_size(entries: &[MenuEntry]) -> Vec2 {
    let height = MENU_PAD * 2.0
        + entries
            .iter()
            .map(|e| match e {
                MenuEntry::Item { .. } => MENU_ITEM_H,
                MenuEntry::Separator => MENU_SEP_H,
            })
            .sum::<f32>();
    Vec2::new(MENU_W, height)
}

fn menu_rect_for(dots: Rect, bounds: Rect, entries: &[MenuEntry]) -> Rect {
    let size = menu_size(entries);
    let max_left = (bounds.max.x - MENU_MARGIN - size.x).max(bounds.min.x + MENU_MARGIN);
    let left = (dots.max.x - size.x).clamp(bounds.min.x + MENU_MARGIN, max_left);
    let mut top = dots.max.y + MENU_GAP;
    if top + size.y > bounds.max.y - MENU_MARGIN {
        top = dots.min.y - MENU_GAP - size.y;
    }
    let max_top = (bounds.max.y - MENU_MARGIN - size.y).max(bounds.min.y + MENU_MARGIN);
    let top = top.clamp(bounds.min.y + MENU_MARGIN, max_top);
    Rect::from_min_size(Pos2::new(left, top), size)
}

fn paint_menu_icon(p: &egui::Painter, action: MenuAction, c: Pos2, color: Color32) {
    let s = Stroke::new(1.4, color);
    match action {
        MenuAction::Open => {
            let r = Rect::from_min_max(Pos2::new(c.x - 5.0, c.y - 4.5), Pos2::new(c.x + 5.0, c.y + 5.5));
            p.add(egui::Shape::line(
                vec![
                    Pos2::new(c.x - 0.5, c.y - 3.0),
                    Pos2::new(c.x - 4.0, c.y - 3.0),
                    Pos2::new(c.x - 4.0, c.y + 4.0),
                    Pos2::new(c.x + 3.5, c.y + 4.0),
                    Pos2::new(c.x + 3.5, c.y + 0.5),
                ],
                s,
            ));
            p.line_segment([Pos2::new(c.x + 0.5, c.y - 0.5), Pos2::new(c.x + 5.0, c.y - 5.0)], s);
            p.add(egui::Shape::line(
                vec![Pos2::new(c.x + 1.5, c.y - 5.0), Pos2::new(c.x + 5.0, c.y - 5.0), Pos2::new(c.x + 5.0, c.y - 1.5)],
                s,
            ));
            let _ = r;
        }
        MenuAction::MoveLeft | MenuAction::MoveRight => {
            let dir = if action == MenuAction::MoveLeft { -1.0 } else { 1.0 };
            p.add(egui::Shape::line(
                vec![Pos2::new(c.x + 2.5 * dir, c.y - 4.5), Pos2::new(c.x - 2.0 * dir, c.y), Pos2::new(c.x + 2.5 * dir, c.y + 4.5)],
                s,
            ));
        }
        MenuAction::WidgetSettings => {
            for dy in [-4.0f32, 0.0, 4.0] {
                let y = c.y + dy;
                p.line_segment([Pos2::new(c.x - 5.0, y), Pos2::new(c.x + 5.0, y)], s);
                let knob_x = c.x
                    + if dy < 0.0 {
                        2.0
                    } else if dy > 0.0 {
                        -2.0
                    } else {
                        0.5
                    };
                p.circle_filled(Pos2::new(knob_x, y), 1.6, color);
            }
        }
        MenuAction::Hide => {
            let eye = vec![
                Pos2::new(c.x - 5.5, c.y),
                Pos2::new(c.x - 2.4, c.y - 2.8),
                Pos2::new(c.x + 2.4, c.y - 2.8),
                Pos2::new(c.x + 5.5, c.y),
                Pos2::new(c.x + 2.4, c.y + 2.8),
                Pos2::new(c.x - 2.4, c.y + 2.8),
                Pos2::new(c.x - 5.5, c.y),
            ];
            p.add(egui::Shape::line(eye, s));
            p.circle_stroke(c, 1.6, s);
            p.line_segment([Pos2::new(c.x - 4.5, c.y + 4.5), Pos2::new(c.x + 4.5, c.y - 4.5)], s);
        }
        MenuAction::Manage => {
            for dx in [-4.8f32, 0.8] {
                for dy in [-4.8f32, 0.8] {
                    p.rect_stroke(Rect::from_min_size(Pos2::new(c.x + dx, c.y + dy), Vec2::splat(4.0)), 1.0, s, StrokeKind::Inside);
                }
            }
        }
    }
}

fn paint_dashed_round_rect(p: &egui::Painter, rect: Rect, radius: f32, color: Color32, dashed: (f32, f32), width: f32) {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    let mut pts: Vec<Pos2> = Vec::new();
    let corners = [
        (Pos2::new(rect.min.x + r, rect.min.y + r), std::f32::consts::PI),
        (Pos2::new(rect.max.x - r, rect.min.y + r), -std::f32::consts::FRAC_PI_2),
        (Pos2::new(rect.max.x - r, rect.max.y - r), 0.0),
        (Pos2::new(rect.min.x + r, rect.max.y - r), std::f32::consts::FRAC_PI_2),
    ];
    let segs = 6;
    for (center, start) in corners.iter() {
        for k in 0..=segs {
            let a = start + std::f32::consts::FRAC_PI_2 * (k as f32 / segs as f32);
            pts.push(Pos2::new(center.x + r * a.cos(), center.y + r * a.sin()));
        }
    }
    let (dash, gap) = dashed;
    let period = (dash + gap).max(0.1);
    let mut carry = 0.0f32;
    for pair in pts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let len = a.distance(b);
        if len <= 0.001 {
            continue;
        }
        let dir = (b - a) / len;
        let mut t = 0.0;
        while t < len {
            let phase = (carry + t) % period;
            if phase < dash {
                let end = (t + (dash - phase)).min(len);
                p.line_segment([a + dir * t, a + dir * end], Stroke::new(width, color));
                t = end;
            } else {
                t = (t + (period - phase)).min(len);
            }
        }
        carry = (carry + len) % period;
    }
}

fn paint_drag_placeholder(p: &egui::Painter, rect: Rect, g: &Glass) {
    p.rect_filled(rect, TILE_RADIUS, g.accent_soft.gamma_multiply(0.45));
    paint_dashed_round_rect(p, rect.shrink(0.75), TILE_RADIUS - 0.75, g.accent, (6.0, 4.0), 1.5);
    p.rect_stroke(rect.shrink(2.0), (TILE_RADIUS - 2.0).max(0.0), Stroke::new(1.0, g.accent_line.gamma_multiply(0.45)), StrokeKind::Inside);
}

fn paint_drop_target(p: &egui::Painter, rect: Rect, g: &Glass) {
    p.rect_stroke(rect.expand(2.0), TILE_RADIUS + 2.0, Stroke::new(2.0, g.accent_soft), StrokeKind::Outside);
    p.rect_stroke(rect, TILE_RADIUS, Stroke::new(2.0, g.accent), StrokeKind::Inside);
}

fn paint_tile_header_base(p: &egui::Painter, g: &Glass, rect: Rect, widget: Widget, index: usize, state: &HomeState) {
    let head_y = rect.min.y + TILE_PAD_TOP + TILE_HEAD_H / 2.0;
    let title_x = if state.edit { rect.min.x + TILE_PAD_X + 14.0 } else { rect.min.x + TILE_PAD_X };
    let actions_left = if state.edit {
        let (_, right) = move_button_rects(rect);
        right.min.x - 2.0 - 24.0
    } else {
        tile_dots_rect(rect).min.x
    };
    if state.edit {
        paint_grip(p, Pos2::new(rect.min.x + TILE_PAD_X + 4.0, head_y), g.text3);
    }
    paint_tile_icon(p, widget, Pos2::new(title_x + 6.0, head_y), g.text3);
    let title = tile_title(widget, state);
    let title_max = (actions_left - 8.0 - (title_x + 16.0)).max(20.0);
    let font = FontId::proportional(11.0);
    let shown = elide_text(p, &title, font.clone(), title_max);
    p.text(Pos2::new(title_x + 16.0, head_y), Align2::LEFT_CENTER, shown, font, g.text2);
    if state.edit {
        let count = state.widgets.len();
        let (left_rect, right_rect) = move_button_rects(rect);
        for (delta, r, enabled) in [(-1isize, left_rect, index > 0), (1isize, right_rect, index + 1 < count)] {
            let color = if enabled { g.text2 } else { g.text3.gamma_multiply(0.45) };
            let c = r.center();
            let pts = if delta < 0 {
                vec![Pos2::new(c.x + 3.0, c.y - 4.5), Pos2::new(c.x - 2.0, c.y), Pos2::new(c.x + 3.0, c.y + 4.5)]
            } else {
                vec![Pos2::new(c.x - 3.0, c.y - 4.5), Pos2::new(c.x + 2.0, c.y), Pos2::new(c.x - 3.0, c.y + 4.5)]
            };
            p.add(egui::Shape::line(pts, Stroke::new(1.6, color)));
        }
    }
    let dots = tile_dots_rect(rect);
    let c = dots.center();
    for dx in [-4.0f32, 0.0, 4.0] {
        p.circle_filled(Pos2::new(c.x + dx, c.y), 1.5, g.text3);
    }
}

fn paint_tile_content(
    ui: &mut Ui,
    g: &Glass,
    index: usize,
    rect: Rect,
    widget: Widget,
    state: &HomeState,
    rec: &mut TileRecords,
    interactive: bool,
) -> Option<HomeAction> {
    match widget {
        Widget::RecentCommand => {
            draw_recent_tile(ui, g, rect, state);
            None
        }
        Widget::Activity => {
            draw_activity_tile(ui, g, rect, state, rec);
            None
        }
        Widget::NowPlaying => draw_now_playing_tile(ui, g, index, rect, state, rec, interactive),
        Widget::Weather => {
            draw_weather_tile(ui, g, rect, state, rec);
            None
        }
        Widget::MySchedule => {
            draw_schedule_tile(ui, g, rect, state, rec);
            None
        }
        Widget::NextEvent => {
            draw_next_event_tile(ui, g, rect, state, rec);
            None
        }
        Widget::Notes => {
            draw_notes_tile(ui, g, rect, state);
            None
        }
        Widget::RecentChats => {
            draw_recent_chats_tile(ui, g, rect, state);
            None
        }
    }
}

fn paint_lifted_tile(ui: &mut Ui, g: &Glass, rect: Rect, widget: Widget, index: usize, state: &HomeState) {
    {
        let p = ui.painter();
        let shadow = RectShape::filled(
            rect.translate(Vec2::new(0.0, 10.0)).expand(2.0),
            TILE_RADIUS,
            Color32::from_black_alpha(if g.dark { 150 } else { 60 }),
        )
        .with_blur_width(if g.dark { 30.0 } else { 24.0 });
        p.add(shadow);
        p.rect_stroke(rect.expand(3.0), TILE_RADIUS + 3.0, Stroke::new(2.0, g.accent_soft), StrokeKind::Outside);
        p.rect_filled(rect, TILE_RADIUS, g.panel);
        draw_tile_surface(p, rect, g, true);
        p.rect_stroke(rect, TILE_RADIUS, Stroke::new(2.0, g.accent), StrokeKind::Inside);
        paint_tile_header_base(p, g, rect, widget, index, state);
    }
    let mut dummy = TileRecords::default();
    let _ = paint_tile_content(ui, g, index, rect, widget, state, &mut dummy, false);
}

fn draw_widget_menu(
    ui: &mut Ui,
    g: &Glass,
    shell: Rect,
    open_widget: Widget,
    index: usize,
    slot: &TileSlot,
    state: &HomeState,
    rec: &mut TileRecords,
) -> Option<HomeAction> {
    let entries = widget_menu_entries(index, slot, state);
    let menu_rect = menu_rect_for(slot.dots, shell, &entries);
    {
        let p = ui.painter();
        let shadow = RectShape::filled(
            menu_rect.translate(Vec2::new(0.0, 12.0)).expand(2.0),
            14.0,
            Color32::from_black_alpha(if g.dark { 150 } else { 52 }),
        )
        .with_blur_width(if g.dark { 38.0 } else { 30.0 });
        p.add(shadow);
        p.rect_filled(menu_rect, 14.0, g.panel);
        let sheen = Rect::from_min_max(menu_rect.min, Pos2::new(menu_rect.max.x, menu_rect.min.y + menu_rect.height() * 0.55));
        paint_gradient_rect(
            p,
            sheen,
            14.0,
            if g.dark { Color32::from_white_alpha(14) } else { Color32::from_white_alpha(120) },
            Color32::TRANSPARENT,
        );
        p.rect_stroke(menu_rect, 14.0, Stroke::new(1.0, g.panel_border), StrokeKind::Inside);
    }
    let mut chosen = None;
    let mut y = menu_rect.min.y + MENU_PAD;
    let focus_pending = ui.ctx().data(|d| d.get_temp::<bool>(menu_focus_pending_id())).unwrap_or(false);
    let mut focus_target = None;
    for (entry_index, entry) in entries.iter().enumerate() {
        match entry {
            MenuEntry::Separator => {
                let ly = y + MENU_SEP_H / 2.0;
                ui.painter().hline((menu_rect.min.x + 10.0)..=(menu_rect.max.x - 10.0), ly, Stroke::new(1.0, g.tile_border));
                y += MENU_SEP_H;
            }
            MenuEntry::Item { action, label, enabled, home } => {
                let row = Rect::from_min_size(
                    Pos2::new(menu_rect.min.x + MENU_PAD, y),
                    Vec2::new(menu_rect.width() - 2.0 * MENU_PAD, MENU_ITEM_H),
                );
                let id = Id::new(("widget-menu-item", open_widget, entry_index, action.key()));
                let resp = ui.interact(row, id, if *enabled { Sense::click() } else { Sense::hover() });
                let resp = if *enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
                let focused = resp.has_focus();
                let hot = *enabled && (resp.hovered() || resp.is_pointer_button_down_on() || focused);
                {
                    let p = ui.painter();
                    if hot {
                        p.rect_filled(row, 8.0, g.row_hover);
                    }
                    if focused && *enabled {
                        p.rect_stroke(row, 8.0, Stroke::new(1.0, g.accent_line), StrokeKind::Inside);
                    }
                    let icon_color = if *enabled {
                        if hot {
                            g.text
                        } else {
                            g.text3
                        }
                    } else {
                        g.text3.gamma_multiply(0.55)
                    };
                    paint_menu_icon(p, *action, Pos2::new(row.min.x + 9.0 + 7.0, row.center().y), icon_color);
                    let text_color = if *enabled { g.text } else { g.text3.gamma_multiply(0.55) };
                    p.text(
                        Pos2::new(row.min.x + 9.0 + 14.0 + 9.0, row.center().y),
                        Align2::LEFT_CENTER,
                        label.as_str(),
                        FontId::proportional(12.5),
                        text_color,
                    );
                }
                rec.menu_items.push((action.key().to_string(), row, *enabled));
                if focus_pending && *enabled && focus_target.is_none() {
                    focus_target = Some(id);
                }
                if *enabled && resp.clicked() && chosen.is_none() {
                    chosen = home.clone();
                }
                y += MENU_ITEM_H;
            }
        }
    }
    if focus_pending {
        if let Some(id) = focus_target {
            ui.memory_mut(|m| m.request_focus(id));
            ui.ctx().data_mut(|d| d.insert_temp(focus_owner_id(), true));
        }
        ui.ctx().data_mut(|d| d.insert_temp(menu_focus_pending_id(), false));
    }
    rec.menu = Some(open_widget);
    rec.menu_rect = Some(menu_rect);
    if chosen.is_some() {
        ui.ctx().data_mut(|d| {
            d.remove::<Widget>(menu_open_id());
            d.remove_temp::<bool>(menu_focus_pending_id());
            d.insert_temp(menu_focus_return_id(), open_widget);
        });
    }
    chosen
}

pub fn draw_home(ui: &mut Ui, pal: &Palette, shell: Rect, state: &HomeState) -> Option<HomeAction> {
    let layout = layout(shell, &state.widgets);
    let g = glass(pal, state.dark);
    let mut action = None;
    let mut tiles = Vec::new();
    let mut dots = Vec::new();
    let mut rec = TileRecords::default();
    let mut detail_panel = None;
    let ctx = ui.ctx().clone();

    let mut drag: Option<WidgetDragState> = ctx.data(|d| d.get_temp::<WidgetDragState>(drag_state_id()));
    if !state.edit || state.detail.is_some() || state.widgets.is_empty() {
        if drag.is_some() {
            ctx.data_mut(|d| d.remove::<WidgetDragState>(drag_state_id()));
        }
        drag = None;
    }
    if let Some(d) = drag.as_mut() {
        if !state.widgets.contains(&d.widget) {
            ctx.data_mut(|d| d.remove::<WidgetDragState>(drag_state_id()));
            drag = None;
        } else if let Some(pos) = layout.tiles.iter().position(|s| s.widget == d.widget) {
            d.from = pos;
        }
    }
    let mut drag_action = None;
    if let Some(d) = drag.as_mut() {
        if !d.preview {
            let pointer = ctx.input(|i| i.pointer.latest_pos()).unwrap_or(d.pointer);
            d.pointer = pointer;
            if !d.active && pointer.distance(d.start_pointer) >= DRAG_THRESHOLD {
                d.active = true;
            }
            d.target = if d.active { drag_target_index(&layout.tiles, pointer, d.from, shell) } else { None };
            let released = ctx.input(|i| i.pointer.button_released(egui::PointerButton::Primary) || i.pointer.any_released());
            let down = ctx.input(|i| i.pointer.primary_down());
            if released || !down {
                let finished = drag.take().unwrap();
                ctx.data_mut(|d| d.remove::<WidgetDragState>(drag_state_id()));
                if finished.active && released {
                    if let Some(to) = drag_target_index(&layout.tiles, finished.pointer, finished.from, shell) {
                        if to != finished.from {
                            drag_action = Some(HomeAction::MoveWidgetTo(finished.from, to));
                        }
                    }
                }
            } else {
                ctx.data_mut(|data| data.insert_temp(drag_state_id(), d.clone()));
            }
        }
    }

    let mut open_menu: Option<Widget> = ctx.data(|d| d.get_temp::<Widget>(menu_open_id())).filter(|w| state.widgets.contains(w));
    if state.detail.is_some() || state.widgets.is_empty() {
        if open_menu.is_some() {
            ctx.data_mut(|d| d.remove::<Widget>(menu_open_id()));
        }
        open_menu = None;
    }
    if let Some(open) = open_menu {
        if let Some((index, slot)) = layout.tiles.iter().enumerate().find(|(_, s)| s.widget == open) {
            let entries = widget_menu_entries(index, slot, state);
            let rect = menu_rect_for(slot.dots, shell, &entries);
            let pressed = ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
            if pressed {
                if let Some(pos) = ctx.input(|i| i.pointer.latest_pos()) {
                    let over_menu = rect.contains(pos);
                    let over_dots = layout.tiles.iter().any(|s| s.dots.contains(pos));
                    if !over_menu && !over_dots {
                        ctx.data_mut(|d| {
                            d.remove::<Widget>(menu_open_id());
                            d.remove_temp::<bool>(menu_focus_pending_id());
                            d.insert_temp(menu_focus_return_id(), open);
                        });
                        open_menu = None;
                    }
                }
            }
        } else {
            ctx.data_mut(|d| d.remove::<Widget>(menu_open_id()));
            open_menu = None;
        }
    }

    if let Some(detail) = state.detail {
        action = draw_detail(ui, pal, state.dark, shell, state, detail, &mut rec.detail_rows, &mut detail_panel);
    } else {
        let active_drag = drag.as_ref().filter(|d| d.active).cloned();
        if active_drag.is_some() {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        for (index, slot) in layout.tiles.iter().enumerate() {
            if let Some(d) = &active_drag {
                if d.widget == slot.widget {
                    paint_drag_placeholder(ui.painter(), slot.rect, &g);
                    rec.drag_widget = Some(d.widget);
                    rec.drag_ghost = Some(slot.rect);
                    tiles.push((slot.widget, slot.rect));
                    dots.push((slot.widget, slot.dots));
                    continue;
                }
            }
            if let Some(next) = draw_tile(ui, &g, index, slot, state, &mut rec) {
                if action.is_none() {
                    action = Some(next);
                }
            }
            if let Some(d) = &active_drag {
                if d.target == Some(index) {
                    paint_drop_target(ui.painter(), slot.rect, &g);
                    rec.drop_target = Some((slot.widget, slot.rect));
                }
            }
            tiles.push((slot.widget, slot.rect));
            dots.push((slot.widget, slot.dots));
        }
        if !state.widgets.is_empty() {
            rec.hint = draw_hint(ui, &g, shell, &layout, state);
        }
        if let Some(open) = open_menu {
            if let Some((index, slot)) = layout.tiles.iter().enumerate().find(|(_, s)| s.widget == open) {
                if let Some(next) = draw_widget_menu(ui, &g, shell, open, index, slot, state, &mut rec) {
                    if action.is_none() {
                        action = Some(next);
                    }
                }
            }
        }
        if let Some(d) = &active_drag {
            if let Some(slot) = layout.tiles.get(d.from).filter(|s| s.widget == d.widget) {
                let lifted = clamp_rect_inside(Rect::from_min_size(d.pointer - d.grab_offset, slot.rect.size()), shell);
                paint_lifted_tile(ui, &g, lifted, d.widget, d.from, state);
                rec.drag_widget = Some(d.widget);
                rec.drag_lifted = Some(lifted);
            }
        }
    }
    if action.is_none() {
        action = drag_action;
    }
    if let Some(want) = ctx.data(|d| d.get_temp::<Widget>(menu_focus_return_id())) {
        if !state.widgets.contains(&want) {
            ctx.data_mut(|d| d.remove::<Widget>(menu_focus_return_id()));
        }
    }
    #[cfg(test)]
    {
        let mut hook = hook(&ui.ctx()).unwrap_or_else(|| HomeHook {
            shell,
            header: layout.header,
            logo: Rect::NOTHING,
            quick_ai: Rect::NOTHING,
            search: Rect::NOTHING,
            search_icon: Rect::NOTHING,
            usage: Rect::NOTHING,
            edit_toggle: Rect::NOTHING,
            hint: None,
            tiles: vec![],
            dots: vec![],
            move_buttons: vec![],
            ring: None,
            artwork: None,
            play: None,
            playing: None,
            progress: None,
            sparkline: None,
            schedule_blocks: vec![],
            schedule_now: None,
            strip: vec![],
            detail: None,
            detail_panel: None,
            detail_rows: vec![],
            menu: None,
            menu_rect: None,
            menu_items: vec![],
            drag_widget: None,
            drag_ghost: None,
            drag_lifted: None,
            drop_target: None,
        });
        hook.shell = shell;
        hook.header = layout.header;
        hook.tiles = tiles;
        hook.dots = dots;
        hook.hint = rec.hint;
        hook.move_buttons = rec.move_buttons;
        hook.ring = rec.ring;
        hook.artwork = rec.artwork;
        hook.play = rec.play;
        hook.playing = rec.playing;
        hook.progress = rec.progress;
        hook.sparkline = rec.sparkline;
        hook.schedule_blocks = rec.schedule_blocks;
        hook.schedule_now = rec.schedule_now;
        hook.strip = rec.strip;
        hook.detail = state.detail;
        hook.detail_panel = detail_panel;
        hook.detail_rows = rec.detail_rows;
        hook.menu = rec.menu;
        hook.menu_rect = rec.menu_rect;
        hook.menu_items = rec.menu_items;
        hook.drag_widget = rec.drag_widget;
        hook.drag_ghost = rec.drag_ghost;
        hook.drag_lifted = rec.drag_lifted;
        hook.drop_target = rec.drop_target;
        ui.ctx().data_mut(|d| d.insert_temp(Id::new("widget-home-hook"), hook));
    }
    #[cfg(not(test))]
    let _ = (layout.header, tiles, dots, rec, detail_panel);
    action
}

#[derive(Default)]
struct TileRecords {
    hint: Option<Rect>,
    move_buttons: Vec<(Widget, isize, Rect)>,
    ring: Option<(Rect, f32)>,
    artwork: Option<Rect>,
    play: Option<Rect>,
    playing: Option<bool>,
    progress: Option<(Rect, f32)>,
    sparkline: Option<Vec<Pos2>>,
    schedule_blocks: Vec<(f32, f32)>,
    schedule_now: Option<f32>,
    strip: Vec<Rect>,
    detail_rows: Vec<(String, Rect)>,
    menu: Option<Widget>,
    menu_rect: Option<Rect>,
    menu_items: Vec<(String, Rect, bool)>,
    drag_widget: Option<Widget>,
    drag_ghost: Option<Rect>,
    drag_lifted: Option<Rect>,
    drop_target: Option<(Widget, Rect)>,
}

fn draw_hint(ui: &Ui, g: &Glass, shell: Rect, layout: &HomeLayout, state: &HomeState) -> Option<Rect> {
    let bottom = layout.tiles.iter().map(|t| t.rect.max.y).fold(f32::MIN, f32::max);
    if !bottom.is_finite() {
        return None;
    }
    let rect = Rect::from_min_size(Pos2::new(shell.min.x, bottom + HINT_GAP), Vec2::new(shell.width(), HINT_H));
    let text = if state.edit {
        tr("Edit mode · drag a tile or use its move buttons to reorder")
    } else {
        tr("Use … for options and Edit widgets to reorder")
    };
    let color = if state.edit { g.text2 } else { g.text3 };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text.as_ref(), FontId::proportional(10.5), color);
    Some(rect)
}

fn tile_title(widget: Widget, state: &HomeState) -> String {
    match widget {
        Widget::Weather => {
            let w = &state.weather;
            if w.weather.is_some() && !w.city.trim().is_empty() {
                format!("{} · {}", tr("Weather"), w.city.trim())
            } else {
                tr("Weather").into_owned()
            }
        }
        other => tr(widget_label(other)).into_owned(),
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_tile(ui: &mut Ui, g: &Glass, index: usize, slot: &TileSlot, state: &HomeState, rec: &mut TileRecords) -> Option<HomeAction> {
    let rect = slot.rect;
    let mut action = None;
    let ctx = ui.ctx().clone();
    let controls = tile_control_rects(rect, slot.widget, state);

    let tile_resp = ui
        .interact(rect, Id::new(("widget-tile", index, slot.widget)), if state.edit { Sense::click_and_drag() } else { Sense::click() })
        .on_hover_cursor(if state.edit { egui::CursorIcon::Grab } else { egui::CursorIcon::PointingHand });
    let tile_resp =
        if slot.widget == Widget::NowPlaying && !state.media_enabled { tile_resp.on_hover_text(tr("Open Settings")) } else { tile_resp };
    let hot = tile_resp.hovered() || tile_resp.is_pointer_button_down_on();
    draw_tile_surface(ui.painter(), rect, g, hot);
    paint_tile_header_base(ui.painter(), g, rect, slot.widget, index, state);

    if state.edit {
        let count = state.widgets.len();
        let (left_rect, right_rect) = move_button_rects(rect);
        for (delta, r, enabled) in [(-1isize, left_rect, index > 0), (1isize, right_rect, index + 1 < count)] {
            let resp =
                ui.interact(r, Id::new(("widget-move", index, slot.widget, delta)), if enabled { Sense::click() } else { Sense::hover() });
            let resp = resp.on_hover_cursor(if enabled { egui::CursorIcon::PointingHand } else { egui::CursorIcon::Default });
            if enabled {
                rec.move_buttons.push((slot.widget, delta, r));
            }
            let p = ui.painter();
            if resp.hovered() && enabled {
                p.rect_filled(r, 7.0, g.chrome_hover);
            }
            let color = if enabled { g.text2 } else { g.text3.gamma_multiply(0.45) };
            let c = r.center();
            let pts = if delta < 0 {
                vec![Pos2::new(c.x + 3.0, c.y - 4.5), Pos2::new(c.x - 2.0, c.y), Pos2::new(c.x + 3.0, c.y + 4.5)]
            } else {
                vec![Pos2::new(c.x - 3.0, c.y - 4.5), Pos2::new(c.x + 2.0, c.y), Pos2::new(c.x - 3.0, c.y + 4.5)]
            };
            p.add(egui::Shape::line(pts, Stroke::new(1.6, color)));
            if resp.clicked() && enabled && action.is_none() {
                action = Some(HomeAction::MoveWidget(slot.widget, delta));
            }
        }
    }

    if let Some(next) = paint_tile_content(ui, g, index, rect, slot.widget, state, rec, true) {
        if action.is_none() {
            action = Some(next);
        }
    }

    // body click (disabled in edit mode)
    if action.is_none() && tile_resp.clicked() && !state.edit {
        action = body_action(slot.widget, state);
    }

    if state.edit && ctx.data(|d| d.get_temp::<WidgetDragState>(drag_state_id())).is_none() {
        let pressed = ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
        if pressed {
            let press = ctx
                .input(|i| i.pointer.press_origin().or_else(|| i.pointer.latest_pos()))
                .or_else(|| ctx.input(|i| i.pointer.latest_pos()));
            if let Some(pos) = press {
                if rect.contains(pos) && !controls.iter().any(|c| c.contains(pos)) {
                    ctx.data_mut(|d| {
                        d.insert_temp(
                            drag_state_id(),
                            WidgetDragState {
                                widget: slot.widget,
                                from: index,
                                start_pointer: pos,
                                grab_offset: pos - rect.min,
                                pointer: pos,
                                active: false,
                                target: None,
                                preview: false,
                            },
                        );
                    });
                }
            }
        }
    }

    // Management dots sit above the tile's own click area so they never run the tile.
    let dots_rect = tile_dots_rect(rect);
    let dots_resp = ui
        .interact(dots_rect, Id::new(("widget-dots", index, slot.widget)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tr("Widget options"));
    if ctx.data(|d| d.get_temp::<Widget>(menu_focus_return_id())) == Some(slot.widget) && !ctx.input(|i| i.pointer.primary_down()) {
        ctx.data_mut(|d| d.remove::<Widget>(menu_focus_return_id()));
        ctx.data_mut(|d| d.insert_temp(focus_owner_id(), true));
        dots_resp.request_focus();
    }
    let menu_open = ctx.data(|d| d.get_temp::<Widget>(menu_open_id())) == Some(slot.widget);
    {
        let p = ui.painter();
        if dots_resp.hovered() || dots_resp.is_pointer_button_down_on() || menu_open {
            p.rect_filled(dots_rect, 8.0, g.chrome_hover);
        }
        let c = dots_rect.center();
        for dx in [-4.0f32, 0.0, 4.0] {
            p.circle_filled(Pos2::new(c.x + dx, c.y), 1.5, g.text3);
        }
    }
    if dots_resp.clicked() {
        if menu_open {
            ctx.data_mut(|d| {
                d.remove::<Widget>(menu_open_id());
                d.remove_temp::<bool>(menu_focus_pending_id());
            });
        } else {
            ctx.data_mut(|d| {
                d.insert_temp(menu_open_id(), slot.widget);
                d.insert_temp(menu_focus_pending_id(), true);
                d.remove::<Widget>(menu_focus_return_id());
            });
        }
    }
    action
}

fn body_action(widget: Widget, state: &HomeState) -> Option<HomeAction> {
    match widget {
        Widget::RecentCommand => state.recent_id.as_ref().map(|id| HomeAction::RunRecent(id.clone())),
        Widget::NowPlaying => {
            Some(if !state.media_enabled { HomeAction::OpenMediaSettings } else { HomeAction::OpenDetail(Widget::NowPlaying) })
        }
        Widget::Weather => {
            let w = &state.weather;
            Some(if !w.configured && w.weather.is_none() && !w.loading {
                HomeAction::OpenWeatherSettings
            } else {
                HomeAction::OpenDetail(Widget::Weather)
            })
        }
        other => Some(HomeAction::OpenDetail(other)),
    }
}

// ---------------------------------------------------------------- rich tiles

fn relative_time(now: i64, ts: i64) -> String {
    let diff = (now - ts).max(0);
    if diff < 60 {
        tr("just now").into_owned()
    } else if diff < 3600 {
        let n = (diff / 60).max(1).to_string();
        trf("{n} min ago", &[("n", &n)])
    } else if diff < 86_400 {
        let n = (diff / 3600).max(1).to_string();
        trf("{n} h ago", &[("n", &n)])
    } else {
        let n = (diff / 86_400).max(1).to_string();
        trf("{n} d ago", &[("n", &n)])
    }
}

fn paint_kbd(p: &egui::Painter, rect: Rect, label: &str, g: &Glass) {
    p.rect_filled(rect, 5.0, g.kbd);
    p.rect_stroke(rect, 5.0, Stroke::new(1.0, g.tile_border), StrokeKind::Inside);
    p.text(rect.center(), Align2::CENTER_CENTER, label, FontId::proportional(9.5), g.text2);
}

fn paint_badge(p: &egui::Painter, rect: Rect, g: &Glass, kind: BadgeKind) {
    p.rect_filled(rect, 11.0, g.accent_soft);
    p.rect_stroke(rect, 11.0, Stroke::new(1.0, g.accent_line), StrokeKind::Inside);
    let c = rect.center();
    let color = g.accent_text;
    match kind {
        BadgeKind::Clock => paint_clock_glyph(p, c, 8.0, color),
        BadgeKind::Note => paint_note_glyph(p, c, 8.0, color),
        BadgeKind::Chat => paint_chat_glyph(p, c, 8.0, color),
    }
}

#[derive(Clone, Copy)]
enum BadgeKind {
    Clock,
    Note,
    Chat,
}

fn paint_clock_glyph(p: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    p.circle_stroke(c, r, Stroke::new(1.6, color));
    p.line_segment([c, Pos2::new(c.x, c.y - r * 0.55)], Stroke::new(1.6, color));
    p.line_segment([c, Pos2::new(c.x + r * 0.45, c.y + r * 0.25)], Stroke::new(1.6, color));
    p.line_segment([Pos2::new(c.x - r * 0.45, c.y - r - 2.0), Pos2::new(c.x + r * 0.45, c.y - r - 2.0)], Stroke::new(1.6, color));
}

fn paint_note_glyph(p: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    let rect = Rect::from_center_size(c, Vec2::new(r * 1.5, r * 1.9));
    p.rect_stroke(rect, 2.5, Stroke::new(1.5, color), StrokeKind::Inside);
    for dy in [-r * 0.35, 0.0, r * 0.35] {
        p.line_segment([Pos2::new(c.x - r * 0.4, c.y + dy), Pos2::new(c.x + r * 0.4, c.y + dy)], Stroke::new(1.3, color));
    }
}

fn paint_chat_glyph(p: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    let rect = Rect::from_center_size(Pos2::new(c.x, c.y - 1.0), Vec2::new(r * 1.8, r * 1.35));
    p.rect_stroke(rect, 4.0, Stroke::new(1.5, color), StrokeKind::Inside);
    p.add(egui::Shape::line(
        vec![Pos2::new(c.x - r * 0.45, c.y + r * 0.55), Pos2::new(c.x - r * 0.65, c.y + r * 1.0), Pos2::new(c.x - r * 0.1, c.y + r * 0.58)],
        Stroke::new(1.5, color),
    ));
}

fn paint_grip(p: &egui::Painter, c: Pos2, color: Color32) {
    for dy in [-5.0f32, 0.0, 5.0] {
        for dx in [-3.0f32, 3.0] {
            p.circle_filled(Pos2::new(c.x + dx, c.y + dy), 1.15, color);
        }
    }
}

fn paint_tile_icon(p: &egui::Painter, widget: Widget, c: Pos2, color: Color32) {
    let s = Stroke::new(1.3, color);
    match widget {
        Widget::RecentCommand => paint_clock_glyph(p, c, 5.0, color),
        Widget::Activity => {
            p.circle_stroke(c, 5.0, s);
            p.circle_filled(c, 1.8, color);
        }
        Widget::NowPlaying => {
            let tri = vec![Pos2::new(c.x - 3.2, c.y - 4.5), Pos2::new(c.x - 3.2, c.y + 4.5), Pos2::new(c.x + 4.5, c.y)];
            p.add(egui::Shape::convex_polygon(tri, color, Stroke::NONE));
        }
        Widget::Notes => paint_note_glyph(p, c, 4.6, color),
        Widget::RecentChats => paint_chat_glyph(p, c, 4.8, color),
        Widget::Weather => {
            p.circle_stroke(Pos2::new(c.x - 2.0, c.y - 2.0), 2.4, s);
            p.circle_filled(Pos2::new(c.x + 1.6, c.y + 1.4), 3.0, color);
            p.rect_filled(Rect::from_min_max(Pos2::new(c.x - 4.2, c.y + 1.2), Pos2::new(c.x + 4.2, c.y + 4.4)), 1.6, color);
        }
        Widget::MySchedule => {
            let r = Rect::from_center_size(c, Vec2::new(10.0, 9.5));
            p.rect_stroke(r, 2.0, s, StrokeKind::Inside);
            p.line_segment([Pos2::new(r.min.x, r.min.y + 3.2), Pos2::new(r.max.x, r.min.y + 3.2)], s);
            p.line_segment([Pos2::new(c.x - 2.6, r.min.y - 1.5), Pos2::new(c.x - 2.6, r.min.y + 1.5)], s);
            p.line_segment([Pos2::new(c.x + 2.6, r.min.y - 1.5), Pos2::new(c.x + 2.6, r.min.y + 1.5)], s);
        }
        Widget::NextEvent => {
            p.circle_stroke(c, 5.2, s);
            p.add(egui::Shape::line(vec![Pos2::new(c.x, c.y - 2.8), Pos2::new(c.x, c.y), Pos2::new(c.x + 2.4, c.y + 1.4)], s));
            p.add(egui::Shape::line(
                vec![Pos2::new(c.x + 4.0, c.y - 5.0), Pos2::new(c.x + 6.5, c.y - 5.0), Pos2::new(c.x + 6.5, c.y - 2.5)],
                s,
            ));
        }
    }
}

fn draw_recent_tile(ui: &Ui, g: &Glass, rect: Rect, state: &HomeState) {
    let c = content_rect(rect);
    let p = ui.painter();
    let badge = Rect::from_min_size(Pos2::new(c.min.x, c.min.y + 4.0), Vec2::splat(36.0));
    paint_badge(p, badge, g, BadgeKind::Clock);
    let tx = badge.max.x + 10.0;
    let max_w = (c.max.x - tx).max(20.0);
    if let Some(title) = &state.recent_title {
        let font = FontId::proportional(16.5);
        let shown = elide_text(p, title, font.clone(), max_w);
        p.text(Pos2::new(tx, c.min.y + 15.0), Align2::LEFT_CENTER, shown, font, g.text);
        if let Some(last) = state.recent_last_used {
            let when = relative_time(state.now, last);
            let sub = trf("Last run · {when}", &[("when", &when)]);
            let font2 = FontId::proportional(10.5);
            let shown_sub = elide_text(p, &sub, font2.clone(), max_w);
            p.text(Pos2::new(tx, c.min.y + 34.0), Align2::LEFT_CENTER, shown_sub, font2, g.text3);
        }
        let foot_y = c.max.y - 11.0;
        let chip_font = FontId::proportional(10.5);
        let chip_label = tr("Command").into_owned();
        let chip_w = p.layout_no_wrap(chip_label.clone(), chip_font.clone(), g.text2).size().x + 16.0;
        let chip = Rect::from_min_size(Pos2::new(c.min.x, foot_y - 11.0), Vec2::new(chip_w, 22.0));
        p.rect_filled(chip, 7.0, g.chrome);
        p.rect_stroke(chip, 7.0, Stroke::new(1.0, g.tile_border), StrokeKind::Inside);
        p.text(chip.center(), Align2::CENTER_CENTER, chip_label, chip_font.clone(), g.text2);

        let repeat = tr("Repeat").into_owned();
        let rep_w = p.layout_no_wrap(repeat.clone(), chip_font.clone(), g.text3).size().x;
        let key_w = (p.layout_no_wrap("↵".to_string(), FontId::proportional(9.5), g.text2).size().x + 10.0).max(20.0);
        let group_w = key_w + 5.0 + rep_w;
        let key_rect = Rect::from_min_size(Pos2::new(c.max.x - group_w, foot_y - 9.5), Vec2::new(key_w, 19.0));
        paint_kbd(p, key_rect, "↵", g);
        p.text(Pos2::new(key_rect.max.x + 5.0, foot_y), Align2::LEFT_CENTER, repeat, chip_font, g.text3);
    } else {
        let font = FontId::proportional(12.5);
        let shown = elide_text(p, &tr("No recent command"), font.clone(), max_w);
        p.text(Pos2::new(tx, c.min.y + 18.0), Align2::LEFT_CENTER, shown, font, g.text2);
    }
}

fn draw_activity_tile(ui: &Ui, g: &Glass, rect: Rect, state: &HomeState, rec: &mut TileRecords) {
    let c = content_rect(rect);
    let p = ui.painter();
    let radius = 26.0;
    let center = Pos2::new(c.min.x + radius + 4.0, c.center().y);
    let fraction = (state.activity.recorded_days as f32 / ferrocast_core::widgets::ACTIVITY_DAYS as f32).clamp(0.0, 1.0);
    p.circle_filled(center, radius - 2.0, Color32::from_rgba_unmultiplied(240, 83, 95, if g.dark { 18 } else { 16 }));
    p.circle_stroke(center, radius, Stroke::new(5.0, g.track));
    if fraction > 0.0 {
        let steps = 48usize;
        let sweep = fraction * std::f32::consts::TAU;
        let segments = ((steps as f32 * fraction).ceil() as usize).max(2);
        for i in 0..segments {
            let t0 = i as f32 / segments as f32;
            let t1 = (i + 1) as f32 / segments as f32;
            let a0 = -std::f32::consts::FRAC_PI_2 + sweep * t0;
            let a1 = -std::f32::consts::FRAC_PI_2 + sweep * t1;
            let p0 = Pos2::new(center.x + radius * a0.cos(), center.y + radius * a0.sin());
            let p1 = Pos2::new(center.x + radius * a1.cos(), center.y + radius * a1.sin());
            let color = lerp_color(g.accent, g.purple, t0);
            p.line_segment([p0, p1], Stroke::new(5.0, color));
        }
    }
    let ring_rect = Rect::from_center_size(center, Vec2::splat(radius * 2.0));
    rec.ring = Some((ring_rect, fraction));

    let tx = ring_rect.max.x + 12.0;
    let max_w = (c.max.x - tx).max(20.0);
    let label = trf("{n} of 7 days", &[("n", &state.activity.recorded_days.to_string())]);
    let font = FontId::proportional(15.0);
    let shown = elide_text(p, &label, font.clone(), max_w);
    p.text(Pos2::new(tx, c.center().y - 14.0), Align2::LEFT_CENTER, shown, font, g.text);
    let sub = tr("Last 7 days");
    p.text(Pos2::new(tx, c.center().y + 4.0), Align2::LEFT_CENTER, sub.as_ref(), FontId::proportional(10.5), g.text3);
    // seven day dots
    let mut x = tx + 3.0;
    for day in &state.activity.days {
        let color = if day.active { g.accent } else { g.track };
        p.circle_filled(Pos2::new(x, c.center().y + 24.0), if day.active { 3.0 } else { 2.2 }, color);
        x += 11.0;
    }
}

fn artwork_shape(p: &egui::Painter, rect: Rect, tex: &egui::TextureHandle) {
    let size = tex.size_vec2();
    let side = size.x.min(size.y).max(1.0);
    let u0 = (size.x - side) / (2.0 * size.x);
    let v0 = (size.y - side) / (2.0 * size.y);
    let uv = Rect::from_min_max(Pos2::new(u0, v0), Pos2::new(1.0 - u0, 1.0 - v0));
    let shape = RectShape::filled(rect, 12.0, Color32::WHITE).with_texture(tex.id(), uv);
    p.add(shape);
}

#[allow(clippy::too_many_arguments)]
fn draw_now_playing_tile(
    ui: &mut Ui,
    g: &Glass,
    index: usize,
    rect: Rect,
    state: &HomeState,
    rec: &mut TileRecords,
    interactive: bool,
) -> Option<HomeAction> {
    let c = content_rect(rect);
    let disabled = !state.media_enabled;
    let media = state.media.as_ref();
    let art_rect = Rect::from_min_size(Pos2::new(c.min.x, c.min.y + 1.0), Vec2::splat(ART_SIZE));
    let meta_x = art_rect.max.x + 10.0;
    let meta_w = (c.max.x - meta_x).max(20.0);
    let texture = media.and_then(|m| artwork_texture(ui, m));
    let glow_color =
        if g.dark { Color32::from_rgba_unmultiplied(120, 84, 180, 70) } else { Color32::from_rgba_unmultiplied(120, 84, 180, 34) };
    {
        let p = ui.painter();
        // glow + artwork frame
        p.add(RectShape::filled(art_rect.expand(4.0), 16.0, glow_color).with_blur_width(10.0));
        if let Some(tex) = &texture {
            p.rect_filled(art_rect, 12.0, Color32::from_white_alpha(18));
            artwork_shape(p, art_rect, tex);
        } else {
            let top = if disabled { g.chrome } else { lerp_color(g.purple, g.accent, 0.55) };
            let bottom = if disabled { g.chrome } else { Color32::from_rgb(56, 38, 82) };
            p.rect_filled(art_rect, 12.0, top);
            paint_gradient_rect(p, art_rect, 12.0, top, bottom);
            p.text(
                art_rect.center(),
                Align2::CENTER_CENTER,
                "♪",
                FontId::proportional(20.0),
                Color32::from_white_alpha(if disabled { 120 } else { 230 }),
            );
        }
        p.rect_stroke(
            art_rect,
            12.0,
            Stroke::new(1.0, if g.dark { Color32::from_white_alpha(46) } else { Color32::from_white_alpha(200) }),
            StrokeKind::Inside,
        );
        // glossy sweep
        p.line_segment(
            [Pos2::new(art_rect.min.x + 5.0, art_rect.max.y - 8.0), Pos2::new(art_rect.max.x - 6.0, art_rect.min.y + 6.0)],
            Stroke::new(1.0, Color32::from_white_alpha(if disabled { 18 } else { 46 })),
        );
    }
    rec.artwork = Some(art_rect);
    let p = ui.painter();
    if disabled {
        let font = FontId::proportional(12.5);
        let shown = elide_text(p, &tr("Enable in Settings"), font.clone(), meta_w);
        p.text(Pos2::new(meta_x, c.min.y + 22.0), Align2::LEFT_CENTER, shown, font, g.accent_text);
        return None;
    }
    let Some(m) = media else {
        let font = FontId::proportional(13.5);
        let shown = elide_text(p, &tr("Nothing playing"), font.clone(), meta_w);
        p.text(Pos2::new(meta_x, c.min.y + 22.0), Align2::LEFT_CENTER, shown, font, g.text2);
        return None;
    };
    let title = if m.title.trim().is_empty() { tr("Now playing").into_owned() } else { m.title.clone() };
    let title_font = FontId::proportional(14.5);
    let shown_title = elide_text(p, &title, title_font.clone(), meta_w);
    p.text(Pos2::new(meta_x, c.min.y + 11.0), Align2::LEFT_CENTER, shown_title, title_font, g.text);

    let artist_raw = if !m.artist.trim().is_empty() {
        m.artist.trim().to_string()
    } else if !m.album.trim().is_empty() {
        m.album.trim().to_string()
    } else {
        tr("Now playing").into_owned()
    };
    let artist_font = FontId::proportional(10.5);
    let album_extra = (!m.artist.trim().is_empty() && !m.album.trim().is_empty()).then(|| m.album.trim().to_string());
    let shown_artist = if let Some(album) = &album_extra {
        let a = elide_text(p, &artist_raw, artist_font.clone(), meta_w * 0.58);
        let artist_w = p.layout_no_wrap(a.clone(), artist_font.clone(), g.text2).size().x;
        let room = (meta_w - artist_w - 10.0).max(10.0);
        let shown_album = elide_text(p, album, artist_font.clone(), room);
        p.text(Pos2::new(meta_x, c.min.y + 27.0), Align2::LEFT_CENTER, a.clone(), artist_font.clone(), g.text2);
        p.circle_filled(Pos2::new(meta_x + artist_w + 5.0, c.min.y + 27.0), 1.2, g.text3);
        p.text(Pos2::new(meta_x + artist_w + 10.0, c.min.y + 27.0), Align2::LEFT_CENTER, shown_album, artist_font.clone(), g.text3);
        a
    } else {
        let a = elide_text(p, &artist_raw, artist_font.clone(), meta_w);
        p.text(Pos2::new(meta_x, c.min.y + 27.0), Align2::LEFT_CENTER, a.clone(), artist_font.clone(), g.text2);
        a
    };
    let _ = shown_artist;

    let is_playing = m.state == PlayState::Playing;
    rec.playing = Some(is_playing);
    let play_rect = Rect::from_min_size(Pos2::new(meta_x, c.min.y + 40.0), Vec2::splat(PLAY_SIZE));
    let resp = if interactive {
        Some(
            ui.interact(play_rect, Id::new(("widget-play", index)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(tr(if is_playing { "Pause" } else { "Play" })),
        )
    } else {
        None
    };
    let play_hot = resp.as_ref().is_some_and(|r| r.hovered() || r.is_pointer_button_down_on());
    {
        let p = ui.painter();
        let center = play_rect.center();
        let radius = PLAY_SIZE / 2.0;
        let fill = if play_hot { g.accent } else { g.play_fill };
        let icon = if play_hot { Color32::WHITE } else { g.play_icon };
        p.circle_filled(center, radius, fill);
        if is_playing {
            for dx in [-2.4, 0.9] {
                p.rect_filled(Rect::from_min_size(Pos2::new(center.x + dx, center.y - 4.8), Vec2::new(2.6, 9.6)), 0.8, icon);
            }
        } else {
            p.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(center.x - 3.4, center.y - 5.0),
                    Pos2::new(center.x - 3.4, center.y + 5.0),
                    Pos2::new(center.x + 5.2, center.y),
                ],
                icon,
                Stroke::NONE,
            ));
        }
        let state_text = if is_playing { tr("Playing") } else { tr("Paused") };
        let state_room = (c.max.x - (play_rect.max.x + 8.0)).max(20.0);
        let sf = FontId::proportional(10.5);
        let shown_state = elide_text(p, state_text.as_ref(), sf.clone(), state_room);
        p.text(Pos2::new(play_rect.max.x + 8.0, play_rect.center().y), Align2::LEFT_CENTER, shown_state, sf, g.text3);
    }
    rec.play = Some(play_rect);

    // gradient progress bar + times
    let (frac, duration) = if m.duration > 0.0 { ((m.position / m.duration).clamp(0.0, 1.0) as f32, m.duration) } else { (0.0, 0.0) };
    let bar = Rect::from_min_size(Pos2::new(c.min.x, c.min.y + 72.0), Vec2::new(c.width(), 5.0));
    {
        let p = ui.painter();
        p.rect_filled(bar, 3.0, g.track);
        if frac > 0.0 {
            let fill = Rect::from_min_size(bar.min, Vec2::new((bar.width() * frac).max(1.0), bar.height()));
            paint_gradient_rect(p, fill, 3.0, g.purple, g.accent);
        }
        rec.progress = Some((bar, frac));
        if duration > 0.0 {
            let tf = FontId::proportional(9.5);
            p.text(Pos2::new(c.min.x, c.min.y + 90.0), Align2::LEFT_CENTER, clock(m.position), tf.clone(), g.text3);
            p.text(Pos2::new(c.max.x, c.min.y + 90.0), Align2::RIGHT_CENTER, clock(m.duration), tf, g.text3);
        }
    }
    resp.is_some_and(|r| r.clicked()).then_some(HomeAction::PlayPause)
}

fn weather_range(weather: &Weather) -> (f64, f64) {
    let mut high = weather.current.temperature;
    let mut low = weather.current.temperature;
    for hour in &weather.hourly {
        if hour.temperature.is_finite() {
            high = high.max(hour.temperature);
            low = low.min(hour.temperature);
        }
    }
    if !high.is_finite() {
        high = 0.0;
    }
    if !low.is_finite() {
        low = high;
    }
    (high, low)
}

fn paint_weather_glyph(p: &egui::Painter, c: Pos2, size: f32, condition: WeatherCondition, g: &Glass) {
    use WeatherCondition as C;
    let r = size / 2.0;
    let sun = |cx: f32, cy: f32, radius: f32| {
        p.circle_filled(Pos2::new(cx, cy), radius, g.sun);
        for i in 0..8 {
            let a = i as f32 * std::f32::consts::TAU / 8.0;
            let p0 = Pos2::new(cx + (radius + 1.6) * a.cos(), cy + (radius + 1.6) * a.sin());
            let p1 = Pos2::new(cx + (radius + 3.4) * a.cos(), cy + (radius + 3.4) * a.sin());
            p.line_segment([p0, p1], Stroke::new(1.3, g.sun));
        }
    };
    let cloud = |cx: f32, cy: f32, scale: f32| {
        p.circle_filled(Pos2::new(cx - scale * 0.32, cy + scale * 0.02), scale * 0.30, g.cloud);
        p.circle_filled(Pos2::new(cx, cy - scale * 0.10), scale * 0.38, g.cloud);
        p.circle_filled(Pos2::new(cx + scale * 0.32, cy + scale * 0.04), scale * 0.28, g.cloud);
        p.rect_filled(
            Rect::from_min_max(Pos2::new(cx - scale * 0.5, cy + scale * 0.04), Pos2::new(cx + scale * 0.5, cy + scale * 0.32)),
            scale * 0.14,
            g.cloud,
        );
    };
    let rain = |cx: f32, cy: f32, drops: usize| {
        for i in 0..drops {
            let x = cx - r * 0.38 + i as f32 * r * 0.38;
            p.line_segment([Pos2::new(x, cy), Pos2::new(x - 1.4, cy + r * 0.34)], Stroke::new(1.5, g.rain));
        }
    };
    let snow = |cx: f32, cy: f32, dots: usize| {
        for i in 0..dots {
            let x = cx - r * 0.38 + i as f32 * r * 0.38;
            p.circle_filled(Pos2::new(x, cy + r * 0.18), 1.5, g.rain);
        }
    };
    match condition {
        C::Clear => sun(c.x, c.y, r * 0.34),
        C::MainlyClear | C::PartlyCloudy => {
            sun(c.x - r * 0.36, c.y - r * 0.34, r * 0.26);
            cloud(c.x + r * 0.08, c.y + r * 0.16, size * 0.74);
        }
        C::Overcast | C::Unknown => cloud(c.x, c.y, size * 0.84),
        C::Fog => {
            cloud(c.x, c.y - r * 0.12, size * 0.72);
            for i in 0..3 {
                let y = c.y + r * 0.24 + i as f32 * 3.2;
                p.line_segment([Pos2::new(c.x - r * 0.48, y), Pos2::new(c.x + r * 0.48, y)], Stroke::new(1.3, g.text3));
            }
        }
        C::Drizzle => {
            cloud(c.x, c.y - r * 0.16, size * 0.74);
            rain(c.x, c.y + r * 0.26, 2);
        }
        C::Rain | C::RainShowers => {
            cloud(c.x, c.y - r * 0.16, size * 0.76);
            rain(c.x, c.y + r * 0.26, 3);
        }
        C::FreezingRain | C::FreezingDrizzle => {
            cloud(c.x, c.y - r * 0.16, size * 0.74);
            rain(c.x, c.y + r * 0.26, 2);
            snow(c.x, c.y + r * 0.5, 2);
        }
        C::Snow | C::SnowShowers => {
            cloud(c.x, c.y - r * 0.16, size * 0.76);
            snow(c.x, c.y + r * 0.36, 3);
        }
        C::Thunderstorm => {
            cloud(c.x, c.y - r * 0.18, size * 0.76);
            p.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(c.x + 1.5, c.y + r * 0.1),
                    Pos2::new(c.x - 3.0, c.y + r * 0.52),
                    Pos2::new(c.x + 0.5, c.y + r * 0.52),
                    Pos2::new(c.x - 1.5, c.y + r * 0.9),
                    Pos2::new(c.x + 4.5, c.y + r * 0.4),
                    Pos2::new(c.x + 1.0, c.y + r * 0.4),
                ],
                g.sun,
                Stroke::NONE,
            ));
        }
    }
}

fn draw_weather_tile(ui: &Ui, g: &Glass, rect: Rect, state: &HomeState, rec: &mut TileRecords) {
    let c = content_rect(rect);
    let w = &state.weather;
    let p = ui.painter();
    if let Some(weather) = &w.weather {
        let glyph_center = Pos2::new(c.min.x + 18.0, c.min.y + 19.0);
        paint_weather_glyph(p, glyph_center, 36.0, weather.current.condition, g);
        let tx = c.min.x + 44.0;
        let temp = format!("{}°", weather.current.temperature.round() as i32);
        p.text(Pos2::new(tx, c.min.y + 14.0), Align2::LEFT_CENTER, temp, FontId::proportional(26.0), g.text);
        let cond_max = (c.max.x - 52.0 - tx).max(30.0);
        let cond = tr(condition_key(weather.current.condition));
        let cf = FontId::proportional(10.5);
        let shown_cond = elide_text(p, cond.as_ref(), cf.clone(), cond_max);
        p.text(Pos2::new(tx, c.min.y + 34.0), Align2::LEFT_CENTER, shown_cond, cf, g.text2);

        let (high, low) = weather_range(weather);
        let hf = FontId::proportional(9.5);
        let high_label = trf("High {n}°", &[("n", &(high.round() as i32).to_string())]);
        let low_label = trf("Low {n}°", &[("n", &(low.round() as i32).to_string())]);
        p.text(Pos2::new(c.max.x, c.min.y + 10.0), Align2::RIGHT_CENTER, high_label, hf.clone(), g.text3);
        p.text(Pos2::new(c.max.x, c.min.y + 23.0), Align2::RIGHT_CENTER, low_label, hf, g.text3);

        // sparkline from the first five real hourly temperatures
        let points_src: Vec<_> = weather.hourly.iter().take(5).collect();
        if points_src.is_empty() {
            let font = FontId::proportional(11.0);
            let msg = tr("No hourly forecast");
            let shown = elide_text(p, msg.as_ref(), font.clone(), c.width());
            p.text(Pos2::new(c.center().x, c.min.y + 70.0), Align2::CENTER_CENTER, shown, font, g.text3);
            return;
        }
        let graph = Rect::from_min_max(Pos2::new(c.min.x, c.min.y + 46.0), Pos2::new(c.max.x, c.min.y + 92.0));
        let temps: Vec<f64> = points_src.iter().map(|h| h.temperature).collect();
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for t in &temps {
            if t.is_finite() {
                lo = lo.min(*t);
                hi = hi.max(*t);
            }
        }
        if !lo.is_finite() || !hi.is_finite() {
            lo = 0.0;
            hi = 1.0;
        }
        let span = (hi - lo).max(1.0);
        let inset_x = 6.0;
        let top_pad = 7.0;
        let bottom_pad = 8.0;
        let count = points_src.len();
        let points: Vec<Pos2> = temps
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let x = if count <= 1 {
                    graph.center().x
                } else {
                    graph.min.x + inset_x + (graph.width() - 2.0 * inset_x) * (i as f32 / (count - 1) as f32)
                };
                let y = if hi - lo < f32::EPSILON as f64 {
                    graph.center().y
                } else {
                    graph.max.y - bottom_pad - (((*t - lo) / span) as f32) * (graph.height() - top_pad - bottom_pad)
                };
                Pos2::new(x, y)
            })
            .collect();
        if points.len() >= 2 {
            // area gradient under the curve
            let mut mesh = egui::Mesh::default();
            let top_color =
                if g.dark { Color32::from_rgba_unmultiplied(237, 240, 247, 52) } else { Color32::from_rgba_unmultiplied(28, 30, 36, 34) };
            let bottom_color = Color32::TRANSPARENT;
            for pair in points.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let base = mesh.vertices.len() as u32;
                mesh.vertices.push(Vertex { pos: a, uv: Pos2::ZERO, color: top_color });
                mesh.vertices.push(Vertex { pos: b, uv: Pos2::ZERO, color: top_color });
                mesh.vertices.push(Vertex { pos: Pos2::new(b.x, graph.max.y), uv: Pos2::ZERO, color: bottom_color });
                mesh.vertices.push(Vertex { pos: Pos2::new(a.x, graph.max.y), uv: Pos2::ZERO, color: bottom_color });
                mesh.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
            p.add(egui::Shape::mesh(mesh));
            let line_color = if g.dark { Color32::from_rgb(237, 240, 247) } else { Color32::from_rgb(28, 30, 36) };
            p.add(egui::Shape::line(points.clone(), Stroke::new(1.8, line_color)));
            for (i, pt) in points.iter().enumerate() {
                if i == 0 {
                    p.circle_filled(*pt, 3.2, g.accent);
                } else {
                    p.circle_filled(*pt, 2.5, if g.dark { Color32::from_rgb(10, 11, 16) } else { Color32::from_rgb(255, 253, 249) });
                    p.circle_stroke(*pt, 2.5, Stroke::new(1.4, line_color));
                }
            }
        } else {
            for (i, pt) in points.iter().enumerate() {
                p.circle_filled(*pt, if i == 0 { 3.2 } else { 2.5 }, g.accent);
            }
        }
        rec.sparkline = Some(points.clone());
        // city-timezone hour labels under each point
        let lf = FontId::proportional(9.0);
        for (i, hour) in points_src.iter().enumerate() {
            let label = hour_label(weather, hour.time).split(':').next().unwrap_or("").to_string();
            if label.is_empty() {
                continue;
            }
            let pt = points.get(i).copied().unwrap_or(Pos2::new(c.min.x, c.min.y + 102.0));
            p.text(Pos2::new(pt.x, c.min.y + 102.0), Align2::CENTER_CENTER, label, lf.clone(), g.text3);
        }
        return;
    }
    if w.loading {
        paint_weather_glyph(p, Pos2::new(c.min.x + 18.0, c.min.y + 18.0), 32.0, WeatherCondition::PartlyCloudy, g);
        p.text(
            Pos2::new(c.min.x + 44.0, c.min.y + 18.0),
            Align2::LEFT_CENTER,
            tr("Loading…").as_ref(),
            FontId::proportional(14.0),
            g.text2,
        );
    } else if let Some(e) = w.error {
        let font = FontId::proportional(12.5);
        let msg = weather_error_text(e);
        let shown = elide_text(p, &msg, font.clone(), c.width());
        p.text(Pos2::new(c.min.x, c.center().y), Align2::LEFT_CENTER, shown, font, g.accent_text);
    } else if !w.city.trim().is_empty() && !w.configured {
        let font = FontId::proportional(12.5);
        let shown = elide_text(p, &tr("Save the city in Settings"), font.clone(), c.width());
        p.text(Pos2::new(c.min.x, c.center().y), Align2::LEFT_CENTER, shown, font, g.accent_text);
    } else {
        let font = FontId::proportional(12.5);
        let shown = elide_text(p, &tr("Set a city in Settings"), font.clone(), c.width());
        p.text(Pos2::new(c.min.x, c.center().y), Align2::LEFT_CENTER, shown, font, g.accent_text);
    }
}

struct CalendarTileState {
    text: String,
    actionable: bool,
    ready: bool,
}

fn calendar_tile_state(state: &HomeState) -> CalendarTileState {
    let c = &state.calendar;
    if let Some(e) = &c.error {
        return CalendarTileState {
            text: if matches!(e, CalendarError::Unavailable) {
                tr("Calendar not available").into_owned()
            } else {
                tr("Could not read calendars").into_owned()
            },
            actionable: true,
            ready: false,
        };
    }
    if c.status_loading || c.status.is_none() {
        return CalendarTileState { text: tr("Loading…").into_owned(), actionable: false, ready: false };
    }
    match c.status {
        Some(AccessStatus::Authorized) => {
            if c.events_loading && !c.events_loaded {
                return CalendarTileState { text: tr("Loading…").into_owned(), actionable: false, ready: false };
            }
            let upcoming = upcoming_events(&c.events, state.now);
            if upcoming.is_empty() {
                CalendarTileState { text: tr("No upcoming events").into_owned(), actionable: false, ready: false }
            } else {
                CalendarTileState { text: String::new(), actionable: false, ready: true }
            }
        }
        Some(AccessStatus::NotDetermined) => {
            CalendarTileState { text: tr("Connect calendar").into_owned(), actionable: true, ready: false }
        }
        Some(AccessStatus::Denied) => CalendarTileState { text: tr("Calendar access denied").into_owned(), actionable: true, ready: false },
        Some(AccessStatus::Restricted) => {
            CalendarTileState { text: tr("Calendar access restricted").into_owned(), actionable: true, ready: false }
        }
        Some(AccessStatus::Unavailable) => {
            CalendarTileState { text: tr("Calendar not available").into_owned(), actionable: true, ready: false }
        }
        Some(AccessStatus::Error) | None => {
            CalendarTileState { text: tr("Could not read calendars").into_owned(), actionable: true, ready: false }
        }
    }
}

fn draw_calendar_gate_tile(ui: &Ui, g: &Glass, rect: Rect, t: &CalendarTileState) {
    let c = content_rect(rect);
    let p = ui.painter();
    let font = FontId::proportional(13.0);
    let shown = elide_text(p, &t.text, font.clone(), c.width());
    let color = if t.actionable { g.accent_text } else { g.text2 };
    p.text(Pos2::new(c.min.x, c.center().y), Align2::LEFT_CENTER, shown, font, color);
    if t.actionable {
        p.rect_filled(Rect::from_min_size(Pos2::new(c.min.x, c.center().y - 9.0), Vec2::new(3.0, 18.0)), 2.0, g.accent);
    }
}

fn upcoming_events(events: &[CalendarEvent], now: i64) -> Vec<&CalendarEvent> {
    let mut upcoming: Vec<&CalendarEvent> = events.iter().filter(|e| e.end > now).collect();
    upcoming.sort_by(|a, b| {
        a.start.cmp(&b.start).then_with(|| a.end.cmp(&b.end)).then_with(|| a.id.cmp(&b.id)).then_with(|| a.title.cmp(&b.title))
    });
    upcoming
}

fn local_datetime(ts: i64) -> Option<chrono::DateTime<chrono::Local>> {
    chrono::DateTime::<chrono::Utc>::from_timestamp(ts, 0).map(|d| d.with_timezone(&chrono::Local))
}

fn local_date(ts: i64) -> chrono::NaiveDate {
    local_datetime(ts).map(|d| d.date_naive()).unwrap_or_else(|| chrono::Local::now().date_naive())
}

fn local_hhmm(ts: i64) -> String {
    local_datetime(ts).map(|d| d.format("%H:%M").to_string()).unwrap_or_default()
}

fn weekday_abbr(date: chrono::NaiveDate) -> String {
    use chrono::TimeZone;
    let Some(naive) = date.and_hms_opt(12, 0, 0) else { return String::new() };
    chrono::Local.from_local_datetime(&naive).earliest().map(|dt| format_unicode(&dt, "EEE")).unwrap_or_default()
}

fn day_label(date: chrono::NaiveDate, now: i64) -> String {
    let today = local_date(now);
    if date == today {
        tr("Today").into_owned()
    } else if Some(date) == today.succ_opt() {
        tr("Tomorrow").into_owned()
    } else {
        weekday_abbr(date)
    }
}

fn countdown_text(target: i64, now: i64) -> String {
    let diff = target - now;
    if diff <= 0 {
        return tr("Now").into_owned();
    }
    if diff < 3600 {
        let n = ((diff + 59) / 60).max(1).to_string();
        trf("in {n} min", &[("n", &n)])
    } else if diff < 86_400 {
        let n = (diff / 3600).max(1).to_string();
        trf("in {n} h", &[("n", &n)])
    } else {
        let n = (diff / 86_400).max(1).to_string();
        trf("in {n} d", &[("n", &n)])
    }
}

fn event_time_and_countdown(event: &CalendarEvent, now: i64) -> String {
    if event.all_day {
        return tr("All day").into_owned();
    }
    let range = format!("{}–{}", local_hhmm(event.start), local_hhmm(event.end));
    let state_text = if event.start <= now && event.end > now {
        tr("Now").into_owned()
    } else if event.start > now {
        countdown_text(event.start, now)
    } else {
        String::new()
    };
    if state_text.is_empty() {
        range
    } else {
        format!("{range} · {state_text}")
    }
}

fn local_day_bounds(date: chrono::NaiveDate, start_hour: u32, end_hour: u32) -> Option<(i64, i64)> {
    use chrono::TimeZone;
    let start = chrono::Local.from_local_datetime(&date.and_hms_opt(start_hour, 0, 0)?).earliest()?.timestamp();
    let end = chrono::Local.from_local_datetime(&date.and_hms_opt(end_hour, 0, 0)?).earliest()?.timestamp();
    (end > start).then_some((start, end))
}

fn draw_day_tag(p: &egui::Painter, right: f32, y: f32, label: &str, g: &Glass) -> Rect {
    let font = FontId::proportional(9.0);
    let w = p.layout_no_wrap(label.to_string(), font.clone(), g.text2).size().x + 14.0;
    let rect = Rect::from_min_size(Pos2::new(right - w, y), Vec2::new(w, 16.0));
    p.rect_filled(rect, 6.0, g.chrome);
    p.rect_stroke(rect, 6.0, Stroke::new(1.0, g.tile_border), StrokeKind::Inside);
    p.text(rect.center(), Align2::CENTER_CENTER, label, font, g.text2);
    rect
}

fn draw_week_strip(p: &egui::Painter, c: Rect, today: chrono::NaiveDate, g: &Glass, rec: &mut TileRecords) {
    let gap = 4.0;
    let n = 5usize;
    let cell_w = ((c.width() - gap * (n as f32 - 1.0)) / n as f32).max(10.0);
    let y = c.min.y + 38.0;
    for i in 0..n {
        let date = today + chrono::Duration::days(i as i64);
        let rect = Rect::from_min_size(Pos2::new(c.min.x + i as f32 * (cell_w + gap), y), Vec2::new(cell_w, 22.0));
        rec.strip.push(rect);
        let is_today = i == 0;
        if is_today {
            p.rect_filled(rect, 6.0, g.chrome);
            p.rect_stroke(rect, 6.0, Stroke::new(1.0, g.tile_border), StrokeKind::Inside);
        }
        let wd = weekday_abbr(date);
        let day = date.format("%-d").to_string();
        let wdf = FontId::proportional(9.0);
        let df = FontId::proportional(10.0);
        let wd_w = p.layout_no_wrap(wd.clone(), wdf.clone(), g.text3).size().x;
        let day_w = p.layout_no_wrap(day.clone(), df.clone(), g.text3).size().x;
        let total = wd_w + 4.0 + day_w;
        let x = rect.center().x - total / 2.0;
        p.text(Pos2::new(x, rect.center().y), Align2::LEFT_CENTER, wd, wdf, if is_today { g.accent } else { g.text3 });
        p.text(Pos2::new(x + wd_w + 4.0, rect.center().y), Align2::LEFT_CENTER, day, df, if is_today { g.text } else { g.text3 });
    }
}

fn draw_schedule_tile(ui: &Ui, g: &Glass, rect: Rect, state: &HomeState, rec: &mut TileRecords) {
    let c = content_rect(rect);
    let t = calendar_tile_state(state);
    if !t.ready {
        draw_calendar_gate_tile(ui, g, rect, &t);
        return;
    }
    let upcoming = upcoming_events(&state.calendar.events, state.now);
    let Some(next) = upcoming.first().copied() else {
        return;
    };
    let p = ui.painter();
    let next_date = local_date(next.start);
    let tag = day_label(next_date, state.now);
    let tag_rect = draw_day_tag(p, c.max.x, c.min.y, &tag, g);
    // accent mark
    p.rect_filled(Rect::from_min_size(Pos2::new(c.min.x, c.min.y + 2.0), Vec2::new(3.0, 32.0)), 2.0, g.accent);
    let tx = c.min.x + 10.0;
    let title_max = (tag_rect.min.x - 8.0 - tx).max(20.0);
    let tf = FontId::proportional(14.5);
    let shown_title = elide_text(p, &next.title, tf.clone(), title_max);
    p.text(Pos2::new(tx, c.min.y + 8.0), Align2::LEFT_CENTER, shown_title, tf, g.text);
    let time_line = event_time_and_countdown(next, state.now);
    let time_font = FontId::proportional(10.5);
    let shown_time = elide_text(p, &time_line, time_font.clone(), (c.max.x - tx).max(20.0));
    p.text(Pos2::new(tx, c.min.y + 24.0), Align2::LEFT_CENTER, shown_time, time_font, g.text2);

    let today = local_date(state.now);
    draw_week_strip(p, c, today, g, rec);

    // day timeline clamped to the working window
    let track = Rect::from_min_size(Pos2::new(c.min.x, c.min.y + 66.0), Vec2::new(c.width(), 8.0));
    p.rect_filled(track, 4.0, g.track);
    if let Some((win_start, win_end)) = local_day_bounds(today, WORK_START_HOUR, WORK_END_HOUR) {
        let span = (win_end - win_start) as f32;
        for event in &state.calendar.events {
            if event.all_day {
                continue;
            }
            let s = event.start.max(win_start);
            let e = event.end.min(win_end);
            if e <= s {
                continue;
            }
            let f0 = ((s - win_start) as f32 / span).clamp(0.0, 1.0);
            let f1 = ((e - win_start) as f32 / span).clamp(0.0, 1.0);
            let block = Rect::from_min_size(
                Pos2::new(track.min.x + f0 * track.width(), track.min.y),
                Vec2::new(((f1 - f0) * track.width()).max(2.0), track.height()),
            );
            p.rect_filled(block, 4.0, g.accent.gamma_multiply(0.9));
            rec.schedule_blocks.push((f0, f1));
        }
        if state.now >= win_start && state.now <= win_end {
            let fnow = ((state.now - win_start) as f32 / span).clamp(0.0, 1.0);
            let x = track.min.x + fnow * track.width();
            p.line_segment([Pos2::new(x, track.min.y - 2.0), Pos2::new(x, track.max.y + 2.0)], Stroke::new(1.5, g.text));
            rec.schedule_now = Some(fnow);
        }
    }
    let tick_font = FontId::proportional(9.0);
    let ticks = [WORK_START_HOUR, 12, 15, WORK_END_HOUR];
    for (i, hour) in ticks.iter().enumerate() {
        let frac = i as f32 / (ticks.len() - 1) as f32;
        let x = track.min.x + frac * track.width();
        let label = hour.to_string();
        let (anchor, px) = if i == 0 {
            (Align2::LEFT_CENTER, x)
        } else if i == ticks.len() - 1 {
            (Align2::RIGHT_CENTER, x)
        } else {
            (Align2::CENTER_CENTER, x)
        };
        p.text(Pos2::new(px, c.min.y + 85.0), anchor, label, tick_font.clone(), g.text3);
    }
    if let Some(after) = upcoming.get(1) {
        let time = if after.all_day { tr("All day").into_owned() } else { local_hhmm(after.start) };
        let line = trf("Next · {time} {title}", &[("time", &time), ("title", &after.title)]);
        let af = FontId::proportional(10.0);
        let shown = elide_text(p, &line, af.clone(), c.width());
        p.text(Pos2::new(c.min.x, c.min.y + 102.0), Align2::LEFT_CENTER, shown, af, g.text3);
    }
}

fn draw_next_event_tile(ui: &Ui, g: &Glass, rect: Rect, state: &HomeState, rec: &mut TileRecords) {
    let c = content_rect(rect);
    let t = calendar_tile_state(state);
    if !t.ready {
        draw_calendar_gate_tile(ui, g, rect, &t);
        return;
    }
    let upcoming = upcoming_events(&state.calendar.events, state.now);
    let Some(next) = upcoming.first().copied() else {
        return;
    };
    let p = ui.painter();
    let panel = Rect::from_min_size(c.min, Vec2::new(c.width(), 74.0));
    p.rect_filled(panel, 12.0, g.chrome);
    paint_gradient_rect(p, panel, 12.0, g.accent_soft, Color32::TRANSPARENT);
    p.rect_stroke(panel, 12.0, Stroke::new(1.0, g.accent_line.gamma_multiply(0.55)), StrokeKind::Inside);
    let next_date = local_date(next.start);
    let tag = day_label(next_date, state.now);
    let tag_rect = draw_day_tag(p, panel.max.x - 8.0, panel.min.y + 8.0, &tag, g);
    p.rect_filled(Rect::from_min_size(Pos2::new(panel.min.x + 10.0, panel.min.y + 10.0), Vec2::new(3.0, 40.0)), 2.0, g.accent);
    let tx = panel.min.x + 20.0;
    let title_max = (tag_rect.min.x - 8.0 - tx).max(20.0);
    let tf = FontId::proportional(15.0);
    let shown_title = elide_text(p, &next.title, tf.clone(), title_max);
    p.text(Pos2::new(tx, panel.min.y + 18.0), Align2::LEFT_CENTER, shown_title, tf, g.text);
    let time_line = event_time_and_countdown(next, state.now);
    let time_font = FontId::proportional(11.0);
    let shown_time = elide_text(p, &time_line, time_font.clone(), (panel.max.x - 10.0 - tx).max(20.0));
    p.text(Pos2::new(tx, panel.min.y + 38.0), Align2::LEFT_CENTER, shown_time, time_font, g.text2);
    if let Some(location) = next.location.as_deref().map(str::trim).filter(|l| !l.is_empty()) {
        let lf = FontId::proportional(10.0);
        let shown_loc = elide_text(p, location, lf.clone(), (panel.max.x - 10.0 - tx).max(20.0));
        p.text(Pos2::new(tx, panel.min.y + 55.0), Align2::LEFT_CENTER, shown_loc, lf, g.text3);
    }
    if upcoming.len() > 1 {
        let count_line = trf("{n} upcoming events", &[("n", &upcoming.len().to_string())]);
        let cf = FontId::proportional(10.0);
        let shown = elide_text(p, &count_line, cf.clone(), c.width());
        p.text(Pos2::new(c.min.x + 2.0, panel.max.y + 19.0), Align2::LEFT_CENTER, shown, cf, g.text3);
    }
    let _ = rec;
}

fn draw_notes_tile(ui: &Ui, g: &Glass, rect: Rect, state: &HomeState) {
    let c = content_rect(rect);
    let p = ui.painter();
    let mut entries: Vec<(&NoteSummary, bool)> = Vec::new();
    for n in &state.notes.pinned {
        if entries.len() < 3 {
            entries.push((n, true));
        }
    }
    for n in &state.notes.recent {
        if entries.len() < 3 {
            entries.push((n, false));
        }
    }
    let badge = Rect::from_min_size(Pos2::new(c.min.x, c.min.y + 2.0), Vec2::splat(32.0));
    paint_badge(p, badge, g, BadgeKind::Note);
    if entries.is_empty() {
        let font = FontId::proportional(13.0);
        let shown = elide_text(p, &tr("No notes yet"), font.clone(), (c.max.x - badge.max.x - 10.0).max(20.0));
        p.text(Pos2::new(badge.max.x + 10.0, c.min.y + 18.0), Align2::LEFT_CENTER, shown, font, g.text2);
        return;
    }
    let (first, pinned) = entries[0];
    let tx = badge.max.x + 10.0;
    let max_w = (c.max.x - tx).max(20.0);
    let tf = FontId::proportional(14.5);
    let shown = elide_text(p, &first.title, tf.clone(), max_w);
    p.text(Pos2::new(tx, c.min.y + 10.0), Align2::LEFT_CENTER, shown, tf, g.text);
    let label = if pinned { tr("Pinned") } else { tr("Recent") };
    p.text(Pos2::new(tx, c.min.y + 26.0), Align2::LEFT_CENTER, label.as_ref(), FontId::proportional(10.0), g.text3);
    let mut y = c.min.y + 50.0;
    for (note, _) in entries.iter().skip(1) {
        p.circle_filled(Pos2::new(c.min.x + 3.0, y), 1.5, g.text3);
        let f = FontId::proportional(11.5);
        let shown = elide_text(p, &note.title, f.clone(), (c.width() - 12.0).max(20.0));
        p.text(Pos2::new(c.min.x + 12.0, y), Align2::LEFT_CENTER, shown, f, g.text2);
        y += 22.0;
    }
}

fn draw_recent_chats_tile(ui: &Ui, g: &Glass, rect: Rect, state: &HomeState) {
    let c = content_rect(rect);
    let p = ui.painter();
    let badge = Rect::from_min_size(Pos2::new(c.min.x, c.min.y + 2.0), Vec2::splat(32.0));
    paint_badge(p, badge, g, BadgeKind::Chat);
    let Some(first) = state.chats.first() else {
        let font = FontId::proportional(13.0);
        let shown = elide_text(p, &tr("No recent chats"), font.clone(), (c.max.x - badge.max.x - 10.0).max(20.0));
        p.text(Pos2::new(badge.max.x + 10.0, c.min.y + 18.0), Align2::LEFT_CENTER, shown, font, g.text2);
        return;
    };
    let tx = badge.max.x + 10.0;
    let max_w = (c.max.x - tx).max(20.0);
    let tf = FontId::proportional(14.5);
    let shown = elide_text(p, &first.title, tf.clone(), max_w);
    p.text(Pos2::new(tx, c.min.y + 10.0), Align2::LEFT_CENTER, shown, tf, g.text);
    let when = relative_time(state.now, first.updated);
    let sub = trf("Last answer · {when}", &[("when", &when)]);
    let sf = FontId::proportional(10.0);
    let shown_sub = elide_text(p, &sub, sf.clone(), max_w);
    p.text(Pos2::new(tx, c.min.y + 26.0), Align2::LEFT_CENTER, shown_sub, sf, g.text3);
    let mut y = c.min.y + 50.0;
    for chat in state.chats.iter().skip(1).take(2) {
        let rel = relative_time(state.now, chat.updated);
        let rf = FontId::proportional(9.5);
        let rel_w = p.layout_no_wrap(rel.clone(), rf.clone(), g.text3).size().x;
        p.circle_filled(Pos2::new(c.min.x + 3.0, y), 1.5, g.text3);
        let f = FontId::proportional(11.5);
        let shown = elide_text(p, &chat.title, f.clone(), (c.width() - 12.0 - rel_w - 8.0).max(20.0));
        p.text(Pos2::new(c.min.x + 12.0, y), Align2::LEFT_CENTER, shown, f, g.text2);
        p.text(Pos2::new(c.max.x, y), Align2::RIGHT_CENTER, rel, rf, g.text3);
        y += 22.0;
    }
}

// ---------------------------------------------------------------- detail sheets

#[allow(clippy::too_many_arguments)]
fn draw_detail(
    ui: &mut Ui,
    pal: &Palette,
    dark: bool,
    shell: Rect,
    state: &HomeState,
    detail: Widget,
    rows: &mut Vec<(String, Rect)>,
    panel_hook: &mut Option<Rect>,
) -> Option<HomeAction> {
    let g = glass(pal, dark);
    let panel = Rect::from_min_max(
        Pos2::new(shell.min.x + INSET, shell.min.y + HEADER_H + 4.0),
        Pos2::new(shell.max.x - INSET, shell.max.y - BOTTOM_INSET),
    );
    {
        let p = ui.painter();
        p.rect_filled(panel, 18.0, g.panel);
        paint_gradient_rect(
            p,
            panel,
            18.0,
            if g.dark { Color32::from_white_alpha(16) } else { Color32::from_white_alpha(120) },
            Color32::TRANSPARENT,
        );
        p.rect_stroke(panel, 18.0, Stroke::new(1.0, g.panel_border), StrokeKind::Inside);
        p.rect_stroke(
            panel.shrink(1.4),
            16.6,
            Stroke::new(1.0, if g.dark { Color32::from_white_alpha(10) } else { Color32::from_white_alpha(120) }),
            StrokeKind::Inside,
        );
    }
    *panel_hook = Some(panel);
    let content = panel.shrink2(Vec2::new(14.0, 12.0));
    let mut action = None;
    ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
        let width = content.width();
        ui.set_width(width);
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
        // Back / close control and the panel title
        ui.horizontal(|ui| {
            if detail_button(ui, pal, dark, &tr("Back"), "back", rows, false) {
                action = Some(HomeAction::CloseDetail);
            }
            ui.add_space(2.0);
            ui.label(egui::RichText::new(tr(widget_label(detail))).size(17.0).strong().color(g.text));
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
    let today = local_date(state.now);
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
    let g = glass(pal, dark);
    let font = FontId::proportional(12.5);
    let text_w = ui.painter().layout_no_wrap(label.to_string(), font.clone(), g.text).size().x;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(text_w + 26.0, 30.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let hot = resp.hovered() || resp.is_pointer_button_down_on();
    if accent {
        let fill = if hot { g.accent.gamma_multiply(1.12) } else { g.accent };
        p.rect_filled(r, 9.0, fill);
        p.rect_stroke(r, 9.0, Stroke::new(1.0, Color32::from_white_alpha(36)), StrokeKind::Inside);
        p.text(r.center(), Align2::CENTER_CENTER, label, font, g.accent_ink);
    } else {
        p.rect_filled(r, 9.0, if hot { g.chrome_hover } else { g.chrome });
        p.rect_stroke(r, 9.0, Stroke::new(1.0, if hot { g.tile_border_hot } else { g.tile_border }), StrokeKind::Inside);
        p.text(r.center(), Align2::CENTER_CENTER, label, font, g.text);
    }
    rows.push((key.to_string(), r));
    resp.clicked()
}

fn detail_list_row(ui: &mut Ui, pal: &Palette, dark: bool, title: &str, sub: &str, key: &str, rows: &mut Vec<(String, Rect)>) -> bool {
    let g = glass(pal, dark);
    let h = if sub.is_empty() { 34.0 } else { 46.0 };
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let hot = resp.hovered() || resp.is_pointer_button_down_on();
    p.rect_filled(r, 11.0, if hot { g.row_hover } else { g.row });
    p.rect_stroke(r, 11.0, Stroke::new(1.0, if hot { g.tile_border_hot } else { g.tile_border }), StrokeKind::Inside);
    let tx = r.min.x + 12.0;
    let max_w = (r.max.x - 12.0 - tx).max(20.0);
    if sub.is_empty() {
        p.text(
            Pos2::new(tx, r.center().y),
            Align2::LEFT_CENTER,
            elide_text(p, title, FontId::proportional(13.0), max_w),
            FontId::proportional(13.0),
            g.text,
        );
    } else {
        p.text(
            Pos2::new(tx, r.center().y - 9.0),
            Align2::LEFT_CENTER,
            elide_text(p, title, FontId::proportional(13.0), max_w),
            FontId::proportional(13.0),
            g.text,
        );
        p.text(
            Pos2::new(tx, r.center().y + 9.0),
            Align2::LEFT_CENTER,
            elide_text(p, sub, FontId::proportional(11.5), max_w),
            FontId::proportional(11.5),
            g.text2,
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

fn event_time_text(event: &CalendarEvent, now: i64) -> String {
    if event.all_day {
        return tr("All day").into_owned();
    }
    let range = format!("{}–{}", local_hhmm(event.start), local_hhmm(event.end));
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

pub fn record_chrome(ctx: &Context, chrome: ChromeRects) {
    #[cfg(test)]
    ctx.data_mut(|d| {
        d.insert_temp(
            Id::new("widget-home-hook"),
            HomeHook {
                shell: chrome.shell,
                header: chrome.header,
                logo: chrome.logo,
                quick_ai: chrome.quick_ai,
                search: chrome.search,
                search_icon: chrome.search_icon,
                usage: chrome.usage,
                edit_toggle: chrome.edit_toggle,
                hint: None,
                tiles: vec![],
                dots: vec![],
                move_buttons: vec![],
                ring: None,
                artwork: None,
                play: None,
                playing: None,
                progress: None,
                sparkline: None,
                schedule_blocks: vec![],
                schedule_now: None,
                strip: vec![],
                detail: None,
                detail_panel: None,
                detail_rows: vec![],
                menu: None,
                menu_rect: None,
                menu_items: vec![],
                drag_widget: None,
                drag_ghost: None,
                drag_lifted: None,
                drop_target: None,
            },
        )
    });
    #[cfg(not(test))]
    let _ = (ctx, chrome);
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
    pub search: Rect,
    pub search_icon: Rect,
    pub usage: Rect,
    pub edit_toggle: Rect,
    pub hint: Option<Rect>,
    pub tiles: Vec<(Widget, Rect)>,
    pub dots: Vec<(Widget, Rect)>,
    pub move_buttons: Vec<(Widget, isize, Rect)>,
    pub ring: Option<(Rect, f32)>,
    pub artwork: Option<Rect>,
    pub play: Option<Rect>,
    pub playing: Option<bool>,
    pub progress: Option<(Rect, f32)>,
    pub sparkline: Option<Vec<Pos2>>,
    pub schedule_blocks: Vec<(f32, f32)>,
    pub schedule_now: Option<f32>,
    pub strip: Vec<Rect>,
    pub detail: Option<Widget>,
    pub detail_panel: Option<Rect>,
    pub detail_rows: Vec<(String, Rect)>,
    pub menu: Option<Widget>,
    pub menu_rect: Option<Rect>,
    /// Menu rows as `(action key, row rect, enabled)` in visual order.
    pub menu_items: Vec<(String, Rect, bool)>,
    pub drag_widget: Option<Widget>,
    /// Original slot rect showing the dashed placeholder.
    pub drag_ghost: Option<Rect>,
    /// Lifted clone tile rect following the pointer.
    pub drag_lifted: Option<Rect>,
    pub drop_target: Option<(Widget, Rect)>,
}

#[cfg(test)]
pub fn hook(ctx: &Context) -> Option<HomeHook> {
    ctx.data(|d| d.get_temp(Id::new("widget-home-hook")))
}
