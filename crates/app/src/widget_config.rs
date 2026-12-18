//! Dedicated full-screen configuration screens for launcher widgets.
//!
//! Shared chrome lives here: the widget identity header, the scrollable body, the generic Card
//! section (width, add/remove) and the Obsidian Glass styling. Per-widget bodies are split into
//! small functions so later tasks can replace each specialized seam without touching routing or
//! the shared chrome.

use crate::app::launcher_widgets;
use crate::ui::Palette;
use egui::{Align2, Color32, FontId, Pos2, Sense, Stroke, StrokeKind, Ui, Vec2};
use ferrocast_core::i18n::tr;
use ferrocast_core::widgets::{Widget, WidgetRef, WIDGET_WIDTHS};

/// Which shared action the config screen produced this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetConfigAction {
    /// Persist a width override; `None` clears the override back to Default.
    SetWidth(Option<u8>),
    /// Add this widget to the launcher selection (respecting the four-card cap).
    Add,
    /// Remove this widget from the launcher selection.
    Remove,
}

/// Per-widget body content prepared outside the drawing layer.
#[derive(Clone, Debug)]
pub enum WidgetConfigBody {
    /// Static widgets (Recent command, Activity, Notes, Recent chats): read-only status rows.
    Static { rows: Vec<(String, String)>, hint: String },
    /// Neutral summary used until the dedicated Markets/Weather/GitHub/Calendar/Now Playing
    /// screens fill in their own options.
    Specialized { summary: String },
    /// Extension widget identity while the extension preferences form is still to come.
    Extension { extension_title: String, extension_name: String, state: String },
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

fn draw_placeholder_body(ui: &mut Ui, pal: &Palette, summary: &str, action: &mut Option<WidgetConfigAction>) {
    let _ = action;
    section_heading(ui, pal, &tr("Widget options"));
    card(ui, pal, |ui| {
        if !summary.trim().is_empty() {
            body_text(ui, &tr("Current"), 11.5, pal.sub_strong);
            body_text(ui, summary, 13.5, pal.text);
            divider(ui, pal);
        }
        body_text(ui, &tr("No extra options yet."), 12.0, pal.sub_strong);
    });
}

/// T3 seam: replace with searchable stock/crypto pickers, chips, save/reset and status.
fn draw_markets_body(ui: &mut Ui, pal: &Palette, info: &WidgetConfigInfo, action: &mut Option<WidgetConfigAction>) {
    let summary = match &info.body {
        WidgetConfigBody::Specialized { summary } => summary.as_str(),
        _ => "",
    };
    draw_placeholder_body(ui, pal, summary, action);
}

/// T3 seam: replace with the searchable city picker, unit control, save and status.
fn draw_weather_body(ui: &mut Ui, pal: &Palette, info: &WidgetConfigInfo, action: &mut Option<WidgetConfigAction>) {
    let summary = match &info.body {
        WidgetConfigBody::Specialized { summary } => summary.as_str(),
        _ => "",
    };
    draw_placeholder_body(ui, pal, summary, action);
}

/// T4 seam: replace with GitHub account connection, token and refresh actions.
fn draw_github_body(ui: &mut Ui, pal: &Palette, info: &WidgetConfigInfo, action: &mut Option<WidgetConfigAction>) {
    let summary = match &info.body {
        WidgetConfigBody::Specialized { summary } => summary.as_str(),
        _ => "",
    };
    draw_placeholder_body(ui, pal, summary, action);
}

/// T4 seam: replace with calendar permission status and Connect/Retry/System Settings actions.
fn draw_calendar_body(ui: &mut Ui, pal: &Palette, info: &WidgetConfigInfo, action: &mut Option<WidgetConfigAction>) {
    let summary = match &info.body {
        WidgetConfigBody::Specialized { summary } => summary.as_str(),
        _ => "",
    };
    draw_placeholder_body(ui, pal, summary, action);
}

/// T4 seam: replace with the Now Playing widget option and actions.
fn draw_now_playing_body(ui: &mut Ui, pal: &Palette, info: &WidgetConfigInfo, action: &mut Option<WidgetConfigAction>) {
    let summary = match &info.body {
        WidgetConfigBody::Specialized { summary } => summary.as_str(),
        _ => "",
    };
    draw_placeholder_body(ui, pal, summary, action);
}

/// T5 seam: replace with the extension preference form, save-merge and Reload actions.
fn draw_extension_body(ui: &mut Ui, pal: &Palette, info: &WidgetConfigInfo, action: &mut Option<WidgetConfigAction>) {
    let _ = action;
    let WidgetConfigBody::Extension { extension_title, extension_name, state } = &info.body else { return };
    section_heading(ui, pal, &tr("Extension"));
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
        body_text(ui, state, 13.5, pal.text);
        divider(ui, pal);
        body_text(ui, &tr("No extra options yet."), 12.0, pal.sub_strong);
    });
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
