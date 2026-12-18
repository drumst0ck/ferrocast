//! Compact launcher home: Obsidian Glass shell geometry, rich local widget tiles and detail sheets.
//!
//! The persisted selection and order and every piece of data come from
//! `ferrocast_core::widgets`; media playback goes through the existing notch player command
//! effect. Nothing here polls, spawns threads or runs a command on its own.

use crate::ext_widgets::{WidgetState, WidgetStatus};
use crate::github_ctl::GitHubSourceKind;
use crate::secrets::GitHubTokenSource;
use crate::ui::Palette;
use egui::epaint::{RectShape, Vertex};
use egui::{Align2, Color32, Context, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2};
use ferrocast_core::calendar::{AccessStatus, CalendarError, CalendarEvent};
use ferrocast_core::github::{GitHubError, NotificationThread, Repository, SearchPage};
use ferrocast_core::i18n::{tr, trf};
use ferrocast_core::nowplaying::{Media, PlayState};
use ferrocast_core::placeholders::format_unicode;
use ferrocast_core::weather::{Weather, WeatherCondition, WeatherError};
use ferrocast_core::widgets::{
    effective_widget_width, is_valid_widget_width, Activity, ChatSummary, CryptoQuote, MarketsConfig, MarketsError, MarketsSnapshot,
    NoteSummary, NotesSummary, StockQuote, TemperatureUnit, WeatherConfig, Widget, WidgetRef, WIDGET_WIDTHS,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

pub const SHELL_RADIUS: f32 = 24.0;
pub const TOP_PAD: f32 = 14.0;
pub const SEARCH_H: f32 = 44.0;
pub const HEADER_H: f32 = TOP_PAD * 2.0 + SEARCH_H;
pub const TILE_H: f32 = 160.0;
pub const GAP: f32 = 12.0;
pub const INSET: f32 = 18.0;
pub const BOTTOM_INSET: f32 = 13.0;
pub const TILE_RADIUS: f32 = 16.0;
pub const HINT_GAP: f32 = 9.0;
pub const HINT_H: f32 = 16.0;
const DOTS_SIZE: f32 = 26.0;
/// Width of the vertical edge strips that start a card resize (clamped to half narrow cards).
pub const RESIZE_HANDLE_W: f32 = 8.0;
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

/// Single search row and the brand mark inside it in the compact header.
#[derive(Clone, Copy, Debug)]
pub struct HeaderLayout {
    pub mark: Rect,
    pub search: Rect,
}

/// Header geometry inside `shell`: one search bar row with the brand mark on its left.
pub fn header_layout(shell: Rect) -> HeaderLayout {
    header_layout_with(shell, SEARCH_H)
}

/// Header geometry with a taller search bar (for a large launcher font), keeping `TOP_PAD` and the
/// brand mark vertically centred in the bar.
pub fn header_layout_with(shell: Rect, search_height: f32) -> HeaderLayout {
    let search = Rect::from_min_size(
        Pos2::new(shell.min.x + INSET, shell.min.y + TOP_PAD),
        Vec2::new((shell.width() - 2.0 * INSET).max(0.0), search_height),
    );
    let mark = Rect::from_center_size(Pos2::new(search.min.x + 12.0 + 13.0, search.center().y), Vec2::splat(26.0));
    HeaderLayout { mark, search }
}

#[derive(Clone, Debug)]
pub struct TileSlot {
    pub widget: WidgetRef,
    pub rect: Rect,
    pub dots: Rect,
    /// Left outer edge strip that starts a horizontal resize.
    pub left_handle: Rect,
    /// Right outer edge strip that starts a horizontal resize.
    pub right_handle: Rect,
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
    pub markets: MarketsRuntime,
    /// Unsaved text in the Settings → Weather city field (`None`: show the persisted city).
    pub city_draft: Option<String>,
    /// Unsaved text in the Settings → Markets stock symbols field.
    pub markets_stocks_draft: Option<String>,
    /// Unsaved text in the Settings → Markets crypto assets field.
    pub markets_crypto_draft: Option<String>,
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
pub struct MarketsRuntime {
    pub config_seen: Option<MarketsConfig>,
    pub request: u64,
    pub last_attempt: Option<Instant>,
    pub snapshot: Option<MarketsSnapshot>,
    pub error: Option<MarketsError>,
    /// True while a fetch for `request` is in flight; ignored by the public `loading()` state.
    pub(crate) in_flight: bool,
    /// Set by an explicit retry so the next tick refetches immediately.
    pub(crate) trigger: bool,
    /// Injectable background fetch hook; None uses the real services thread.
    pub(crate) markets_fetch: Option<fn(&crate::services::Bus, u64, MarketsConfig, i64)>,
}

impl MarketsRuntime {
    /// Loading while no snapshot or error exists and a fetch attempt has started.
    pub fn loading(&self) -> bool {
        self.snapshot.is_none() && self.error.is_none() && self.last_attempt.is_some()
    }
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
pub struct MarketsCard {
    pub loading: bool,
    pub snapshot: Option<MarketsSnapshot>,
    pub error: Option<MarketsError>,
}

/// One GitHub widget card fed by the async GitHub runtime. Signed out means no token source and no
/// data nor error yet, or an Unauthorized response: both show the actionable Settings setup state.
#[derive(Clone, Debug)]
pub struct GitHubCard<T> {
    pub data: Option<T>,
    pub error: Option<GitHubError>,
    pub loading: bool,
    pub token_source: GitHubTokenSource,
}

impl<T> Default for GitHubCard<T> {
    fn default() -> Self {
        Self { data: None, error: None, loading: false, token_source: GitHubTokenSource::None }
    }
}

impl<T> GitHubCard<T> {
    pub fn signed_out(&self) -> bool {
        matches!(self.error, Some(GitHubError::Unauthorized))
            || (self.token_source == GitHubTokenSource::None && self.data.is_none() && self.error.is_none() && !self.loading)
    }
}

/// Async state of the GitHub source backing a native GitHub widget, if `widget` is one.
pub fn github_source_kind(widget: Widget) -> Option<GitHubSourceKind> {
    match widget {
        Widget::GitHubPullRequests => Some(GitHubSourceKind::PullRequests),
        Widget::GitHubNotifications => Some(GitHubSourceKind::Notifications),
        Widget::GitHubRepositories => Some(GitHubSourceKind::Repositories),
        _ => None,
    }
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
    pub widgets: Vec<WidgetRef>,
    pub widget_widths: HashMap<String, u8>,
    /// Managed extension widget states keyed by [`WidgetRef::key`].
    pub ext_widgets: HashMap<String, WidgetState>,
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
    pub markets: MarketsCard,
    pub github_pull_requests: GitHubCard<SearchPage>,
    pub github_notifications: GitHubCard<Vec<NotificationThread>>,
    pub github_repositories: GitHubCard<Vec<Repository>>,
    pub detail: Option<Widget>,
    pub edit: bool,
    pub now: i64,
    pub dark: bool,
}

/// Which outer card edge is being dragged for a resize.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeEdge {
    Left,
    Right,
}

impl ResizeEdge {
    pub const fn key(self) -> &'static str {
        match self {
            ResizeEdge::Left => "left",
            ResizeEdge::Right => "right",
        }
    }
}

/// Live state of a pointer drag on a widget card's left or right resize handle. Persisted widths
/// only change when the gesture is released on a different snapped width; while dragging the
/// layout uses `preview_width` as a temporary override.
#[derive(Clone, Debug)]
pub struct WidgetResizeState {
    pub widget: WidgetRef,
    /// `WidgetRef::key()` of `widget`, used for the `settings.launcher_widget_widths` override.
    pub key: String,
    pub edge: ResizeEdge,
    /// Effective 12-unit width when the drag started.
    pub start_width: u8,
    pub start_pointer_x: f32,
    /// Pixels per 12-unit grid unit for the card's row (from the layout geometry).
    pub unit_width: f32,
    /// Current snapped width previewed in the layout without persisting it.
    pub preview_width: u8,
}

impl WidgetResizeState {
    /// Snapped width preview for a pointer at `pointer_x`. Right-edge drags grow to the right and
    /// left-edge drags grow to the left; a zero-width layout keeps the starting width.
    pub fn preview_width_at(&self, pointer_x: f32) -> u8 {
        if !self.unit_width.is_finite() || self.unit_width <= 0.0 {
            return self.start_width;
        }
        let delta = match self.edge {
            ResizeEdge::Right => (pointer_x - self.start_pointer_x) / self.unit_width,
            ResizeEdge::Left => (self.start_pointer_x - pointer_x) / self.unit_width,
        };
        snap_widget_width(self.start_width as f32 + delta)
    }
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
    OpenMarketsSettings,
    RetryMarkets,
    ConnectCalendar,
    RetryCalendar,
    OpenCalendarSettings,
    OpenMeetingUrl(String),
    OpenNote(String),
    OpenChat(String),
    OpenNotes,
    MoveWidget(WidgetRef, isize),
    /// Absolute reorder from one visible slot to another (pointer drag).
    MoveWidgetTo(usize, usize),
    RemoveWidget(WidgetRef),
    /// Persist a snapped width override for a widget card (native or extension).
    ResizeWidget(WidgetRef, u8),
    /// Retry or refresh one GitHub data source.
    RetryGitHub(GitHubSourceKind),
    /// Open Settings → Integrations on the GitHub token section.
    OpenGitHubSettings,
    /// Open a GitHub item URL in the default browser.
    OpenGitHubUrl(String),
    /// Copy a GitHub item URL to the clipboard.
    CopyGitHubUrl(String),
    /// Dispatch an extension card/item action by its Raycast action `_id`.
    ExtAction {
        key: String,
        action_id: String,
    },
    /// Retry loading an extension widget.
    ExtRetry(String),
    /// Open the extension preferences form (widget/extension preferences).
    ExtConfigure {
        extension: String,
        widget: String,
    },
    /// Show the localized error/details for an extension widget.
    ExtShowError(String),
}

#[derive(Clone, Debug)]
struct WidgetDragState {
    widget: WidgetRef,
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
fn resize_state_id() -> Id {
    Id::new("widget-resize-state")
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

fn take_widget_temp(ctx: &Context, id: Id) -> Option<WidgetRef> {
    let value = ctx.data(|d| d.get_temp::<WidgetRef>(id));
    if value.is_some() {
        ctx.data_mut(|d| d.remove::<WidgetRef>(id));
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

fn take_resize_temp(ctx: &Context) -> Option<WidgetResizeState> {
    let value = ctx.data(|d| d.get_temp::<WidgetResizeState>(resize_state_id()));
    if value.is_some() {
        ctx.data_mut(|d| d.remove::<WidgetResizeState>(resize_state_id()));
    }
    value
}

/// Remove transient widget-home interaction state (open menu, pending focus, active drag).
/// Called whenever the launcher leaves the compact home, hides, changes query or changes widgets.
pub fn clear_widget_interaction(ctx: &Context) {
    ctx.data_mut(|d| {
        d.remove::<WidgetDragState>(drag_state_id());
        d.remove::<WidgetResizeState>(resize_state_id());
        d.remove::<WidgetRef>(menu_open_id());
        d.remove::<bool>(menu_focus_pending_id());
        d.remove::<WidgetRef>(menu_focus_return_id());
        d.remove::<bool>(focus_owner_id());
    });
}

/// True while the widget dots/menu own keyboard focus so the background search field does not
/// immediately steal it back every frame. Cleared when the search field itself gains focus.
pub fn widget_focus_holds(ctx: &Context) -> bool {
    ctx.data(|d| {
        d.get_temp::<bool>(focus_owner_id()).unwrap_or(false)
            || d.get_temp::<WidgetRef>(menu_open_id()).is_some()
            || d.get_temp::<WidgetRef>(menu_focus_return_id()).is_some()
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

/// Clear any active edge-resize state without persisting a width change.
pub fn clear_widget_resize(ctx: &Context) {
    ctx.data_mut(|d| {
        d.remove::<WidgetResizeState>(resize_state_id());
    });
}

/// Cancel an active edge resize without persisting its preview. Returns whether one was active.
pub fn cancel_widget_resize(ctx: &Context) -> bool {
    take_resize_temp(ctx).is_some()
}

/// Update an active resize preview from the latest pointer position so geometry computed later in
/// the frame (shell height and packed rows) reflects the live drag.
pub fn sync_widget_resize_preview(ctx: &Context) {
    let Some(mut state) = ctx.data(|d| d.get_temp::<WidgetResizeState>(resize_state_id())) else { return };
    if !ctx.input(|i| i.pointer.primary_down()) {
        return;
    }
    if let Some(pos) = ctx.input(|i| i.pointer.latest_pos()) {
        let next = state.preview_width_at(pos.x);
        if next != state.preview_width {
            state.preview_width = next;
            ctx.data_mut(|d| d.insert_temp(resize_state_id(), state));
        }
    }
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

/// True while the widget menu is open or a drag/resize gesture is in progress.
#[cfg(test)]
pub fn widget_interaction_active(ctx: &Context) -> bool {
    ctx.data(|d| {
        d.get_temp::<WidgetRef>(menu_open_id()).is_some()
            || d.get_temp::<WidgetDragState>(drag_state_id()).is_some()
            || d.get_temp::<WidgetResizeState>(resize_state_id()).is_some()
    })
}

#[cfg(test)]
pub fn test_open_widget_menu<W: Into<WidgetRef>>(ctx: &Context, widget: W) {
    let widget = widget.into();
    ctx.data_mut(|d| {
        d.insert_temp(menu_open_id(), widget);
        d.insert_temp(menu_focus_pending_id(), true);
        d.remove::<WidgetRef>(menu_focus_return_id());
    });
}

#[cfg(test)]
pub fn test_drag_preview<W: Into<WidgetRef>>(ctx: &Context, widget: W, from: usize, grab_offset: Vec2, pointer: Pos2, target: usize) {
    let widget = widget.into();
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

/// Split Raycast 12-unit widget widths into rows that never exceed 12 units. Each entry carries its
/// original index and its clamped unit width so the packing geometry can place it in order.
fn pack_width_rows(widths: &[u8]) -> Vec<Vec<(usize, u8)>> {
    let mut rows: Vec<Vec<(usize, u8)>> = Vec::new();
    let mut row: Vec<(usize, u8)> = Vec::new();
    let mut used: u16 = 0;
    for (index, &width) in widths.iter().enumerate() {
        let units = width.clamp(1, 12);
        if !row.is_empty() && used + units as u16 > 12 {
            rows.push(std::mem::take(&mut row));
            used = 0;
        }
        row.push((index, units));
        used += units as u16;
    }
    if !row.is_empty() {
        rows.push(row);
    }
    rows
}

/// Pack a list of 12-unit card widths into tile rectangles inside `shell`, flowing left to right
/// and wrapping when the next card would exceed 12 units. Cards keep their proportional width for
/// their units (leftover units on a row stay empty) inside the usable width after that row's gaps.
/// `GAP` separates cards and rows; `INSET` lines both sides and `TILE_H` is every card's height.
pub fn pack_tile_rects(shell: Rect, widths: &[u8]) -> Vec<Rect> {
    let row_w = (shell.width() - 2.0 * INSET).max(0.0);
    let top = shell.min.y + HEADER_H + GAP;
    let rows = pack_width_rows(widths);
    let mut rects = vec![Rect::NOTHING; widths.len()];
    for (row_index, row) in rows.iter().enumerate() {
        let gaps = GAP * row.len().saturating_sub(1) as f32;
        let avail = (row_w - gaps).max(0.0);
        let mut x = shell.min.x + INSET;
        let y = top + row_index as f32 * (TILE_H + GAP);
        for &(index, units) in row {
            let width = avail * units as f32 / 12.0;
            rects[index] = Rect::from_min_size(Pos2::new(x, y), Vec2::new(width, TILE_H));
            x += width + GAP;
        }
    }
    rects
}

/// Number of tile rows the packed widths occupy: zero when there are no cards.
pub fn row_count(widths: &[u8]) -> usize {
    pack_width_rows(widths).len()
}

/// Effective 12-unit width for each displayed widget, keyed by [`WidgetRef::key`] in
/// `overrides`; missing or invalid entries fall back to the legacy contextual default for
/// `widgets.len()`.
pub fn widget_widths<W: Clone + Into<WidgetRef>>(widgets: &[W], overrides: &HashMap<String, u8>) -> Vec<u8> {
    let count = widgets.len();
    widgets
        .iter()
        .map(|widget| {
            let reference: WidgetRef = widget.clone().into();
            effective_widget_width(overrides, &reference, count)
        })
        .collect()
}

/// Effective widths with any active drag-resize preview merged over the persisted overrides. Used
/// for shell-height and layout geometry while the user drags a card edge.
pub fn widget_widths_with_preview<W: Clone + Into<WidgetRef>>(ctx: &Context, widgets: &[W], overrides: &HashMap<String, u8>) -> Vec<u8> {
    if ctx.data(|d| d.get_temp::<WidgetRef>(menu_open_id()).is_some()) {
        return widget_widths(widgets, overrides);
    }
    let mut merged = overrides.clone();
    let refs: Vec<WidgetRef> = widgets.iter().map(|w| w.clone().into()).collect();
    if let Some(resize) = ctx.data(|d| d.get_temp::<WidgetResizeState>(resize_state_id())) {
        if refs.contains(&resize.widget) {
            merged.insert(resize.key, resize.preview_width);
        }
    }
    widget_widths(&refs, &merged)
}

/// Snap a continuous width (in 12-unit row units) to the nearest allowed Raycast width
/// (`3, 4, 6, 8, 9, 12`), clamping to `3..=12`. Ties resolve to the narrower width.
pub fn snap_widget_width(units: f32) -> u8 {
    let min = WIDGET_WIDTHS[0] as f32;
    let max = WIDGET_WIDTHS[WIDGET_WIDTHS.len() - 1] as f32;
    if !units.is_finite() {
        return WIDGET_WIDTHS[0];
    }
    let units = units.clamp(min, max);
    let mut best = WIDGET_WIDTHS[0];
    let mut best_dist = f32::INFINITY;
    for &width in &WIDGET_WIDTHS {
        let dist = (units - width as f32).abs();
        if dist < best_dist - 1e-4 {
            best_dist = dist;
            best = width;
        }
    }
    best
}

/// Pixels per 12-unit grid unit for a row whose packed card of `units` units has `rect_width`.
/// This inverts the exact row packing math in [`pack_tile_rects`], so the card's gap-aware row
/// width is honoured; degenerate geometry returns `0.0` (guarded by callers).
pub fn resize_unit_width(rect_width: f32, units: u8) -> f32 {
    if units == 0 || !rect_width.is_finite() || rect_width <= 0.0 {
        return 0.0;
    }
    rect_width / units as f32
}

/// Outer left and right vertical resize handle strips for a card rect. Handles are
/// [`RESIZE_HANDLE_W`] px wide, clamped to half the card width, inside the card's outer edges.
/// The dots button occupies the top-right `x = max.x - 35..max.x - 9`; it does not overlap the
/// 8 px right strip, and dots interactions are registered after the handles so they also win any
/// future overlap; open menus disable handles for their frame.
pub fn tile_resize_handles(rect: Rect) -> (Rect, Rect) {
    let w = RESIZE_HANDLE_W.min((rect.width() * 0.5).max(0.0));
    let left = Rect::from_min_max(rect.min, Pos2::new(rect.min.x + w, rect.max.y));
    let right = Rect::from_min_max(Pos2::new(rect.max.x - w, rect.min.y), rect.max);
    (left, right)
}

/// Height of the compact shell: the single search row header, the tile rows and bottom inset. The
/// normal home has no footer hint row; edit mode uses `edit_shell_height` to reserve its hint.
pub fn shell_height(widths: &[u8]) -> f32 {
    let rows = row_count(widths);
    if rows == 0 {
        HEADER_H
    } else {
        HEADER_H + GAP + rows as f32 * TILE_H + (rows.saturating_sub(1)) as f32 * GAP + BOTTOM_INSET
    }
}

/// Height of the compact shell in edit mode: the normal shell plus the edit-mode hint row.
pub fn edit_shell_height(widths: &[u8]) -> f32 {
    if widths.is_empty() {
        HEADER_H
    } else {
        shell_height(widths) + HINT_GAP + HINT_H
    }
}

/// Header and tile rectangles inside `shell`, in the selected order. Each widget uses its persisted
/// 12-unit width override (or the legacy contextual default) and cards pack into rows of at most 12
/// units. `GAP` separates tiles and rows and `INSET` lines the sides and bottom.
pub fn layout<W: Clone + Into<WidgetRef>>(shell: Rect, widgets: &[W], overrides: &HashMap<String, u8>) -> HomeLayout {
    let header = Rect::from_min_size(shell.min, Vec2::new(shell.width(), HEADER_H));
    if widgets.is_empty() {
        return HomeLayout { header, tiles: vec![] };
    }
    let refs: Vec<WidgetRef> = widgets.iter().map(|w| w.clone().into()).collect();
    let widths = widget_widths(&refs, overrides);
    let rects = pack_tile_rects(shell, &widths);
    let tiles = refs
        .into_iter()
        .zip(rects)
        .map(|(widget, rect)| {
            let (left_handle, right_handle) = tile_resize_handles(rect);
            TileSlot { widget, rect, dots: tile_dots_rect(rect), left_handle, right_handle }
        })
        .collect();
    HomeLayout { header, tiles }
}

/// Chrome rectangles recorded for the headless test hook (header lives in draw.rs).
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug)]
pub struct ChromeRects {
    pub shell: Rect,
    pub header: Rect,
    pub logo: Rect,
    pub quick_ai: Rect,
    pub search: Rect,
    pub usage: Rect,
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

/// Colours for the compact single search-bar header. Shared by the compact home and the
/// typing/results state so both draw the exact same Obsidian Glass bar.
#[derive(Clone, Copy)]
pub struct HeaderStyle {
    pub text: Color32,
    pub text2: Color32,
    pub text3: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub accent_soft: Color32,
    pub accent_line: Color32,
    pub border: Color32,
    pub chrome: Color32,
    pub search_bg: Color32,
    pub inner_rim: Color32,
}

pub fn header_style(pal: &Palette, dark: bool) -> HeaderStyle {
    let g = glass(pal, dark);
    HeaderStyle {
        text: g.text,
        text2: g.text2,
        text3: g.text3,
        accent: pal.accent,
        accent_text: g.accent_text,
        accent_soft: g.accent_soft,
        accent_line: g.accent_line,
        border: g.tile_border,
        chrome: g.chrome,
        search_bg: if dark { Color32::from_white_alpha(18) } else { Color32::from_rgba_unmultiplied(255, 255, 255, 205) },
        inner_rim: if dark { Color32::from_white_alpha(18) } else { Color32::from_white_alpha(180) },
    }
}

/// Palette for the expanded results list and footer under the compact single-bar header: uses
/// the same Obsidian Glass tokens as the compact home instead of the old expanded chrome.
pub fn results_palette(pal: &Palette, dark: bool) -> Palette {
    let g = glass(pal, dark);
    let mut p = *pal;
    p.bg = g.shell_base;
    p.border = g.rim;
    p.text = g.text;
    p.sub = g.text3;
    p.sub_strong = g.text2;
    p.accent_text = g.accent_text;
    p.sel = g.row_hover;
    p.accent = pal.accent;
    p.field = g.chrome;
    p.sep = g.tile_border;
    p.hover = g.chrome_hover;
    p.popover = g.panel;
    p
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

fn ext_palette(g: &Glass) -> crate::app::ext_widget_render::ExtPalette {
    crate::app::ext_widget_render::ExtPalette {
        text: g.text,
        text2: g.text2,
        text3: g.text3,
        accent: g.accent,
        accent_line: g.accent_line,
        track: g.track,
    }
}

fn content_rect(rect: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(rect.min.x + TILE_PAD_X, rect.min.y + CONTENT_TOP),
        Pos2::new(rect.max.x - TILE_PAD_X, rect.max.y - CONTENT_BOTTOM_PAD),
    )
}

/// Shared rounded glass card used inside the widget detail sheets: translucent fill, vertical
/// sheen, optional accent wash and a light double rim. Keeps every interior panel consistent with
/// the Obsidian Glass shell in both themes.
fn paint_glass_card(p: &egui::Painter, rect: Rect, radius: f32, g: &Glass, hot: bool, wash: bool) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let base = if hot { g.row_hover } else { g.tile_base };
    p.rect_filled(rect, radius, base);
    let (top, bottom) = if hot { (g.tile_top_hot, g.tile_bottom_hot) } else { (g.tile_top, g.tile_bottom) };
    paint_gradient_rect(p, rect, radius, top, bottom);
    if wash {
        paint_gradient_rect(p, rect, radius, g.accent_soft, Color32::TRANSPARENT);
    }
    let border = if hot { g.tile_border_hot } else { g.tile_border };
    p.rect_stroke(rect, radius, Stroke::new(1.0, border), StrokeKind::Inside);
    p.rect_stroke(
        rect.shrink(1.0),
        (radius - 1.0).max(0.0),
        Stroke::new(1.0, if g.dark { Color32::from_white_alpha(14) } else { Color32::from_white_alpha(130) }),
        StrokeKind::Inside,
    );
}

fn paint_activity_ring(p: &egui::Painter, center: Pos2, radius: f32, thickness: f32, fraction: f32, g: &Glass) {
    let fraction = fraction.clamp(0.0, 1.0);
    p.circle_filled(
        center,
        (radius - thickness * 0.4).max(0.0),
        Color32::from_rgba_unmultiplied(240, 83, 95, if g.dark { 18 } else { 16 }),
    );
    p.circle_stroke(center, radius, Stroke::new(thickness, g.track));
    if fraction <= 0.0 {
        return;
    }
    let steps = 60usize;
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
        p.line_segment([p0, p1], Stroke::new(thickness, color));
    }
    // rounded end cap on the leading edge
    let end_a = -std::f32::consts::FRAC_PI_2 + sweep;
    p.circle_filled(Pos2::new(center.x + radius * end_a.cos(), center.y + radius * end_a.sin()), thickness * 0.5, g.purple);
}

fn tile_widget_id(prefix: &'static str, index: usize, reference: &WidgetRef) -> Id {
    match reference {
        WidgetRef::Native(widget) => Id::new((prefix, index, *widget)),
        WidgetRef::Extension { .. } => Id::new((prefix, index, reference.key())),
    }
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

fn tile_control_rects(rect: Rect, widget: Option<Widget>, state: &HomeState) -> Vec<Rect> {
    let mut controls = vec![tile_dots_rect(rect)];
    if state.edit {
        let (left, right) = move_button_rects(rect);
        controls.push(left);
        controls.push(right);
    }
    if widget == Some(Widget::NowPlaying) && state.media_enabled && state.media.is_some() {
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
    RunAction,
    Retry,
    ShowError,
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
            MenuAction::RunAction => "action",
            MenuAction::Retry => "ext_retry",
            MenuAction::ShowError => "ext_show_error",
        }
    }
}

enum MenuEntry {
    Item { action: MenuAction, key: String, label: String, enabled: bool, home: Option<HomeAction> },
    Header(String),
    Separator,
}

fn menu_item(action: MenuAction, label: String, enabled: bool, home: Option<HomeAction>) -> MenuEntry {
    MenuEntry::Item { action, key: action.key().to_string(), label, enabled, home }
}

fn widget_settings_action(widget: Widget, state: &HomeState) -> Option<HomeAction> {
    match widget {
        Widget::Weather => Some(HomeAction::OpenWeatherSettings),
        Widget::Markets => Some(HomeAction::OpenMarketsSettings),
        Widget::GitHubPullRequests | Widget::GitHubNotifications | Widget::GitHubRepositories => Some(HomeAction::OpenGitHubSettings),
        Widget::NowPlaying => Some(HomeAction::OpenMediaSettings),
        Widget::MySchedule | Widget::NextEvent if state.calendar.status != Some(AccessStatus::Authorized) => {
            Some(HomeAction::OpenCalendarSettings)
        }
        _ => None,
    }
}

fn extension_menu_entries(index: usize, _slot: &TileSlot, state: &HomeState, reference: &WidgetRef) -> Vec<MenuEntry> {
    let key = reference.key();
    let ext_state = state.ext_widgets.get(&key);
    let mut entries = Vec::new();
    if let Some(st) = ext_state {
        if !st.disabled {
            if let Some(card) = &st.card {
                let actionable = st.is_actionable();
                for entry in crate::app::ext_widget_render::card_action_entries(&card.tree) {
                    match entry {
                        crate::app::ext_widget_render::MenuActionEntry::Header(title) => entries.push(MenuEntry::Header(title)),
                        crate::app::ext_widget_render::MenuActionEntry::Action(a) => {
                            let label = if a.title.is_empty() { a.id.clone() } else { a.title.clone() };
                            entries.push(MenuEntry::Item {
                                action: MenuAction::RunAction,
                                key: a.id.clone(),
                                label,
                                enabled: actionable,
                                home: Some(HomeAction::ExtAction { key: key.clone(), action_id: a.id }),
                            });
                        }
                    }
                }
            }
            if matches!(st.status, WidgetStatus::Error(_)) {
                entries.push(menu_item(MenuAction::Retry, tr("Retry").into_owned(), true, Some(HomeAction::ExtRetry(key.clone()))));
                entries.push(menu_item(
                    MenuAction::ShowError,
                    tr("Show error").into_owned(),
                    true,
                    Some(HomeAction::ExtShowError(key.clone())),
                ));
            }
            let configure =
                st.has_preferences || matches!(st.status, WidgetStatus::Error(crate::ext_widgets::WidgetErrorKind::SetupRequired(_)));
            if configure {
                entries.push(menu_item(
                    MenuAction::WidgetSettings,
                    tr("Configure…").into_owned(),
                    true,
                    Some(HomeAction::ExtConfigure { extension: st.extension.clone(), widget: st.widget.clone() }),
                ));
            }
        }
    }
    if !entries.is_empty() {
        entries.push(MenuEntry::Separator);
    }
    entries.push(menu_item(
        MenuAction::MoveLeft,
        tr("Move left").into_owned(),
        index > 0,
        Some(HomeAction::MoveWidget(reference.clone(), -1)),
    ));
    entries.push(menu_item(
        MenuAction::MoveRight,
        tr("Move right").into_owned(),
        index + 1 < state.widgets.len(),
        Some(HomeAction::MoveWidget(reference.clone(), 1)),
    ));
    entries.push(MenuEntry::Separator);
    entries.push(menu_item(MenuAction::Hide, tr("Hide widget").into_owned(), true, Some(HomeAction::RemoveWidget(reference.clone()))));
    entries.push(menu_item(MenuAction::Manage, tr("Manage widgets…").into_owned(), true, Some(HomeAction::OpenWidgetsSettings)));
    entries
}

fn widget_menu_entries(index: usize, slot: &TileSlot, state: &HomeState) -> Vec<MenuEntry> {
    let Some(widget) = slot.widget.as_native() else {
        return extension_menu_entries(index, slot, state, &slot.widget);
    };
    let reference = WidgetRef::Native(widget);
    let open = body_action(widget, state);
    let mut entries = vec![menu_item(MenuAction::Open, tr("Open").into_owned(), open.is_some(), open)];
    entries.push(MenuEntry::Separator);
    entries.push(menu_item(
        MenuAction::MoveLeft,
        tr("Move left").into_owned(),
        index > 0,
        Some(HomeAction::MoveWidget(reference.clone(), -1)),
    ));
    entries.push(menu_item(
        MenuAction::MoveRight,
        tr("Move right").into_owned(),
        index + 1 < state.widgets.len(),
        Some(HomeAction::MoveWidget(reference.clone(), 1)),
    ));
    if let Some(home) = widget_settings_action(widget, state) {
        entries.push(menu_item(MenuAction::WidgetSettings, tr("Widget settings…").into_owned(), true, Some(home)));
    }
    entries.push(MenuEntry::Separator);
    entries.push(menu_item(MenuAction::Hide, tr("Hide widget").into_owned(), true, Some(HomeAction::RemoveWidget(reference.clone()))));
    entries.push(menu_item(MenuAction::Manage, tr("Manage widgets…").into_owned(), true, Some(HomeAction::OpenWidgetsSettings)));
    entries
}

fn menu_size(entries: &[MenuEntry]) -> Vec2 {
    let height = MENU_PAD * 2.0
        + entries
            .iter()
            .map(|e| match e {
                MenuEntry::Item { .. } => MENU_ITEM_H,
                MenuEntry::Header(_) => MENU_ITEM_H * 0.72,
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
        MenuAction::RunAction => {
            p.add(egui::Shape::convex_polygon(
                vec![Pos2::new(c.x - 3.0, c.y - 4.5), Pos2::new(c.x + 4.5, c.y), Pos2::new(c.x - 3.0, c.y + 4.5)],
                color,
                Stroke::NONE,
            ));
        }
        MenuAction::Retry => {
            p.circle_stroke(c, 4.5, s);
            p.line_segment([Pos2::new(c.x + 2.2, c.y - 5.2), Pos2::new(c.x + 4.8, c.y - 4.2)], s);
            p.line_segment([Pos2::new(c.x + 4.8, c.y - 4.2), Pos2::new(c.x + 3.8, c.y - 1.6)], s);
        }
        MenuAction::ShowError => {
            p.circle_stroke(c, 4.8, s);
            p.line_segment([Pos2::new(c.x, c.y - 2.6), Pos2::new(c.x, c.y + 0.8)], s);
            p.circle_filled(Pos2::new(c.x, c.y + 2.8), 0.8, color);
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

fn paint_extension_icon(p: &egui::Painter, c: Pos2, color: Color32) {
    let rect = Rect::from_center_size(c, Vec2::splat(10.0));
    p.rect_stroke(rect, 2.5, Stroke::new(1.2, color), StrokeKind::Inside);
    p.circle_filled(Pos2::new(c.x, c.y), 1.6, color);
}

fn tile_title_ref(widget: &WidgetRef, state: &HomeState) -> String {
    match widget.as_native() {
        Some(native) => tile_title(native, state),
        None => {
            let key = widget.key();
            if let Some(st) = state.ext_widgets.get(&key) {
                if !st.title.is_empty() {
                    return st.title.clone();
                }
                if !st.widget.is_empty() {
                    return st.widget.clone();
                }
            }
            widget.extension_parts().map(|(_, w)| w.to_string()).unwrap_or_default()
        }
    }
}

fn paint_tile_header_base(p: &egui::Painter, g: &Glass, rect: Rect, widget: &WidgetRef, index: usize, state: &HomeState) {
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
    if let Some(native) = widget.as_native() {
        paint_tile_icon(p, native, Pos2::new(title_x + 6.0, head_y), g.text3);
    } else {
        paint_extension_icon(p, Pos2::new(title_x + 6.0, head_y), g.text3);
    }
    let title = tile_title_ref(widget, state);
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

#[allow(clippy::too_many_arguments)]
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
        Widget::Markets => draw_markets_tile(ui, g, index, rect, state, rec, interactive),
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
        Widget::GitHubPullRequests | Widget::GitHubNotifications | Widget::GitHubRepositories => {
            draw_github_tile(ui, g, index, rect, widget, state, rec, interactive)
        }
    }
}

fn paint_lifted_tile(ui: &mut Ui, g: &Glass, rect: Rect, widget: &WidgetRef, index: usize, state: &HomeState) {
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
    }
    let mut tile_ui = ui.new_child(UiBuilder::new().max_rect(rect));
    tile_ui.set_clip_rect(rect);
    paint_tile_header_base(tile_ui.painter(), g, rect, widget, index, state);
    let mut dummy = TileRecords::default();
    if let Some(native) = widget.as_native() {
        let _ = paint_tile_content(&mut tile_ui, g, index, rect, native, state, &mut dummy, false);
    } else {
        let key = widget.key();
        let placeholder;
        let st = match state.ext_widgets.get(&key) {
            Some(st) => st,
            None => {
                placeholder = WidgetState::placeholder(widget.clone(), false);
                &placeholder
            }
        };
        let units = effective_widget_width(&state.widget_widths, widget, state.widgets.len());
        let ep = ext_palette(g);
        let _ = crate::app::ext_widget_render::draw_card(
            &tile_ui,
            &ep,
            rect,
            content_rect(rect),
            st,
            units,
            state.now.saturating_mul(1000),
            false,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_widget_menu(
    ui: &mut Ui,
    g: &Glass,
    shell: Rect,
    open_widget: WidgetRef,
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
    // The menu sits over the single-row header: its surface claims clicks that miss an enabled
    // row too, so a disabled row never falls through to the search field or Quick AI behind it.
    ui.interact(menu_rect, Id::new(("widget-menu-surface", open_widget.key())), Sense::click());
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
            MenuEntry::Header(title) => {
                let h = MENU_ITEM_H * 0.72;
                ui.painter().text(
                    Pos2::new(menu_rect.min.x + MENU_PAD + 9.0, y + h / 2.0),
                    Align2::LEFT_CENTER,
                    title.as_str(),
                    FontId::proportional(10.0),
                    g.text3,
                );
                y += h;
            }
            MenuEntry::Item { action, key, label, enabled, home } => {
                let row = Rect::from_min_size(
                    Pos2::new(menu_rect.min.x + MENU_PAD, y),
                    Vec2::new(menu_rect.width() - 2.0 * MENU_PAD, MENU_ITEM_H),
                );
                let id = Id::new(("widget-menu-item", open_widget.key(), entry_index, key));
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
                rec.menu_items.push((key.clone(), row, *enabled));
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
    rec.menu = Some(open_widget.clone());
    rec.menu_rect = Some(menu_rect);
    if chosen.is_some() {
        ui.ctx().data_mut(|d| {
            d.remove::<WidgetRef>(menu_open_id());
            d.remove_temp::<bool>(menu_focus_pending_id());
            d.insert_temp(menu_focus_return_id(), open_widget);
        });
    }
    chosen
}

fn consume_cmd_digit(ctx: &Context) -> Option<usize> {
    const KEYS: [egui::Key; 9] = [
        egui::Key::Num1,
        egui::Key::Num2,
        egui::Key::Num3,
        egui::Key::Num4,
        egui::Key::Num5,
        egui::Key::Num6,
        egui::Key::Num7,
        egui::Key::Num8,
        egui::Key::Num9,
    ];
    for (i, key) in KEYS.iter().enumerate() {
        if ctx.input_mut(|inp| inp.consume_key(egui::Modifiers::COMMAND, *key)) {
            return Some(i + 1);
        }
    }
    None
}

pub fn draw_home(ui: &mut Ui, pal: &Palette, shell: Rect, state: &HomeState) -> Option<HomeAction> {
    let ctx = ui.ctx().clone();
    sync_widget_resize_preview(&ctx);

    let mut open_menu: Option<WidgetRef> = ctx.data(|d| d.get_temp::<WidgetRef>(menu_open_id())).filter(|w| state.widgets.contains(w));
    if state.detail.is_some() || state.widgets.is_empty() {
        if open_menu.is_some() {
            ctx.data_mut(|d| d.remove::<WidgetRef>(menu_open_id()));
        }
        open_menu = None;
    }
    let menu_blocking = open_menu.is_some();

    let mut resize: Option<WidgetResizeState> = ctx.data(|d| d.get_temp::<WidgetResizeState>(resize_state_id()));
    if let Some(r) = resize.as_ref() {
        if state.detail.is_some() || state.widgets.is_empty() || !state.widgets.contains(&r.widget) {
            ctx.data_mut(|d| d.remove::<WidgetResizeState>(resize_state_id()));
            resize = None;
        }
    }
    if menu_blocking && resize.is_some() {
        // An open menu blocks card edges and cancels any in-flight edge resize without persisting.
        ctx.data_mut(|d| d.remove::<WidgetResizeState>(resize_state_id()));
        resize = None;
    }
    let mut resize_action = None;
    let mut active_resize_preview: Option<(String, u8)> = None;
    if let Some(r) = resize.as_mut() {
        if let Some(pos) = ctx.input(|i| i.pointer.latest_pos()) {
            r.preview_width = r.preview_width_at(pos.x);
        }
        let released = ctx.input(|i| i.pointer.button_released(egui::PointerButton::Primary));
        let down = ctx.input(|i| i.pointer.primary_down());
        active_resize_preview = Some((r.key.clone(), r.preview_width));
        if released || !down {
            let finished = resize.take().unwrap();
            ctx.data_mut(|d| d.remove::<WidgetResizeState>(resize_state_id()));
            if released && finished.preview_width != finished.start_width && is_valid_widget_width(finished.preview_width) {
                resize_action = Some(HomeAction::ResizeWidget(finished.widget, finished.preview_width));
            }
        } else {
            ctx.data_mut(|d| d.insert_temp(resize_state_id(), r.clone()));
        }
    }
    let mut layout_overrides = state.widget_widths.clone();
    if let Some((key, width)) = &active_resize_preview {
        layout_overrides.insert(key.clone(), *width);
    }
    let layout = layout(shell, &state.widgets, &layout_overrides);
    let g = glass(pal, state.dark);
    let mut action = None;
    let mut tiles = Vec::new();
    let mut dots = Vec::new();
    let mut rec = TileRecords::default();
    let mut detail_panel = None;

    let mut drag: Option<WidgetDragState> = ctx.data(|d| d.get_temp::<WidgetDragState>(drag_state_id()));
    if !state.edit || state.detail.is_some() || state.widgets.is_empty() || resize.is_some() {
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

    if let Some(open) = open_menu.as_ref() {
        if let Some((index, slot)) = layout.tiles.iter().enumerate().find(|(_, s)| &s.widget == open) {
            let entries = widget_menu_entries(index, slot, state);
            let rect = menu_rect_for(slot.dots, shell, &entries);
            let pressed = ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
            if pressed {
                if let Some(pos) = ctx.input(|i| i.pointer.latest_pos()) {
                    let over_menu = rect.contains(pos);
                    let over_dots = layout.tiles.iter().any(|s| s.dots.contains(pos));
                    if !over_menu && !over_dots {
                        let open = open.clone();
                        ctx.data_mut(|d| {
                            d.remove::<WidgetRef>(menu_open_id());
                            d.remove_temp::<bool>(menu_focus_pending_id());
                            d.insert_temp(menu_focus_return_id(), open);
                        });
                        open_menu = None;
                    }
                }
            }
        } else {
            ctx.data_mut(|d| d.remove::<WidgetRef>(menu_open_id()));
            open_menu = None;
        }
    }

    if let Some(detail) = state.detail {
        action = draw_detail(ui, pal, state.dark, shell, state, detail, &mut rec, &mut detail_panel);
    } else {
        let active_drag = drag.as_ref().filter(|d| d.active).cloned();
        let suppress_tile_actions = active_resize_preview.is_some();
        let handles_enabled = !menu_blocking && open_menu.is_none() && !suppress_tile_actions && drag.is_none();
        if active_drag.is_some() {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if resize.is_some() {
            ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        for (index, slot) in layout.tiles.iter().enumerate() {
            if let Some(d) = &active_drag {
                if d.widget == slot.widget {
                    paint_drag_placeholder(ui.painter(), slot.rect, &g);
                    rec.drag_widget = Some(d.widget.clone());
                    rec.drag_ghost = Some(slot.rect);
                    tiles.push((slot.widget.clone(), slot.rect));
                    dots.push((slot.widget.clone(), slot.dots));
                    continue;
                }
            }
            if let Some(next) = draw_tile(ui, &g, index, slot, state, &mut rec, handles_enabled, suppress_tile_actions) {
                if action.is_none() {
                    action = Some(next);
                }
            }
            if let Some(d) = &active_drag {
                if d.target == Some(index) {
                    paint_drop_target(ui.painter(), slot.rect, &g);
                    rec.drop_target = Some((slot.widget.clone(), slot.rect));
                }
            }
            tiles.push((slot.widget.clone(), slot.rect));
            dots.push((slot.widget.clone(), slot.dots));
        }
        if !state.widgets.is_empty() {
            rec.hint = draw_hint(ui, &g, shell, &layout, state);
        }
        if let Some(open) = open_menu {
            if let Some((index, slot)) = layout.tiles.iter().enumerate().find(|(_, s)| s.widget == open) {
                if let Some(next) = draw_widget_menu(ui, &g, shell, open.clone(), index, slot, state, &mut rec) {
                    if action.is_none() {
                        action = Some(next);
                    }
                }
            }
        }
        if let Some(d) = &active_drag {
            if let Some(slot) = layout.tiles.get(d.from).filter(|s| s.widget == d.widget) {
                let lifted = clamp_rect_inside(Rect::from_min_size(d.pointer - d.grab_offset, slot.rect.size()), shell);
                paint_lifted_tile(ui, &g, lifted, &d.widget, d.from, state);
                rec.drag_widget = Some(d.widget.clone());
                rec.drag_lifted = Some(lifted);
            }
        }
    }
    if action.is_none() && state.detail.is_none() && !menu_blocking && resize.is_none() && drag.is_none() {
        if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
            if let Some(slot) = layout.tiles.iter().find(|s| s.rect.contains(pos) && s.widget.as_native().is_none()) {
                if let Some(n) = consume_cmd_digit(&ctx) {
                    if let Some(st) = state.ext_widgets.get(&slot.widget.key()) {
                        if let Some(card) = &st.card {
                            if let Some(action_id) = crate::app::ext_widget_render::nth_item_action(&card.tree, n) {
                                action = Some(HomeAction::ExtAction { key: slot.widget.key(), action_id });
                            }
                        }
                    }
                }
            }
        }
    }
    if action.is_none() {
        action = drag_action;
    }
    if action.is_none() {
        action = resize_action;
    }
    if resize.is_some() {
        // Keep the horizontal resize cursor even while the pointer is over tile chrome.
        ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    if let Some(want) = ctx.data(|d| d.get_temp::<WidgetRef>(menu_focus_return_id())) {
        if !state.widgets.contains(&want) {
            ctx.data_mut(|d| d.remove::<WidgetRef>(menu_focus_return_id()));
        }
    }
    #[cfg(test)]
    {
        let mut hook = hook(ui.ctx()).unwrap_or_else(|| HomeHook {
            shell,
            header: layout.header,
            logo: Rect::NOTHING,
            quick_ai: Rect::NOTHING,
            search: Rect::NOTHING,
            usage: Rect::NOTHING,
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
            detail_hourly: vec![],
            detail_days: vec![],
            market_sparklines: vec![],
            detail_market_sparklines: vec![],
            detail_state: None,
            detail_artwork: None,
            detail_progress: None,
            detail_ring: None,
            menu: None,
            menu_rect: None,
            menu_items: vec![],
            drag_widget: None,
            drag_ghost: None,
            drag_lifted: None,
            drop_target: None,
            resize_handles: vec![],
            resize_state: None,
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
        hook.detail_hourly = rec.detail_hourly;
        hook.detail_days = rec.detail_days;
        hook.market_sparklines = rec.market_sparklines;
        hook.detail_market_sparklines = rec.detail_market_sparklines;
        hook.detail_state = rec.detail_state;
        hook.detail_artwork = rec.detail_artwork;
        hook.detail_progress = rec.detail_progress;
        hook.detail_ring = rec.detail_ring;
        hook.menu = rec.menu;
        hook.menu_rect = rec.menu_rect;
        hook.menu_items = rec.menu_items;
        hook.drag_widget = rec.drag_widget;
        hook.drag_ghost = rec.drag_ghost;
        hook.drag_lifted = rec.drag_lifted;
        hook.drop_target = rec.drop_target;
        hook.resize_handles = rec.resize_handles;
        hook.resize_state = ctx.data(|d| d.get_temp::<WidgetResizeState>(resize_state_id()));
        ui.ctx().data_mut(|d| d.insert_temp(Id::new("widget-home-hook"), hook));
    }
    #[cfg(not(test))]
    let _ = (layout.header, tiles, dots, rec, detail_panel);
    action
}

#[derive(Default)]
struct TileRecords {
    hint: Option<Rect>,
    move_buttons: Vec<(WidgetRef, isize, Rect)>,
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
    detail_hourly: Vec<Rect>,
    detail_days: Vec<Rect>,
    market_sparklines: Vec<Rect>,
    detail_market_sparklines: Vec<Rect>,
    detail_state: Option<Rect>,
    detail_artwork: Option<Rect>,
    detail_progress: Option<(Rect, f32)>,
    detail_ring: Option<(Rect, f32)>,
    menu: Option<WidgetRef>,
    menu_rect: Option<Rect>,
    menu_items: Vec<(String, Rect, bool)>,
    drag_widget: Option<WidgetRef>,
    drag_ghost: Option<Rect>,
    drag_lifted: Option<Rect>,
    drop_target: Option<(WidgetRef, Rect)>,
    resize_handles: Vec<(WidgetRef, ResizeEdge, Rect)>,
}

fn draw_hint(ui: &Ui, g: &Glass, shell: Rect, layout: &HomeLayout, state: &HomeState) -> Option<Rect> {
    if !state.edit {
        return None;
    }
    let bottom = layout.tiles.iter().map(|t| t.rect.max.y).fold(f32::MIN, f32::max);
    if !bottom.is_finite() {
        return None;
    }
    let rect = Rect::from_min_size(Pos2::new(shell.min.x, bottom + HINT_GAP), Vec2::new(shell.width(), HINT_H));
    let text = tr("Edit mode · drag a tile or use its move buttons to reorder · Esc exits");
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text.as_ref(), FontId::proportional(10.5), g.text2);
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
        Widget::Markets => tr("Markets").into_owned(),
        other => tr(widget_label(other)).into_owned(),
    }
}

fn ext_button_action(reference: &WidgetRef, button: crate::app::ext_widget_render::CardButton, state: &HomeState) -> HomeAction {
    let key = reference.key();
    match button {
        crate::app::ext_widget_render::CardButton::Retry => HomeAction::ExtRetry(key),
        crate::app::ext_widget_render::CardButton::ShowError => HomeAction::ExtShowError(key),
        crate::app::ext_widget_render::CardButton::Configure => {
            let (extension, widget) = state
                .ext_widgets
                .get(&key)
                .map(|st| (st.extension.clone(), st.widget.clone()))
                .or_else(|| reference.extension_parts().map(|(e, w)| (e.to_string(), w.to_string())))
                .unwrap_or_default();
            HomeAction::ExtConfigure { extension, widget }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_tile(
    ui: &mut Ui,
    g: &Glass,
    index: usize,
    slot: &TileSlot,
    state: &HomeState,
    rec: &mut TileRecords,
    handles_enabled: bool,
    suppress_actions: bool,
) -> Option<HomeAction> {
    let rect = slot.rect;
    let mut action = None;
    let ctx = ui.ctx().clone();
    let native = slot.widget.as_native();
    let mut controls = tile_control_rects(rect, native, state);
    controls.push(slot.left_handle);
    controls.push(slot.right_handle);

    let tile_resp = ui
        .interact(
            rect,
            tile_widget_id("widget-tile", index, &slot.widget),
            if state.edit { Sense::click_and_drag() } else { Sense::click() },
        )
        .on_hover_cursor(if state.edit { egui::CursorIcon::Grab } else { egui::CursorIcon::PointingHand });
    let tile_resp =
        if native == Some(Widget::NowPlaying) && !state.media_enabled { tile_resp.on_hover_text(tr("Open Settings")) } else { tile_resp };
    let hot = tile_resp.hovered() || tile_resp.is_pointer_button_down_on();
    let tile_painter = ui.painter().with_clip_rect(rect);
    let mut tile_ui = ui.new_child(UiBuilder::new().max_rect(rect));
    tile_ui.set_clip_rect(rect);
    draw_tile_surface(tile_ui.painter(), rect, g, hot);
    paint_tile_header_base(tile_ui.painter(), g, rect, &slot.widget, index, state);

    if state.edit {
        let count = state.widgets.len();
        let (left_rect, right_rect) = move_button_rects(rect);
        for (delta, r, enabled) in [(-1isize, left_rect, index > 0), (1isize, right_rect, index + 1 < count)] {
            let resp = ui.interact(
                r,
                Id::new((tile_widget_id("widget-move", index, &slot.widget), delta)),
                if enabled { Sense::click() } else { Sense::hover() },
            );
            let resp = resp.on_hover_cursor(if enabled { egui::CursorIcon::PointingHand } else { egui::CursorIcon::Default });
            if enabled {
                rec.move_buttons.push((slot.widget.clone(), delta, r));
            }
            let p = &tile_painter;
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
            if resp.clicked() && enabled && !suppress_actions && action.is_none() {
                action = Some(HomeAction::MoveWidget(slot.widget.clone(), delta));
            }
        }
    }

    let mut ext_render: Option<crate::app::ext_widget_render::CardRender> = None;
    if let Some(widget) = native {
        if let Some(next) = paint_tile_content(&mut tile_ui, g, index, rect, widget, state, rec, !suppress_actions) {
            if action.is_none() {
                action = Some(next);
            }
        }
    } else {
        let key = slot.widget.key();
        let placeholder;
        let st = match state.ext_widgets.get(&key) {
            Some(st) => st,
            None => {
                placeholder = WidgetState::placeholder(slot.widget.clone(), false);
                &placeholder
            }
        };
        let units = effective_widget_width(&state.widget_widths, &slot.widget, state.widgets.len());
        let ep = ext_palette(g);
        let render = crate::app::ext_widget_render::draw_card(
            &tile_ui,
            &ep,
            rect,
            content_rect(rect),
            st,
            units,
            state.now.saturating_mul(1000),
            !suppress_actions,
        );
        if !suppress_actions {
            if let Some((_, btn)) = render.buttons.first() {
                action = Some(ext_button_action(&slot.widget, *btn, state));
            } else if let Some((_, id)) = render.controls.first() {
                action = Some(HomeAction::ExtAction { key: key.clone(), action_id: id.clone() });
            }
            if let Some(p) = render.progress {
                rec.progress = Some(p);
            }
        }
        ext_render = Some(render);
    }

    // Resize handles sit on the outer 8 px vertical strips of the card, above the card's own click
    // area but below the dots button (registered later), so dots win any overlap. While a resize
    // preview or menu owns the pointer they are recorded but not interactive.
    for (edge, handle_rect) in [(ResizeEdge::Left, slot.left_handle), (ResizeEdge::Right, slot.right_handle)] {
        rec.resize_handles.push((slot.widget.clone(), edge, handle_rect));
    }
    let mut resize_started = false;
    let can_start_resize = handles_enabled
        && !suppress_actions
        && ctx.data(|d| d.get_temp::<WidgetResizeState>(resize_state_id()).is_none())
        && ctx.data(|d| d.get_temp::<WidgetDragState>(drag_state_id()).is_none());
    if can_start_resize {
        let pressed = ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
        for (edge, handle_rect) in [(ResizeEdge::Left, slot.left_handle), (ResizeEdge::Right, slot.right_handle)] {
            let resp = ui
                .interact(handle_rect, Id::new((tile_widget_id("widget-resize", index, &slot.widget), edge.key())), Sense::click_and_drag())
                .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            if pressed && !resize_started && resp.is_pointer_button_down_on() {
                let start_width = effective_widget_width(&state.widget_widths, &slot.widget, state.widgets.len());
                let unit_width = resize_unit_width(rect.width(), start_width);
                let pointer_x = ctx
                    .input(|i| i.pointer.latest_pos().or_else(|| i.pointer.press_origin()).map(|p| p.x))
                    .unwrap_or(handle_rect.center().x);
                ctx.data_mut(|d| {
                    d.insert_temp(
                        resize_state_id(),
                        WidgetResizeState {
                            widget: slot.widget.clone(),
                            key: slot.widget.key(),
                            edge,
                            start_width,
                            start_pointer_x: pointer_x,
                            unit_width,
                            preview_width: start_width,
                        },
                    );
                });
                resize_started = true;
            }
        }
    }

    // body click (disabled in edit mode and during an edge resize gesture)
    if action.is_none() && tile_resp.clicked() && !state.edit && !suppress_actions && !resize_started {
        if let Some(widget) = native {
            action = body_action(widget, state);
        } else if let Some(render) = &ext_render {
            let key = slot.widget.key();
            let pointer = ctx.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.latest_pos()));
            let mut picked = None;
            if let Some(pos) = pointer {
                if let Some((_, id)) = render.controls.iter().find(|(r, _)| r.contains(pos)) {
                    picked = Some(id.clone());
                } else if let Some((_, btn)) = render.buttons.iter().find(|(r, _)| r.contains(pos)) {
                    action = Some(ext_button_action(&slot.widget, *btn, state));
                } else if let Some((_, first)) = render.items.iter().find(|(r, _)| r.contains(pos)) {
                    picked = first.clone().or_else(|| render.primary.clone());
                } else {
                    picked = render.primary.clone();
                }
            } else {
                picked = render.primary.clone();
            }
            if action.is_none() {
                if let Some(action_id) = picked {
                    action = Some(HomeAction::ExtAction { key, action_id });
                }
            }
        }
    }

    if state.edit
        && !suppress_actions
        && !resize_started
        && ctx.data(|d| d.get_temp::<WidgetDragState>(drag_state_id()).is_none())
        && ctx.data(|d| d.get_temp::<WidgetResizeState>(resize_state_id()).is_none())
    {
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
                                widget: slot.widget.clone(),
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
        .interact(dots_rect, tile_widget_id("widget-dots", index, &slot.widget), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tr("Widget options"));
    if ctx.data(|d| d.get_temp::<WidgetRef>(menu_focus_return_id())).as_ref() == Some(&slot.widget)
        && !ctx.input(|i| i.pointer.primary_down())
    {
        ctx.data_mut(|d| d.remove::<WidgetRef>(menu_focus_return_id()));
        ctx.data_mut(|d| d.insert_temp(focus_owner_id(), true));
        dots_resp.request_focus();
    }
    let menu_open = ctx.data(|d| d.get_temp::<WidgetRef>(menu_open_id())).as_ref() == Some(&slot.widget);
    {
        let p = &tile_painter;
        if dots_resp.hovered() || dots_resp.is_pointer_button_down_on() || menu_open {
            p.rect_filled(dots_rect, 8.0, g.chrome_hover);
        }
        let c = dots_rect.center();
        for dx in [-4.0f32, 0.0, 4.0] {
            p.circle_filled(Pos2::new(c.x + dx, c.y), 1.5, g.text3);
        }
    }
    if dots_resp.clicked() && !suppress_actions && !resize_started {
        if menu_open {
            ctx.data_mut(|d| {
                d.remove::<WidgetRef>(menu_open_id());
                d.remove_temp::<bool>(menu_focus_pending_id());
            });
        } else {
            ctx.data_mut(|d| {
                d.insert_temp(menu_open_id(), slot.widget.clone());
                d.insert_temp(menu_focus_pending_id(), true);
                d.remove::<WidgetRef>(menu_focus_return_id());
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
        Widget::Markets => Some(HomeAction::OpenDetail(Widget::Markets)),
        Widget::GitHubPullRequests | Widget::GitHubNotifications | Widget::GitHubRepositories => {
            if github_card_signed_out(widget, state) {
                Some(HomeAction::OpenGitHubSettings)
            } else {
                Some(HomeAction::OpenDetail(widget))
            }
        }
        other => Some(HomeAction::OpenDetail(other)),
    }
}

fn github_card_signed_out(widget: Widget, state: &HomeState) -> bool {
    match widget {
        Widget::GitHubPullRequests => state.github_pull_requests.signed_out(),
        Widget::GitHubNotifications => state.github_notifications.signed_out(),
        Widget::GitHubRepositories => state.github_repositories.signed_out(),
        _ => false,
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
        Widget::Markets => paint_markets_glyph(p, c, 10.5, color),
        Widget::GitHubPullRequests | Widget::GitHubNotifications | Widget::GitHubRepositories => paint_github_glyph(p, c, 10.5, color),
    }
}

fn paint_markets_glyph(p: &egui::Painter, c: Pos2, size: f32, color: Color32) {
    let s = Stroke::new((size * 0.13).clamp(1.1, 1.7), color);
    let k = size / 10.0;
    let at = |x: f32, y: f32| Pos2::new(c.x + x * k, c.y + y * k);
    p.add(egui::Shape::line(vec![at(-5.0, -4.5), at(-5.0, 4.5), at(5.0, 4.5)], s));
    p.add(egui::Shape::line(vec![at(-3.4, 2.2), at(-0.8, -0.5), at(1.2, -1.2), at(4.4, -4.0)], s));
    p.add(egui::Shape::line(vec![at(2.2, -4.0), at(4.4, -4.0), at(4.4, -1.8)], s));
}

fn paint_github_glyph(p: &egui::Painter, c: Pos2, size: f32, color: Color32) {
    let s = Stroke::new((size * 0.12).clamp(1.1, 1.7), color);
    let k = size / 10.0;
    let at = |x: f32, y: f32| Pos2::new(c.x + x * k, c.y + y * k);
    p.circle_stroke(at(-2.4, -2.2), 2.0 * k, s);
    p.circle_stroke(at(-2.4, 2.8), 2.0 * k, s);
    p.circle_stroke(at(2.8, -0.6), 2.0 * k, s);
    p.add(egui::Shape::line(vec![at(-2.4, 0.2), at(-2.4, 0.8)], s));
    p.add(egui::Shape::line(vec![at(-0.4, -2.2), at(0.9, -1.7), at(1.4, -0.9)], s));
}

#[derive(Clone)]
struct MarketRow {
    symbol: String,
    name: String,
    price: f64,
    change: f64,
    currency: String,
    sparkline: Vec<f64>,
}

fn stock_market_row(q: &StockQuote) -> MarketRow {
    MarketRow {
        symbol: q.symbol.trim().to_ascii_uppercase(),
        name: if q.name.trim().is_empty() { q.symbol.trim().to_string() } else { q.name.clone() },
        price: q.price,
        change: q.change_percent,
        currency: q.currency.clone(),
        sparkline: q.sparkline.clone(),
    }
}

fn crypto_market_row(q: &CryptoQuote) -> MarketRow {
    let symbol = if q.symbol.trim().is_empty() { q.id.trim().to_ascii_uppercase() } else { q.symbol.trim().to_ascii_uppercase() };
    MarketRow {
        symbol,
        name: if q.name.trim().is_empty() { q.id.clone() } else { q.name.clone() },
        price: q.price,
        change: q.change_percent_24h,
        currency: "USD".into(),
        sparkline: q.sparkline.clone(),
    }
}

fn preview_market_rows(snapshot: &MarketsSnapshot, max: usize) -> Vec<MarketRow> {
    let mut out = Vec::new();
    let (mut si, mut ci) = (0usize, 0usize);
    while out.len() < max && (si < snapshot.stocks.len() || ci < snapshot.crypto.len()) {
        if si < snapshot.stocks.len() {
            out.push(stock_market_row(&snapshot.stocks[si]));
            si += 1;
        }
        if out.len() >= max {
            break;
        }
        if ci < snapshot.crypto.len() {
            out.push(crypto_market_row(&snapshot.crypto[ci]));
            ci += 1;
        }
    }
    out
}

fn group_thousands(digits: &str) -> String {
    let mut out = String::new();
    let len = digits.len();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn format_market_price(price: f64, currency: &str) -> String {
    if !price.is_finite() {
        return "—".into();
    }
    let abs = price.abs();
    let decimals = if abs > 0.0 && abs < 0.01 {
        6
    } else if abs < 1.0 {
        4
    } else {
        2
    };
    let raw = format!("{:.*}", decimals, abs);
    let (int, frac) = raw.split_once('.').unwrap_or((&raw, ""));
    let grouped = group_thousands(int);
    let body = if frac.is_empty() { grouped } else { format!("{grouped}.{frac}") };
    let sign = if price < 0.0 { "-" } else { "" };
    let currency = currency.trim();
    if currency.is_empty() || currency.eq_ignore_ascii_case("USD") {
        format!("{sign}${body}")
    } else {
        format!("{sign}{body} {currency}")
    }
}

fn format_market_change(change: f64) -> String {
    if !change.is_finite() {
        return "—".into();
    }
    let arrow = if change > 0.0 {
        "▲"
    } else if change < 0.0 {
        "▼"
    } else {
        "•"
    };
    let sign = if change > 0.0 { "+" } else { "" };
    format!("{arrow} {sign}{change:.2}%")
}

fn market_change_color(change: f64, g: &Glass) -> Color32 {
    if change > 0.0 {
        if g.dark {
            Color32::from_rgb(89, 212, 153)
        } else {
            Color32::from_rgb(10, 96, 56)
        }
    } else if change < 0.0 {
        if g.dark {
            Color32::from_rgb(255, 140, 140)
        } else {
            Color32::from_rgb(164, 26, 26)
        }
    } else {
        g.text3
    }
}

fn paint_market_sparkline(p: &egui::Painter, rect: Rect, values: &[f64], color: Color32, g: &Glass) -> bool {
    let values: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if values.len() < 2 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return false;
    }
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for v in &values {
        lo = lo.min(*v);
        hi = hi.max(*v);
    }
    if !lo.is_finite() || !hi.is_finite() {
        return false;
    }
    let _ = g;
    let span = (hi - lo).max(f64::EPSILON);
    let pad = 1.5;
    let count = values.len();
    let pts: Vec<Pos2> = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let x = rect.min.x + rect.width() * (i as f32 / (count - 1) as f32);
            let y = rect.max.y - pad - (((*v - lo) / span) as f32) * (rect.height() - 2.0 * pad);
            Pos2::new(x, y)
        })
        .collect();
    p.add(egui::Shape::line(pts.clone(), Stroke::new(1.5, color)));
    if let Some(last) = pts.last() {
        p.circle_filled(*last, 1.8, color);
    }
    true
}

fn draw_markets_tile(
    ui: &mut Ui,
    g: &Glass,
    index: usize,
    rect: Rect,
    state: &HomeState,
    rec: &mut TileRecords,
    interactive: bool,
) -> Option<HomeAction> {
    let c = content_rect(rect);
    let m = &state.markets;
    if let Some(snapshot) = &m.snapshot {
        let rows = preview_market_rows(snapshot, 3);
        if !rows.is_empty() {
            let row_h = (c.height() / rows.len() as f32).clamp(24.0, 36.0);
            let narrow = c.width() < 250.0;
            let (left_w, right_w) = if narrow { (72.0, 70.0) } else { (130.0, 112.0) };
            for (i, row) in rows.iter().enumerate() {
                let y = c.min.y + i as f32 * row_h;
                let change_color = market_change_color(row.change, g);
                let spark = Rect::from_min_max(
                    Pos2::new(c.min.x + left_w + 4.0, y + 7.0),
                    Pos2::new((c.max.x - right_w - 4.0).max(c.min.x + left_w + 12.0), y + row_h - 7.0),
                );
                let p = ui.painter();
                if i > 0 {
                    p.hline(c.min.x..=c.max.x, y, Stroke::new(1.0, g.track));
                }
                let sf = FontId::proportional(10.5);
                let shown_symbol = elide_text(p, &row.symbol, sf.clone(), left_w - 2.0);
                p.text(Pos2::new(c.min.x, y + 11.0), Align2::LEFT_CENTER, shown_symbol, sf, g.text);
                let nf = FontId::proportional(8.3);
                let shown_name = elide_text(p, &row.name, nf.clone(), left_w - 2.0);
                p.text(Pos2::new(c.min.x, y + 24.0), Align2::LEFT_CENTER, shown_name, nf, g.text3);
                let pf = FontId::proportional(10.5);
                let price = format_market_price(row.price, &row.currency);
                let shown_price = elide_text(p, &price, pf.clone(), right_w);
                p.text(Pos2::new(c.max.x, y + 11.0), Align2::RIGHT_CENTER, shown_price, pf, g.text);
                let cf = FontId::proportional(9.3);
                let change = format_market_change(row.change);
                let shown_change = elide_text(p, &change, cf.clone(), right_w);
                p.text(Pos2::new(c.max.x, y + 24.0), Align2::RIGHT_CENTER, shown_change, cf, change_color);
                if paint_market_sparkline(p, spark, &row.sparkline, change_color, g) {
                    rec.market_sparklines.push(spark);
                }
            }
            return None;
        }
    }
    let (message, retry) = if m.loading {
        (tr("Loading markets…").into_owned(), false)
    } else if let Some(e) = m.error {
        (markets_error_text(e), true)
    } else {
        (tr("No market data yet").into_owned(), true)
    };
    {
        let p = ui.painter();
        let glyph_c = Pos2::new(c.min.x + 10.0, c.min.y + 10.0);
        paint_markets_glyph(p, glyph_c, 20.0, if m.error.is_some() { g.accent_text } else { g.text3 });
        let msg_font = FontId::proportional(11.5);
        let shown = elide_text(p, &message, msg_font.clone(), c.width());
        p.text(
            Pos2::new(c.min.x, c.min.y + 30.0),
            Align2::LEFT_CENTER,
            shown,
            msg_font,
            if m.error.is_some() { g.accent_text } else { g.text2 },
        );
    }
    if !retry {
        return None;
    }
    let label = tr("Retry").into_owned();
    let font = FontId::proportional(10.5);
    let w = ui.painter().layout_no_wrap(label.clone(), font.clone(), g.text).size().x + 26.0;
    let r = Rect::from_min_size(Pos2::new(c.min.x, c.min.y + 50.0), Vec2::new(w, 24.0));
    let clicked = if interactive {
        ui.interact(r, Id::new(("widget-markets-retry", index)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    } else {
        false
    };
    let p = ui.painter();
    p.rect_filled(r, 8.0, g.chrome);
    p.rect_stroke(r, 8.0, Stroke::new(1.0, g.tile_border), StrokeKind::Inside);
    p.text(r.center(), Align2::CENTER_CENTER, label, font, g.text2);
    clicked.then_some(HomeAction::RetryMarkets)
}

fn draw_market_quote_card(ui: &mut Ui, g: &Glass, rec: &mut TileRecords, row: &MarketRow, key: &str, card_w: f32, card_h: f32) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::hover());
    rec.detail_rows.push((key.to_string(), rect));
    let change_color = market_change_color(row.change, g);
    let p = ui.painter();
    paint_glass_card(p, rect, 13.0, g, resp.hovered(), false);
    let left = rect.min.x + 12.0;
    let name_w = (card_w * 0.36).clamp(72.0, 158.0);
    let sf = FontId::proportional(13.0);
    let shown_symbol = elide_text(p, &row.symbol, sf.clone(), name_w);
    p.text(Pos2::new(left, rect.min.y + 21.0), Align2::LEFT_CENTER, shown_symbol, sf, g.text);
    let nf = FontId::proportional(10.5);
    let shown_name = elide_text(p, &row.name, nf.clone(), name_w);
    p.text(Pos2::new(left, rect.min.y + 40.0), Align2::LEFT_CENTER, shown_name, nf, g.text3);
    let right_w = (card_w * 0.29).clamp(76.0, 124.0);
    let right = rect.max.x - 12.0;
    let pf = FontId::proportional(13.0);
    let price = format_market_price(row.price, &row.currency);
    let shown_price = elide_text(p, &price, pf.clone(), right_w);
    p.text(Pos2::new(right, rect.min.y + 21.0), Align2::RIGHT_CENTER, shown_price, pf, g.text);
    let cf = FontId::proportional(11.0);
    let change = format_market_change(row.change);
    let shown_change = elide_text(p, &change, cf.clone(), right_w);
    p.text(Pos2::new(right, rect.min.y + 40.0), Align2::RIGHT_CENTER, shown_change, cf, change_color);
    let spark_left = rect.min.x + name_w + 16.0;
    let spark_right = rect.max.x - right_w - 16.0;
    if spark_right - spark_left >= 24.0 {
        let spark = Rect::from_min_max(Pos2::new(spark_left, rect.min.y + 14.0), Pos2::new(spark_right, rect.max.y - 14.0));
        if paint_market_sparkline(p, spark, &row.sparkline, change_color, g) {
            rec.detail_market_sparklines.push(spark);
        }
    }
}

fn draw_market_cards_grid(ui: &mut Ui, g: &Glass, rec: &mut TileRecords, rows: &[(MarketRow, String)]) {
    let gap = 10.0;
    let width = ui.available_width().max(160.0);
    let card_w = ((width - gap) / 2.0).max(120.0);
    let mut i = 0usize;
    while i < rows.len() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (row, key) in rows.iter().skip(i).take(2) {
                draw_market_quote_card(ui, g, rec, row, key, card_w, 56.0);
            }
        });
        i += 2;
    }
}

fn draw_markets_detail(ui: &mut Ui, g: &Glass, state: &HomeState, rec: &mut TileRecords, action: &mut Option<HomeAction>) {
    let m = &state.markets;
    ui.spacing_mut().item_spacing.y = 8.0;
    let has_data = m.snapshot.as_ref().is_some_and(|s| !s.stocks.is_empty() || !s.crypto.is_empty());
    if has_data {
        let snapshot = m.snapshot.as_ref().unwrap();
        let width = ui.available_width().max(160.0);
        let (hero, _) = ui.allocate_exact_size(Vec2::new(width, 104.0), Sense::hover());
        let refresh_label = tr("Refresh").into_owned();
        let settings_label = tr("Markets settings").into_owned();
        let btn_font = FontId::proportional(11.5);
        let refresh_w = ui.painter().layout_no_wrap(refresh_label.clone(), btn_font.clone(), g.text).size().x + 26.0;
        let settings_w = ui.painter().layout_no_wrap(settings_label.clone(), btn_font.clone(), g.text).size().x + 26.0;
        let settings_rect = Rect::from_min_size(Pos2::new(hero.max.x - 14.0 - settings_w, hero.max.y - 40.0), Vec2::new(settings_w, 28.0));
        let refresh_rect =
            Rect::from_min_size(Pos2::new(settings_rect.min.x - 8.0 - refresh_w, hero.max.y - 40.0), Vec2::new(refresh_w, 28.0));
        let title = tr(widget_label(Widget::Markets)).into_owned();
        let updated = trf("Updated {when}", &[("when", &relative_time(state.now, snapshot.fetched_at))]);
        let warning = m.error.is_some().then(|| tr("Could not refresh · showing cached markets").into_owned());
        {
            let p = ui.painter();
            paint_glass_card(p, hero, 16.0, g, false, true);
            let badge = Rect::from_min_size(Pos2::new(hero.min.x + 14.0, hero.min.y + 14.0), Vec2::splat(44.0));
            p.rect_filled(badge, 13.0, g.accent_soft);
            p.rect_stroke(badge, 13.0, Stroke::new(1.0, g.accent_line), StrokeKind::Inside);
            paint_markets_glyph(p, badge.center(), 24.0, g.accent_text);
            let tx = badge.max.x + 12.0;
            let tf = FontId::proportional(20.0);
            p.text(Pos2::new(tx, hero.min.y + 31.0), Align2::LEFT_CENTER, title, tf, g.text);
            let sf = FontId::proportional(11.0);
            p.text(Pos2::new(tx, hero.min.y + 53.0), Align2::LEFT_CENTER, updated, sf, g.text3);
            if let Some(warning) = &warning {
                let wf = FontId::proportional(10.5);
                let max_w = (hero.max.x - 16.0 - tx).max(80.0);
                let shown = elide_text(p, warning, wf.clone(), max_w);
                p.text(Pos2::new(tx, hero.min.y + 74.0), Align2::LEFT_CENTER, shown, wf, g.accent_text);
            }
        }
        if detail_button_at(ui, g, refresh_rect, &refresh_label, "markets-refresh", true, &mut rec.detail_rows) {
            *action = Some(HomeAction::RetryMarkets);
        }
        if detail_button_at(ui, g, settings_rect, &settings_label, "markets-settings", false, &mut rec.detail_rows) {
            *action = Some(HomeAction::OpenMarketsSettings);
        }
        if !snapshot.stocks.is_empty() {
            detail_section(ui, g, &tr("Stocks"));
            let rows: Vec<(MarketRow, String)> =
                snapshot.stocks.iter().map(|q| (stock_market_row(q), format!("market:stock:{}", q.symbol))).collect();
            draw_market_cards_grid(ui, g, rec, &rows);
        }
        if !snapshot.crypto.is_empty() {
            detail_section(ui, g, &tr("Crypto"));
            let rows: Vec<(MarketRow, String)> =
                snapshot.crypto.iter().map(|q| (crypto_market_row(q), format!("market:crypto:{}", q.id))).collect();
            draw_market_cards_grid(ui, g, rec, &rows);
        }
        return;
    }
    let (icon, message, actions) = if m.loading {
        (
            StateIcon::Loading,
            tr("Loading markets…").into_owned(),
            vec![StateAction::new(tr("Markets settings").into_owned(), "markets-settings", false)],
        )
    } else if let Some(e) = m.error {
        (
            StateIcon::Error,
            markets_error_text(e),
            vec![
                StateAction::new(tr("Retry").into_owned(), "markets-refresh", true),
                StateAction::new(tr("Markets settings").into_owned(), "markets-settings", false),
            ],
        )
    } else {
        (
            StateIcon::Markets,
            tr("No market data yet").into_owned(),
            vec![
                StateAction::new(tr("Retry").into_owned(), "markets-refresh", true),
                StateAction::new(tr("Markets settings").into_owned(), "markets-settings", false),
            ],
        )
    };
    if let Some(clicked) = detail_state_card(ui, g, icon, &message, &actions, &mut rec.detail_rows, &mut rec.detail_state, 226.0) {
        match clicked.as_str() {
            "markets-refresh" => *action = Some(HomeAction::RetryMarkets),
            "markets-settings" => *action = Some(HomeAction::OpenMarketsSettings),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- GitHub widgets

const GITHUB_CARD_ROWS: usize = 3;
const GITHUB_DETAIL_LIMIT: usize = 20;

fn github_widget_loading_key(widget: Widget) -> &'static str {
    match widget {
        Widget::GitHubPullRequests => "Loading GitHub pull requests…",
        Widget::GitHubNotifications => "Loading GitHub notifications…",
        Widget::GitHubRepositories => "Loading GitHub repositories…",
        _ => "Loading…",
    }
}

fn github_widget_empty_key(widget: Widget) -> &'static str {
    match widget {
        Widget::GitHubPullRequests => "No open pull requests",
        Widget::GitHubNotifications => "No unread notifications",
        Widget::GitHubRepositories => "No recently updated repositories",
        _ => "",
    }
}

fn github_pr_card_rows(page: &SearchPage) -> Vec<(String, String)> {
    page.items
        .iter()
        .take(GITHUB_CARD_ROWS)
        .map(|item| {
            let sub = format!("{} #{}", item.repo.trim(), item.number);
            let title = if item.title.trim().is_empty() { sub.clone() } else { item.title.trim().to_string() };
            (title, sub)
        })
        .collect()
}

fn github_notification_card_rows(items: &[NotificationThread]) -> Vec<(String, String)> {
    items
        .iter()
        .take(GITHUB_CARD_ROWS)
        .map(|item| {
            let repo = item.repo.trim();
            let title = if item.title.trim().is_empty() { repo.to_string() } else { item.title.trim().to_string() };
            let sub = if item.reason.trim().is_empty() { repo.to_string() } else { format!("{repo} · {}", item.reason.trim()) };
            (title, sub)
        })
        .collect()
}

fn github_repo_card_subtitle(item: &Repository) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(language) = item.language.as_deref().map(str::trim).filter(|l| !l.is_empty()) {
        parts.push(language.to_string());
    }
    parts.push(format!("★ {}", item.stargazers_count));
    if item.private {
        parts.push(tr("Private").into_owned());
    }
    parts.join(" · ")
}

fn github_repo_card_rows(items: &[Repository]) -> Vec<(String, String)> {
    items.iter().take(GITHUB_CARD_ROWS).map(|item| (item.full_name.trim().to_string(), github_repo_card_subtitle(item))).collect()
}

fn github_time_label(now: i64, raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() {
        return String::new();
    }
    match chrono::DateTime::parse_from_rfc3339(raw) {
        Ok(dt) => relative_time(now, dt.timestamp()),
        Err(_) => raw.to_string(),
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_github_tile_state(
    ui: &mut Ui,
    g: &Glass,
    index: usize,
    rect: Rect,
    widget: Widget,
    icon: StateIcon,
    message: &str,
    retry: Option<GitHubSourceKind>,
    interactive: bool,
) -> Option<HomeAction> {
    let c = content_rect(rect);
    let error = matches!(icon, StateIcon::Error);
    {
        let p = ui.painter();
        paint_state_glyph(p, Pos2::new(c.min.x + 10.0, c.min.y + 10.0), 10.0, icon, g);
        let msg_font = FontId::proportional(11.5);
        let shown = elide_text(p, message, msg_font.clone(), c.width());
        p.text(Pos2::new(c.min.x, c.min.y + 30.0), Align2::LEFT_CENTER, shown, msg_font, if error { g.accent_text } else { g.text2 });
    }
    let kind = retry?;
    let label = tr("Retry").into_owned();
    let font = FontId::proportional(10.5);
    let w = ui.painter().layout_no_wrap(label.clone(), font.clone(), g.text).size().x + 26.0;
    let r = Rect::from_min_size(Pos2::new(c.min.x, c.min.y + 50.0), Vec2::new(w, 24.0));
    let clicked = if interactive {
        ui.interact(r, Id::new(("widget-github-retry", index, widget)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    } else {
        false
    };
    let p = ui.painter();
    p.rect_filled(r, 8.0, g.chrome);
    p.rect_stroke(r, 8.0, Stroke::new(1.0, g.tile_border), StrokeKind::Inside);
    p.text(r.center(), Align2::CENTER_CENTER, label, font, g.text2);
    clicked.then_some(HomeAction::RetryGitHub(kind))
}

#[allow(clippy::too_many_arguments)]
fn draw_github_card<T>(
    ui: &mut Ui,
    g: &Glass,
    index: usize,
    rect: Rect,
    widget: Widget,
    card: &GitHubCard<T>,
    rows: Vec<(String, String)>,
    interactive: bool,
) -> Option<HomeAction> {
    let c = content_rect(rect);
    if card.signed_out() {
        return draw_github_tile_state(
            ui,
            g,
            index,
            rect,
            widget,
            StateIcon::Lock,
            &tr("Sign in to GitHub in Settings → Integrations"),
            None,
            interactive,
        );
    }
    if let Some(err) = &card.error {
        let msg = crate::github_ctl::error_message(err);
        return draw_github_tile_state(ui, g, index, rect, widget, StateIcon::Error, &msg, github_source_kind(widget), interactive);
    }
    if card.data.is_some() {
        if rows.is_empty() {
            return draw_github_tile_state(
                ui,
                g,
                index,
                rect,
                widget,
                StateIcon::GitHub,
                &tr(github_widget_empty_key(widget)),
                None,
                interactive,
            );
        }
        let row_h = (c.height() / rows.len() as f32).clamp(22.0, 38.0);
        for (i, (title, sub)) in rows.iter().enumerate() {
            let y = c.min.y + i as f32 * row_h;
            let p = ui.painter();
            if i > 0 {
                p.hline(c.min.x..=c.max.x, y, Stroke::new(1.0, g.track));
            }
            let tf = FontId::proportional(10.8);
            let shown_title = elide_text(p, title, tf.clone(), c.width());
            p.text(Pos2::new(c.min.x, y + 11.0), Align2::LEFT_CENTER, shown_title, tf, g.text);
            let sf = FontId::proportional(8.5);
            let shown_sub = elide_text(p, sub, sf.clone(), c.width());
            p.text(Pos2::new(c.min.x, y + 25.0), Align2::LEFT_CENTER, shown_sub, sf, g.text3);
        }
        return None;
    }
    if card.loading {
        return draw_github_tile_state(
            ui,
            g,
            index,
            rect,
            widget,
            StateIcon::Loading,
            &tr(github_widget_loading_key(widget)),
            None,
            interactive,
        );
    }
    draw_github_tile_state(
        ui,
        g,
        index,
        rect,
        widget,
        StateIcon::Lock,
        &tr("Sign in to GitHub in Settings → Integrations"),
        None,
        interactive,
    )
}

#[allow(clippy::too_many_arguments)]
fn draw_github_tile(
    ui: &mut Ui,
    g: &Glass,
    index: usize,
    rect: Rect,
    widget: Widget,
    state: &HomeState,
    _rec: &mut TileRecords,
    interactive: bool,
) -> Option<HomeAction> {
    match widget {
        Widget::GitHubPullRequests => {
            let card = &state.github_pull_requests;
            let rows = card.data.as_ref().map(github_pr_card_rows).unwrap_or_default();
            draw_github_card(ui, g, index, rect, widget, card, rows, interactive)
        }
        Widget::GitHubNotifications => {
            let card = &state.github_notifications;
            let rows = card.data.as_ref().map(|items| github_notification_card_rows(items)).unwrap_or_default();
            draw_github_card(ui, g, index, rect, widget, card, rows, interactive)
        }
        Widget::GitHubRepositories => {
            let card = &state.github_repositories;
            let rows = card.data.as_ref().map(|items| github_repo_card_rows(items)).unwrap_or_default();
            draw_github_card(ui, g, index, rect, widget, card, rows, interactive)
        }
        _ => None,
    }
}

struct GitHubDetailItem {
    key: String,
    title: String,
    subtitle: String,
    url: String,
}

fn github_pr_detail_items(page: &SearchPage, now: i64) -> Vec<GitHubDetailItem> {
    page.items
        .iter()
        .take(GITHUB_DETAIL_LIMIT)
        .map(|item| {
            let when = github_time_label(now, &item.updated_at);
            let mut parts = vec![format!("{} #{}", item.repo.trim(), item.number)];
            if !item.author.trim().is_empty() {
                parts.push(item.author.trim().to_string());
            }
            if !when.is_empty() {
                parts.push(when);
            }
            let title =
                if item.title.trim().is_empty() { format!("{} #{}", item.repo.trim(), item.number) } else { item.title.trim().to_string() };
            GitHubDetailItem {
                key: format!("pr:{}:{}", item.repo.trim(), item.number),
                title,
                subtitle: parts.join(" · "),
                url: item.html_url.clone(),
            }
        })
        .collect()
}

fn github_notification_detail_items(items: &[NotificationThread], now: i64) -> Vec<GitHubDetailItem> {
    items
        .iter()
        .enumerate()
        .take(GITHUB_DETAIL_LIMIT)
        .map(|(i, item)| {
            let mut parts = Vec::new();
            if !item.repo.trim().is_empty() {
                parts.push(item.repo.trim().to_string());
            }
            if !item.kind.trim().is_empty() {
                parts.push(item.kind.trim().to_string());
            }
            if !item.reason.trim().is_empty() {
                parts.push(item.reason.trim().to_string());
            }
            let when = github_time_label(now, &item.updated_at);
            if !when.is_empty() {
                parts.push(when);
            }
            let title = if item.title.trim().is_empty() { item.repo.trim().to_string() } else { item.title.trim().to_string() };
            let key = if item.id.trim().is_empty() { format!("index-{i}") } else { item.id.trim().to_string() };
            GitHubDetailItem { key, title, subtitle: parts.join(" · "), url: item.html_url.clone() }
        })
        .collect()
}

fn github_repo_detail_items(items: &[Repository], now: i64) -> Vec<GitHubDetailItem> {
    items
        .iter()
        .take(GITHUB_DETAIL_LIMIT)
        .map(|item| {
            let mut parts = Vec::new();
            if let Some(desc) = item.description.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
                parts.push(desc.to_string());
            }
            if let Some(language) = item.language.as_deref().map(str::trim).filter(|l| !l.is_empty()) {
                parts.push(language.to_string());
            }
            parts.push(format!("★ {}", item.stargazers_count));
            if item.private {
                parts.push(tr("Private").into_owned());
            }
            let _ = now;
            GitHubDetailItem {
                key: format!("repo:{}", item.full_name.trim()),
                title: item.full_name.trim().to_string(),
                subtitle: parts.join(" · "),
                url: item.html_url.clone(),
            }
        })
        .collect()
}

fn detail_github_item(ui: &mut Ui, g: &Glass, rec: &mut TileRecords, item: &GitHubDetailItem) -> (bool, bool) {
    let width = ui.available_width().max(120.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 64.0), Sense::hover());
    let hot = resp.hovered();
    let open_label = tr("Open on GitHub").into_owned();
    let copy_label = tr("Copy URL").into_owned();
    let btn_font = FontId::proportional(11.0);
    let (open_w, copy_w) = {
        let p = ui.painter();
        (
            p.layout_no_wrap(open_label.clone(), btn_font.clone(), g.text).size().x + 24.0,
            p.layout_no_wrap(copy_label.clone(), btn_font.clone(), g.text).size().x + 24.0,
        )
    };
    let copy_rect = Rect::from_min_size(Pos2::new(rect.max.x - 12.0 - copy_w, rect.center().y - 14.0), Vec2::new(copy_w, 28.0));
    let open_rect = Rect::from_min_size(Pos2::new(copy_rect.min.x - 8.0 - open_w, rect.center().y - 14.0), Vec2::new(open_w, 28.0));
    {
        let p = ui.painter();
        paint_glass_card(p, rect, 13.0, g, hot, false);
        let tx = rect.min.x + 14.0;
        let max_w = (open_rect.min.x - 12.0 - tx).max(40.0);
        let tf = FontId::proportional(13.5);
        p.text(Pos2::new(tx, rect.center().y - 8.0), Align2::LEFT_CENTER, elide_text(p, &item.title, tf.clone(), max_w), tf, g.text);
        let sf = FontId::proportional(10.5);
        p.text(Pos2::new(tx, rect.center().y + 10.0), Align2::LEFT_CENTER, elide_text(p, &item.subtitle, sf.clone(), max_w), sf, g.text3);
    }
    let open_key = format!("github-open:{}", item.key);
    let copy_key = format!("github-copy:{}", item.key);
    let open_clicked = detail_button_at(ui, g, open_rect, &open_label, &open_key, true, &mut rec.detail_rows);
    let copy_clicked = detail_button_at(ui, g, copy_rect, &copy_label, &copy_key, false, &mut rec.detail_rows);
    (open_clicked, copy_clicked)
}

#[allow(clippy::too_many_arguments)]
fn draw_github_detail_card<T>(
    ui: &mut Ui,
    g: &Glass,
    widget: Widget,
    kind: GitHubSourceKind,
    card: &GitHubCard<T>,
    items: Vec<GitHubDetailItem>,
    rec: &mut TileRecords,
    action: &mut Option<HomeAction>,
) {
    let signed_out_card = |ui: &mut Ui, rec: &mut TileRecords, action: &mut Option<HomeAction>| {
        let message = tr("Sign in to GitHub in Settings → Integrations").into_owned();
        let actions = [StateAction::new(tr("GitHub settings").into_owned(), "github-settings", true)];
        let clicked = detail_state_card(ui, g, StateIcon::Lock, &message, &actions, &mut rec.detail_rows, &mut rec.detail_state, 226.0);
        if clicked.as_deref() == Some("github-settings") {
            *action = Some(HomeAction::OpenGitHubSettings);
        }
    };
    if card.signed_out() {
        signed_out_card(ui, rec, action);
        return;
    }
    if let Some(err) = &card.error {
        let message = crate::github_ctl::error_message(err);
        let actions = [
            StateAction::new(tr("Retry").into_owned(), "github-retry", true),
            StateAction::new(tr("GitHub settings").into_owned(), "github-settings", false),
        ];
        let clicked = detail_state_card(ui, g, StateIcon::Error, &message, &actions, &mut rec.detail_rows, &mut rec.detail_state, 226.0);
        match clicked.as_deref() {
            Some("github-retry") => *action = Some(HomeAction::RetryGitHub(kind)),
            Some("github-settings") => *action = Some(HomeAction::OpenGitHubSettings),
            _ => {}
        }
        return;
    }
    if card.data.is_some() {
        if items.is_empty() {
            let message = tr(github_widget_empty_key(widget)).into_owned();
            let actions = [StateAction::new(tr("Refresh").into_owned(), "github-refresh", true)];
            let clicked =
                detail_state_card(ui, g, StateIcon::GitHub, &message, &actions, &mut rec.detail_rows, &mut rec.detail_state, 226.0);
            if clicked.as_deref() == Some("github-refresh") {
                *action = Some(HomeAction::RetryGitHub(kind));
            }
            return;
        }
        let width = ui.available_width().max(160.0);
        let (bar, _) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::hover());
        let refresh_label = tr("Refresh").into_owned();
        let btn_font = FontId::proportional(11.5);
        let btn_w = ui.painter().layout_no_wrap(refresh_label.clone(), btn_font.clone(), g.text).size().x + 28.0;
        let refresh_rect = Rect::from_min_size(Pos2::new(bar.max.x - btn_w, bar.min.y + 2.0), Vec2::new(btn_w, 28.0));
        if detail_button_at(ui, g, refresh_rect, &refresh_label, "github-refresh", false, &mut rec.detail_rows) {
            *action = Some(HomeAction::RetryGitHub(kind));
        }
        for item in &items {
            let (open, copy) = detail_github_item(ui, g, rec, item);
            if open {
                *action = Some(HomeAction::OpenGitHubUrl(item.url.clone()));
            } else if copy {
                *action = Some(HomeAction::CopyGitHubUrl(item.url.clone()));
            }
        }
        return;
    }
    if card.loading {
        let message = tr(github_widget_loading_key(widget)).into_owned();
        detail_state_card(ui, g, StateIcon::Loading, &message, &[], &mut rec.detail_rows, &mut rec.detail_state, 226.0);
        return;
    }
    signed_out_card(ui, rec, action);
}

fn draw_github_detail(ui: &mut Ui, g: &Glass, state: &HomeState, widget: Widget, rec: &mut TileRecords, action: &mut Option<HomeAction>) {
    let Some(kind) = github_source_kind(widget) else { return };
    match widget {
        Widget::GitHubPullRequests => {
            let card = &state.github_pull_requests;
            let items = card.data.as_ref().map(|page| github_pr_detail_items(page, state.now)).unwrap_or_default();
            draw_github_detail_card(ui, g, widget, kind, card, items, rec, action);
        }
        Widget::GitHubNotifications => {
            let card = &state.github_notifications;
            let items = card.data.as_ref().map(|threads| github_notification_detail_items(threads, state.now)).unwrap_or_default();
            draw_github_detail_card(ui, g, widget, kind, card, items, rec, action);
        }
        Widget::GitHubRepositories => {
            let card = &state.github_repositories;
            let items = card.data.as_ref().map(|repos| github_repo_detail_items(repos, state.now)).unwrap_or_default();
            draw_github_detail_card(ui, g, widget, kind, card, items, rec, action);
        }
        _ => {}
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
    paint_activity_ring(p, center, radius, 5.0, fraction, g);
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

#[derive(Clone, Copy)]
enum StateIcon {
    Weather,
    Markets,
    GitHub,
    Calendar,
    Media,
    Notes,
    Chat,
    Activity,
    Error,
    Loading,
    Lock,
}

fn paint_state_glyph(p: &egui::Painter, c: Pos2, r: f32, icon: StateIcon, g: &Glass) {
    let color = g.accent_text;
    let s = Stroke::new(1.7, color);
    match icon {
        StateIcon::Weather => paint_weather_glyph(p, c, r * 2.3, WeatherCondition::PartlyCloudy, g),
        StateIcon::Markets => paint_markets_glyph(p, c, r * 1.5, color),
        StateIcon::GitHub => paint_github_glyph(p, c, r * 1.5, color),
        StateIcon::Calendar => {
            let rect = Rect::from_center_size(c, Vec2::new(r * 2.0, r * 1.75));
            p.rect_stroke(rect, 2.5, s, StrokeKind::Inside);
            p.line_segment([Pos2::new(rect.min.x, rect.min.y + r * 0.55), Pos2::new(rect.max.x, rect.min.y + r * 0.55)], s);
            p.line_segment([Pos2::new(c.x - r * 0.5, rect.min.y - r * 0.3), Pos2::new(c.x - r * 0.5, rect.min.y + r * 0.2)], s);
            p.line_segment([Pos2::new(c.x + r * 0.5, rect.min.y - r * 0.3), Pos2::new(c.x + r * 0.5, rect.min.y + r * 0.2)], s);
        }
        StateIcon::Media => {
            p.add(egui::Shape::convex_polygon(
                vec![Pos2::new(c.x - r * 0.55, c.y - r * 0.8), Pos2::new(c.x - r * 0.55, c.y + r * 0.8), Pos2::new(c.x + r * 0.85, c.y)],
                color,
                Stroke::NONE,
            ));
        }
        StateIcon::Notes => paint_note_glyph(p, c, r * 0.72, color),
        StateIcon::Chat => paint_chat_glyph(p, c, r * 0.78, color),
        StateIcon::Activity => {
            p.circle_stroke(c, r * 0.82, Stroke::new(1.8, g.track));
            let steps = 18usize;
            for i in 0..steps {
                let a0 = -std::f32::consts::FRAC_PI_2 + 0.62 * std::f32::consts::TAU * i as f32 / steps as f32;
                let a1 = -std::f32::consts::FRAC_PI_2 + 0.62 * std::f32::consts::TAU * (i + 1) as f32 / steps as f32;
                p.line_segment(
                    [
                        Pos2::new(c.x + r * 0.82 * a0.cos(), c.y + r * 0.82 * a0.sin()),
                        Pos2::new(c.x + r * 0.82 * a1.cos(), c.y + r * 0.82 * a1.sin()),
                    ],
                    Stroke::new(2.0, lerp_color(g.accent, g.purple, i as f32 / steps as f32)),
                );
            }
        }
        StateIcon::Error => {
            let pts = vec![
                Pos2::new(c.x, c.y - r * 0.95),
                Pos2::new(c.x + r * 0.95, c.y + r * 0.75),
                Pos2::new(c.x - r * 0.95, c.y + r * 0.75),
                Pos2::new(c.x, c.y - r * 0.95),
            ];
            p.add(egui::Shape::line(pts, s));
            p.line_segment([Pos2::new(c.x, c.y - r * 0.32), Pos2::new(c.x, c.y + r * 0.25)], s);
            p.circle_filled(Pos2::new(c.x, c.y + r * 0.53), 1.4, color);
        }
        StateIcon::Loading => {
            p.circle_stroke(c, r * 0.78, Stroke::new(1.6, g.track));
            for i in 0..3 {
                let a = i as f32 * std::f32::consts::TAU / 3.0;
                let p0 = Pos2::new(c.x + r * 0.78 * a.cos(), c.y + r * 0.78 * a.sin());
                let p1 = Pos2::new(c.x + r * 0.78 * (a + 0.6).cos(), c.y + r * 0.78 * (a + 0.6).sin());
                p.line_segment([p0, p1], Stroke::new(1.9, lerp_color(g.accent, g.purple, i as f32 / 3.0)));
            }
        }
        StateIcon::Lock => {
            let body = Rect::from_center_size(Pos2::new(c.x, c.y + r * 0.28), Vec2::new(r * 1.45, r * 1.1));
            p.rect_stroke(body, 2.5, s, StrokeKind::Inside);
            p.add(egui::Shape::line(
                vec![
                    Pos2::new(c.x - r * 0.48, c.y - r * 0.18),
                    Pos2::new(c.x - r * 0.48, c.y - r * 0.62),
                    Pos2::new(c.x, c.y - r * 0.86),
                    Pos2::new(c.x + r * 0.48, c.y - r * 0.62),
                    Pos2::new(c.x + r * 0.48, c.y - r * 0.18),
                ],
                s,
            ));
        }
    }
}

struct StateAction {
    label: String,
    key: String,
    accent: bool,
}

impl StateAction {
    fn new(label: impl Into<String>, key: &str, accent: bool) -> Self {
        StateAction { label: label.into(), key: key.to_string(), accent }
    }
}

fn paint_detail_pill(p: &egui::Painter, rect: Rect, g: &Glass, label: &str, font: FontId, accent: bool, hot: bool) {
    if accent {
        let fill = if hot { g.accent.gamma_multiply(1.12) } else { g.accent };
        p.rect_filled(rect, 10.0, fill);
        p.rect_stroke(rect, 10.0, Stroke::new(1.0, Color32::from_white_alpha(36)), StrokeKind::Inside);
        p.text(rect.center(), Align2::CENTER_CENTER, label, font, g.accent_ink);
    } else {
        p.rect_filled(rect, 10.0, if hot { g.chrome_hover } else { g.chrome });
        p.rect_stroke(rect, 10.0, Stroke::new(1.0, if hot { g.tile_border_hot } else { g.tile_border }), StrokeKind::Inside);
        p.text(rect.center(), Align2::CENTER_CENTER, label, font, g.text);
    }
}

fn detail_button_at(ui: &mut Ui, g: &Glass, rect: Rect, label: &str, key: &str, accent: bool, rows: &mut Vec<(String, Rect)>) -> bool {
    let resp = ui.interact(rect, Id::new(("detail-button", key)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let resp = resp.on_hover_text(label);
    let hot = resp.hovered() || resp.is_pointer_button_down_on();
    paint_detail_pill(ui.painter(), rect, g, label, FontId::proportional(12.5), accent, hot);
    rows.push((key.to_string(), rect));
    resp.clicked()
}

#[allow(clippy::too_many_arguments)]
fn detail_state_card(
    ui: &mut Ui,
    g: &Glass,
    icon: StateIcon,
    message: &str,
    actions: &[StateAction],
    rows: &mut Vec<(String, Rect)>,
    state_hook: &mut Option<Rect>,
    height: f32,
) -> Option<String> {
    let width = ui.available_width().max(160.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    *state_hook = Some(rect);
    let cx = rect.center().x;
    let icon_y = rect.min.y + if actions.is_empty() { height * 0.34 } else { 52.0 };
    let icon_r = 24.0;
    let msg_y = icon_y + icon_r + 20.0;
    {
        let p = ui.painter();
        paint_glass_card(p, rect, 16.0, g, false, true);
        p.circle_filled(Pos2::new(cx, icon_y), icon_r, g.accent_soft);
        p.circle_stroke(Pos2::new(cx, icon_y), icon_r, Stroke::new(1.0, g.accent_line));
        paint_state_glyph(p, Pos2::new(cx, icon_y), icon_r * 0.42, icon, g);
        let font = FontId::proportional(14.0);
        let shown = elide_text(p, message, font.clone(), (rect.width() - 36.0).max(40.0));
        p.text(Pos2::new(cx, msg_y), Align2::CENTER_CENTER, shown, font, g.text);
    }
    if actions.is_empty() {
        return None;
    }
    let font = FontId::proportional(12.5);
    let sizes: Vec<f32> = {
        let p = ui.painter();
        actions.iter().map(|a| p.layout_no_wrap(a.label.clone(), font.clone(), g.text).size().x + 34.0).collect()
    };
    let gap = 10.0;
    let total: f32 = sizes.iter().sum::<f32>() + gap * actions.len().saturating_sub(1) as f32;
    let mut x = (cx - total / 2.0).max(rect.min.x + 12.0);
    let y = rect.max.y - 50.0;
    let mut clicked = None;
    for (i, a) in actions.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(sizes[i], 34.0));
        x += sizes[i] + gap;
        if detail_button_at(ui, g, r, &a.label, &a.key, a.accent, rows) {
            clicked = Some(a.key.clone());
        }
    }
    clicked
}

fn detail_subtitle(widget: Widget, state: &HomeState) -> String {
    match widget {
        Widget::Weather => {
            let city = state.weather.city.trim();
            if !city.is_empty() {
                city.to_string()
            } else if state.weather.weather.is_some() {
                tr("Next 24 hours").into_owned()
            } else {
                String::new()
            }
        }
        Widget::NowPlaying => state
            .media
            .as_ref()
            .map(|m| if !m.artist.trim().is_empty() { m.artist.trim().to_string() } else { m.album.trim().to_string() })
            .unwrap_or_default(),
        Widget::MySchedule => {
            if state.calendar.status == Some(AccessStatus::Authorized) {
                let count = upcoming_events(&state.calendar.events, state.now).len();
                if count > 0 {
                    trf("{n} upcoming events", &[("n", &count.to_string())])
                } else {
                    tr("No upcoming events").into_owned()
                }
            } else {
                String::new()
            }
        }
        Widget::NextEvent => upcoming_events(&state.calendar.events, state.now)
            .first()
            .map(|e| day_label(local_date(e.start), state.now))
            .unwrap_or_default(),
        Widget::Notes => {
            if !state.notes.pinned.is_empty() {
                tr("Pinned").into_owned()
            } else if !state.notes.recent.is_empty() {
                tr("Recent").into_owned()
            } else {
                String::new()
            }
        }
        Widget::RecentChats => {
            state.chats.first().map(|c| trf("Last answer · {when}", &[("when", &relative_time(state.now, c.updated))])).unwrap_or_default()
        }
        Widget::Activity => tr("Last 7 days").into_owned(),
        Widget::Markets => {
            let m = &state.markets;
            if let Some(snapshot) = &m.snapshot {
                trf("Updated {when}", &[("when", &relative_time(state.now, snapshot.fetched_at))])
            } else if m.loading {
                tr("Loading…").into_owned()
            } else if let Some(e) = m.error {
                markets_error_text(e)
            } else {
                String::new()
            }
        }
        Widget::GitHubPullRequests => github_card_subtitle(&state.github_pull_requests),
        Widget::GitHubNotifications => github_card_subtitle(&state.github_notifications),
        Widget::GitHubRepositories => github_card_subtitle(&state.github_repositories),
        Widget::RecentCommand => String::new(),
    }
}

fn github_card_subtitle<T>(card: &GitHubCard<T>) -> String {
    if card.signed_out() {
        tr("Not signed in").into_owned()
    } else if card.data.is_none() && card.loading {
        tr("Loading…").into_owned()
    } else if card.data.is_none() {
        card.error.as_ref().map(crate::github_ctl::error_message).unwrap_or_default()
    } else {
        String::new()
    }
}

fn detail_header(ui: &mut Ui, g: &Glass, detail: Widget, state: &HomeState, rows: &mut Vec<(String, Rect)>) -> bool {
    let width = ui.available_width().max(160.0);
    let (header_rect, _) = ui.allocate_exact_size(Vec2::new(width, 46.0), Sense::hover());
    let label = tr("Back").into_owned();
    let font = FontId::proportional(12.5);
    let text_w = ui.painter().layout_no_wrap(label.clone(), font.clone(), g.text).size().x;
    let back_rect = Rect::from_min_size(Pos2::new(header_rect.min.x, header_rect.center().y - 15.0), Vec2::new(text_w + 38.0, 30.0));
    let resp = ui.interact(back_rect, Id::new(("detail-back", detail)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label.as_str()));
    let resp = resp.on_hover_text(label.as_str());
    let hot = resp.hovered() || resp.is_pointer_button_down_on();
    let title = tr(widget_label(detail)).into_owned();
    let subtitle = detail_subtitle(detail, state);
    {
        let p = ui.painter();
        p.rect_filled(back_rect, 10.0, if hot { g.chrome_hover } else { g.chrome });
        p.rect_stroke(back_rect, 10.0, Stroke::new(1.0, if hot { g.tile_border_hot } else { g.tile_border }), StrokeKind::Inside);
        let c = Pos2::new(back_rect.min.x + 14.0, back_rect.center().y);
        let arrow = vec![Pos2::new(c.x + 2.5, c.y - 4.2), Pos2::new(c.x - 1.8, c.y), Pos2::new(c.x + 2.5, c.y + 4.2)];
        p.add(egui::Shape::line(arrow, Stroke::new(1.5, g.text)));
        p.text(Pos2::new(back_rect.min.x + 24.0, back_rect.center().y), Align2::LEFT_CENTER, label.as_str(), font, g.text);

        let badge = Rect::from_center_size(Pos2::new(back_rect.max.x + 28.0, header_rect.center().y), Vec2::splat(34.0));
        p.rect_filled(badge, 11.0, g.accent_soft);
        p.rect_stroke(badge, 11.0, Stroke::new(1.0, g.accent_line), StrokeKind::Inside);
        paint_tile_icon(p, detail, badge.center(), g.accent_text);
        let title_x = badge.max.x + 10.0;
        let max_w = (header_rect.max.x - title_x).max(40.0);
        let tf = FontId::proportional(17.0);
        let shown_title = elide_text(p, &title, tf.clone(), max_w);
        if subtitle.is_empty() {
            p.text(Pos2::new(title_x, header_rect.center().y), Align2::LEFT_CENTER, shown_title, tf, g.text);
        } else {
            p.text(Pos2::new(title_x, header_rect.center().y - 8.0), Align2::LEFT_CENTER, shown_title, tf, g.text);
            let sf = FontId::proportional(10.5);
            let shown_sub = elide_text(p, &subtitle, sf.clone(), max_w);
            p.text(Pos2::new(title_x, header_rect.center().y + 10.0), Align2::LEFT_CENTER, shown_sub, sf, g.text3);
        }
    }
    rows.push(("back".to_string(), back_rect));
    resp.clicked()
}

#[allow(clippy::too_many_arguments)]
fn draw_detail(
    ui: &mut Ui,
    pal: &Palette,
    dark: bool,
    shell: Rect,
    state: &HomeState,
    detail: Widget,
    rec: &mut TileRecords,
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
        paint_gradient_rect(p, panel, 18.0, Color32::TRANSPARENT, g.accent_glow);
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
        if detail_header(ui, &g, detail, state, &mut rec.detail_rows) {
            action = Some(HomeAction::CloseDetail);
        }
        ui.add_space(2.0);
        egui::ScrollArea::vertical().id_salt(("widget-detail-scroll", detail.id())).auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 10.0);
            match detail {
                Widget::Notes => draw_notes_detail(ui, &g, state, rec, &mut action),
                Widget::RecentChats => draw_chats_detail(ui, &g, state, rec, &mut action),
                Widget::Weather => draw_weather_detail(ui, &g, state, rec, &mut action),
                Widget::Markets => draw_markets_detail(ui, &g, state, rec, &mut action),
                Widget::GitHubPullRequests | Widget::GitHubNotifications | Widget::GitHubRepositories => {
                    draw_github_detail(ui, &g, state, detail, rec, &mut action)
                }
                Widget::MySchedule => draw_schedule_detail(ui, &g, state, rec, &mut action),
                Widget::NextEvent => draw_next_event_detail(ui, &g, state, rec, &mut action),
                Widget::NowPlaying => draw_now_playing_detail(ui, &g, state, rec, &mut action),
                Widget::Activity => draw_activity_detail(ui, &g, state, rec, &mut action),
                Widget::RecentCommand => {}
            }
        });
    });
    action
}

fn paint_pin_glyph(p: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    p.circle_filled(Pos2::new(c.x, c.y - r * 0.32), r * 0.42, color);
    p.line_segment([Pos2::new(c.x - r * 0.38, c.y - r * 0.02), Pos2::new(c.x + r * 0.38, c.y - r * 0.02)], Stroke::new(1.6, color));
    p.line_segment([Pos2::new(c.x, c.y + r * 0.1), Pos2::new(c.x, c.y + r)], Stroke::new(1.6, color));
}

fn paint_chevron_right(p: &egui::Painter, c: Pos2, color: Color32) {
    p.add(egui::Shape::line(
        vec![Pos2::new(c.x - 2.6, c.y - 4.2), Pos2::new(c.x + 1.6, c.y), Pos2::new(c.x - 2.6, c.y + 4.2)],
        Stroke::new(1.5, color),
    ));
}

fn detail_note_card(ui: &mut Ui, g: &Glass, title: &str, sub: &str, pinned: bool, key: &str, rows: &mut Vec<(String, Rect)>) -> bool {
    let width = ui.available_width().max(120.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 54.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hot = resp.hovered() || resp.is_pointer_button_down_on();
    {
        let p = ui.painter();
        paint_glass_card(p, rect, 13.0, g, hot, false);
        let badge = Rect::from_center_size(Pos2::new(rect.min.x + 27.0, rect.center().y), Vec2::splat(30.0));
        p.rect_filled(badge, 9.0, if pinned { g.accent_soft } else { g.chrome });
        p.rect_stroke(badge, 9.0, Stroke::new(1.0, if pinned { g.accent_line } else { g.tile_border }), StrokeKind::Inside);
        let ink = if pinned { g.accent_text } else { g.text2 };
        if pinned {
            paint_pin_glyph(p, badge.center(), 8.0, ink);
        } else {
            paint_note_glyph(p, badge.center(), 7.8, ink);
        }
        let tx = badge.max.x + 12.0;
        let max_w = (rect.max.x - 16.0 - tx).max(30.0);
        if sub.is_empty() {
            let tf = FontId::proportional(13.5);
            p.text(Pos2::new(tx, rect.center().y), Align2::LEFT_CENTER, elide_text(p, title, tf.clone(), max_w), tf, g.text);
        } else {
            let tf = FontId::proportional(13.5);
            p.text(Pos2::new(tx, rect.center().y - 8.0), Align2::LEFT_CENTER, elide_text(p, title, tf.clone(), max_w), tf, g.text);
            let sf = FontId::proportional(10.5);
            p.text(Pos2::new(tx, rect.center().y + 9.0), Align2::LEFT_CENTER, elide_text(p, sub, sf.clone(), max_w), sf, g.text3);
        }
    }
    rows.push((key.to_string(), rect));
    resp.clicked()
}

fn detail_chat_card(ui: &mut Ui, g: &Glass, title: &str, sub: &str, key: &str, rows: &mut Vec<(String, Rect)>) -> bool {
    let width = ui.available_width().max(120.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 58.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hot = resp.hovered() || resp.is_pointer_button_down_on();
    {
        let p = ui.painter();
        paint_glass_card(p, rect, 13.0, g, hot, false);
        let badge = Rect::from_center_size(Pos2::new(rect.min.x + 27.0, rect.center().y), Vec2::splat(30.0));
        p.rect_filled(badge, 9.0, g.accent_soft);
        p.rect_stroke(badge, 9.0, Stroke::new(1.0, g.accent_line), StrokeKind::Inside);
        paint_chat_glyph(p, badge.center(), 7.8, g.accent_text);
        let tx = badge.max.x + 12.0;
        let max_w = (rect.max.x - 34.0 - tx).max(30.0);
        let tf = FontId::proportional(13.5);
        p.text(Pos2::new(tx, rect.center().y - 8.0), Align2::LEFT_CENTER, elide_text(p, title, tf.clone(), max_w), tf, g.text);
        if !sub.is_empty() {
            let sf = FontId::proportional(10.5);
            p.text(Pos2::new(tx, rect.center().y + 9.0), Align2::LEFT_CENTER, elide_text(p, sub, sf.clone(), max_w), sf, g.text3);
        }
        paint_chevron_right(p, Pos2::new(rect.max.x - 18.0, rect.center().y), if hot { g.text2 } else { g.text3 });
    }
    rows.push((key.to_string(), rect));
    resp.clicked()
}

fn draw_notes_detail(ui: &mut Ui, g: &Glass, state: &HomeState, rec: &mut TileRecords, action: &mut Option<HomeAction>) {
    if state.notes.pinned.is_empty() && state.notes.recent.is_empty() {
        let message = tr("No notes yet").into_owned();
        let button = tr("Open Notes").into_owned();
        let clicked = detail_state_card(
            ui,
            g,
            StateIcon::Notes,
            &message,
            &[StateAction::new(button, "open-notes", true)],
            &mut rec.detail_rows,
            &mut rec.detail_state,
            226.0,
        );
        if clicked.as_deref() == Some("open-notes") {
            *action = Some(HomeAction::OpenNotes);
        }
        return;
    }
    if !state.notes.pinned.is_empty() {
        detail_section(ui, g, &tr("Pinned"));
        for note in &state.notes.pinned {
            let sub = relative_time(state.now, note.modified);
            if detail_note_card(ui, g, &note.title, &sub, true, &format!("note:{}", note.id), &mut rec.detail_rows) {
                *action = Some(HomeAction::OpenNote(note.id.clone()));
            }
        }
    }
    if !state.notes.recent.is_empty() {
        detail_section(ui, g, &tr("Recent"));
        for note in &state.notes.recent {
            let sub = relative_time(state.now, note.modified);
            if detail_note_card(ui, g, &note.title, &sub, false, &format!("note:{}", note.id), &mut rec.detail_rows) {
                *action = Some(HomeAction::OpenNote(note.id.clone()));
            }
        }
    }
}

fn draw_chats_detail(ui: &mut Ui, g: &Glass, state: &HomeState, rec: &mut TileRecords, action: &mut Option<HomeAction>) {
    if state.chats.is_empty() {
        let message = tr("No recent chats").into_owned();
        detail_state_card(ui, g, StateIcon::Chat, &message, &[], &mut rec.detail_rows, &mut rec.detail_state, 226.0);
        return;
    }
    detail_section(ui, g, &tr("Recent chats"));
    for chat in &state.chats {
        let sub = relative_time(state.now, chat.updated);
        if detail_chat_card(ui, g, &chat.title, &sub, &format!("chat:{}", chat.id), &mut rec.detail_rows) {
            *action = Some(HomeAction::OpenChat(chat.id.clone()));
        }
    }
}

fn unit_symbol(unit: TemperatureUnit) -> &'static str {
    match unit {
        TemperatureUnit::Celsius => "°C",
        TemperatureUnit::Fahrenheit => "°F",
    }
}

fn paint_chip_right(p: &egui::Painter, right: f32, y: f32, label: &str, g: &Glass, accent: bool) -> (Rect, f32) {
    let font = FontId::proportional(9.5);
    let text_w = p.layout_no_wrap(label.to_string(), font.clone(), g.text).size().x;
    let w = text_w + 16.0;
    let rect = Rect::from_min_size(Pos2::new(right - w, y), Vec2::new(w, 20.0));
    p.rect_filled(rect, 8.0, if accent { g.accent_soft } else { g.chrome });
    p.rect_stroke(rect, 8.0, Stroke::new(1.0, if accent { g.accent_line } else { g.tile_border }), StrokeKind::Inside);
    p.text(rect.center(), Align2::CENTER_CENTER, label, font, if accent { g.accent_text } else { g.text2 });
    (rect, w)
}

fn draw_weather_detail(ui: &mut Ui, g: &Glass, state: &HomeState, rec: &mut TileRecords, action: &mut Option<HomeAction>) {
    let w = &state.weather;
    if let Some(weather) = &w.weather {
        let width = ui.available_width().max(160.0);
        let (hero, _) = ui.allocate_exact_size(Vec2::new(width, 136.0), Sense::hover());
        let settings_label = tr("Weather settings").into_owned();
        let btn_font = FontId::proportional(11.5);
        let btn_w = ui.painter().layout_no_wrap(settings_label.clone(), btn_font.clone(), g.text).size().x + 26.0;
        let settings_rect = Rect::from_min_size(Pos2::new(hero.max.x - 14.0 - btn_w, hero.min.y + 12.0), Vec2::new(btn_w, 28.0));
        let temp = format!("{}{}", weather.current.temperature.round() as i32, unit_symbol(weather.unit));
        let condition = tr(condition_key(weather.current.condition)).into_owned();
        let city = w.city.trim().to_string();
        let (high, low) = weather_range(weather);
        let high_label = trf("High {n}°", &[("n", &(high.round() as i32).to_string())]);
        let low_label = trf("Low {n}°", &[("n", &(low.round() as i32).to_string())]);
        let warning = w.error.is_some().then(|| tr("Could not refresh · showing cached weather").into_owned());
        {
            let p = ui.painter();
            paint_glass_card(p, hero, 16.0, g, false, true);
            paint_weather_glyph(p, Pos2::new(hero.min.x + 62.0, hero.min.y + 72.0), 82.0, weather.current.condition, g);
            let tx = hero.min.x + 122.0;
            p.text(Pos2::new(tx, hero.min.y + 49.0), Align2::LEFT_CENTER, temp, FontId::proportional(42.0), g.text);
            p.text(Pos2::new(tx + 2.0, hero.min.y + 83.0), Align2::LEFT_CENTER, condition, FontId::proportional(14.0), g.text2);
            if !city.is_empty() {
                p.text(Pos2::new(tx + 2.0, hero.min.y + 105.0), Align2::LEFT_CENTER, city, FontId::proportional(11.5), g.text3);
            }
            let (_, low_w) = paint_chip_right(p, hero.max.x - 14.0, hero.max.y - 42.0, &low_label, g, false);
            let _ = paint_chip_right(p, hero.max.x - 14.0 - low_w - 6.0, hero.max.y - 42.0, &high_label, g, false);
            if let Some(warning) = &warning {
                paint_chip_right(p, hero.max.x - 14.0, hero.max.y - 68.0, warning, g, true);
            }
        }
        if detail_button_at(ui, g, settings_rect, &settings_label, "weather-settings", false, &mut rec.detail_rows) {
            *action = Some(HomeAction::OpenWeatherSettings);
        }

        detail_section(ui, g, &tr("Next 24 hours"));
        let empty_message = tr("No hourly forecast").into_owned();
        if weather.hourly.is_empty() {
            let width = ui.available_width().max(160.0);
            let (card, _) = ui.allocate_exact_size(Vec2::new(width, 62.0), Sense::hover());
            let p = ui.painter();
            paint_glass_card(p, card, 12.0, g, false, false);
            p.text(card.center(), Align2::CENTER_CENTER, empty_message, FontId::proportional(12.5), g.text3);
            return;
        }
        let hourly = &weather.hourly;
        egui::ScrollArea::horizontal().id_salt("widget-weather-hourly").auto_shrink([false, true]).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
                for (i, hour) in hourly.iter().enumerate() {
                    let (card, _) = ui.allocate_exact_size(Vec2::new(76.0, 96.0), Sense::hover());
                    rec.detail_hourly.push(card);
                    let hot = i == 0;
                    let p = ui.painter();
                    paint_glass_card(p, card, 12.0, g, false, hot);
                    if hot {
                        p.rect_stroke(card, 12.0, Stroke::new(1.0, g.accent_line), StrokeKind::Inside);
                    }
                    let time_label = hour_label(weather, hour.time);
                    let tf = FontId::proportional(9.5);
                    p.text(
                        Pos2::new(card.center().x, card.min.y + 13.0),
                        Align2::CENTER_CENTER,
                        elide_text(p, &time_label, tf.clone(), card.width() - 8.0),
                        tf,
                        if hot { g.accent_text } else { g.text2 },
                    );
                    paint_weather_glyph(p, Pos2::new(card.center().x, card.min.y + 38.0), 26.0, hour.condition, g);
                    let temp_label = format!("{}°", hour.temperature.round() as i32);
                    p.text(
                        Pos2::new(card.center().x, card.min.y + 61.0),
                        Align2::CENTER_CENTER,
                        temp_label,
                        FontId::proportional(14.0),
                        g.text,
                    );
                    let cond = tr(condition_key(hour.condition));
                    let cf = FontId::proportional(8.0);
                    p.text(
                        Pos2::new(card.center().x, card.min.y + 81.0),
                        Align2::CENTER_CENTER,
                        elide_text(p, cond.as_ref(), cf.clone(), card.width() - 8.0),
                        cf,
                        if hot { g.accent_text } else { g.text3 },
                    );
                }
            });
        });
        return;
    }
    let (icon, message, actions) = if w.loading {
        (
            StateIcon::Loading,
            tr("Loading weather…").into_owned(),
            vec![StateAction::new(tr("Weather settings").into_owned(), "weather-settings", false)],
        )
    } else if let Some(e) = w.error {
        (
            StateIcon::Error,
            weather_error_text(e),
            vec![
                StateAction::new(tr("Retry").into_owned(), "weather-retry", true),
                StateAction::new(tr("Weather settings").into_owned(), "weather-settings", false),
            ],
        )
    } else if !w.city.trim().is_empty() && !w.configured {
        (
            StateIcon::Weather,
            tr("Save the city in Settings to load the weather").into_owned(),
            vec![StateAction::new(tr("Weather settings").into_owned(), "weather-settings", false)],
        )
    } else {
        (
            StateIcon::Weather,
            tr("Set a city in Settings to see the weather").into_owned(),
            vec![StateAction::new(tr("Weather settings").into_owned(), "weather-settings", false)],
        )
    };
    if let Some(clicked) = detail_state_card(ui, g, icon, &message, &actions, &mut rec.detail_rows, &mut rec.detail_state, 226.0) {
        match clicked.as_str() {
            "weather-retry" => *action = Some(HomeAction::RetryWeather),
            "weather-settings" => *action = Some(HomeAction::OpenWeatherSettings),
            _ => {}
        }
    }
}

fn draw_meta_chip(p: &egui::Painter, x: f32, y: f32, max_w: f32, label: &str, g: &Glass, accent: bool) -> f32 {
    if max_w < 24.0 || label.is_empty() {
        return 0.0;
    }
    let font = FontId::proportional(9.5);
    let full_w = p.layout_no_wrap(label.to_string(), font.clone(), g.text).size().x;
    let w = (full_w + 16.0).min(max_w);
    let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 20.0));
    p.rect_filled(rect, 8.0, if accent { g.accent_soft } else { g.chrome });
    p.rect_stroke(rect, 8.0, Stroke::new(1.0, if accent { g.accent_line } else { g.tile_border }), StrokeKind::Inside);
    let shown = elide_text(p, label, font.clone(), (w - 14.0).max(4.0));
    p.text(rect.center(), Align2::CENTER_CENTER, shown, font, if accent { g.accent_text } else { g.text2 });
    w + 6.0
}

fn detail_day_header(ui: &mut Ui, g: &Glass, date: chrono::NaiveDate, now: i64, heading: &str) {
    let width = ui.available_width().max(120.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::hover());
    let today = date == local_date(now);
    let wd = weekday_abbr(date);
    let day = date.format("%-d").to_string();
    let p = ui.painter();
    let badge = Rect::from_min_size(Pos2::new(rect.min.x, rect.center().y - 11.0), Vec2::new(56.0, 22.0));
    p.rect_filled(badge, 8.0, if today { g.accent_soft } else { g.chrome });
    p.rect_stroke(badge, 8.0, Stroke::new(1.0, if today { g.accent_line } else { g.tile_border }), StrokeKind::Inside);
    let wdf = FontId::proportional(8.5);
    p.text(Pos2::new(badge.min.x + 7.0, badge.center().y), Align2::LEFT_CENTER, wd, wdf, if today { g.accent_text } else { g.text3 });
    let df = FontId::proportional(10.5);
    p.text(Pos2::new(badge.max.x - 7.0, badge.center().y), Align2::RIGHT_CENTER, day, df, if today { g.accent_text } else { g.text2 });
    let hf = FontId::proportional(12.5);
    let shown = elide_text(p, heading, hf.clone(), (rect.max.x - badge.max.x - 12.0).max(20.0));
    p.text(Pos2::new(badge.max.x + 10.0, rect.center().y), Align2::LEFT_CENTER, shown, hf, g.text2);
}

fn draw_event_card(
    ui: &mut Ui,
    g: &Glass,
    state: &HomeState,
    event: &CalendarEvent,
    rec: &mut TileRecords,
    action: &mut Option<HomeAction>,
) {
    let width = ui.available_width().max(160.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 74.0), Sense::hover());
    let hot = resp.hovered();
    let meeting = event.meeting_url.as_deref().and_then(ferrocast_core::calendar::eligible_meeting_url);
    let meet_label = tr("Join meeting").into_owned();
    let meet_w = meeting
        .as_ref()
        .map(|_| ui.painter().layout_no_wrap(meet_label.clone(), FontId::proportional(11.5), g.text).size().x + 26.0)
        .unwrap_or(0.0);
    let meet_rect = meeting
        .as_ref()
        .map(|_| Rect::from_min_size(Pos2::new(rect.max.x - 12.0 - meet_w, rect.center().y - 14.0), Vec2::new(meet_w, 28.0)));
    {
        let p = ui.painter();
        paint_glass_card(p, rect, 13.0, g, hot, false);
        let rail = Rect::from_min_size(Pos2::new(rect.min.x + 8.0, rect.min.y + 12.0), Vec2::new(3.0, rect.height() - 24.0));
        p.rect_filled(rail, 1.5, g.accent);
        let time_x = rect.min.x + 20.0;
        let time_col_w = 58.0;
        if event.all_day {
            let label = tr("All day");
            let f = FontId::proportional(10.5);
            p.text(
                Pos2::new(time_x, rect.center().y),
                Align2::LEFT_CENTER,
                elide_text(p, label.as_ref(), f.clone(), time_col_w),
                f,
                g.text2,
            );
        } else {
            let start = local_hhmm(event.start);
            let end = local_hhmm(event.end);
            let sf = FontId::proportional(12.5);
            p.text(Pos2::new(time_x, rect.center().y - 9.0), Align2::LEFT_CENTER, start, sf, g.text);
            let ef = FontId::proportional(10.5);
            p.text(
                Pos2::new(time_x, rect.center().y + 9.0),
                Align2::LEFT_CENTER,
                end,
                ef,
                if event.end > state.now { g.text2 } else { g.text3 },
            );
        }
        let tx = time_x + time_col_w + 12.0;
        let right_limit = meet_rect.map(|r| r.min.x - 10.0).unwrap_or(rect.max.x - 14.0);
        let title_max = (right_limit - tx).max(30.0);
        let tf = FontId::proportional(14.5);
        p.text(Pos2::new(tx, rect.min.y + 21.0), Align2::LEFT_CENTER, elide_text(p, &event.title, tf.clone(), title_max), tf, g.text);
        let mut cx = tx;
        let chip_y = rect.min.y + 42.0;
        if event.start <= state.now && event.end > state.now {
            let label = tr("Now").into_owned();
            cx += draw_meta_chip(p, cx, chip_y, (right_limit - cx).max(0.0), &label, g, true);
        }
        if let Some(location) = event.location.as_deref().map(str::trim).filter(|l| !l.is_empty()) {
            cx += draw_meta_chip(p, cx, chip_y, (right_limit - cx).max(0.0), location, g, false);
        }
        if let Some(calendar) = event.calendar.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
            let _ = draw_meta_chip(p, cx, chip_y, (right_limit - cx).max(0.0), calendar, g, false);
        }
    }
    rec.detail_rows.push((format!("event:{}", event.id), rect));
    if let (Some(url), Some(mrect)) = (meeting, meet_rect) {
        if detail_button_at(ui, g, mrect, &meet_label, &format!("meeting:{}", event.id), true, &mut rec.detail_rows) {
            *action = Some(HomeAction::OpenMeetingUrl(url));
        }
    }
}

fn draw_schedule_detail(ui: &mut Ui, g: &Glass, state: &HomeState, rec: &mut TileRecords, action: &mut Option<HomeAction>) {
    if draw_calendar_gate(ui, g, state, rec, action) {
        return;
    }
    if state.calendar.events_loading && !state.calendar.events_loaded {
        let message = tr("Loading…").into_owned();
        detail_state_card(ui, g, StateIcon::Loading, &message, &[], &mut rec.detail_rows, &mut rec.detail_state, 226.0);
        return;
    }
    let upcoming: Vec<CalendarEvent> = state.calendar.events.iter().filter(|e| e.end > state.now).cloned().collect();
    if upcoming.is_empty() {
        let message = tr("No upcoming events").into_owned();
        detail_state_card(ui, g, StateIcon::Calendar, &message, &[], &mut rec.detail_rows, &mut rec.detail_state, 226.0);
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
        detail_day_header(ui, g, day.date, state.now, &heading);
        for event in &day.events {
            draw_event_card(ui, g, state, event, rec, action);
        }
    }
}

fn draw_next_event_detail(ui: &mut Ui, g: &Glass, state: &HomeState, rec: &mut TileRecords, action: &mut Option<HomeAction>) {
    if draw_calendar_gate(ui, g, state, rec, action) {
        return;
    }
    if state.calendar.events_loading && !state.calendar.events_loaded {
        let message = tr("Loading…").into_owned();
        detail_state_card(ui, g, StateIcon::Loading, &message, &[], &mut rec.detail_rows, &mut rec.detail_state, 226.0);
        return;
    }
    match ferrocast_core::calendar::next_event(&state.calendar.events, state.now) {
        Some(event) => draw_next_event_hero(ui, g, state, event, rec, action),
        None => {
            let message = tr("No upcoming events").into_owned();
            detail_state_card(ui, g, StateIcon::Calendar, &message, &[], &mut rec.detail_rows, &mut rec.detail_state, 226.0);
        }
    }
}

fn draw_next_event_hero(
    ui: &mut Ui,
    g: &Glass,
    state: &HomeState,
    event: &CalendarEvent,
    rec: &mut TileRecords,
    action: &mut Option<HomeAction>,
) {
    let width = ui.available_width().max(160.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 176.0), Sense::hover());
    let hot = resp.hovered();
    let meeting = event.meeting_url.as_deref().and_then(ferrocast_core::calendar::eligible_meeting_url);
    let meet_label = tr("Join meeting").into_owned();
    let meet_w = meeting
        .as_ref()
        .map(|_| ui.painter().layout_no_wrap(meet_label.clone(), FontId::proportional(12.0), g.text).size().x + 30.0)
        .unwrap_or(0.0);
    let meet_rect =
        meeting.as_ref().map(|_| Rect::from_min_size(Pos2::new(rect.max.x - 18.0 - meet_w, rect.max.y - 44.0), Vec2::new(meet_w, 30.0)));
    let day = day_label(local_date(event.start), state.now);
    let time_line = event_time_and_countdown(event, state.now);
    {
        let p = ui.painter();
        paint_glass_card(p, rect, 16.0, g, hot, true);
        let rail = Rect::from_min_size(Pos2::new(rect.min.x + 12.0, rect.min.y + 18.0), Vec2::new(4.0, rect.height() - 36.0));
        p.rect_filled(rail, 2.0, g.accent);
        let (day_rect, _) = paint_chip_right(p, rect.max.x - 18.0, rect.min.y + 18.0, &day, g, false);
        let tx = rect.min.x + 30.0;
        let title_max = (day_rect.min.x - 12.0 - tx).max(60.0);
        let tf = FontId::proportional(21.0);
        p.text(Pos2::new(tx, rect.min.y + 38.0), Align2::LEFT_CENTER, elide_text(p, &event.title, tf.clone(), title_max), tf, g.text);
        let time_font = FontId::proportional(15.0);
        p.text(
            Pos2::new(tx, rect.min.y + 68.0),
            Align2::LEFT_CENTER,
            elide_text(p, &time_line, time_font.clone(), (rect.max.x - 36.0 - tx).max(60.0)),
            time_font,
            g.accent_text,
        );
        let right_limit = meet_rect.map(|r| r.min.x - 12.0).unwrap_or(rect.max.x - 18.0);
        let mut cx = tx;
        let chip_y = rect.min.y + 90.0;
        if let Some(location) = event.location.as_deref().map(str::trim).filter(|l| !l.is_empty()) {
            cx += draw_meta_chip(p, cx, chip_y, (right_limit - cx).max(0.0), location, g, false);
        }
        if let Some(calendar) = event.calendar.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
            let _ = draw_meta_chip(p, cx, chip_y, (right_limit - cx).max(0.0), calendar, g, false);
        }
    }
    rec.detail_rows.push((format!("event:{}", event.id), rect));
    if let (Some(url), Some(mrect)) = (meeting, meet_rect) {
        if detail_button_at(ui, g, mrect, &meet_label, &format!("meeting:{}", event.id), true, &mut rec.detail_rows) {
            *action = Some(HomeAction::OpenMeetingUrl(url));
        }
    }
}

/// Returns true when access is not granted and the gate drew its state/action.
fn draw_calendar_gate(ui: &mut Ui, g: &Glass, state: &HomeState, rec: &mut TileRecords, action: &mut Option<HomeAction>) -> bool {
    let c = &state.calendar;
    if let Some(e) = &c.error {
        let msg = match e {
            CalendarError::Unavailable => tr("Calendar is not available on this Mac").into_owned(),
            CalendarError::Other(_) => tr("Could not read calendars").into_owned(),
        };
        let actions = [StateAction::new(tr("Retry").into_owned(), "calendar-retry", true)];
        let clicked = detail_state_card(ui, g, StateIcon::Error, &msg, &actions, &mut rec.detail_rows, &mut rec.detail_state, 226.0);
        if clicked.as_deref() == Some("calendar-retry") {
            *action = Some(HomeAction::RetryCalendar);
        }
        return true;
    }
    if c.status.is_none() || c.status_loading {
        let message = tr("Loading…").into_owned();
        detail_state_card(ui, g, StateIcon::Loading, &message, &[], &mut rec.detail_rows, &mut rec.detail_state, 226.0);
        return true;
    }
    match c.status {
        Some(AccessStatus::Authorized) => false,
        Some(AccessStatus::NotDetermined) => {
            let msg = tr("Allow Ferrocast to read your calendars to show upcoming events").into_owned();
            let actions = [StateAction::new(tr("Connect Calendar").into_owned(), "calendar-connect", true)];
            let clicked = detail_state_card(ui, g, StateIcon::Calendar, &msg, &actions, &mut rec.detail_rows, &mut rec.detail_state, 226.0);
            if clicked.as_deref() == Some("calendar-connect") {
                *action = Some(HomeAction::ConnectCalendar);
            }
            true
        }
        Some(AccessStatus::Denied) => {
            let msg = tr("Calendar access is denied").into_owned();
            let actions = [
                StateAction::new(tr("Open System Settings").into_owned(), "calendar-settings", false),
                StateAction::new(tr("Retry").into_owned(), "calendar-retry", true),
            ];
            let clicked = detail_state_card(ui, g, StateIcon::Lock, &msg, &actions, &mut rec.detail_rows, &mut rec.detail_state, 226.0);
            match clicked.as_deref() {
                Some("calendar-settings") => *action = Some(HomeAction::OpenCalendarSettings),
                Some("calendar-retry") => *action = Some(HomeAction::RetryCalendar),
                _ => {}
            }
            true
        }
        Some(AccessStatus::Restricted) => {
            let msg = tr("Calendar access is restricted on this Mac").into_owned();
            detail_state_card(ui, g, StateIcon::Lock, &msg, &[], &mut rec.detail_rows, &mut rec.detail_state, 226.0);
            true
        }
        Some(AccessStatus::Unavailable) => {
            let msg = tr("Calendar is not available on this Mac").into_owned();
            detail_state_card(ui, g, StateIcon::Calendar, &msg, &[], &mut rec.detail_rows, &mut rec.detail_state, 226.0);
            true
        }
        Some(AccessStatus::Error) | None => {
            let msg = tr("Could not read calendars").into_owned();
            let actions = [StateAction::new(tr("Retry").into_owned(), "calendar-retry", true)];
            let clicked = detail_state_card(ui, g, StateIcon::Error, &msg, &actions, &mut rec.detail_rows, &mut rec.detail_state, 226.0);
            if clicked.as_deref() == Some("calendar-retry") {
                *action = Some(HomeAction::RetryCalendar);
            }
            true
        }
    }
}

#[derive(Clone, Copy)]
enum MediaGlyph {
    Prev,
    Play,
    Pause,
    Next,
}

#[allow(clippy::too_many_arguments)]
fn detail_media_control(
    ui: &mut Ui,
    g: &Glass,
    rect: Rect,
    label: &str,
    key: &str,
    glyph: MediaGlyph,
    primary: bool,
    rows: &mut Vec<(String, Rect)>,
) -> bool {
    let resp = ui.interact(rect, Id::new(("detail-media", key)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let resp = resp.on_hover_text(label);
    let hot = resp.hovered() || resp.is_pointer_button_down_on();
    {
        let p = ui.painter();
        let c = rect.center();
        let radius = rect.width().min(rect.height()) / 2.0;
        let fill = if primary {
            if hot {
                g.accent.gamma_multiply(1.12)
            } else {
                g.accent
            }
        } else if hot {
            g.chrome_hover
        } else {
            g.chrome
        };
        p.circle_filled(c, radius, fill);
        p.circle_stroke(
            c,
            radius,
            Stroke::new(
                1.0,
                if primary {
                    Color32::from_white_alpha(40)
                } else if hot {
                    g.tile_border_hot
                } else {
                    g.tile_border
                },
            ),
        );
        let ink = if primary { g.accent_ink } else { g.text };
        match glyph {
            MediaGlyph::Prev => {
                p.add(egui::Shape::convex_polygon(
                    vec![Pos2::new(c.x + 4.6, c.y - 5.2), Pos2::new(c.x + 4.6, c.y + 5.2), Pos2::new(c.x - 3.6, c.y)],
                    ink,
                    Stroke::NONE,
                ));
                p.rect_filled(Rect::from_min_size(Pos2::new(c.x - 6.0, c.y - 5.2), Vec2::new(2.2, 10.4)), 1.0, ink);
            }
            MediaGlyph::Next => {
                p.add(egui::Shape::convex_polygon(
                    vec![Pos2::new(c.x - 4.6, c.y - 5.2), Pos2::new(c.x - 4.6, c.y + 5.2), Pos2::new(c.x + 3.6, c.y)],
                    ink,
                    Stroke::NONE,
                ));
                p.rect_filled(Rect::from_min_size(Pos2::new(c.x + 3.8, c.y - 5.2), Vec2::new(2.2, 10.4)), 1.0, ink);
            }
            MediaGlyph::Play => {
                p.add(egui::Shape::convex_polygon(
                    vec![Pos2::new(c.x - 4.6, c.y - 6.2), Pos2::new(c.x - 4.6, c.y + 6.2), Pos2::new(c.x + 6.4, c.y)],
                    ink,
                    Stroke::NONE,
                ));
            }
            MediaGlyph::Pause => {
                for dx in [-3.2, 1.0] {
                    p.rect_filled(Rect::from_min_size(Pos2::new(c.x + dx, c.y - 6.0), Vec2::new(2.8, 12.0)), 0.8, ink);
                }
            }
        }
    }
    rows.push((key.to_string(), rect));
    resp.clicked()
}

fn paint_album_fallback(p: &egui::Painter, rect: Rect, g: &Glass) {
    let top = lerp_color(g.purple, g.accent, 0.55);
    let bottom = Color32::from_rgb(56, 38, 82);
    p.rect_filled(rect, 16.0, top);
    paint_gradient_rect(p, rect, 16.0, top, bottom);
    let c = rect.center();
    let disc_r = rect.width() * 0.34;
    p.circle_filled(c, disc_r, Color32::from_rgba_unmultiplied(12, 10, 18, if g.dark { 230 } else { 205 }));
    p.circle_stroke(c, disc_r * 0.72, Stroke::new(1.0, Color32::from_white_alpha(26)));
    p.circle_stroke(c, disc_r * 0.46, Stroke::new(1.0, Color32::from_white_alpha(22)));
    p.circle_filled(c, disc_r * 0.26, g.accent);
    p.circle_filled(c, disc_r * 0.07, Color32::from_white_alpha(220));
    p.line_segment(
        [Pos2::new(rect.min.x + 14.0, rect.max.y - 18.0), Pos2::new(rect.max.x - 18.0, rect.min.y + 14.0)],
        Stroke::new(1.2, Color32::from_white_alpha(42)),
    );
}

fn draw_now_playing_detail(ui: &mut Ui, g: &Glass, state: &HomeState, rec: &mut TileRecords, action: &mut Option<HomeAction>) {
    if !state.media_enabled {
        let message = tr("Enable Now playing in Settings to control the track here").into_owned();
        let button = tr("Open Settings").into_owned();
        let clicked = detail_state_card(
            ui,
            g,
            StateIcon::Media,
            &message,
            &[StateAction::new(button, "media-settings", true)],
            &mut rec.detail_rows,
            &mut rec.detail_state,
            226.0,
        );
        if clicked.as_deref() == Some("media-settings") {
            *action = Some(HomeAction::OpenMediaSettings);
        }
        return;
    }
    let Some(m) = &state.media else {
        let message = tr("Nothing playing").into_owned();
        detail_state_card(ui, g, StateIcon::Media, &message, &[], &mut rec.detail_rows, &mut rec.detail_state, 226.0);
        return;
    };
    let width = ui.available_width().max(160.0);
    let (hero, resp) = ui.allocate_exact_size(Vec2::new(width, 224.0), Sense::hover());
    let hot = resp.hovered();
    let title = if m.title.trim().is_empty() { tr("Now playing").into_owned() } else { m.title.clone() };
    let artist_line = if !m.artist.trim().is_empty() {
        m.artist.trim().to_string()
    } else if !m.album.trim().is_empty() {
        m.album.trim().to_string()
    } else {
        tr("Now playing").into_owned()
    };
    let album_line = (!m.artist.trim().is_empty() && !m.album.trim().is_empty()).then(|| m.album.trim().to_string());
    let is_playing = m.state == PlayState::Playing;
    let state_label = tr(if is_playing { "Playing" } else { "Paused" }).into_owned();
    let progress = if m.duration > 0.0 { (m.position / m.duration).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let texture = artwork_texture(ui, m);
    let art_rect = Rect::from_min_size(Pos2::new(hero.min.x + 18.0, hero.min.y + 18.0), Vec2::splat(140.0));
    rec.detail_artwork = Some(art_rect);
    let info_x = art_rect.max.x + 18.0;
    let info_w = (hero.max.x - info_x - 18.0).max(80.0);
    let info_right = hero.max.x - 18.0;
    let controls_y = hero.min.y + 128.0;
    let prev_rect = Rect::from_min_size(Pos2::new(info_x, controls_y - 18.0), Vec2::splat(36.0));
    let play_rect = Rect::from_min_size(Pos2::new(prev_rect.max.x + 10.0, controls_y - 24.0), Vec2::splat(48.0));
    let next_rect = Rect::from_min_size(Pos2::new(play_rect.max.x + 10.0, controls_y - 18.0), Vec2::splat(36.0));
    let bar = Rect::from_min_size(Pos2::new(hero.min.x + 18.0, hero.max.y - 40.0), Vec2::new(hero.width() - 36.0, 6.0));
    {
        let p = ui.painter();
        paint_glass_card(p, hero, 18.0, g, hot, true);
        let glow =
            if g.dark { Color32::from_rgba_unmultiplied(120, 84, 180, 78) } else { Color32::from_rgba_unmultiplied(120, 84, 180, 36) };
        p.add(RectShape::filled(art_rect.expand(6.0), 20.0, glow).with_blur_width(16.0));
        if let Some(tex) = &texture {
            p.rect_filled(art_rect, 12.0, Color32::from_white_alpha(18));
            artwork_shape(p, art_rect, tex);
        } else {
            paint_album_fallback(p, art_rect, g);
        }
        p.rect_stroke(
            art_rect,
            12.0,
            Stroke::new(1.0, if g.dark { Color32::from_white_alpha(46) } else { Color32::from_white_alpha(200) }),
            StrokeKind::Inside,
        );

        let state_font = FontId::proportional(10.5);
        let state_w = p.layout_no_wrap(state_label.clone(), state_font.clone(), g.accent_text).size().x + 18.0;
        let chip = Rect::from_min_size(Pos2::new(info_right - state_w, hero.min.y + 16.0), Vec2::new(state_w, 22.0));
        p.rect_filled(chip, 9.0, g.accent_soft);
        p.rect_stroke(chip, 9.0, Stroke::new(1.0, g.accent_line), StrokeKind::Inside);
        p.text(chip.center(), Align2::CENTER_CENTER, state_label.as_str(), state_font, g.accent_text);

        let title_max = (info_w - state_w - 10.0).max(80.0);
        let tf = FontId::proportional(21.0);
        p.text(Pos2::new(info_x, hero.min.y + 38.0), Align2::LEFT_CENTER, elide_text(p, &title, tf.clone(), title_max), tf, g.text);
        let af = FontId::proportional(13.5);
        p.text(Pos2::new(info_x, hero.min.y + 65.0), Align2::LEFT_CENTER, elide_text(p, &artist_line, af.clone(), info_w), af, g.text2);
        if let Some(album) = &album_line {
            let lf = FontId::proportional(11.0);
            p.text(Pos2::new(info_x, hero.min.y + 85.0), Align2::LEFT_CENTER, elide_text(p, album, lf.clone(), info_w), lf, g.text3);
        }
        p.rect_filled(bar, 3.0, g.track);
        if progress > 0.0 {
            let fill = Rect::from_min_size(bar.min, Vec2::new((bar.width() * progress).max(1.0), bar.height()));
            paint_gradient_rect(p, fill, 3.0, g.purple, g.accent);
            p.circle_filled(Pos2::new(fill.max.x, fill.center().y), 4.0, g.accent);
        }
        rec.detail_progress = Some((bar, progress));
        if m.duration > 0.0 {
            let tf = FontId::proportional(10.0);
            p.text(Pos2::new(hero.min.x + 18.0, hero.max.y - 20.0), Align2::LEFT_CENTER, clock(m.position), tf.clone(), g.text3);
            p.text(Pos2::new(hero.max.x - 18.0, hero.max.y - 20.0), Align2::RIGHT_CENTER, clock(m.duration), tf, g.text3);
        }
    }
    let prev_label = tr("Previous Track").into_owned();
    if detail_media_control(ui, g, prev_rect, &prev_label, "play-prev", MediaGlyph::Prev, false, &mut rec.detail_rows) {
        *action = Some(HomeAction::PreviousTrack);
    }
    let play_label = tr(if is_playing { "Pause" } else { "Play" }).into_owned();
    let play_glyph = if is_playing { MediaGlyph::Pause } else { MediaGlyph::Play };
    if detail_media_control(ui, g, play_rect, &play_label, "play-pause", play_glyph, true, &mut rec.detail_rows) {
        *action = Some(HomeAction::PlayPause);
    }
    let next_label = tr("Next Track").into_owned();
    if detail_media_control(ui, g, next_rect, &next_label, "play-next", MediaGlyph::Next, false, &mut rec.detail_rows) {
        *action = Some(HomeAction::NextTrack);
    }
}

fn draw_activity_detail(ui: &mut Ui, g: &Glass, state: &HomeState, rec: &mut TileRecords, _action: &mut Option<HomeAction>) {
    let width = ui.available_width().max(160.0);
    let (hero, resp) = ui.allocate_exact_size(Vec2::new(width, 172.0), Sense::hover());
    let fraction = (state.activity.recorded_days as f32 / ferrocast_core::widgets::ACTIVITY_DAYS as f32).clamp(0.0, 1.0);
    let heading = trf("{n} of 7 days", &[("n", &state.activity.recorded_days.to_string())]);
    let sub = tr("Last 7 days").into_owned();
    {
        let p = ui.painter();
        paint_glass_card(p, hero, 16.0, g, resp.hovered(), true);
        let radius = 58.0;
        let center = Pos2::new(hero.min.x + 84.0, hero.center().y);
        paint_activity_ring(p, center, radius, 9.0, fraction, g);
        let ring_rect = Rect::from_center_size(center, Vec2::splat(radius * 2.0));
        rec.detail_ring = Some((ring_rect, fraction));
        let tx = ring_rect.max.x + 26.0;
        let hf = FontId::proportional(25.0);
        p.text(
            Pos2::new(tx, hero.center().y - 20.0),
            Align2::LEFT_CENTER,
            elide_text(p, &heading, hf.clone(), (hero.max.x - tx - 18.0).max(60.0)),
            hf,
            g.text,
        );
        let sf = FontId::proportional(12.5);
        p.text(
            Pos2::new(tx, hero.center().y + 8.0),
            Align2::LEFT_CENTER,
            elide_text(p, &sub, sf.clone(), (hero.max.x - tx - 18.0).max(60.0)),
            sf,
            g.text2,
        );
    }
    let gap = 8.0;
    let cell_w = ((width - gap * 6.0) / 7.0).max(20.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(gap, 0.0);
        for day in &state.activity.days {
            let (cell, _) = ui.allocate_exact_size(Vec2::new(cell_w, 64.0), Sense::hover());
            rec.detail_days.push(cell);
            let date = chrono::DateTime::<chrono::Utc>::from_timestamp(day.day * 86_400, 0).map(|d| d.date_naive());
            let wd = date.map(weekday_abbr).unwrap_or_default();
            let num = date.map(|d| d.format("%-d").to_string()).unwrap_or_default();
            let p = ui.painter();
            paint_glass_card(p, cell, 12.0, g, false, day.active);
            if day.active {
                p.rect_stroke(cell, 12.0, Stroke::new(1.0, g.accent_line), StrokeKind::Inside);
            }
            let wf = FontId::proportional(9.0);
            p.text(
                Pos2::new(cell.center().x, cell.min.y + 16.0),
                Align2::CENTER_CENTER,
                wd,
                wf,
                if day.active { g.accent_text } else { g.text3 },
            );
            let nf = FontId::proportional(12.5);
            p.text(
                Pos2::new(cell.center().x, cell.min.y + 34.0),
                Align2::CENTER_CENTER,
                num,
                nf,
                if day.active { g.text } else { g.text3 },
            );
            p.circle_filled(
                Pos2::new(cell.center().x, cell.min.y + 52.0),
                if day.active { 3.2 } else { 2.2 },
                if day.active { g.accent } else { g.track },
            );
        }
    });
    if state.activity.recorded_days == 0 {
        let message = tr("No activity recorded in the last 7 days").into_owned();
        detail_state_card(ui, g, StateIcon::Activity, &message, &[], &mut rec.detail_rows, &mut rec.detail_state, 118.0);
    }
}

fn detail_section(ui: &mut Ui, g: &Glass, text: &str) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
    let p = ui.painter();
    let bar = Rect::from_min_size(Pos2::new(r.min.x, r.center().y - 5.0), Vec2::new(3.0, 10.0));
    p.rect_filled(bar, 1.5, g.accent);
    p.text(Pos2::new(r.min.x + 10.0, r.center().y), Align2::LEFT_CENTER, text, FontId::proportional(11.5), g.text3);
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
        W::Markets => "Markets",
        W::GitHubPullRequests => "GitHub Pull Requests",
        W::GitHubNotifications => "GitHub Notifications",
        W::GitHubRepositories => "GitHub Repositories",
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

pub fn markets_error_key(e: MarketsError) -> &'static str {
    match e {
        MarketsError::InvalidConfig => "Check stock and crypto symbols in Settings",
        MarketsError::Offline => "Markets service unreachable",
        MarketsError::RateLimited => "Markets service busy, try again later",
        MarketsError::Http(_) => "Markets service error",
        MarketsError::Parse => "Could not read the market data",
        MarketsError::NoData => "No market data for these symbols",
    }
}

pub fn markets_error_text(e: MarketsError) -> String {
    tr(markets_error_key(e)).into_owned()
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
                usage: chrome.usage,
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
                detail_hourly: vec![],
                detail_days: vec![],
                market_sparklines: vec![],
                detail_market_sparklines: vec![],
                detail_state: None,
                detail_artwork: None,
                detail_progress: None,
                detail_ring: None,
                menu: None,
                menu_rect: None,
                menu_items: vec![],
                drag_widget: None,
                drag_ghost: None,
                drag_lifted: None,
                drop_target: None,
                resize_handles: vec![],
                resize_state: None,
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
    pub usage: Rect,
    pub hint: Option<Rect>,
    pub tiles: Vec<(WidgetRef, Rect)>,
    pub dots: Vec<(WidgetRef, Rect)>,
    pub move_buttons: Vec<(WidgetRef, isize, Rect)>,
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
    pub detail_hourly: Vec<Rect>,
    pub detail_days: Vec<Rect>,
    pub market_sparklines: Vec<Rect>,
    pub detail_market_sparklines: Vec<Rect>,
    pub detail_state: Option<Rect>,
    pub detail_artwork: Option<Rect>,
    pub detail_progress: Option<(Rect, f32)>,
    pub detail_ring: Option<(Rect, f32)>,
    pub menu: Option<WidgetRef>,
    pub menu_rect: Option<Rect>,
    /// Menu rows as `(action key, row rect, enabled)` in visual order.
    pub menu_items: Vec<(String, Rect, bool)>,
    pub drag_widget: Option<WidgetRef>,
    /// Original slot rect showing the dashed placeholder.
    pub drag_ghost: Option<Rect>,
    /// Lifted clone tile rect following the pointer.
    pub drag_lifted: Option<Rect>,
    pub drop_target: Option<(WidgetRef, Rect)>,
    /// Edge resize hit zones `(widget, edge, rect)` for every rendered card.
    pub resize_handles: Vec<(WidgetRef, ResizeEdge, Rect)>,
    /// Active edge-resize state while dragging, if any.
    pub resize_state: Option<WidgetResizeState>,
}

#[cfg(test)]
pub fn hook(ctx: &Context) -> Option<HomeHook> {
    ctx.data(|d| d.get_temp(Id::new("widget-home-hook")))
}
