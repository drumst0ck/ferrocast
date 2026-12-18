//! Dedicated full-screen configuration screens for launcher widgets.
//!
//! Shared chrome lives here: the widget identity header, the scrollable body, the generic Card
//! section (width, add/remove) and the Obsidian Glass styling. Per-widget bodies are split into
//! small functions so later tasks can replace each specialized seam without touching routing or
//! the shared chrome.

use crate::app::launcher_widgets;
use crate::ui::Palette;
use egui::{Align2, Color32, FontId, Id, Pos2, Sense, Stroke, StrokeKind, Ui, Vec2};
use ferrocast_core::calendar::{AccessStatus, CalendarError};
use ferrocast_core::extensions::manifest::{PrefInput, PrefSpec};
use ferrocast_core::i18n::{language, tr, trf, Lang};
use ferrocast_core::widgets::{MarketsConfig, TemperatureUnit, WeatherConfig, Widget, WidgetRef, WIDGET_WIDTHS};
use serde_json::{Map, Value};

/// Which shared action the config screen produced this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WidgetConfigAction {
    /// Persist a width override; `None` clears the override back to Default.
    SetWidth(Option<u8>),
    /// Add this widget to the launcher selection (respecting the four-card cap).
    Add,
    /// Remove this widget from the launcher selection.
    Remove,
    /// Persist the validated Markets draft symbols.
    MarketsSave { stocks: Vec<String>, crypto: Vec<String> },
    /// Restore the default Markets configuration.
    MarketsReset,
    /// Resolve and save a manual weather city through the existing geocoding path.
    WeatherSaveCity(String),
    /// Persist the Weather temperature unit and refresh cached conditions.
    WeatherSetUnit(TemperatureUnit),
    /// Retry the last weather resolution or forecast fetch.
    WeatherRetry,
    /// Save the trimmed GitHub token through the existing Keychain handler.
    GitHubSaveToken(String),
    /// Clear the stored GitHub token through the existing Keychain handler.
    GitHubClearToken,
    /// Force a refresh of the widget's GitHub source.
    GitHubRefresh,
    /// Retry the widget's GitHub source after an error.
    GitHubRetry,
    /// Request calendar access through the existing prompt-capable connect handler.
    CalendarConnect,
    /// Re-query calendar status through the existing retry handler.
    CalendarRetry,
    /// Open the macOS Calendar privacy pane.
    CalendarOpenSettings,
    /// Refresh authorized calendar events through the existing handler.
    CalendarRefresh,
    /// Persist the Now Playing option and apply it immediately.
    NowPlayingSetEnabled(bool),
    /// Retry loading one extension widget through the existing manager retry path.
    ExtensionRetry,
    /// Scroll the extension preference form into view for the missing required fields.
    ExtensionSetupPrefs,
    /// Merge the edited widget preference values into the extension's saved preferences.
    ExtensionSavePrefs { values: Vec<(String, Value)> },
}

/// Semantic tone of a configuration screen status label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusTone {
    Ok,
    Warn,
    Error,
    Neutral,
}

/// Per-widget body content prepared outside the drawing layer.
#[derive(Clone, Debug)]
pub enum WidgetConfigBody {
    /// Static widgets (Recent command, Activity, Notes, Recent chats): read-only status rows.
    Static { rows: Vec<(String, String)>, hint: String },
    /// GitHub account/connection panel plus the widget's cached data summary and actions.
    GitHub {
        has_token: bool,
        tone: StatusTone,
        status: String,
        status_detail: String,
        summary: String,
        hint: Option<String>,
        can_refresh: bool,
        can_retry: bool,
    },
    /// Calendar permission/connection status, explanation, summary and actions.
    Calendar { status: Option<AccessStatus>, error: Option<CalendarError>, loading: bool, summary: String },
    /// Now Playing widget option, current media status and current track.
    NowPlaying { enabled: bool, status: String, track: Option<String> },
    /// Searchable stock/crypto picker with a local draft until Save or Reset defaults.
    Markets { saved: MarketsConfig, loading: bool, error: Option<ferrocast_core::widgets::MarketsError>, has_snapshot: bool },
    /// Searchable city picker, unit control and existing resolve/fetch status.
    Weather {
        saved: WeatherConfig,
        loading: bool,
        error: Option<ferrocast_core::weather::WeatherError>,
        resolving: bool,
        resolve_error: Option<ferrocast_core::weather::WeatherError>,
    },
    /// Extension widget identity, live status and its typed preference form.
    Extension {
        extension_title: String,
        extension_name: String,
        status: String,
        tone: StatusTone,
        detail: String,
        missing_prefs: Vec<String>,
        can_retry: bool,
        can_setup: bool,
        prefs: Vec<PrefSpec>,
        saved: Map<String, Value>,
    },
}

/// Everything the shared config screen draws for one widget.
#[derive(Clone, Debug)]
pub struct WidgetConfigInfo {
    pub reference: WidgetRef,
    pub title: String,
    pub description: String,
    pub subtitle: String,
    /// Verbatim extension identity line (`Extension title · extension name`) for extension widgets.
    pub extension_line: Option<String>,
    pub body: WidgetConfigBody,
    /// Persisted width override, or `None` when the contextual Default is active.
    pub width_override: Option<u8>,
    /// Effective contextual Default width (kept for summaries/seams).
    pub default_width: u8,
    pub selected: bool,
    pub is_full: bool,
}

/// State ids are keyed by the widget reference so drafts never leak between Markets and Weather.
fn markets_state_id(key: &str) -> Id {
    Id::new(("widget-config-markets-state", key))
}

fn weather_state_id(key: &str) -> Id {
    Id::new(("widget-config-weather-state", key))
}

fn github_state_id(key: &str) -> Id {
    Id::new(("widget-config-github-state", key))
}

fn extension_state_id(key: &str) -> Id {
    Id::new(("widget-config-extension-state", key))
}

/// Clear local draft/search UI state for one widget when its config screen opens or closes.
pub(crate) fn clear_ui_state(ctx: &egui::Context, reference_key: &str) {
    ctx.data_mut(|d| {
        d.remove::<MarketsUiState>(markets_state_id(reference_key));
        d.remove::<WeatherUiState>(weather_state_id(reference_key));
        d.remove::<GitHubUiState>(github_state_id(reference_key));
        d.remove::<ExtensionPrefsUiState>(extension_state_id(reference_key));
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MarketsCategory {
    Stocks,
    Crypto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MarketsFeedback {
    LimitReached,
    EmptySelection,
    InvalidSymbol,
    Duplicate,
}

#[derive(Clone, Debug)]
struct MarketsUiState {
    category: MarketsCategory,
    query: String,
    stocks: Vec<String>,
    crypto: Vec<String>,
    custom: String,
    feedback: Option<MarketsFeedback>,
}

impl MarketsUiState {
    fn from_saved(saved: &MarketsConfig) -> Self {
        Self {
            category: MarketsCategory::Stocks,
            query: String::new(),
            stocks: saved.stocks.clone(),
            crypto: saved.crypto.clone(),
            custom: String::new(),
            feedback: None,
        }
    }

    fn selected(&self) -> &[String] {
        match self.category {
            MarketsCategory::Stocks => &self.stocks,
            MarketsCategory::Crypto => &self.crypto,
        }
    }

    fn selected_mut(&mut self) -> &mut Vec<String> {
        match self.category {
            MarketsCategory::Stocks => &mut self.stocks,
            MarketsCategory::Crypto => &mut self.crypto,
        }
    }

    fn max(&self) -> usize {
        match self.category {
            MarketsCategory::Stocks => ferrocast_core::markets::MAX_STOCKS_PER_CATEGORY,
            MarketsCategory::Crypto => ferrocast_core::markets::MAX_CRYPTO_PER_CATEGORY,
        }
    }
}

#[derive(Clone, Debug, Default)]
struct WeatherUiState {
    query: String,
    custom: String,
    feedback: Option<ferrocast_core::weather::WeatherError>,
}

#[derive(Clone, Debug, Default)]
struct GitHubUiState {
    token: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ExtensionPrefsFeedback {
    RequiredMissing(Vec<String>),
}

#[derive(Clone, Debug, Default)]
struct ExtensionPrefsUiState {
    values: Map<String, Value>,
    feedback: Option<ExtensionPrefsFeedback>,
}

impl ExtensionPrefsUiState {
    fn from_body(prefs: &[PrefSpec], saved: &Map<String, Value>) -> Self {
        let values = prefs.iter().map(|p| (p.name.clone(), p.form_value(saved))).collect();
        Self { values, feedback: None }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ButtonStyle {
    Primary,
    Secondary,
    SegmentOn,
    Segment,
}

/// Draw one widget's configuration screen inside `ui`'s current area. Returns the action clicked
/// this frame, if any.
pub fn draw(ui: &mut Ui, pal: &Palette, info: &WidgetConfigInfo) -> Option<WidgetConfigAction> {
    let mut action = None;
    let full = ui.max_rect();
    ui.scope_builder(egui::UiBuilder::new().max_rect(full), |ui| {
        egui::ScrollArea::vertical().id_salt("widget-config-scroll").auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 12.0);
            draw_hero(ui, pal, info);
            draw_body(ui, pal, info, &mut action);
            draw_card_section(ui, pal, info, &mut action);
            ui.add_space(6.0);
        });
    });
    action
}

fn draw_hero(ui: &mut Ui, pal: &Palette, info: &WidgetConfigInfo) {
    egui::Frame::new()
        .fill(pal.popover)
        .corner_radius(16)
        .stroke(Stroke::new(1.0, pal.border))
        .inner_margin(egui::Margin::symmetric(18, 16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                let (badge, _) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::hover());
                {
                    let p = ui.painter();
                    p.rect_filled(badge, 14.0, pal.accent.gamma_multiply(0.22));
                    p.rect_stroke(badge, 14.0, Stroke::new(1.0, pal.accent.gamma_multiply(0.55)), StrokeKind::Inside);
                    match &info.reference {
                        WidgetRef::Native(widget) => {
                            launcher_widgets::paint_config_icon(p, *widget, badge.center(), pal.accent_text);
                        }
                        WidgetRef::Extension { .. } => {
                            let initial =
                                info.title.chars().find(|c| c.is_alphanumeric()).and_then(|c| c.to_uppercase().next()).unwrap_or('W');
                            p.text(badge.center(), Align2::CENTER_CENTER, initial.to_string(), FontId::proportional(22.0), pal.accent_text);
                        }
                    }
                }
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 3.4;
                    ui.add(egui::Label::new(egui::RichText::new(&info.title).size(20.0).strong().color(pal.text)).wrap());
                    if let Some(line) = &info.extension_line {
                        ui.add(egui::Label::new(egui::RichText::new(line).size(11.5).color(pal.sub_strong)).wrap());
                    }
                    if !info.description.trim().is_empty() {
                        ui.add(egui::Label::new(egui::RichText::new(&info.description).size(12.5).color(pal.sub_strong)).wrap());
                    }
                    if !info.subtitle.trim().is_empty() {
                        ui.add(egui::Label::new(egui::RichText::new(&info.subtitle).size(11.5).color(pal.sub)).wrap());
                    }
                    ui.add_space(4.0);
                    let label = if info.selected { tr("In launcher").into_owned() } else { tr("Not in launcher").into_owned() };
                    chip(ui, pal, &label, info.selected);
                });
            });
        });
}

fn chip(ui: &mut Ui, pal: &Palette, label: &str, on: bool) {
    let font = FontId::proportional(11.0);
    let w = ui.painter().layout_no_wrap(label.to_string(), font.clone(), pal.text).size().x + 18.0;
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::hover());
    let p = ui.painter();
    let fill = if on { pal.accent.gamma_multiply(0.22) } else { pal.lift(1.3) };
    let rim = if on { pal.accent.gamma_multiply(0.55) } else { pal.border };
    p.rect_filled(r, 11.0, fill);
    p.rect_stroke(r, 11.0, Stroke::new(1.0, rim), StrokeKind::Inside);
    p.text(r.center(), Align2::CENTER_CENTER, label, font, if on { pal.accent_text } else { pal.sub_strong });
}

fn section_heading(ui: &mut Ui, pal: &Palette, title: &str) {
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (bar, _) = ui.allocate_exact_size(Vec2::new(3.0, 13.0), Sense::hover());
        ui.painter().rect_filled(bar, 1.5, pal.accent);
        ui.add(egui::Label::new(egui::RichText::new(title).size(12.5).strong().color(pal.sub_strong)).wrap());
    });
}

fn card(ui: &mut Ui, pal: &Palette, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(pal.popover)
        .corner_radius(14)
        .stroke(Stroke::new(1.0, pal.border))
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            add(ui);
        });
}

fn divider(ui: &mut Ui, pal: &Palette) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, pal.sep);
}

fn body_text(ui: &mut Ui, text: &str, size: f32, color: Color32) {
    ui.add(egui::Label::new(egui::RichText::new(text).size(size).color(color)).wrap());
}

fn draw_body(ui: &mut Ui, pal: &Palette, info: &WidgetConfigInfo, action: &mut Option<WidgetConfigAction>) {
    match &info.reference {
        WidgetRef::Native(Widget::RecentCommand | Widget::Activity | Widget::Notes | Widget::RecentChats) => {
            draw_static_body(ui, pal, info);
        }
        WidgetRef::Native(Widget::Markets) => draw_markets_body(ui, pal, info, action),
        WidgetRef::Native(Widget::Weather) => draw_weather_body(ui, pal, info, action),
        WidgetRef::Native(Widget::GitHubPullRequests | Widget::GitHubNotifications | Widget::GitHubRepositories) => {
            draw_github_body(ui, pal, info, action);
        }
        WidgetRef::Native(Widget::MySchedule | Widget::NextEvent) => draw_calendar_body(ui, pal, info, action),
        WidgetRef::Native(Widget::NowPlaying) => draw_now_playing_body(ui, pal, info, action),
        WidgetRef::Extension { .. } => draw_extension_body(ui, pal, info, action),
    }
}

fn draw_static_body(ui: &mut Ui, pal: &Palette, info: &WidgetConfigInfo) {
    let WidgetConfigBody::Static { rows, hint } = &info.body else { return };
    section_heading(ui, pal, &tr("Overview"));
    card(ui, pal, |ui| {
        for (i, (label, value)) in rows.iter().enumerate() {
            if i > 0 {
                divider(ui, pal);
            }
            body_text(ui, label, 11.5, pal.sub_strong);
            body_text(ui, value, 13.5, pal.text);
        }
    });
    if !hint.trim().is_empty() {
        body_text(ui, hint, 11.5, pal.sub_strong);
    }
}

fn text_field(ui: &mut Ui, pal: &Palette, text: &mut String, width: f32, hint: &str, id: Id) -> egui::Response {
    let fill = pal.lift(1.6);
    let radius = egui::CornerRadius::same(8);
    let r = ui
        .scope(|ui| {
            ui.spacing_mut().interact_size.y = 28.0;
            let v = ui.visuals_mut();
            v.text_edit_bg_color = Some(fill);
            v.selection.stroke = Stroke::new(1.0, pal.accent);
            for (w, f, line) in [
                (&mut v.widgets.inactive, fill, pal.border),
                (&mut v.widgets.hovered, pal.lift(2.4), pal.border.gamma_multiply(2.2)),
                (&mut v.widgets.active, pal.lift(2.4), pal.accent),
                (&mut v.widgets.open, pal.lift(2.4), pal.border.gamma_multiply(2.2)),
            ] {
                w.weak_bg_fill = f;
                w.bg_fill = f;
                w.bg_stroke = Stroke::new(1.0, line);
                w.corner_radius = radius;
                w.expansion = 0.0;
                w.fg_stroke.color = pal.text;
            }
            let mut edit = egui::TextEdit::singleline(text)
                .id(id)
                .desired_width(width.max(120.0))
                .font(FontId::proportional(12.5))
                .margin(egui::Margin::symmetric(8, 5))
                .min_size(Vec2::new(0.0, 28.0))
                .vertical_align(egui::Align::Center);
            if !hint.is_empty() {
                edit = edit.hint_text(egui::RichText::new(tr(hint)).color(pal.sub_strong));
            }
            ui.add(edit)
        })
        .inner;
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect.expand(1.0), 9.0, Stroke::new(2.0, pal.accent.gamma_multiply(0.7)), StrokeKind::Outside);
    }
    r
}

fn elide_text(p: &egui::Painter, text: &str, font: FontId, max_w: f32) -> String {
    if max_w <= 1.0 {
        return String::new();
    }
    let width = |t: &str| p.layout_no_wrap(t.to_string(), font.clone(), Color32::WHITE).size().x;
    if width(text) <= max_w {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let cand = format!("{}…", chars[..mid].iter().collect::<String>());
        if width(&cand) <= max_w {
            lo = mid;
        } else {
            hi = mid.saturating_sub(1);
        }
    }
    format!("{}…", chars[..lo].iter().collect::<String>().trim_end())
}

fn selected_chip(ui: &mut Ui, pal: &Palette, id: Id, label: &str, accessible: &str, max_w: f32) -> bool {
    let font = FontId::proportional(11.5);
    let shown = elide_text(ui.painter(), label, font.clone(), (max_w - 20.0).max(40.0));
    let text_w = ui.painter().layout_no_wrap(shown.clone(), font.clone(), pal.text).size().x;
    let w = (text_w + 20.0).min(max_w.max(50.0));
    let (r, resp) = ui.push_id(id, |ui| ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click())).inner;
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, accessible));
    let hot = resp.hovered() || resp.is_pointer_button_down_on() || resp.has_focus();
    let p = ui.painter();
    p.rect_filled(r, 12.0, if hot { pal.accent.gamma_multiply(0.32) } else { pal.accent.gamma_multiply(0.22) });
    p.rect_stroke(r, 12.0, Stroke::new(1.0, pal.accent.gamma_multiply(0.55)), StrokeKind::Inside);
    if resp.has_focus() {
        p.rect_stroke(r.expand(1.0), 13.0, Stroke::new(2.0, pal.accent.gamma_multiply(0.7)), StrokeKind::Outside);
    }
    p.text(r.center(), Align2::CENTER_CENTER, shown.as_str(), font, pal.accent_text);
    resp.clicked()
}

#[allow(clippy::too_many_arguments)]
fn result_row(
    ui: &mut Ui,
    pal: &Palette,
    id: Id,
    selected: bool,
    primary: &str,
    secondary: &str,
    trailing: Option<&str>,
    height: f32,
) -> bool {
    let width = ui.available_width().max(120.0);
    let (r, resp) = ui.push_id(id, |ui| ui.allocate_exact_size(Vec2::new(width, height), Sense::click())).inner;
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let accessible = if secondary.is_empty() { primary.to_string() } else { format!("{primary} {secondary}") };
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, accessible.clone()));
    let hot = resp.hovered() || resp.is_pointer_button_down_on();
    let p = ui.painter().clone();
    let fill = if selected {
        pal.accent.gamma_multiply(0.22)
    } else if hot {
        pal.sel
    } else {
        pal.lift(1.1)
    };
    let rim = if selected { pal.accent.gamma_multiply(0.55) } else { pal.border };
    p.rect_filled(r, 8.0, fill);
    p.rect_stroke(r, 8.0, Stroke::new(1.0, rim), StrokeKind::Inside);
    if resp.has_focus() {
        p.rect_stroke(r.expand(1.0), 9.0, Stroke::new(2.0, pal.accent.gamma_multiply(0.7)), StrokeKind::Outside);
    }
    let primary_font = FontId::proportional(12.5);
    let secondary_font = FontId::proportional(12.0);
    let trailing_font = FontId::proportional(10.5);
    let pad = 10.0;
    let check_w = 20.0;
    let primary_w = (width * 0.17).clamp(58.0, 92.0);
    let prim = elide_text(&p, primary, primary_font.clone(), primary_w - 4.0);
    p.text(
        Pos2::new(r.min.x + pad, r.center().y),
        Align2::LEFT_CENTER,
        prim,
        primary_font,
        if selected { pal.accent_text } else { pal.text },
    );
    let mut right = r.max.x - pad - check_w;
    if let Some(t) = trailing {
        let tw = (width * 0.22).clamp(56.0, 140.0);
        let shown = elide_text(&p, t, trailing_font.clone(), tw);
        p.text(Pos2::new(right, r.center().y), Align2::RIGHT_CENTER, shown, trailing_font, pal.sub);
        right -= tw + 8.0;
    }
    let sec_x = r.min.x + pad + primary_w + 6.0;
    let sec_w = (right - sec_x).max(20.0);
    let sec = elide_text(&p, secondary, secondary_font.clone(), sec_w);
    p.text(Pos2::new(sec_x, r.center().y), Align2::LEFT_CENTER, sec, secondary_font, pal.sub_strong);
    if selected {
        let c = Pos2::new(r.max.x - pad - 8.0, r.center().y);
        let s = Stroke::new(1.8, pal.accent_text);
        p.line_segment([c + Vec2::new(-4.0, 0.5), c + Vec2::new(-1.0, 3.0)], s);
        p.line_segment([c + Vec2::new(-1.0, 3.0), c + Vec2::new(4.0, -3.2)], s);
    }
    resp.clicked()
}

fn markets_chip(category: MarketsCategory, key: &str) -> (String, String) {
    let display = match category {
        MarketsCategory::Stocks => match ferrocast_core::markets_catalog::stock_entry(key) {
            Some(entry) => format!("{} · {}", entry.symbol, entry.name),
            None => key.to_string(),
        },
        MarketsCategory::Crypto => match ferrocast_core::markets_catalog::crypto_entry(key) {
            Some(entry) => format!("{} · {}", entry.symbol, entry.name),
            None => key.to_string(),
        },
    };
    (format!("{display} ×"), display)
}

fn markets_saved_summary(saved: &MarketsConfig) -> String {
    let stocks = if saved.stocks.is_empty() { tr("None").into_owned() } else { saved.stocks.join(", ") };
    let crypto = if saved.crypto.is_empty() { tr("None").into_owned() } else { saved.crypto.join(", ") };
    let stocks_label = tr("Stocks");
    let crypto_label = tr("Crypto");
    format!("{stocks_label}: {stocks} · {crypto_label}: {crypto}")
}

fn draw_markets_body(ui: &mut Ui, pal: &Palette, info: &WidgetConfigInfo, action: &mut Option<WidgetConfigAction>) {
    let WidgetConfigBody::Markets { saved, loading, error, has_snapshot } = &info.body else { return };
    let key = info.reference.key();
    let state_key = markets_state_id(&key);
    let mut state = ui.ctx().data(|d| d.get_temp::<MarketsUiState>(state_key)).unwrap_or_else(|| MarketsUiState::from_saved(saved));

    section_heading(ui, pal, &tr("Markets settings"));
    card(ui, pal, |ui| {
        body_text(
            ui,
            &tr("The Markets widget shows stocks and crypto together. Use CoinGecko ids such as bitcoin or common tickers such as btc. At most 6 per category and at least one symbol in total."),
            11.5,
            pal.sub_strong,
        );
        divider(ui, pal);
        let summary = markets_saved_summary(saved);
        body_text(ui, &trf("Saved: {name}", &[("name", &summary)]), 12.5, pal.text);
        if *loading {
            body_text(ui, &tr("Loading markets…"), 11.5, pal.sub_strong);
        }
        if let Some(e) = error {
            let msg = if *has_snapshot {
                tr("Could not refresh · showing cached markets").into_owned()
            } else {
                launcher_widgets::markets_error_text(*e)
            };
            body_text(ui, &msg, 11.5, pal.accent_text);
        }
    });

    section_heading(ui, pal, &tr("Symbols"));
    card(ui, pal, |ui| {
        body_text(ui, &tr("You can select up to 6 per category. Remove one before adding another."), 11.5, pal.sub_strong);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if button(ui, pal, &tr("Stocks"), state.category == MarketsCategory::Stocks, ButtonStyle::SegmentOn, ButtonStyle::Segment, true)
                && state.category != MarketsCategory::Stocks
            {
                state.category = MarketsCategory::Stocks;
                state.query.clear();
                state.custom.clear();
                state.feedback = None;
            }
            if button(ui, pal, &tr("Crypto"), state.category == MarketsCategory::Crypto, ButtonStyle::SegmentOn, ButtonStyle::Segment, true)
                && state.category != MarketsCategory::Crypto
            {
                state.category = MarketsCategory::Crypto;
                state.query.clear();
                state.custom.clear();
                state.feedback = None;
            }
        });
        let category = state.category;
        let max = state.max();
        let hint = match category {
            MarketsCategory::Stocks => "Search stocks or ETFs…",
            MarketsCategory::Crypto => "Search crypto assets…",
        };
        let query_id = Id::new(("widget-config-markets-query", key.clone()));
        let query_w = ui.available_width();
        text_field(ui, pal, &mut state.query, query_w, hint, query_id);

        let selected_keys: Vec<String> = state.selected().to_vec();
        let count_label = trf("{count} of {max}", &[("count", &selected_keys.len().to_string()), ("max", &max.to_string())]);
        body_text(ui, &count_label, 11.5, pal.sub_strong);
        if selected_keys.is_empty() {
            body_text(ui, &tr("None"), 11.5, pal.sub_strong);
        } else {
            let chip_max_w = (ui.available_width() - 2.0).max(80.0);
            let mut remove_key: Option<String> = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                for k in &selected_keys {
                    let (label, display) = markets_chip(category, k);
                    let accessible = format!("{} {display}", tr("Remove"));
                    let chip_id = Id::new(("widget-config-markets-chip", key.clone(), category as u8, k.clone()));
                    if selected_chip(ui, pal, chip_id, &label, &accessible, chip_max_w) {
                        remove_key = Some(k.clone());
                    }
                }
            });
            if let Some(k) = remove_key {
                state.selected_mut().retain(|x| x != &k);
                state.feedback = None;
            }
        }

        let stock_results =
            if category == MarketsCategory::Stocks { ferrocast_core::markets_catalog::search_stocks(&state.query) } else { Vec::new() };
        let crypto_results =
            if category == MarketsCategory::Crypto { ferrocast_core::markets_catalog::search_crypto(&state.query) } else { Vec::new() };
        let result_count = stock_results.len() + crypto_results.len();
        if result_count == 0 {
            body_text(ui, &tr("No results"), 12.0, pal.sub_strong);
        } else {
            let selected_now = state.selected().to_vec();
            let mut toggled: Option<(String, bool)> = None;
            let (_, list_rect) = ui.allocate_space(Vec2::new(ui.available_width(), 184.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(list_rect), |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(0.0, 4.0);
                egui::ScrollArea::vertical()
                    .id_salt(("widget-config-markets-results", key.clone(), category as u8))
                    .max_height(184.0)
                    .auto_shrink([false, false])
                    .show_rows(ui, 36.0, result_count, |ui, range| {
                        ui.set_width(ui.available_width());
                        if category == MarketsCategory::Stocks {
                            for idx in range {
                                if let Some(entry) = stock_results.get(idx) {
                                    let selected = selected_now.iter().any(|k| k == entry.symbol);
                                    let id = Id::new(("widget-config-markets-row", key.clone(), "stock", entry.symbol));
                                    if result_row(ui, pal, id, selected, entry.symbol, entry.name, None, 36.0) {
                                        toggled = Some((entry.symbol.to_string(), selected));
                                    }
                                }
                            }
                        } else {
                            for idx in range {
                                if let Some(entry) = crypto_results.get(idx) {
                                    let selected = selected_now.iter().any(|k| k == entry.id);
                                    let id = Id::new(("widget-config-markets-row", key.clone(), "crypto", entry.id));
                                    if result_row(ui, pal, id, selected, entry.symbol, entry.name, Some(entry.id), 36.0) {
                                        toggled = Some((entry.id.to_string(), selected));
                                    }
                                }
                            }
                        }
                    });
            });
            if let Some((k, was_selected)) = toggled {
                if was_selected {
                    state.selected_mut().retain(|x| x != &k);
                    state.feedback = None;
                } else {
                    let len = state.selected().len();
                    if len >= max {
                        state.feedback = Some(MarketsFeedback::LimitReached);
                    } else {
                        state.selected_mut().push(k);
                        state.feedback = None;
                    }
                }
            }
        }

        divider(ui, pal);
        body_text(ui, &tr("Custom symbol"), 11.5, pal.sub_strong);
        let add_label = tr("Add").into_owned();
        let add_w = (ui.painter().layout_no_wrap(add_label.clone(), FontId::proportional(13.0), pal.text).size().x + 28.0).max(72.0);
        let field_w = (ui.available_width() - add_w - 8.0).max(120.0);
        let custom_id = Id::new(("widget-config-markets-custom", key.clone()));
        let mut add_custom = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            text_field(ui, pal, &mut state.custom, field_w, "Custom symbol or CoinGecko id", custom_id);
            if button(ui, pal, &add_label, false, ButtonStyle::Primary, ButtonStyle::Secondary, true) {
                add_custom = true;
            }
        });
        if add_custom {
            let raw = state.custom.trim().to_string();
            let normalized = match category {
                MarketsCategory::Stocks => ferrocast_core::markets::normalize_stock_symbol(&raw),
                MarketsCategory::Crypto => ferrocast_core::markets::normalize_crypto_id(&raw),
            };
            match normalized {
                Err(_) => state.feedback = Some(MarketsFeedback::InvalidSymbol),
                Ok(key_value) => {
                    let exists = state.selected().contains(&key_value);
                    let len = state.selected().len();
                    if exists {
                        state.feedback = Some(MarketsFeedback::Duplicate);
                    } else if len >= max {
                        state.feedback = Some(MarketsFeedback::LimitReached);
                    } else {
                        state.selected_mut().push(key_value);
                        state.custom.clear();
                        state.feedback = None;
                    }
                }
            }
        }

        if let Some(feedback) = state.feedback {
            let msg = match feedback {
                MarketsFeedback::LimitReached => tr("You can select up to 6 per category. Remove one before adding another.").into_owned(),
                MarketsFeedback::EmptySelection => tr("Select at least one stock or crypto asset.").into_owned(),
                MarketsFeedback::InvalidSymbol => tr("Enter a valid symbol.").into_owned(),
                MarketsFeedback::Duplicate => tr("That symbol is already selected.").into_owned(),
            };
            body_text(ui, &msg, 11.5, pal.accent_text);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if button(ui, pal, &tr("Save"), false, ButtonStyle::Primary, ButtonStyle::Secondary, true) {
                let draft = MarketsConfig { stocks: state.stocks.clone(), crypto: state.crypto.clone() };
                match ferrocast_core::markets::normalize_markets_config(&draft) {
                    Ok(normalized) => {
                        state.stocks = normalized.stocks.clone();
                        state.crypto = normalized.crypto.clone();
                        state.feedback = None;
                        *action = Some(WidgetConfigAction::MarketsSave { stocks: normalized.stocks, crypto: normalized.crypto });
                    }
                    Err(_) => {
                        state.feedback = Some(if state.stocks.is_empty() && state.crypto.is_empty() {
                            MarketsFeedback::EmptySelection
                        } else {
                            MarketsFeedback::InvalidSymbol
                        });
                    }
                }
            }
            if button(ui, pal, &tr("Reset defaults"), false, ButtonStyle::Secondary, ButtonStyle::Secondary, true) {
                let defaults = MarketsConfig::default();
                state.stocks = defaults.stocks;
                state.crypto = defaults.crypto;
                state.query.clear();
                state.custom.clear();
                state.feedback = None;
                *action = Some(WidgetConfigAction::MarketsReset);
            }
        });
    });
    ui.ctx().data_mut(|d| d.insert_temp(state_key, state));
}

fn city_labels(entry: &ferrocast_core::weather::CityEntry) -> (&'static str, &'static str) {
    if matches!(language(), Lang::Es) {
        (entry.name_es, entry.country_es)
    } else {
        (entry.name_en, entry.country_en)
    }
}

fn weather_city_display(city: &str) -> String {
    if city.trim().is_empty() {
        return tr("No city set").into_owned();
    }
    match ferrocast_core::weather::city_entry(city) {
        Some(entry) => {
            let (name, country) = city_labels(entry);
            format!("{name}, {country}")
        }
        None => city.to_string(),
    }
}

fn draw_weather_body(ui: &mut Ui, pal: &Palette, info: &WidgetConfigInfo, action: &mut Option<WidgetConfigAction>) {
    let WidgetConfigBody::Weather { saved, loading, error, resolving, resolve_error } = &info.body else { return };
    let key = info.reference.key();
    let state_key = weather_state_id(&key);
    let mut state = ui.ctx().data(|d| d.get_temp::<WeatherUiState>(state_key)).unwrap_or_default();

    section_heading(ui, pal, &tr("Weather settings"));
    card(ui, pal, |ui| {
        body_text(ui, &tr("City for the Weather widget, found through Open-Meteo. No device location is used."), 11.5, pal.sub_strong);
        divider(ui, pal);
        body_text(ui, &tr("Current"), 11.5, pal.sub_strong);
        body_text(ui, &weather_city_display(&saved.city), 15.0, pal.text);
        let city_empty = saved.city.trim().is_empty();
        if *resolving {
            body_text(ui, &tr("Resolving…"), 11.5, pal.accent_text);
        }
        if let Some(e) = state.feedback {
            body_text(ui, &launcher_widgets::weather_error_text(e), 11.5, pal.accent_text);
        } else if let Some(e) = resolve_error {
            body_text(ui, &launcher_widgets::weather_error_text(*e), 11.5, pal.accent_text);
        }
        if !city_empty && saved.location.is_none() && !*resolving && state.feedback.is_none() && resolve_error.is_none() {
            body_text(ui, &tr("Not resolved yet"), 11.5, pal.accent_text);
        }
        if !city_empty && saved.location.is_some() && state.feedback.is_none() && resolve_error.is_none() && !*resolving {
            body_text(ui, &tr("Location saved"), 11.5, pal.sub_strong);
        }
        if *loading {
            body_text(ui, &tr("Loading weather…"), 11.5, pal.sub_strong);
        }
        if let Some(e) = error {
            body_text(ui, &launcher_widgets::weather_error_text(*e), 11.5, pal.accent_text);
        }
        if (resolve_error.is_some() || error.is_some())
            && button(ui, pal, &tr("Retry"), false, ButtonStyle::Secondary, ButtonStyle::Secondary, true)
        {
            state.feedback = None;
            *action = Some(WidgetConfigAction::WeatherRetry);
        }
        divider(ui, pal);
        body_text(ui, &tr("Weather unit"), 13.5, pal.text);
        body_text(ui, &tr("Temperature unit used by the Weather widget."), 11.5, pal.sub_strong);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for (unit, label) in [(TemperatureUnit::Celsius, "Celsius"), (TemperatureUnit::Fahrenheit, "Fahrenheit")] {
                if button(ui, pal, &tr(label), saved.unit == unit, ButtonStyle::SegmentOn, ButtonStyle::Segment, true) {
                    state.feedback = None;
                    *action = Some(WidgetConfigAction::WeatherSetUnit(unit));
                }
            }
        });
    });

    section_heading(ui, pal, &tr("Weather city"));
    card(ui, pal, |ui| {
        let query_id = Id::new(("widget-config-weather-query", key.clone()));
        let query_w = ui.available_width();
        text_field(ui, pal, &mut state.query, query_w, "Search cities…", query_id);
        let results = ferrocast_core::weather::search_cities(&state.query);
        if results.is_empty() {
            body_text(ui, &tr("No results"), 12.0, pal.sub_strong);
        } else {
            let saved_entry = ferrocast_core::weather::city_entry(&saved.city).map(|e| e.city);
            let saved_city = saved.city.trim().to_string();
            let mut chosen: Option<String> = None;
            let (_, list_rect) = ui.allocate_space(Vec2::new(ui.available_width(), 184.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(list_rect), |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(0.0, 4.0);
                egui::ScrollArea::vertical()
                    .id_salt(("widget-config-weather-results", key.clone()))
                    .max_height(184.0)
                    .auto_shrink([false, false])
                    .show_rows(ui, 36.0, results.len(), |ui, range| {
                        ui.set_width(ui.available_width());
                        for idx in range {
                            if let Some(entry) = results.get(idx) {
                                let (name, country) = city_labels(entry);
                                let selected = saved_entry == Some(entry.city) || saved_city.eq_ignore_ascii_case(entry.city);
                                let id = Id::new(("widget-config-weather-row", key.clone(), entry.city));
                                if result_row(ui, pal, id, selected, name, country, None, 36.0) {
                                    chosen = Some(entry.city.to_string());
                                }
                            }
                        }
                    });
            });
            if let Some(city) = chosen {
                state.feedback = None;
                *action = Some(WidgetConfigAction::WeatherSaveCity(city));
            }
        }
        divider(ui, pal);
        body_text(ui, &tr("Custom city"), 11.5, pal.sub_strong);
        let add_label = tr("Add").into_owned();
        let add_w = (ui.painter().layout_no_wrap(add_label.clone(), FontId::proportional(13.0), pal.text).size().x + 28.0).max(72.0);
        let field_w = (ui.available_width() - add_w - 8.0).max(120.0);
        let custom_id = Id::new(("widget-config-weather-custom", key.clone()));
        let mut add_custom = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            text_field(ui, pal, &mut state.custom, field_w, "e.g. Madrid", custom_id);
            if button(ui, pal, &add_label, false, ButtonStyle::Primary, ButtonStyle::Secondary, true) {
                add_custom = true;
            }
        });
        if add_custom {
            match ferrocast_core::weather::validate_city(&state.custom) {
                Ok(trimmed) => {
                    let city = trimmed.to_string();
                    state.custom.clear();
                    state.feedback = None;
                    *action = Some(WidgetConfigAction::WeatherSaveCity(city));
                }
                Err(e) => state.feedback = Some(e),
            }
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(state_key, state));
}

fn status_badge(ui: &mut Ui, pal: &Palette, tone: StatusTone, label: &str) {
    let dark = pal.text.r() > 128;
    let color = match (tone, dark) {
        (StatusTone::Ok, true) => Color32::from_rgb(89, 212, 153),
        (StatusTone::Ok, false) => Color32::from_rgb(10, 96, 56),
        (StatusTone::Warn, true) => Color32::from_rgb(240, 184, 76),
        (StatusTone::Warn, false) => Color32::from_rgb(122, 74, 0),
        (StatusTone::Error, true) => Color32::from_rgb(255, 140, 140),
        (StatusTone::Error, false) => Color32::from_rgb(164, 26, 26),
        (StatusTone::Neutral, _) => pal.sub_strong,
    };
    let font = FontId::proportional(12.0);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font.clone(), color);
    let (r, _) = ui.allocate_exact_size(Vec2::new(galley.size().x + 30.0, 22.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 11.0, color.gamma_multiply(0.16));
    p.circle_filled(Pos2::new(r.min.x + 11.0, r.center().y), 3.0, color);
    p.galley(Pos2::new(r.min.x + 20.0, r.center().y - galley.size().y / 2.0), galley, color);
}

fn password_field(ui: &mut Ui, pal: &Palette, text: &mut String, width: f32, hint: &str, id: Id) -> egui::Response {
    let fill = pal.lift(1.6);
    let radius = egui::CornerRadius::same(8);
    let r = ui
        .scope(|ui| {
            ui.spacing_mut().interact_size.y = 28.0;
            let v = ui.visuals_mut();
            v.text_edit_bg_color = Some(fill);
            v.selection.stroke = Stroke::new(1.0, pal.accent);
            for (w, f, line) in [
                (&mut v.widgets.inactive, fill, pal.border),
                (&mut v.widgets.hovered, pal.lift(2.4), pal.border.gamma_multiply(2.2)),
                (&mut v.widgets.active, pal.lift(2.4), pal.accent),
                (&mut v.widgets.open, pal.lift(2.4), pal.border.gamma_multiply(2.2)),
            ] {
                w.weak_bg_fill = f;
                w.bg_fill = f;
                w.bg_stroke = Stroke::new(1.0, line);
                w.corner_radius = radius;
                w.expansion = 0.0;
                w.fg_stroke.color = pal.text;
            }
            ui.add(
                egui::TextEdit::singleline(text)
                    .id(id)
                    .password(true)
                    .desired_width(width.max(120.0))
                    .font(FontId::proportional(12.5))
                    .hint_text(egui::RichText::new(hint).color(pal.sub_strong))
                    .margin(egui::Margin::symmetric(8, 5))
                    .min_size(Vec2::new(0.0, 28.0))
                    .vertical_align(egui::Align::Center),
            )
        })
        .inner;
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect.expand(1.0), 9.0, Stroke::new(2.0, pal.accent.gamma_multiply(0.7)), StrokeKind::Outside);
    }
    r
}

fn draw_github_body(ui: &mut Ui, pal: &Palette, info: &WidgetConfigInfo, action: &mut Option<WidgetConfigAction>) {
    let WidgetConfigBody::GitHub { has_token, tone, status, status_detail, summary, hint, can_refresh, can_retry } = &info.body else {
        return;
    };
    let reference_key = info.reference.key();
    let state_key = github_state_id(&reference_key);
    let mut state = ui.ctx().data(|d| d.get_temp::<GitHubUiState>(state_key)).unwrap_or_default();

    section_heading(ui, pal, &tr("GitHub account"));
    card(ui, pal, |ui| {
        status_badge(ui, pal, *tone, status);
        body_text(ui, status_detail, 11.5, pal.sub_strong);
        divider(ui, pal);
        body_text(ui, &tr("GitHub token"), 13.5, pal.text);
        let desc = if *has_token {
            "A GitHub token is stored in the Keychain. Enter a new one to replace it, or use Clear token to remove it."
        } else {
            "Stored in the macOS Keychain, never in a file. Without a saved token, Ferrocast uses gh auth token."
        };
        body_text(ui, &tr(desc), 11.5, pal.sub_strong);
        let field_w = ui.available_width();
        let field_id = Id::new(("widget-config-github-token", reference_key.clone()));
        let hint = if *has_token { "••••••••" } else { "ghp_…" };
        password_field(ui, pal, &mut state.token, field_w, hint, field_id);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if button(ui, pal, &tr("Save token"), false, ButtonStyle::Primary, ButtonStyle::Secondary, true) {
                let token = state.token.trim().to_string();
                state.token.clear();
                *action = Some(WidgetConfigAction::GitHubSaveToken(token));
            }
            if button(ui, pal, &tr("Clear token"), false, ButtonStyle::Secondary, ButtonStyle::Secondary, true) {
                state.token.clear();
                *action = Some(WidgetConfigAction::GitHubClearToken);
            }
        });
        body_text(
            ui,
            &tr("Token scopes: repo and notifications. Without a saved token, Ferrocast uses gh auth token."),
            11.5,
            pal.sub_strong,
        );
    });

    section_heading(ui, pal, &tr("Overview"));
    card(ui, pal, |ui| {
        body_text(ui, &tr("Current"), 11.5, pal.sub_strong);
        body_text(ui, summary, 13.5, pal.text);
        if let Some(text) = hint {
            body_text(ui, text, 11.5, pal.accent_text);
        }
        if *can_refresh || *can_retry {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if *can_refresh && button(ui, pal, &tr("Refresh"), false, ButtonStyle::Primary, ButtonStyle::Secondary, true) {
                    *action = Some(WidgetConfigAction::GitHubRefresh);
                }
                if *can_retry && button(ui, pal, &tr("Retry"), false, ButtonStyle::Primary, ButtonStyle::Secondary, true) {
                    *action = Some(WidgetConfigAction::GitHubRetry);
                }
            });
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(state_key, state));
}

fn draw_calendar_body(ui: &mut Ui, pal: &Palette, info: &WidgetConfigInfo, action: &mut Option<WidgetConfigAction>) {
    let WidgetConfigBody::Calendar { status, error, loading, summary } = &info.body else { return };
    let (tone, label, desc, can_connect, can_retry, can_settings, can_refresh): (StatusTone, String, &'static str, bool, bool, bool, bool) =
        if let Some(err) = error {
            match err {
                CalendarError::Unavailable => (
                    StatusTone::Warn,
                    tr("Calendar is not available on this Mac").into_owned(),
                    "This Mac does not provide calendar access to Ferrocast.",
                    false,
                    true,
                    true,
                    false,
                ),
                CalendarError::Other(_) => (
                    StatusTone::Error,
                    tr("Could not read calendars").into_owned(),
                    "Try again or check System Settings.",
                    false,
                    true,
                    false,
                    false,
                ),
            }
        } else if *loading || status.is_none() {
            (StatusTone::Neutral, tr("Loading…").into_owned(), "Checking calendar access…", false, false, false, false)
        } else {
            match status.unwrap() {
                AccessStatus::Authorized => (
                    StatusTone::Ok,
                    tr("Ready").into_owned(),
                    "Ferrocast reads your calendars on this Mac to show your schedule.",
                    false,
                    false,
                    false,
                    true,
                ),
                AccessStatus::NotDetermined => (
                    StatusTone::Neutral,
                    tr("Calendar access not requested").into_owned(),
                    "Allow Ferrocast to read your calendars to show upcoming events",
                    true,
                    false,
                    false,
                    false,
                ),
                AccessStatus::Denied => (
                    StatusTone::Warn,
                    tr("Calendar access is denied").into_owned(),
                    "Allow calendar access in System Settings, then try again.",
                    false,
                    true,
                    true,
                    false,
                ),
                AccessStatus::Restricted => (
                    StatusTone::Warn,
                    tr("Calendar access is restricted on this Mac").into_owned(),
                    "Calendar access is controlled by this Mac's restrictions.",
                    false,
                    false,
                    true,
                    false,
                ),
                AccessStatus::Unavailable => (
                    StatusTone::Warn,
                    tr("Calendar is not available on this Mac").into_owned(),
                    "This Mac does not provide calendar access to Ferrocast.",
                    false,
                    false,
                    true,
                    false,
                ),
                AccessStatus::Error => (
                    StatusTone::Error,
                    tr("Could not read calendars").into_owned(),
                    "Try again or check System Settings.",
                    false,
                    true,
                    false,
                    false,
                ),
            }
        };

    section_heading(ui, pal, &tr("Calendar access"));
    card(ui, pal, |ui| {
        status_badge(ui, pal, tone, &label);
        body_text(ui, &tr(desc), 11.5, pal.sub_strong);
        if can_connect || can_retry || can_settings || can_refresh {
            divider(ui, pal);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                if can_connect && button(ui, pal, &tr("Connect Calendar"), false, ButtonStyle::Primary, ButtonStyle::Secondary, true) {
                    *action = Some(WidgetConfigAction::CalendarConnect);
                }
                if can_retry && button(ui, pal, &tr("Retry"), false, ButtonStyle::Primary, ButtonStyle::Secondary, true) {
                    *action = Some(WidgetConfigAction::CalendarRetry);
                }
                if can_refresh && button(ui, pal, &tr("Refresh"), false, ButtonStyle::Primary, ButtonStyle::Secondary, true) {
                    *action = Some(WidgetConfigAction::CalendarRefresh);
                }
                if can_settings && button(ui, pal, &tr("Open System Settings"), false, ButtonStyle::Secondary, ButtonStyle::Secondary, true)
                {
                    *action = Some(WidgetConfigAction::CalendarOpenSettings);
                }
            });
        }
    });

    if !summary.trim().is_empty() {
        section_heading(ui, pal, &tr("Overview"));
        card(ui, pal, |ui| {
            body_text(ui, &tr("Current"), 11.5, pal.sub_strong);
            body_text(ui, summary, 13.5, pal.text);
        });
    }
}

fn switch(ui: &mut Ui, pal: &Palette, on: bool, accessible: &str) -> bool {
    let label = if on { tr("On") } else { tr("Off") };
    let font = FontId::proportional(11.5);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font.clone(), pal.text);
    let w = (galley.size().x + 26.0).max(54.0);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let accessible = format!("{accessible} {label}");
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, accessible.clone()));
    let hot = resp.hovered() || resp.is_pointer_button_down_on() || resp.has_focus();
    let (fill, ink, rim) = if on {
        (if hot { pal.accent.gamma_multiply(1.12) } else { pal.accent }, pal.on_accent, pal.accent)
    } else {
        (if hot { pal.lift(2.2) } else { pal.lift(1.4) }, pal.sub_strong, pal.border)
    };
    let p = ui.painter();
    p.rect_filled(r, 14.0, fill);
    p.rect_stroke(r, 14.0, Stroke::new(1.0, rim), StrokeKind::Inside);
    if resp.has_focus() {
        p.rect_stroke(r.expand(1.0), 15.0, Stroke::new(2.0, pal.accent.gamma_multiply(0.7)), StrokeKind::Outside);
    }
    p.galley(Pos2::new(r.center().x - galley.size().x / 2.0, r.center().y - galley.size().y / 2.0), galley, ink);
    resp.clicked()
}

fn draw_now_playing_body(ui: &mut Ui, pal: &Palette, info: &WidgetConfigInfo, action: &mut Option<WidgetConfigAction>) {
    let WidgetConfigBody::NowPlaying { enabled, status, track } = &info.body else { return };
    section_heading(ui, pal, &tr("Widget options"));
    card(ui, pal, |ui| {
        let mut toggled = false;
        ui.horizontal_top(|ui| {
            let sw_w = 66.0;
            let text_w = (ui.available_width() - sw_w - 12.0).max(140.0);
            ui.vertical(|ui| {
                ui.set_width(text_w);
                body_text(ui, &tr("Now playing in the notch"), 13.5, pal.text);
                body_text(
                    ui,
                    &tr(
                        "Shows what is playing on your Mac (browser, Spotify, Music, Podcasts, VLC…) in a pill at the notch. Hover it to open the player. Off by default.",
                    ),
                    11.5,
                    pal.sub_strong,
                );
            });
            toggled = switch(ui, pal, *enabled, &tr("Now playing in the notch"));
        });
        if toggled {
            *action = Some(WidgetConfigAction::NowPlayingSetEnabled(!*enabled));
        }
        divider(ui, pal);
        body_text(
            ui,
            &tr(
                "Shows any app that reports to macOS Now Playing. It uses an open-source helper that runs through macOS's own perl and needs no permission; it may stop working after a macOS update. The pill hides while nothing plays and when an app is full screen.",
            ),
            11.5,
            pal.sub_strong,
        );
    });

    section_heading(ui, pal, &tr("Overview"));
    card(ui, pal, |ui| {
        body_text(ui, &tr("Current"), 11.5, pal.sub_strong);
        body_text(ui, status, 13.5, pal.text);
        if let Some(title) = track {
            body_text(ui, title, 13.5, pal.text);
        }
        if !*enabled {
            body_text(ui, &tr("Turn it on to use the Now Playing widget and the notch player."), 11.5, pal.sub_strong);
        }
    });
}

fn extension_missing_required(prefs: &[PrefSpec], values: &Map<String, Value>) -> Vec<String> {
    prefs
        .iter()
        .filter(|p| p.required && values.get(&p.name).is_none_or(|v| v.is_null() || v.as_str() == Some("")))
        .map(|p| p.title.clone())
        .collect()
}

#[cfg(test)]
fn record_extension_field(ctx: &egui::Context, title: &str, rect: egui::Rect) {
    let mut rects: Vec<(String, egui::Rect)> = ctx.data(|d| d.get_temp(Id::new("widget-config-ext-field-rects"))).unwrap_or_default();
    rects.push((title.to_string(), rect));
    ctx.data_mut(|d| d.insert_temp(Id::new("widget-config-ext-field-rects"), rects));
}

fn draw_extension_pref(ui: &mut Ui, pal: &Palette, reference_key: &str, pref: &PrefSpec, state: &mut ExtensionPrefsUiState) {
    let title = if pref.required { trf("{title} (required)", &[("title", &pref.title)]) } else { pref.title.clone() };
    match pref.input() {
        PrefInput::Checkbox => {
            let mut on = state.values.get(&pref.name).and_then(Value::as_bool).unwrap_or(false);
            ui.horizontal_top(|ui| {
                let sw_w = 66.0;
                let text_w = (ui.available_width() - sw_w - 12.0).max(140.0);
                ui.vertical(|ui| {
                    ui.set_width(text_w);
                    body_text(ui, &title, 13.5, pal.text);
                    if !pref.description.trim().is_empty() {
                        body_text(ui, &pref.description, 11.5, pal.sub_strong);
                    }
                });
                if switch(ui, pal, on, &title) {
                    on = !on;
                    state.values.insert(pref.name.clone(), Value::Bool(on));
                }
            });
        }
        PrefInput::Dropdown => {
            body_text(ui, &title, 13.5, pal.text);
            if !pref.description.trim().is_empty() {
                body_text(ui, &pref.description, 11.5, pal.sub_strong);
            }
            let current = state.values.get(&pref.name).and_then(Value::as_str).unwrap_or("").to_string();
            let shown = pref.options.iter().find(|(_, v)| *v == current).map(|(t, _)| t.clone()).unwrap_or_else(|| current.clone());
            let id = Id::new(("widget-config-ext-pref", reference_key, pref.name.clone()));
            let _response = egui::ComboBox::from_id_salt(id)
                .selected_text(egui::RichText::new(shown).size(12.5))
                .width(220.0)
                .show_ui(ui, |ui| {
                    for (option_title, value) in &pref.options {
                        let selected = state.values.get(&pref.name).and_then(Value::as_str) == Some(value.as_str());
                        if ui.selectable_label(selected, option_title).clicked() {
                            state.values.insert(pref.name.clone(), Value::String(value.clone()));
                        }
                    }
                })
                .response;
            #[cfg(test)]
            record_extension_field(ui.ctx(), &pref.title, _response.rect);
        }
        input => {
            body_text(ui, &title, 13.5, pal.text);
            if !pref.description.trim().is_empty() {
                body_text(ui, &pref.description, 11.5, pal.sub_strong);
            }
            let mut value = state.values.get(&pref.name).and_then(Value::as_str).unwrap_or("").to_string();
            let hint = match pref.kind.as_str() {
                "file" | "directory" | "appPicker" => "Path or name",
                _ => "",
            };
            let id = Id::new(("widget-config-ext-pref", reference_key, pref.name.clone()));
            let width = ui.available_width();
            let _response = if input == PrefInput::Password {
                password_field(ui, pal, &mut value, width, "", id)
            } else {
                text_field(ui, pal, &mut value, width, hint, id)
            };
            #[cfg(test)]
            record_extension_field(ui.ctx(), &pref.title, _response.rect);
            state.values.insert(pref.name.clone(), Value::String(value));
        }
    }
}

fn draw_extension_body(ui: &mut Ui, pal: &Palette, info: &WidgetConfigInfo, action: &mut Option<WidgetConfigAction>) {
    let WidgetConfigBody::Extension {
        extension_title,
        extension_name,
        status,
        tone,
        detail,
        missing_prefs,
        can_retry,
        can_setup,
        prefs,
        saved,
    } = &info.body
    else {
        return;
    };
    let reference_key = info.reference.key();
    let state_key = extension_state_id(&reference_key);
    #[cfg(test)]
    ui.ctx().data_mut(|d| d.insert_temp(Id::new("widget-config-ext-field-rects"), Vec::<(String, egui::Rect)>::new()));
    let mut state =
        ui.ctx().data(|d| d.get_temp::<ExtensionPrefsUiState>(state_key)).unwrap_or_else(|| ExtensionPrefsUiState::from_body(prefs, saved));

    section_heading(ui, pal, &tr("Extension"));
    let mut setup_clicked = false;
    card(ui, pal, |ui| {
        let identity = if !extension_title.trim().is_empty() && extension_title != extension_name {
            format!("{extension_title} · {extension_name}")
        } else {
            extension_name.clone()
        };
        body_text(ui, &tr("Extension"), 11.5, pal.sub_strong);
        body_text(ui, &identity, 13.5, pal.text);
        divider(ui, pal);
        body_text(ui, &tr("State"), 11.5, pal.sub_strong);
        status_badge(ui, pal, *tone, status);
        if !detail.trim().is_empty() {
            body_text(ui, detail, 11.5, pal.sub_strong);
        }
        if !missing_prefs.is_empty() {
            let names = missing_prefs.join(", ");
            body_text(ui, &trf("Missing preferences: {names}", &[("names", &names)]), 11.5, pal.accent_text);
        }
        if *can_retry || *can_setup {
            divider(ui, pal);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                if *can_retry && button(ui, pal, &tr("Retry"), false, ButtonStyle::Primary, ButtonStyle::Secondary, true) {
                    *action = Some(WidgetConfigAction::ExtensionRetry);
                }
                if *can_setup && button(ui, pal, &tr("Set up preferences"), false, ButtonStyle::Primary, ButtonStyle::Secondary, true) {
                    setup_clicked = true;
                    *action = Some(WidgetConfigAction::ExtensionSetupPrefs);
                }
            });
        }
    });

    if prefs.is_empty() {
        section_heading(ui, pal, &tr("Widget preferences"));
        card(ui, pal, |ui| {
            body_text(ui, &tr("No preferences for this widget."), 12.5, pal.sub_strong);
        });
    } else {
        if setup_clicked {
            let top = ui.cursor().min;
            ui.scroll_to_rect(egui::Rect::from_min_size(top, Vec2::new(1.0, 1.0)), Some(egui::Align::TOP));
        }
        section_heading(ui, pal, &tr("Widget preferences"));
        card(ui, pal, |ui| {
            body_text(
                ui,
                &tr(
                    "Saved in a file on this Mac (extensions/<name>/preferences.json in Ferrocast's data folder), not in the Keychain. Passwords are masked here and never written to the log.",
                ),
                11.5,
                pal.sub_strong,
            );
            divider(ui, pal);
            for pref in prefs {
                draw_extension_pref(ui, pal, &reference_key, pref, &mut state);
            }
            if let Some(ExtensionPrefsFeedback::RequiredMissing(names)) = &state.feedback {
                let names = names.join(", ");
                body_text(ui, &trf("Missing preferences: {names}", &[("names", &names)]), 11.5, pal.accent_text);
            }
            divider(ui, pal);
            if button(ui, pal, &tr("Save"), false, ButtonStyle::Primary, ButtonStyle::Secondary, true) {
                let missing = extension_missing_required(prefs, &state.values);
                if !missing.is_empty() {
                    state.feedback = Some(ExtensionPrefsFeedback::RequiredMissing(missing));
                } else {
                    state.feedback = None;
                    let values = prefs
                        .iter()
                        .map(|p| {
                            let value = state.values.get(&p.name).cloned().unwrap_or_else(|| p.form_value(saved));
                            (p.name.clone(), value)
                        })
                        .collect();
                    *action = Some(WidgetConfigAction::ExtensionSavePrefs { values });
                }
            }
        });
    }
    ui.ctx().data_mut(|d| d.insert_temp(state_key, state));
}

fn draw_card_section(ui: &mut Ui, pal: &Palette, info: &WidgetConfigInfo, action: &mut Option<WidgetConfigAction>) {
    let _ = info.default_width;
    section_heading(ui, pal, &tr("Card"));
    card(ui, pal, |ui| {
        body_text(ui, &tr("Width"), 13.5, pal.text);
        body_text(
            ui,
            &tr("Choose how many grid units the card takes. Default follows the number of cards in the row."),
            11.5,
            pal.sub_strong,
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            if button(ui, pal, &tr("Default"), info.width_override.is_none(), ButtonStyle::SegmentOn, ButtonStyle::Segment, true) {
                *action = Some(WidgetConfigAction::SetWidth(None));
            }
            for &width in &WIDGET_WIDTHS {
                let label = width.to_string();
                let selected = info.width_override == Some(width);
                if button(ui, pal, &label, selected, ButtonStyle::SegmentOn, ButtonStyle::Segment, true) {
                    *action = Some(WidgetConfigAction::SetWidth(Some(width)));
                }
            }
        });
        divider(ui, pal);
        body_text(ui, &tr("Launcher"), 13.5, pal.text);
        body_text(ui, &tr("Show this card in the compact launcher. Up to four widgets can be shown at once."), 11.5, pal.sub_strong);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if info.selected {
                if button(ui, pal, &tr("Remove"), false, ButtonStyle::Secondary, ButtonStyle::Secondary, true) {
                    *action = Some(WidgetConfigAction::Remove);
                }
            } else {
                let enabled = !info.is_full;
                if button(ui, pal, &tr("Add"), false, ButtonStyle::Primary, ButtonStyle::Secondary, enabled) {
                    *action = Some(WidgetConfigAction::Add);
                }
            }
        });
        if !info.selected && info.is_full {
            body_text(ui, &tr("The launcher is full (4 widgets). Remove one before adding this one."), 11.5, pal.accent_text);
        }
    });
}

fn button(
    ui: &mut Ui,
    pal: &Palette,
    label: &str,
    selected: bool,
    style_selected: ButtonStyle,
    style_rest: ButtonStyle,
    enabled: bool,
) -> bool {
    let style = if selected { style_selected } else { style_rest };
    let font = FontId::proportional(13.0);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font.clone(), pal.text);
    let segment = matches!(style, ButtonStyle::Segment | ButtonStyle::SegmentOn);
    let min_w = if segment { 46.0 } else { 72.0 };
    let w = (galley.size().x + if segment { 22.0 } else { 28.0 }).max(min_w);
    let h = if segment { 30.0 } else { 32.0 };
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), sense);
    let resp = if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let hot = enabled && (resp.hovered() || resp.is_pointer_button_down_on() || resp.has_focus());
    let (fill, ink, rim) = match style {
        ButtonStyle::Primary => (if hot { pal.accent.gamma_multiply(1.12) } else { pal.accent }, pal.on_accent, pal.accent),
        ButtonStyle::Secondary => (if hot { pal.sel } else { pal.lift(1.6) }, if enabled { pal.text } else { pal.sub }, pal.border),
        ButtonStyle::SegmentOn => (if hot { pal.accent.gamma_multiply(1.12) } else { pal.accent }, pal.on_accent, pal.accent),
        ButtonStyle::Segment => (if hot { pal.lift(2.2) } else { pal.lift(1.3) }, pal.text, pal.border),
    };
    let ink = if enabled { ink } else { pal.sub.gamma_multiply(0.8) };
    let p = ui.painter();
    p.rect_filled(r, 8.0, if enabled { fill } else { pal.lift(1.2) });
    p.rect_stroke(r, 8.0, Stroke::new(1.0, rim), StrokeKind::Inside);
    if enabled && resp.has_focus() {
        p.rect_stroke(r.expand(1.0), 9.0, Stroke::new(2.0, pal.accent.gamma_multiply(0.7)), StrokeKind::Outside);
    }
    p.galley(Pos2::new(r.center().x - galley.size().x / 2.0, r.center().y - galley.size().y / 2.0), galley, ink);
    enabled && resp.clicked()
}
