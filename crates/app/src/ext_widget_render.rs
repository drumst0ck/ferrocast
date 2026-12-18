//! Raycast-compatible extension widget card rendering for the launcher (T10).
//!
//! Draws the T9 [`WidgetState`] into the same 160 px glass card chrome as native widgets: display
//! states (disabled, missing, setup required, error, loading, cached non-live) and the eight
//! Raycast widget templates. No network or blocking work happens here; every coordinate stays
//! inside the card rect and text is elided to its cell so 3-unit cards never overflow.

use crate::ext_widgets::{WidgetErrorKind, WidgetState, WidgetStatus};
use egui::{Align2, Color32, FontId, Pos2, Rect, Stroke, StrokeKind, Ui};
use ferrocast_core::extensions::protocol::Node;
use ferrocast_core::i18n::{tr, trf};
use serde_json::{Map, Value};
use std::time::Duration;

/// Obsidian Glass colours needed by extension cards (copied from launcher_widgets::Glass so this
/// module stays independent of the private glass struct).
#[derive(Clone, Copy)]
pub(crate) struct ExtPalette {
    pub text: Color32,
    pub text2: Color32,
    pub text3: Color32,
    pub accent: Color32,
    pub accent_line: Color32,
    pub track: Color32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MenuActionEntry {
    Header(String),
    Action(ActionInfo),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ActionInfo {
    pub id: String,
    pub title: String,
    pub shortcut: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CardButton {
    Retry,
    Configure,
    ShowError,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct CardRender {
    pub primary: Option<String>,
    /// `(rect, first action id)` for each rendered item; `None` when the item has no actions.
    pub items: Vec<(Rect, Option<String>)>,
    /// `(rect, action id)` for explicit controls such as media play/next/previous.
    pub controls: Vec<(Rect, String)>,
    /// `(rect, button)` for Retry / Configure / Show error affordances.
    pub buttons: Vec<(Rect, CardButton)>,
    /// `(progress rect, fraction 0..=1)` for the Media/Timer progress bar.
    pub progress: Option<(Rect, f32)>,
    /// True while a live Timer (or playing Media) should repaint every second.
    pub needs_tick: bool,
    pub actions: Vec<MenuActionEntry>,
    pub title: String,
}

fn val_str<'a>(p: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    p.get(key).and_then(Value::as_str)
}

fn val_f64(p: &Map<String, Value>, key: &str) -> Option<f64> {
    p.get(key).and_then(Value::as_f64).filter(|v| v.is_finite())
}

fn val_i64(p: &Map<String, Value>, key: &str) -> Option<i64> {
    p.get(key).and_then(Value::as_i64)
}

fn val_bool(p: &Map<String, Value>, key: &str) -> bool {
    p.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn shortcut_label(v: Option<&Value>) -> Option<String> {
    let o = v?.as_object()?;
    let key = o.get("key").and_then(Value::as_str)?;
    let mut parts = Vec::new();
    for m in o.get("modifiers").and_then(Value::as_array).into_iter().flatten() {
        match m.as_str() {
            Some("cmd") => parts.push("⌘".to_string()),
            Some("shift") => parts.push("⇧".to_string()),
            Some("opt") | Some("alt") => parts.push("⌥".to_string()),
            Some("ctrl") => parts.push("⌃".to_string()),
            _ => {}
        }
    }
    parts.push(match key {
        "return" => "↵".into(),
        "arrowRight" => "→".into(),
        "arrowLeft" => "←".into(),
        k if k.chars().count() == 1 => k.to_uppercase(),
        k => k.to_string(),
    });
    Some(parts.concat())
}

fn action_info(n: &Node) -> Option<ActionInfo> {
    if !(n.t == "Action" || n.t.starts_with("Action.")) {
        return None;
    }
    let id = val_str(&n.p, "_id")?.to_string();
    let title = val_str(&n.p, "title").unwrap_or("").to_string();
    Some(ActionInfo { id, title, shortcut: shortcut_label(n.p.get("shortcut")) })
}

fn collect_panel_entries(n: &Node, out: &mut Vec<MenuActionEntry>) {
    match n.t.as_str() {
        "ActionPanel" => {
            for c in &n.c {
                collect_panel_entries(c, out);
            }
        }
        "ActionPanel.Section" => {
            if let Some(title) = val_str(&n.p, "title").filter(|t| !t.is_empty()) {
                out.push(MenuActionEntry::Header(title.to_string()));
            }
            for c in &n.c {
                collect_panel_entries(c, out);
            }
        }
        "ActionPanel.Submenu" => {
            if let Some(title) = val_str(&n.p, "title").filter(|t| !t.is_empty()) {
                out.push(MenuActionEntry::Header(title.to_string()));
            }
            for c in &n.c {
                collect_panel_entries(c, out);
            }
        }
        _ => {
            if let Some(a) = action_info(n) {
                out.push(MenuActionEntry::Action(a));
            }
        }
    }
}

fn card_panel(tree: &Node) -> Option<&Node> {
    tree.c.iter().find(|c| c.t == "ActionPanel")
}

fn item_panel(item: &Node) -> Option<&Node> {
    item.c.iter().find(|c| c.t == "ActionPanel")
}

/// Card ActionPanel entries (actions plus section/submenu headers) in tree order.
pub(crate) fn card_action_entries(tree: &Node) -> Vec<MenuActionEntry> {
    let mut out = Vec::new();
    if let Some(panel) = card_panel(tree) {
        collect_panel_entries(panel, &mut out);
    }
    out
}

fn flat_actions(n: &Node, out: &mut Vec<ActionInfo>) {
    match n.t.as_str() {
        "ActionPanel" | "ActionPanel.Section" | "ActionPanel.Submenu" => {
            for c in &n.c {
                flat_actions(c, out);
            }
        }
        _ => {
            if let Some(a) = action_info(n) {
                out.push(a);
            }
        }
    }
}

pub(crate) fn panel_actions(node: Option<&Node>) -> Vec<ActionInfo> {
    let mut out = Vec::new();
    if let Some(n) = node {
        flat_actions(n, &mut out);
    }
    out
}

fn item_action_entries(tree: &Node) -> Vec<(String, ActionInfo)> {
    let mut out = Vec::new();
    for child in &tree.c {
        if is_item(child) {
            let id = val_str(&child.p, "id").unwrap_or("").to_string();
            if let Some(a) = panel_actions(item_panel(child)).into_iter().next() {
                out.push((id, a));
            }
        }
    }
    out
}

/// First card action id (item action leading when there is a single actionable item).
pub(crate) fn primary_action(tree: &Node) -> Option<String> {
    let items = item_action_entries(tree);
    if items.len() == 1 && count_items(tree) == 1 {
        return Some(items[0].1.id.clone());
    }
    panel_actions(card_panel(tree)).into_iter().next().map(|a| a.id)
}

/// First action id of the nth (1-based) item, for ⌘1–⌘9 item shortcuts.
pub(crate) fn nth_item_action(tree: &Node, n: usize) -> Option<String> {
    item_action_entries(tree).get(n.checked_sub(1)?).map(|(_, a)| a.id.clone())
}

fn is_item(n: &Node) -> bool {
    matches!(n.t.as_str(), "Widget.Charts.Item" | "Widget.Gauges.Item" | "Widget.List.Item" | "Widget.Stats.Item")
}

fn count_items(tree: &Node) -> usize {
    tree.c.iter().filter(|c| is_item(c)).count()
}

/// Localized compact message for the error/disabled display states (also used by the Show error
/// menu action and failed action toasts).
pub(crate) fn state_message(state: &WidgetState) -> String {
    if state.disabled {
        return tr("Extension turned off").into_owned();
    }
    match &state.status {
        WidgetStatus::Error(WidgetErrorKind::MissingExtension) => tr("Extension not installed").into_owned(),
        WidgetStatus::Error(WidgetErrorKind::MissingWidget) => tr("Widget not found").into_owned(),
        WidgetStatus::Error(WidgetErrorKind::MissingEntry) => tr("Widget file missing").into_owned(),
        WidgetStatus::Error(WidgetErrorKind::SetupRequired(_)) => tr("Setup required").into_owned(),
        WidgetStatus::Error(WidgetErrorKind::Timeout) => tr("Widget timed out").into_owned(),
        WidgetStatus::Error(WidgetErrorKind::Runtime(_)) => tr("Widget error").into_owned(),
        WidgetStatus::Error(WidgetErrorKind::Spawn(_)) => tr("Could not start widget").into_owned(),
        WidgetStatus::Error(WidgetErrorKind::Closed) => tr("Widget stopped").into_owned(),
        WidgetStatus::Loading | WidgetStatus::Ready | WidgetStatus::Running => String::new(),
    }
}

/// Full error text for the Show error affordance/toast (host label plus extension detail).
pub(crate) fn state_toast(state: &WidgetState) -> String {
    let title = state_message(state);
    let detail = match &state.status {
        WidgetStatus::Error(WidgetErrorKind::Runtime(msg)) | WidgetStatus::Error(WidgetErrorKind::Spawn(msg)) if !msg.is_empty() => {
            msg.clone()
        }
        _ => String::new(),
    };
    if detail.is_empty() {
        title
    } else {
        format!("{title}: {detail}")
    }
}

fn is_error(state: &WidgetState) -> bool {
    matches!(state.status, WidgetStatus::Error(_))
}

fn parse_hex(hex: &str) -> Option<Color32> {
    let h = hex.strip_prefix('#').unwrap_or(hex);
    let parse = |s: &str| u8::from_str_radix(s, 16).ok();
    match h.len() {
        6 => Some(Color32::from_rgb(parse(&h[0..2])?, parse(&h[2..4])?, parse(&h[4..6])?)),
        8 => Some(Color32::from_rgba_unmultiplied(parse(&h[0..2])?, parse(&h[2..4])?, parse(&h[4..6])?, parse(&h[6..8])?)),
        3 => {
            let d = |i: usize| u8::from_str_radix(&h[i..i + 1].repeat(2), 16).ok();
            Some(Color32::from_rgb(d(0)?, d(1)?, d(2)?))
        }
        _ => None,
    }
}

/// Parse Raycast Color values: hex strings, named constants or `{ red, green, blue }`-like objects.
pub(crate) fn parse_color(v: Option<&Value>, fallback: Color32) -> Color32 {
    let Some(v) = v else { return fallback };
    match v {
        Value::String(s) => {
            let lower = s.trim().to_ascii_lowercase();
            if let Some(c) = parse_hex(&lower) {
                return c;
            }
            match lower.as_str() {
                "red" => Color32::from_rgb(255, 69, 58),
                "orange" => Color32::from_rgb(255, 159, 10),
                "yellow" => Color32::from_rgb(255, 214, 10),
                "green" => Color32::from_rgb(50, 215, 75),
                "blue" | "blueberry" => Color32::from_rgb(10, 132, 255),
                "purple" => Color32::from_rgb(191, 90, 242),
                "magenta" | "pink" => Color32::from_rgb(255, 55, 95),
                "primarytext" | "primary" => fallback,
                "secondarytext" | "secondary" | "grey" | "gray" => fallback.gamma_multiply(0.72),
                "background" => Color32::from_rgb(30, 30, 34),
                "backgroundsecondary" => Color32::from_rgb(44, 44, 50),
                "backgroundtertiary" => Color32::from_rgb(58, 58, 66),
                _ => fallback,
            }
        }
        Value::Object(o) => {
            let r = o.get("red").and_then(Value::as_u64).map(|x| x as u8);
            let g = o.get("green").and_then(Value::as_u64).map(|x| x as u8);
            let b = o.get("blue").and_then(Value::as_u64).map(|x| x as u8);
            match (r, g, b) {
                (Some(r), Some(g), Some(b)) => Color32::from_rgb(r, g, b),
                _ => fallback,
            }
        }
        _ => fallback,
    }
}

/// Initial/fallback glyph for a Raycast ImageLike value (string path, icon name or object).
fn image_initial(v: Option<&Value>) -> Option<String> {
    let text = match v? {
        Value::String(s) => s.clone(),
        Value::Object(o) => {
            let source = o.get("source").or_else(|| o.get("value")).or_else(|| o.get("name")).or_else(|| o.get("text"));
            match source {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Object(inner)) => inner.get("source").and_then(Value::as_str).unwrap_or("").to_string(),
                _ => String::new(),
            }
        }
        _ => String::new(),
    };
    let base = text.rsplit('/').next().unwrap_or(&text);
    let stem = base.rsplit_once('.').map(|(a, _)| a).unwrap_or(base);
    let ch = stem.chars().find(|c| c.is_alphanumeric())?;
    Some(ch.to_uppercase().collect())
}

fn accessory_text(v: &Value) -> Option<(String, Option<Color32>)> {
    match v {
        Value::String(s) if !s.is_empty() => Some((s.clone(), None)),
        Value::Number(n) => Some((n.to_string(), None)),
        Value::Object(o) => {
            let text = o.get("text").and_then(Value::as_str).or_else(|| o.get("value").and_then(Value::as_str)).map(str::to_string);
            let color = o.get("color").map(|c| parse_color(Some(c), Color32::WHITE));
            text.map(|t| (t, color))
        }
        _ => None,
    }
}

fn toggle_clicked(ui: &Ui, rect: Rect, id: egui::Id) -> bool {
    let resp = ui.interact(rect, id, egui::Sense::click());
    resp.clicked()
}

fn elide(p: &egui::Painter, text: &str, font: FontId, max_w: f32) -> String {
    if max_w <= 0.0 {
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
        let cand: String = chars[..mid].iter().collect::<String>() + "…";
        if width(&cand) <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo == 0 {
        "…".to_string()
    } else {
        chars[..lo].iter().collect::<String>().trim_end().to_string() + "…"
    }
}

fn proj_min_max(values: &[(Option<f64>, f64)], min: Option<f64>, max: Option<f64>) -> (f64, f64) {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for (_, v) in values {
        if *v < lo {
            lo = *v;
        }
        if *v > hi {
            hi = *v;
        }
    }
    if !lo.is_finite() || !hi.is_finite() {
        lo = 0.0;
        hi = 1.0;
    }
    if (hi - lo).abs() < 1e-9 {
        hi = lo + 1.0;
    }
    let (mut a, mut b) = (min.unwrap_or(lo), max.unwrap_or(hi));
    if a.partial_cmp(&b) != Some(std::cmp::Ordering::Less) {
        a = lo;
        b = hi;
    }
    (a, b)
}

fn parse_points(p: &Map<String, Value>) -> (Vec<(Option<f64>, f64)>, bool) {
    let raw = p.get("points").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut plain = Vec::with_capacity(raw.len());
    let mut timed = Vec::new();
    let mut is_timed = false;
    for (i, v) in raw.iter().enumerate() {
        match v {
            Value::Null => plain.push((Some(i as f64), f64::NAN)),
            Value::Number(num) => {
                if let Some(x) = num.as_f64().filter(|x| x.is_finite()) {
                    plain.push((Some(i as f64), x));
                }
            }
            Value::Object(o) => {
                is_timed = true;
                let t = o.get("time").and_then(Value::as_f64).unwrap_or(i as f64);
                let val = o.get("value").and_then(Value::as_f64);
                timed.push((t, val));
            }
            _ => {}
        }
    }
    if is_timed {
        timed.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let out = timed.into_iter().map(|(t, v)| (Some(t), v.unwrap_or(f64::NAN))).collect();
        (out, true)
    } else {
        (plain, false)
    }
}

fn draw_rounded(ui: &Ui, rect: Rect, radius: f32, fill: Color32, stroke: Option<Stroke>) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let p = ui.painter();
    p.rect_filled(rect, radius, fill);
    if let Some(s) = stroke {
        p.rect_stroke(rect, radius, s, StrokeKind::Inside);
    }
}

fn draw_pill(ui: &Ui, rect: Rect, label: &str, pal: &ExtPalette, accent: bool) -> bool {
    let p = ui.painter();
    draw_rounded(
        ui,
        rect,
        8.0,
        if accent { pal.accent } else { pal.track },
        Some(Stroke::new(1.0, if accent { pal.accent } else { pal.accent_line })),
    );
    let font = FontId::proportional(10.5);
    let shown = elide(p, label, font.clone(), rect.width() - 8.0);
    p.text(rect.center(), Align2::CENTER_CENTER, shown, font, if accent { Color32::WHITE } else { pal.text });
    false
}

#[allow(clippy::too_many_arguments)]
fn draw_error_button(ui: &Ui, x: &mut f32, y: f32, h: f32, max_x: f32, label: &str, pal: &ExtPalette, accent: bool) -> Option<Rect> {
    let p = ui.painter();
    let font = FontId::proportional(10.5);
    let w = (p.layout_no_wrap(label.to_string(), font, Color32::WHITE).size().x + 18.0).min((max_x - *x).max(0.0));
    if w < 12.0 {
        return None;
    }
    let rect = Rect::from_min_size(Pos2::new(*x, y), egui::Vec2::new(w, h));
    draw_pill(ui, rect, label, pal, accent);
    *x += w + 6.0;
    Some(rect)
}

fn draw_state_card(ui: &Ui, pal: &ExtPalette, _card: Rect, content: Rect, state: &WidgetState, render: &mut CardRender, interactive: bool) {
    let p = ui.painter();
    let title = state_message(state);
    let font = FontId::proportional(12.5);
    let title_text = elide(p, &title, font.clone(), content.width());
    let title_pos = Pos2::new(content.min.x, content.min.y + 4.0);
    p.text(title_pos, Align2::LEFT_TOP, title_text, font, pal.text);

    let desc = if state.disabled {
        tr("Enable Raycast extensions in Settings → Integrations to use this widget.").into_owned()
    } else {
        match &state.status {
            WidgetStatus::Error(WidgetErrorKind::SetupRequired(missing)) => {
                let names = missing.join(", ");
                trf("Missing preferences: {names}", &[("names", &names)])
            }
            WidgetStatus::Error(WidgetErrorKind::Runtime(msg)) => msg.clone(),
            WidgetStatus::Error(WidgetErrorKind::Spawn(msg)) => msg.clone(),
            WidgetStatus::Error(WidgetErrorKind::Closed) => String::new(),
            WidgetStatus::Error(WidgetErrorKind::MissingExtension)
            | WidgetStatus::Error(WidgetErrorKind::MissingWidget)
            | WidgetStatus::Error(WidgetErrorKind::MissingEntry) => {
                if state.description.is_empty() {
                    String::new()
                } else {
                    state.description.clone()
                }
            }
            WidgetStatus::Error(WidgetErrorKind::Timeout) => String::new(),
            WidgetStatus::Loading | WidgetStatus::Ready | WidgetStatus::Running => String::new(),
        }
    };
    if !desc.is_empty() && desc != title {
        let df = FontId::proportional(10.5);
        let shown = elide(p, &desc, df.clone(), content.width());
        let max_y = content.max.y - 24.0;
        if content.min.y + 22.0 < max_y {
            p.text(Pos2::new(content.min.x, content.min.y + 22.0), Align2::LEFT_TOP, shown, df, pal.text2);
        }
    }

    let mut x = content.min.x;
    let y = (content.max.y - 20.0).max(content.min.y + 26.0);
    let needs_retry = matches!(
        state.status,
        WidgetStatus::Error(WidgetErrorKind::Timeout | WidgetErrorKind::Runtime(_) | WidgetErrorKind::Spawn(_) | WidgetErrorKind::Closed)
    );
    let needs_configure = matches!(state.status, WidgetStatus::Error(WidgetErrorKind::SetupRequired(_)));
    if needs_retry {
        let label = tr("Retry");
        let label = label.as_ref();
        if let Some(r) = draw_error_button(ui, &mut x, y, 20.0, content.max.x, label, pal, true) {
            if interactive && toggle_clicked(ui, r, egui::Id::new(("ext-card-retry", &state.key))) {
                render.buttons.push((r, CardButton::Retry));
            }
        }
        let label = tr("Show error");
        let label = label.as_ref();
        if let Some(r) = draw_error_button(ui, &mut x, y, 20.0, content.max.x, label, pal, false) {
            if interactive && toggle_clicked(ui, r, egui::Id::new(("ext-card-show-error", &state.key))) {
                render.buttons.push((r, CardButton::ShowError));
            }
        }
    } else if needs_configure {
        let label = tr("Configure…");
        let label = label.as_ref();
        if let Some(r) = draw_error_button(ui, &mut x, y, 20.0, content.max.x, label, pal, true) {
            if interactive && toggle_clicked(ui, r, egui::Id::new(("ext-card-configure", &state.key))) {
                render.buttons.push((r, CardButton::Configure));
            }
        }
    }
    let _ = is_error(state);
}

fn draw_note(ui: &Ui, pal: &ExtPalette, content: Rect, text: &str, render: &mut CardRender) {
    let p = ui.painter();
    let font = FontId::proportional(9.5);
    let shown = elide(p, text, font.clone(), content.width());
    p.text(Pos2::new(content.min.x, content.max.y - 12.0), Align2::LEFT_BOTTOM, shown, font, pal.text3);
    let _ = render;
}

fn draw_header_line(p: &egui::Painter, pal: &ExtPalette, content: Rect, text: &str, accessories: &[Value]) -> Rect {
    let font = FontId::proportional(11.0);
    let y = content.min.y;
    let mut right = content.max.x;
    let acc_font = FontId::proportional(9.5);
    for a in accessories.iter().rev() {
        if let Some((t, color)) = accessory_text(a) {
            let shown = elide(p, &t, acc_font.clone(), (right - content.min.x) * 0.4);
            let w = p.layout_no_wrap(shown.clone(), acc_font.clone(), Color32::WHITE).size().x;
            if w > 0.0 && right - w > content.min.x + 30.0 {
                p.text(Pos2::new(right, y + 6.0), Align2::RIGHT_CENTER, shown, acc_font.clone(), color.unwrap_or(pal.text2));
                right -= w + 6.0;
            }
        }
    }
    let title_font = font.clone();
    let shown = elide(p, text, title_font.clone(), (right - content.min.x - 2.0).max(0.0));
    p.text(Pos2::new(content.min.x, y + 6.0), Align2::LEFT_CENTER, shown, title_font, pal.text);
    Rect::from_min_max(Pos2::new(content.min.x, y + 14.0), Pos2::new(content.max.x, content.max.y))
}

fn columns_for_width(units: u8) -> usize {
    match units {
        0..=3 => 1,
        4..=4 => 1,
        5..=8 => 2,
        9..=9 => 3,
        _ => 4,
    }
}

fn list_tile_slots(units: u8) -> usize {
    columns_for_width(units)
}

fn list_row_slots(units: u8) -> usize {
    match units {
        0..=4 => 3,
        5..=8 => 6,
        _ => 9,
    }
}

fn draw_image_placeholder(ui: &Ui, rect: Rect, value: Option<&Value>, pal: &ExtPalette) {
    let p = ui.painter();
    let rounded = 6.0;
    draw_rounded(ui, rect, rounded, pal.track, Some(Stroke::new(1.0, pal.accent_line)));
    if let Some(initial) = image_initial(value) {
        p.text(rect.center(), Align2::CENTER_CENTER, initial, FontId::proportional((rect.height() * 0.46).clamp(8.0, 18.0)), pal.text2);
    } else {
        p.circle_filled(rect.center(), (rect.height() * 0.20).max(1.5), pal.text3);
    }
}

fn truncate_text(p: &egui::Painter, text: &str, font: FontId, rect: Rect, align: Align2, color: Color32) {
    let shown = elide(p, text, font.clone(), rect.width().max(0.0));
    if !shown.is_empty() {
        let pos = match align {
            Align2::LEFT_CENTER => Pos2::new(rect.min.x, rect.center().y),
            Align2::LEFT_TOP => rect.min,
            Align2::RIGHT_CENTER => Pos2::new(rect.max.x, rect.center().y),
            Align2::RIGHT_TOP => Pos2::new(rect.max.x, rect.min.y),
            _ => rect.center(),
        };
        p.with_clip_rect(rect.expand(0.5)).text(pos, align, shown, font, color);
    }
}

fn item_subtitle(v: Option<&Value>) -> Option<(String, Option<Color32>)> {
    let v = v?;
    match v {
        Value::String(s) => Some((s.clone(), None)),
        Value::Object(o) => {
            let text = o.get("value").and_then(Value::as_str).map(str::to_string);
            let color = o.get("color").map(|c| parse_color(Some(c), Color32::WHITE));
            text.map(|t| (t, color))
        }
        _ => None,
    }
}

fn draw_items_state(ui: &Ui, pal: &ExtPalette, content: Rect, _tree: &Node, _render: &mut CardRender, empty: Option<(String, String)>) {
    let p = ui.painter();
    let empty = empty.unwrap_or_else(|| (tr("No items").into_owned(), String::new()));
    let font = FontId::proportional(11.5);
    truncate_text(
        p,
        &empty.0,
        font.clone(),
        Rect::from_min_max(content.min, Pos2::new(content.max.x, content.min.y + 20.0)),
        Align2::LEFT_TOP,
        pal.text,
    );
    if !empty.1.is_empty() {
        truncate_text(
            p,
            &empty.1,
            FontId::proportional(10.0),
            Rect::from_min_max(Pos2::new(content.min.x, content.min.y + 22.0), Pos2::new(content.max.x, content.min.y + 42.0)),
            Align2::LEFT_TOP,
            pal.text2,
        );
    }
}

fn empty_state_of(tree: &Node) -> Option<(String, String)> {
    tree.c
        .iter()
        .find(|c| c.t == "Widget.EmptyState")
        .map(|n| (val_str(&n.p, "title").unwrap_or("").to_string(), val_str(&n.p, "subtitle").unwrap_or("").to_string()))
}

fn draw_status(ui: &Ui, pal: &ExtPalette, content: Rect, tree: &Node, render: &mut CardRender) {
    let p = ui.painter();
    let title = val_str(&tree.p, "title").unwrap_or("");
    let subtitle = val_str(&tree.p, "subtitle").unwrap_or("");
    let icon = tree.p.get("icon");
    let icon_rect = Rect::from_min_size(Pos2::new(content.max.x - 30.0, content.min.y + 2.0), egui::Vec2::splat(28.0));
    draw_image_placeholder(ui, icon_rect, icon, pal);
    let text_rect = Rect::from_min_max(content.min, Pos2::new(content.max.x - 36.0, content.max.y));
    let tf = FontId::proportional(20.0);
    truncate_text(
        p,
        title,
        tf,
        Rect::from_min_max(text_rect.min, Pos2::new(text_rect.max.x, content.min.y + 34.0)),
        Align2::LEFT_TOP,
        pal.text,
    );
    if !subtitle.is_empty() {
        let sf = FontId::proportional(12.0);
        truncate_text(
            p,
            subtitle,
            sf,
            Rect::from_min_max(Pos2::new(text_rect.min.x, content.min.y + 38.0), Pos2::new(text_rect.max.x, content.min.y + 62.0)),
            Align2::LEFT_TOP,
            pal.text2,
        );
    }
    render.title = title.to_string();
}

fn draw_list(ui: &Ui, pal: &ExtPalette, content: Rect, tree: &Node, units: u8, render: &mut CardRender) {
    let layout = val_str(&tree.p, "layout").unwrap_or("tiles");
    let items: Vec<&Node> = tree.c.iter().filter(|c| c.t == "Widget.List.Item").collect();
    if items.is_empty() {
        draw_items_state(ui, pal, content, tree, render, empty_state_of(tree));
        return;
    }
    let p = ui.painter();
    let limit = if layout == "rows" { list_row_slots(units) } else { list_tile_slots(units) };
    let shown = items.len().min(limit);
    if layout == "rows" {
        let row_h = (content.height() / shown.max(1) as f32).clamp(10.0, 24.0);
        for (i, item) in items.iter().take(shown).enumerate() {
            let y = content.min.y + i as f32 * (content.height() / shown.max(1) as f32);
            let rect = Rect::from_min_size(Pos2::new(content.min.x, y), egui::Vec2::new(content.width(), row_h));
            let icon_rect =
                Rect::from_center_size(Pos2::new(rect.min.x + 7.0, rect.center().y), egui::Vec2::splat((row_h - 4.0).clamp(8.0, 16.0)));
            draw_image_placeholder(ui, icon_rect, item.p.get("icon"), pal);
            let mut right = rect.max.x;
            let accessories = item.p.get("accessories").and_then(Value::as_array);
            if let Some(accs) = accessories {
                for a in accs.iter().rev() {
                    if let Some((t, color)) = accessory_text(a) {
                        let af = FontId::proportional(9.0);
                        let max_w = (rect.width() * 0.26).max(16.0);
                        let shown_t = elide(p, &t, af.clone(), max_w);
                        let w = p.layout_no_wrap(shown_t.clone(), af.clone(), Color32::WHITE).size().x;
                        if right - w > rect.min.x + 30.0 {
                            p.with_clip_rect(rect.expand(0.5)).text(
                                Pos2::new(right, rect.center().y),
                                Align2::RIGHT_CENTER,
                                shown_t,
                                af,
                                color.unwrap_or(pal.text3),
                            );
                            right -= w + 5.0;
                        }
                    }
                }
            }
            let title = val_str(&item.p, "title").unwrap_or("");
            let subtitle = item_subtitle(item.p.get("subtitle"));
            let text_left = rect.min.x + icon_rect.width() + 5.0;
            let text_right = (right - 2.0).max(text_left);
            let has_sub = subtitle.is_some() && row_h >= 18.0;
            if has_sub {
                truncate_text(
                    p,
                    title,
                    FontId::proportional(10.0),
                    Rect::from_min_max(Pos2::new(text_left, rect.min.y), Pos2::new(text_right, rect.center().y + 1.0)),
                    Align2::LEFT_CENTER,
                    pal.text,
                );
                if let Some((sub, color)) = subtitle {
                    truncate_text(
                        p,
                        &sub,
                        FontId::proportional(8.5),
                        Rect::from_min_max(Pos2::new(text_left, rect.center().y - 1.0), Pos2::new(text_right, rect.max.y)),
                        Align2::LEFT_CENTER,
                        color.unwrap_or(pal.text3),
                    );
                }
            } else {
                truncate_text(
                    p,
                    title,
                    FontId::proportional(if row_h < 14.0 { 8.5 } else { 10.0 }),
                    Rect::from_min_max(Pos2::new(text_left, rect.min.y), Pos2::new(text_right, rect.max.y)),
                    Align2::LEFT_CENTER,
                    pal.text,
                );
            }
            let first = panel_actions(item_panel(item)).into_iter().next().map(|a| a.id);
            render.items.push((rect, first));
        }
    } else {
        let cols = shown.max(1);
        let gap = 5.0;
        let cell_w = ((content.width() - gap * (cols.saturating_sub(1)) as f32) / cols as f32).max(1.0);
        for (i, item) in items.iter().take(shown).enumerate() {
            let rect = Rect::from_min_size(
                Pos2::new(content.min.x + i as f32 * (cell_w + gap), content.min.y),
                egui::Vec2::new(cell_w, content.height()),
            );
            draw_rounded(ui, rect.shrink(1.0), 8.0, pal.track, Some(Stroke::new(1.0, pal.accent_line)));
            let icon_size = 18.0_f32.min((cell_w - 8.0).max(6.0));
            let icon_rect = Rect::from_min_size(Pos2::new(rect.min.x + 5.0, rect.min.y + 5.0), egui::Vec2::splat(icon_size));
            draw_image_placeholder(ui, icon_rect, item.p.get("icon"), pal);
            let title = val_str(&item.p, "title").unwrap_or("");
            let subtitle = item_subtitle(item.p.get("subtitle"));
            let text_rect =
                Rect::from_min_max(Pos2::new(rect.min.x + 5.0, icon_rect.max.y + 5.0), Pos2::new(rect.max.x - 5.0, rect.max.y - 5.0));
            truncate_text(
                p,
                title,
                FontId::proportional(10.0),
                Rect::from_min_max(text_rect.min, Pos2::new(text_rect.max.x, (text_rect.min.y + 15.0).min(text_rect.max.y))),
                Align2::LEFT_TOP,
                pal.text,
            );
            if let Some((sub, color)) = subtitle {
                let top = text_rect.min.y + 16.0;
                if top < text_rect.max.y {
                    truncate_text(
                        p,
                        &sub,
                        FontId::proportional(8.5),
                        Rect::from_min_max(Pos2::new(text_rect.min.x, top), Pos2::new(text_rect.max.x, (top + 14.0).min(text_rect.max.y))),
                        Align2::LEFT_TOP,
                        color.unwrap_or(pal.text3),
                    );
                }
            }
            if let Some(accs) = item.p.get("accessories").and_then(Value::as_array) {
                let mut y = rect.max.y - 13.0;
                for a in accs.iter().take(1) {
                    if let Some((t, color)) = accessory_text(a) {
                        truncate_text(
                            p,
                            &t,
                            FontId::proportional(8.5),
                            Rect::from_min_max(Pos2::new(rect.min.x + 5.0, y), Pos2::new(rect.max.x - 5.0, y + 12.0)),
                            Align2::LEFT_CENTER,
                            color.unwrap_or(pal.text3),
                        );
                        y -= 12.0;
                    }
                }
            }
            let first = panel_actions(item_panel(item)).into_iter().next().map(|a| a.id);
            render.items.push((rect, first));
        }
    }
}

fn draw_charts(ui: &Ui, pal: &ExtPalette, content: Rect, tree: &Node, units: u8, render: &mut CardRender) {
    let items: Vec<&Node> = tree.c.iter().filter(|c| c.t == "Widget.Charts.Item").collect();
    if items.is_empty() {
        draw_items_state(ui, pal, content, tree, render, empty_state_of(tree));
        return;
    }
    let p = ui.painter();
    let cols = columns_for_width(units);
    let shown = items.len().min(cols);
    let gap = 6.0;
    let cell_w = ((content.width() - gap * (shown.saturating_sub(1)) as f32) / shown.max(1) as f32).max(1.0);
    for (i, item) in items.iter().take(shown).enumerate() {
        let cell = Rect::from_min_size(
            Pos2::new(content.min.x + i as f32 * (cell_w + gap), content.min.y),
            egui::Vec2::new(cell_w, content.height()),
        );
        let title = val_str(&item.p, "title").unwrap_or("");
        let color = parse_color(item.p.get("color"), pal.accent);
        let accessories: Vec<Value> = item.p.get("accessories").and_then(Value::as_array).cloned().unwrap_or_default();
        let plot = draw_header_line(p, pal, cell, title, &accessories);
        let plot = Rect::from_min_max(plot.min, Pos2::new(plot.max.x, cell.max.y));
        if plot.width() <= 2.0 || plot.height() <= 2.0 {
            continue;
        }
        let (points, timed) = parse_points(&item.p);
        let min = val_f64(&item.p, "min");
        let max = val_f64(&item.p, "max");
        let valid: Vec<(Option<f64>, f64)> = points.iter().filter(|(_, v)| v.is_finite()).cloned().collect();
        let (lo, hi) = proj_min_max(&valid, min, max);
        let x_range = {
            let xs: Vec<f64> = points.iter().filter_map(|(x, _)| *x).collect();
            let minx = xs.iter().copied().fold(f64::INFINITY, f64::min);
            let maxx = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            if maxx > minx {
                Some((minx, maxx))
            } else {
                None
            }
        };
        let count = points.len().max(1);
        let map_pt = |idx: usize, x: Option<f64>, val: f64| -> Pos2 {
            let tx = if timed {
                match x_range {
                    Some((a, b)) => ((x.unwrap_or(a) - a) / (b - a)).clamp(0.0, 1.0),
                    None => 0.0,
                }
            } else {
                idx as f64 / (count.saturating_sub(1).max(1)) as f64
            };
            let ty = ((val.clamp(lo, hi) - lo) / (hi - lo).max(1e-9)).clamp(0.0, 1.0);
            Pos2::new(plot.min.x + tx as f32 * plot.width(), plot.max.y - ty as f32 * plot.height())
        };
        let mut segment: Vec<Pos2> = Vec::new();
        for (idx, (x, v)) in points.iter().enumerate() {
            if v.is_finite() {
                segment.push(map_pt(idx, *x, *v));
            } else if segment.len() >= 2 {
                p.with_clip_rect(plot.expand(1.0)).add(egui::Shape::line(std::mem::take(&mut segment), Stroke::new(1.5, color)));
            } else {
                segment.clear();
            }
        }
        if segment.len() >= 2 {
            p.with_clip_rect(plot.expand(1.0)).add(egui::Shape::line(segment, Stroke::new(1.5, color)));
        } else if segment.len() == 1 {
            p.with_clip_rect(plot.expand(1.0)).circle_filled(segment[0], 1.5, color);
        }
        if let Some(reference) = val_f64(&item.p, "referenceLine").filter(|r| *r >= lo && *r <= hi) {
            let ty = ((reference.clamp(lo, hi) - lo) / (hi - lo).max(1e-9)).clamp(0.0, 1.0);
            let y = plot.max.y - ty as f32 * plot.height();
            let dash = 4.0;
            let mut x = plot.min.x;
            while x < plot.max.x {
                let end = (x + dash).min(plot.max.x);
                p.with_clip_rect(plot.expand(1.0)).line_segment([Pos2::new(x, y), Pos2::new(end, y)], Stroke::new(1.0, pal.text3));
                x += dash * 2.0;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_arc(p: &egui::Painter, center: Pos2, radius: f32, fraction: f32, color: Color32, track: Color32, start: f32, sweep: f32) {
    p.circle_stroke(center, radius, Stroke::new(3.0, track));
    let fraction = fraction.clamp(0.0, 1.0);
    if fraction <= 0.0 {
        return;
    }
    let segments = ((48.0 * fraction).ceil() as usize).max(2);
    for i in 0..segments {
        let t0 = i as f32 / segments as f32;
        let t1 = (i + 1) as f32 / segments as f32;
        let a0 = start + sweep * fraction * t0;
        let a1 = start + sweep * fraction * t1;
        let p0 = Pos2::new(center.x + radius * a0.cos(), center.y + radius * a0.sin());
        let p1 = Pos2::new(center.x + radius * a1.cos(), center.y + radius * a1.sin());
        p.line_segment([p0, p1], Stroke::new(3.0, color));
    }
}

fn draw_gauges(ui: &Ui, pal: &ExtPalette, content: Rect, tree: &Node, units: u8, render: &mut CardRender) {
    let items: Vec<&Node> = tree.c.iter().filter(|c| c.t == "Widget.Gauges.Item").collect();
    if items.is_empty() {
        draw_items_state(ui, pal, content, tree, render, empty_state_of(tree));
        return;
    }
    let p = ui.painter();
    let variant = val_str(&tree.p, "variant").unwrap_or("ring");
    let shown = items.len().min(columns_for_width(units));
    let gap = 6.0;
    let cell_w = ((content.width() - gap * (shown.saturating_sub(1)) as f32) / shown.max(1) as f32).max(1.0);
    for (i, item) in items.iter().take(shown).enumerate() {
        let cell = Rect::from_min_size(
            Pos2::new(content.min.x + i as f32 * (cell_w + gap), content.min.y),
            egui::Vec2::new(cell_w, content.height()),
        );
        let stale = val_bool(&item.p, "isStale");
        let fade = |c: Color32| if stale { c.gamma_multiply(0.5) } else { c };
        let color = fade(parse_color(item.p.get("color"), pal.accent));
        let fraction = val_f64(&item.p, "fraction").unwrap_or(0.0).clamp(0.0, 1.0) as f32;
        let title = val_str(&item.p, "title").unwrap_or("");
        let value = val_str(&item.p, "value").unwrap_or("");
        let subtitle = val_str(&item.p, "subtitle").unwrap_or("");
        let radius = (cell.width().min(cell.height() * 0.55) * 0.28).clamp(6.0, 26.0);
        let center = Pos2::new(cell.min.x + radius + 4.0, cell.center().y);
        if variant == "dial" {
            draw_arc(p, center, radius, fraction, color, fade(pal.track), std::f32::consts::PI, std::f32::consts::PI);
            let angle = std::f32::consts::PI + std::f32::consts::PI * fraction;
            let tip = Pos2::new(center.x + radius * 0.82 * angle.cos(), center.y + radius * 0.82 * angle.sin());
            p.line_segment([center, tip], Stroke::new(2.0, color));
            p.circle_filled(center, 2.0, color);
        } else {
            draw_arc(p, center, radius, fraction, color, fade(pal.track), -std::f32::consts::FRAC_PI_2, std::f32::consts::TAU);
        }
        if !value.is_empty() {
            let vf = FontId::proportional((radius * 0.75).clamp(8.0, 13.0));
            let shown_v = elide(p, value, vf.clone(), radius * 1.8);
            p.text(center, Align2::CENTER_CENTER, shown_v, vf, fade(pal.text));
        }
        let text_left = center.x + radius + 7.0;
        if text_left < cell.max.x - 2.0 {
            let text_rect = Rect::from_min_max(Pos2::new(text_left, cell.min.y + 2.0), Pos2::new(cell.max.x, cell.max.y - 2.0));
            let title_rect = Rect::from_min_max(text_rect.min, Pos2::new(text_rect.max.x, (text_rect.min.y + 16.0).min(text_rect.max.y)));
            truncate_text(p, title, FontId::proportional(10.0), title_rect, Align2::LEFT_TOP, fade(pal.text));
            if !subtitle.is_empty() && title_rect.max.y < text_rect.max.y {
                truncate_text(
                    p,
                    subtitle,
                    FontId::proportional(9.0),
                    Rect::from_min_max(Pos2::new(text_rect.min.x, title_rect.max.y), Pos2::new(text_rect.max.x, text_rect.max.y)),
                    Align2::LEFT_TOP,
                    fade(pal.text2),
                );
            }
        }
        render.title = title.to_string();
    }
}

fn draw_stats(ui: &Ui, pal: &ExtPalette, content: Rect, tree: &Node, units: u8, render: &mut CardRender) {
    let items: Vec<&Node> = tree.c.iter().filter(|c| c.t == "Widget.Stats.Item").collect();
    if items.is_empty() {
        draw_items_state(ui, pal, content, tree, render, empty_state_of(tree));
        return;
    }
    let p = ui.painter();
    let shown = items.len().min(columns_for_width(units));
    let gap = 6.0;
    let cell_w = ((content.width() - gap * (shown.saturating_sub(1)) as f32) / shown.max(1) as f32).max(1.0);
    for (i, item) in items.iter().take(shown).enumerate() {
        let cell = Rect::from_min_size(
            Pos2::new(content.min.x + i as f32 * (cell_w + gap), content.min.y),
            egui::Vec2::new(cell_w, content.height()),
        );
        let stale = val_bool(&item.p, "isStale");
        let fade = |c: Color32| if stale { c.gamma_multiply(0.5) } else { c };
        let color = fade(parse_color(item.p.get("color"), pal.accent));
        let value = val_str(&item.p, "value").unwrap_or("");
        let title = val_str(&item.p, "title").unwrap_or("");
        let ring_r = (cell.height() * 0.18).clamp(7.0, 15.0);
        let has_ring = item.p.get("fraction").and_then(Value::as_f64).is_some();
        let text_left = if has_ring {
            let center = Pos2::new(cell.min.x + ring_r + 2.0, cell.min.y + ring_r + 2.0);
            draw_arc(
                p,
                center,
                ring_r,
                val_f64(&item.p, "fraction").unwrap_or(0.0).clamp(0.0, 1.0) as f32,
                color,
                fade(pal.track),
                -std::f32::consts::FRAC_PI_2,
                std::f32::consts::TAU,
            );
            cell.min.x + ring_r * 2.0 + 6.0
        } else {
            cell.min.x
        };
        if text_left < cell.max.x - 2.0 {
            let rect = Rect::from_min_max(Pos2::new(text_left, cell.min.y + 2.0), Pos2::new(cell.max.x, cell.max.y - 2.0));
            let value_rect = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, (rect.min.y + 30.0).min(rect.max.y)));
            truncate_text(p, value, FontId::proportional(22.0), value_rect, Align2::LEFT_TOP, fade(pal.text));
            if value_rect.max.y < rect.max.y {
                truncate_text(
                    p,
                    title,
                    FontId::proportional(10.0),
                    Rect::from_min_max(Pos2::new(rect.min.x, value_rect.max.y), Pos2::new(rect.max.x, rect.max.y)),
                    Align2::LEFT_TOP,
                    fade(pal.text2),
                );
            }
        }
        render.title = title.to_string();
    }
}

fn fmt_time(seconds: f64) -> String {
    let total = seconds.max(0.0).floor() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

fn draw_media(ui: &Ui, pal: &ExtPalette, content: Rect, tree: &Node, now_ms: i64, render: &mut CardRender, interactive: bool) {
    let p = ui.painter();
    let Some(media) = tree.p.get("media").and_then(Value::as_object) else {
        let empty = empty_state_of(tree).unwrap_or_else(|| (tr("No media playing").into_owned(), String::new()));
        let font = FontId::proportional(11.5);
        truncate_text(
            p,
            &empty.0,
            font.clone(),
            Rect::from_min_max(content.min, Pos2::new(content.max.x, content.min.y + 20.0)),
            Align2::LEFT_TOP,
            pal.text,
        );
        if !empty.1.is_empty() {
            truncate_text(
                p,
                &empty.1,
                FontId::proportional(10.0),
                Rect::from_min_max(Pos2::new(content.min.x, content.min.y + 22.0), Pos2::new(content.max.x, content.min.y + 42.0)),
                Align2::LEFT_TOP,
                pal.text2,
            );
        }
        return;
    };
    let title = val_str(media, "title").unwrap_or("");
    let artist = val_str(media, "artist").unwrap_or("");
    let position = val_f64(media, "position").unwrap_or(0.0);
    let observed = val_i64(media, "observedAt").unwrap_or(now_ms);
    let playing = media.get("isPlaying").and_then(Value::as_bool).unwrap_or(false);
    let duration = val_f64(media, "duration").filter(|d| *d > 0.0).unwrap_or(0.0);
    let mut pos = position;
    if playing {
        pos += (now_ms - observed).max(0) as f64 / 1000.0;
    }
    if duration > 0.0 {
        pos = pos.clamp(0.0, duration);
    }
    let art_size = (content.height() * 0.48).clamp(24.0, 44.0);
    let art_rect = Rect::from_min_size(Pos2::new(content.min.x, content.min.y + 1.0), egui::Vec2::splat(art_size));
    let art_val = media.get("artwork").or_else(|| media.get("appIcon"));
    draw_image_placeholder(ui, art_rect, art_val, pal);
    let text_left = art_rect.max.x + 8.0;
    let text_rect = Rect::from_min_max(Pos2::new(text_left, content.min.y + 1.0), Pos2::new(content.max.x, content.min.y + art_size));
    truncate_text(
        p,
        title,
        FontId::proportional(12.5),
        Rect::from_min_max(text_rect.min, Pos2::new(text_rect.max.x, text_rect.min.y + 18.0)),
        Align2::LEFT_TOP,
        pal.text,
    );
    if !artist.is_empty() {
        truncate_text(
            p,
            artist,
            FontId::proportional(10.0),
            Rect::from_min_max(Pos2::new(text_rect.min.x, text_rect.min.y + 18.0), Pos2::new(text_rect.max.x, text_rect.max.y)),
            Align2::LEFT_TOP,
            pal.text2,
        );
    }
    // progress bar + current/total time
    let bar_y = content.max.y - 24.0;
    let bar = Rect::from_min_size(Pos2::new(content.min.x, bar_y), egui::Vec2::new(content.width(), 4.0));
    draw_rounded(ui, bar, 2.0, pal.track, None);
    let frac = if duration > 0.0 { (pos / duration).clamp(0.0, 1.0) as f32 } else { 0.0 };
    if frac > 0.0 {
        let fill = Rect::from_min_size(bar.min, egui::Vec2::new(bar.width() * frac, bar.height()));
        draw_rounded(ui, fill, 2.0, pal.accent, None);
    }
    render.progress = Some((bar, frac));
    let time_font = FontId::proportional(9.0);
    let times = if duration > 0.0 { format!("{} / {}", fmt_time(pos), fmt_time(duration)) } else { fmt_time(pos) };
    truncate_text(
        p,
        &times,
        time_font,
        Rect::from_min_max(Pos2::new(content.min.x, bar_y + 5.0), Pos2::new(content.max.x - 70.0, content.max.y)),
        Align2::LEFT_TOP,
        pal.text3,
    );
    // synthetic media actions become clickable controls on the right
    let actions = panel_actions(card_panel(tree));
    let controls: Vec<&ActionInfo> = actions
        .iter()
        .filter(|a| {
            a.id == "media:toggle"
                || a.id == "media:next"
                || a.id == "media:previous"
                || a.title == "Play"
                || a.title == "Pause"
                || a.title == "Next Track"
                || a.title == "Previous Track"
        })
        .collect();
    let mut x = content.max.x;
    for a in controls.iter().rev() {
        let size = 20.0;
        let rect = Rect::from_center_size(Pos2::new(x - size / 2.0, bar_y - 2.0), egui::Vec2::splat(size));
        if rect.min.x < content.min.x + 70.0 {
            break;
        }
        draw_rounded(ui, rect, 10.0, pal.track, Some(Stroke::new(1.0, pal.accent_line)));
        let symbol = match a.id.as_str() {
            "media:toggle" => {
                if playing {
                    "❚❚".to_string()
                } else {
                    "▶".to_string()
                }
            }
            "media:next" => "⏭".to_string(),
            "media:previous" => "⏮".to_string(),
            _ => elide(p, &a.title, FontId::proportional(8.0), size - 2.0),
        };
        p.text(rect.center(), Align2::CENTER_CENTER, symbol, FontId::proportional(10.0), pal.text);
        if interactive && toggle_clicked(ui, rect, egui::Id::new(("ext-media-ctrl", &a.id, rect.min.x as i32))) {
            render.controls.push((rect, a.id.clone()));
        }
        x -= size + 4.0;
    }
    if playing {
        render.needs_tick = true;
    }
    render.title = title.to_string();
}

fn draw_timer(ui: &Ui, pal: &ExtPalette, content: Rect, tree: &Node, now_ms: i64, render: &mut CardRender) {
    let p = ui.painter();
    let title = val_str(&tree.p, "title").unwrap_or("");
    let ends = val_i64(&tree.p, "endsAt");
    let started = val_i64(&tree.p, "startedAt");
    let paused = val_i64(&tree.p, "pausedAt");
    let duration = val_f64(&tree.p, "duration").filter(|d| *d > 0.0);
    if ends.is_none() && started.is_none() {
        let empty = empty_state_of(tree).unwrap_or_else(|| (tr("No timer set").into_owned(), String::new()));
        let font = FontId::proportional(11.5);
        truncate_text(
            p,
            &empty.0,
            font.clone(),
            Rect::from_min_max(content.min, Pos2::new(content.max.x, content.min.y + 20.0)),
            Align2::LEFT_TOP,
            pal.text,
        );
        if !empty.1.is_empty() {
            truncate_text(
                p,
                &empty.1,
                FontId::proportional(10.0),
                Rect::from_min_max(Pos2::new(content.min.x, content.min.y + 22.0), Pos2::new(content.max.x, content.min.y + 42.0)),
                Align2::LEFT_TOP,
                pal.text2,
            );
        }
        return;
    }
    render.needs_tick = true;
    let stale = val_bool(&tree.p, "isStale");
    let fade = |c: Color32| if stale { c.gamma_multiply(0.5) } else { c };
    let color = fade(parse_color(tree.p.get("color"), pal.accent));
    truncate_text(
        p,
        title,
        FontId::proportional(11.0),
        Rect::from_min_max(content.min, Pos2::new(content.max.x, content.min.y + 16.0)),
        Align2::LEFT_TOP,
        fade(pal.text2),
    );
    let (seconds, progress) = if let Some(ends) = ends {
        let now = paused.unwrap_or(now_ms);
        let remaining = ((ends - now) as f64 / 1000.0).max(0.0);
        let frac = duration.map(|d| ((d - remaining) / d).clamp(0.0, 1.0) as f32);
        (remaining, frac)
    } else if let Some(start) = started {
        let now = paused.unwrap_or(now_ms);
        let elapsed = ((now - start) as f64 / 1000.0).max(0.0);
        let frac = duration.map(|d| (elapsed / d).clamp(0.0, 1.0) as f32);
        (elapsed, frac)
    } else {
        (0.0, None)
    };
    let time_text = fmt_time(seconds);
    truncate_text(
        p,
        &time_text,
        FontId::proportional(26.0),
        Rect::from_min_max(Pos2::new(content.min.x, content.min.y + 18.0), Pos2::new(content.max.x, content.min.y + 56.0)),
        Align2::LEFT_TOP,
        fade(pal.text),
    );
    if let Some(frac) = progress {
        let bar = Rect::from_min_size(Pos2::new(content.min.x, content.max.y - 10.0), egui::Vec2::new(content.width(), 5.0));
        draw_rounded(ui, bar, 2.5, fade(pal.track), None);
        if frac > 0.0 {
            draw_rounded(ui, Rect::from_min_size(bar.min, egui::Vec2::new(bar.width() * frac, bar.height())), 2.5, color, None);
        }
        render.progress = Some((bar, frac));
    }
    render.title = title.to_string();
}

/// Draw the extension card content. `card` is the full 160 px card rect, `content` its padded
/// interior; `units` is the snapped 12-unit width used for per-template item counts.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_card(
    ui: &Ui,
    pal: &ExtPalette,
    card: Rect,
    content: Rect,
    state: &WidgetState,
    units: u8,
    now_ms: i64,
    interactive: bool,
) -> CardRender {
    let mut render = CardRender { title: state.title.clone(), ..Default::default() };
    if state.disabled {
        draw_state_card(ui, pal, card, content, state, &mut render, interactive);
        return render;
    }
    if is_error(state) {
        draw_state_card(ui, pal, card, content, state, &mut render, interactive);
        return render;
    }
    let Some(card_state) = &state.card else {
        // Loading placeholder: the card header carries the manifest title.
        let p = ui.painter();
        let label = tr("Loading…");
        let font = FontId::proportional(11.0);
        let shown = elide(p, &label, font.clone(), content.width());
        p.text(Pos2::new(content.min.x, content.min.y + 4.0), Align2::LEFT_TOP, shown, font, pal.text2);
        return render;
    };
    let tree = &card_state.tree;
    render.actions = card_action_entries(tree);
    render.primary = primary_action(tree);
    match tree.t.as_str() {
        "Widget.Status" => draw_status(ui, pal, content, tree, &mut render),
        "Widget.List" => draw_list(ui, pal, content, tree, units, &mut render),
        "Widget.Charts" => draw_charts(ui, pal, content, tree, units, &mut render),
        "Widget.Gauges" => draw_gauges(ui, pal, content, tree, units, &mut render),
        "Widget.Media" => draw_media(ui, pal, content, tree, now_ms, &mut render, interactive),
        "Widget.Stats" => draw_stats(ui, pal, content, tree, units, &mut render),
        "Widget.Timer" => draw_timer(ui, pal, content, tree, now_ms, &mut render),
        "Widget.EmptyState" => {
            draw_items_state(ui, pal, content, tree, &mut render, empty_state_of(tree));
        }
        _ => {
            let p = ui.painter();
            let label = tr("Not supported");
            truncate_text(
                p,
                &label,
                FontId::proportional(11.0),
                Rect::from_min_max(content.min, Pos2::new(content.max.x, content.min.y + 20.0)),
                Align2::LEFT_TOP,
                pal.text2,
            );
        }
    }
    if !card_state.live {
        let note = if matches!(state.status, WidgetStatus::Running) { tr("Updating…").into_owned() } else { tr("Cached").into_owned() };
        draw_note(ui, pal, content, &note, &mut render);
    }
    if render.needs_tick {
        ui.ctx().request_repaint_after(Duration::from_secs(1));
    }
    render
}
