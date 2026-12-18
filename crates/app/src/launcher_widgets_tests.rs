//! Headless UI tests for T2: compact branded search header and functional launcher widgets.

use super::*;
use crate::app::launcher_widgets as lw;
use ferrocast_core::nowplaying::{PlayState, Snapshot};
use ferrocast_core::widgets::{default_widget_width, MarketsConfig, MarketsError, Widget, WidgetRef, Widgets};
use std::collections::HashMap;

fn legacy_widths(count: usize) -> Vec<u8> {
    vec![default_widget_width(count); count]
}

fn assert_rect_near(a: Rect, b: Rect, what: &str) {
    let eps = 0.02;
    assert!(
        (a.min.x - b.min.x).abs() < eps
            && (a.min.y - b.min.y).abs() < eps
            && (a.max.x - b.max.x).abs() < eps
            && (a.max.y - b.max.y).abs() < eps,
        "{what}: {a:?} != {b:?}"
    );
}

fn render_compact(app: &mut App, events: Vec<Event>) -> (Vec<(String, Rect)>, f32) {
    let h = app.window_height();
    let input =
        egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(ui::WIDTH, h))), events, ..Default::default() };
    let ctx = app.ctx.clone();
    let mut output = ctx.run_ui(input, |ui| app.draw(ui));
    output.textures_delta.clear();
    fn walk(shape: &egui::Shape, out: &mut Vec<(String, Rect)>) {
        match shape {
            egui::Shape::Text(t) => out.push((t.galley.text().to_string(), Rect::from_min_size(t.pos, t.galley.size()))),
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = vec![];
    output.shapes.iter().for_each(|c| walk(&c.shape, &mut out));
    (out, h)
}

fn compact_texts(app: &mut App, events: Vec<Event>) -> Vec<(String, Rect)> {
    render_compact(app, events).0
}

struct Details {
    texts: Vec<(String, Rect, Color32)>,
    circles: Vec<(Pos2, f32)>,
    rects: Vec<egui::epaint::RectShape>,
    paths: Vec<egui::epaint::PathShape>,
}

fn collect_details(shape: &egui::Shape, out: &mut Details) {
    match shape {
        egui::Shape::Text(t) => out.texts.push((
            t.galley.text().to_string(),
            Rect::from_min_size(t.pos, t.galley.size()),
            t.galley.job.sections.first().map(|s| s.format.color).unwrap_or(t.fallback_color),
        )),
        egui::Shape::Circle(c) => out.circles.push((c.center, c.radius)),
        egui::Shape::Rect(r) => out.rects.push(r.clone()),
        egui::Shape::Path(p) => out.paths.push(p.clone()),
        egui::Shape::Vec(v) => v.iter().for_each(|s| collect_details(s, out)),
        _ => {}
    }
}

fn compact_details(app: &mut App, events: Vec<Event>) -> Details {
    let h = app.window_height();
    let input =
        egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(ui::WIDTH, h))), events, ..Default::default() };
    let ctx = app.ctx.clone();
    let mut output = ctx.run_ui(input, |ui| app.draw(ui));
    output.textures_delta.clear();
    let _ = h;
    let mut out = Details { texts: vec![], circles: vec![], rects: vec![], paths: vec![] };
    output.shapes.iter().for_each(|c| collect_details(&c.shape, &mut out));
    out
}

fn accessibility_labels(app: &mut App) -> Vec<String> {
    app.ctx.enable_accesskit();
    let h = app.window_height();
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(ui::WIDTH, h))), ..Default::default() };
    let ctx = app.ctx.clone();
    let mut output = ctx.run_ui(input, |ui| app.draw(ui));
    output.textures_delta.clear();
    output
        .platform_output
        .accesskit_update
        .as_ref()
        .map(|u| u.nodes.iter().filter_map(|(_, n)| n.label().map(str::to_string)).collect())
        .unwrap_or_default()
}

fn detail_text_rect(d: &Details, want: &str) -> Rect {
    d.texts
        .iter()
        .find(|(t, _, _)| t == want)
        .map(|(_, r, _)| *r)
        .unwrap_or_else(|| panic!("no `{want}` in {:?}", d.texts.iter().map(|(t, _, _)| t.as_str()).collect::<Vec<_>>()))
}

fn rect_fill_and_radius(d: &Details, rect: Rect) -> (Color32, egui::CornerRadius) {
    d.rects
        .iter()
        .find(|r| r.rect == rect && r.fill.a() > 0)
        .map(|r| (r.fill, r.corner_radius))
        .unwrap_or_else(|| panic!("no filled rect {rect:?}"))
}

fn rect_rim_and_radius(d: &Details, rect: Rect) -> (Stroke, egui::CornerRadius) {
    d.rects
        .iter()
        .find(|r| r.rect == rect && r.stroke.width > 0.0)
        .map(|r| (r.stroke, r.corner_radius))
        .unwrap_or_else(|| panic!("no stroked rect {rect:?}"))
}

fn frame(app: &mut App) {
    let _ = render_compact(app, vec![]);
}

fn click_compact(app: &mut App, pos: Pos2) {
    let btn = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    let _ = render_compact(app, vec![Event::PointerMoved(pos)]);
    let _ = render_compact(app, vec![btn(true)]);
    let _ = render_compact(app, vec![btn(false)]);
    let _ = render_compact(app, vec![]);
}

fn compact_app() -> App {
    let mut app = fixture();
    app.settings.compact_mode = true;
    for _ in 0..3 {
        frame(&mut app);
    }
    app
}

fn tile_rect(app: &App, widget: impl Into<WidgetRef>) -> Rect {
    let widget = widget.into();
    lw::hook(&app.ctx)
        .unwrap()
        .tiles
        .iter()
        .find(|(w, _)| w == &widget)
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("no tile for {widget:?}"))
}

fn dots_rect(app: &App, widget: impl Into<WidgetRef>) -> Rect {
    let widget = widget.into();
    lw::hook(&app.ctx).unwrap().dots.iter().find(|(w, _)| w == &widget).map(|(_, r)| *r).unwrap_or_else(|| panic!("no dots for {widget:?}"))
}

fn pointer_pos(app: &mut App, pos: Pos2) {
    let _ = render_compact(app, vec![Event::PointerMoved(pos)]);
}

fn pointer_button(app: &mut App, pos: Pos2, pressed: bool) {
    let _ =
        render_compact(app, vec![Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
}

fn begin_drag(app: &mut App, widget: Widget) -> (Pos2, Rect) {
    frame(app);
    let rect = tile_rect(app, widget);
    let pos = rect.center();
    pointer_pos(app, pos);
    pointer_button(app, pos, true);
    (pos, rect)
}

fn drag_release(app: &mut App, pos: Pos2) {
    pointer_button(app, pos, false);
    frame(app);
}

fn render_cursor(app: &mut App, events: Vec<Event>) -> egui::CursorIcon {
    let h = app.window_height();
    let input =
        egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(ui::WIDTH, h))), events, ..Default::default() };
    let ctx = app.ctx.clone();
    let mut output = ctx.run_ui(input, |ui| app.draw(ui));
    output.textures_delta.clear();
    output.platform_output.cursor_icon
}

fn edge_handle_point(rect: Rect, right: bool) -> Pos2 {
    Pos2::new(if right { rect.max.x - 4.0 } else { rect.min.x + 4.0 }, rect.center().y)
}

fn assert_tiles_pack(app: &App, widths: &[u8], what: &str) {
    let hook = lw::hook(&app.ctx).expect("compact hook");
    let want_h = if app.widget_runtime.edit { lw::edit_shell_height(widths) } else { lw::shell_height(widths) };
    assert_eq!(hook.shell.height(), want_h, "{what}: shell height");
    let want = lw::pack_tile_rects(hook.shell, widths);
    assert_eq!(hook.tiles.len(), widths.len(), "{what}: tile count");
    for (i, ((widget, got), expected)) in hook.tiles.iter().zip(want.iter()).enumerate() {
        assert_rect_near(*got, *expected, &format!("{what}[{i}] {widget:?}"));
    }
}

fn begin_edge_resize(app: &mut App, widget: Widget, units: u8, right: bool) -> (Rect, Pos2, f32) {
    frame(app);
    let rect = tile_rect(app, widget);
    let pos = edge_handle_point(rect, right);
    let unit = rect.width() / units as f32;
    pointer_pos(app, pos);
    pointer_button(app, pos, true);
    (rect, pos, unit)
}

fn open_widget_menu(app: &mut App, widget: impl Into<WidgetRef>) {
    let widget = widget.into();
    frame(app);
    let dots = dots_rect(app, widget);
    click_compact(app, dots.center());
    let _ = compact_texts(app, vec![]);
}

fn menu_item(app: &App, key: &str) -> (Rect, bool) {
    let hook = lw::hook(&app.ctx).expect("compact hook");
    hook.menu_items
        .iter()
        .find(|(k, _, _)| k == key)
        .map(|(_, r, enabled)| (*r, *enabled))
        .unwrap_or_else(|| panic!("no `{key}` menu item: {:?}", hook.menu_items.iter().map(|(k, _, _)| k.as_str()).collect::<Vec<_>>()))
}

fn click_menu_item(app: &mut App, key: &str) {
    let (rect, enabled) = menu_item(app, key);
    assert!(enabled, "menu item `{key}` is disabled");
    click_compact(app, rect.center());
}

fn has_text(texts: &[(String, Rect)], want: &str) -> bool {
    texts.iter().any(|(t, _)| t == want)
}

fn text_rect(texts: &[(String, Rect)], want: &str) -> Rect {
    texts
        .iter()
        .find(|(t, _)| t == want)
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("no `{want}` on screen: {:?}", texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()))
}

/// Open Settings → Widgets for these tests, scroll the widget order row into view and return the
/// rect of its Edit widgets control.
fn open_widget_settings(app: &mut App) -> Rect {
    app.ctx.data_mut(|d| d.insert_temp(Id::new("settings_tab"), 1usize));
    if !matches!(app.view(), View::Settings) {
        app.push(View::Settings);
    }
    settle(app);
    reach_settings_row(app, "Widget order");
    app.ctx.data_mut(|d| d.remove::<Vec<(String, Id, Rect, bool)>>(Id::new("ctl-hits")));
    render(app, vec![]);
    let hits: Vec<(String, Id, Rect, bool)> = app.ctx.data(|d| d.get_temp(Id::new("ctl-hits"))).unwrap_or_default();
    let found = hits.iter().find(|(kind, _, _, _)| kind == "settings-edit-widgets").map(|(_, _, r, _)| *r);
    found.unwrap_or_else(|| panic!("no Edit widgets control in Settings: {:?}", hits.iter().map(|h| h.0.as_str()).collect::<Vec<_>>()))
}

fn enter_widget_edit_from_settings(app: &mut App) {
    let control = open_widget_settings(app);
    click_at(app, control.center());
    frame(app);
}

fn png_art() -> Vec<u8> {
    let img = image::RgbaImage::from_fn(8, 8, |x, y| image::Rgba([(x * 30) as u8, (y * 30) as u8, 180, 255]));
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    out
}

fn playing_app(state: PlayState) -> App {
    let mut app = compact_app();
    app.settings.now_playing = true;
    let now = ferrocast_core::nowplaying::mono_secs();
    app.now_playing.set_enabled(true, now);
    let snap = Snapshot {
        bundle_id: "com.example.player".into(),
        state,
        title: "Song".into(),
        artist: "Band".into(),
        album: "Record".into(),
        duration: 200.0,
        position: 10.0,
        artwork: Some(std::sync::Arc::new(png_art())),
    };
    app.now_playing.on_media(now, Some(snap));
    app
}

#[test]
fn layout_three_equal_tiles_with_insets_gaps_and_shell_radius() {
    assert_eq!(lw::SHELL_RADIUS, 24.0);
    assert_eq!(lw::HEADER_H, 72.0);
    assert_eq!(lw::HEADER_H, lw::TOP_PAD * 2.0 + lw::SEARCH_H);
    assert_eq!(lw::TILE_H, 160.0);
    assert_eq!(lw::GAP, 12.0);
    assert_eq!(lw::INSET, 18.0);
    assert_eq!(lw::BOTTOM_INSET, 13.0);
    assert_eq!(lw::HINT_GAP, 9.0);
    assert_eq!(lw::HINT_H, 16.0);
    assert_eq!(lw::shell_height(&legacy_widths(3)), lw::HEADER_H + lw::GAP + lw::TILE_H + lw::BOTTOM_INSET);
    assert_eq!(lw::shell_height(&legacy_widths(0)), lw::HEADER_H);

    let shell = Rect::from_min_size(Pos2::ZERO, Vec2::new(ui::WIDTH, lw::shell_height(&legacy_widths(3))));
    let layout = lw::layout(shell, &Widget::ALL[..3], &HashMap::new());
    assert_eq!(layout.header, Rect::from_min_max(Pos2::ZERO, Pos2::new(ui::WIDTH, lw::HEADER_H)));
    assert_eq!(layout.tiles.len(), 3);
    let want_w = (ui::WIDTH - 2.0 * lw::INSET - 2.0 * lw::GAP) / 3.0;
    let tiles_bottom = shell.max.y - lw::BOTTOM_INSET;
    for (i, slot) in layout.tiles.iter().enumerate() {
        assert_eq!(slot.widget, Widget::ALL[i]);
        assert!((slot.rect.width() - want_w).abs() < 0.01, "{:?}", slot.rect);
        assert!((slot.rect.height() - lw::TILE_H).abs() < 0.01);
        assert!((slot.rect.min.y - (lw::HEADER_H + lw::GAP)).abs() < 0.01);
        assert!((slot.rect.max.y - tiles_bottom).abs() < 0.01);
        assert!(slot.dots.max.x <= slot.rect.max.x && slot.dots.min.x >= slot.rect.min.x);
    }
    assert!((layout.tiles[0].rect.min.x - lw::INSET).abs() < 0.01);
    assert!((layout.tiles[2].rect.max.x - (ui::WIDTH - lw::INSET)).abs() < 0.01);
    for w in layout.tiles.windows(2) {
        assert!((w[1].rect.min.x - w[0].rect.max.x - lw::GAP).abs() < 0.01);
    }
}

#[test]
fn layout_follows_custom_order_and_count() {
    let shell = Rect::from_min_size(Pos2::ZERO, Vec2::new(ui::WIDTH, lw::shell_height(&legacy_widths(2))));
    let order = [Widget::NowPlaying, Widget::RecentCommand];
    let layout = lw::layout(shell, &order, &HashMap::new());
    assert_eq!(layout.tiles.len(), 2);
    assert_eq!(layout.tiles[0].widget, Widget::NowPlaying);
    assert_eq!(layout.tiles[1].widget, Widget::RecentCommand);
    let want_w = (ui::WIDTH - 2.0 * lw::INSET - lw::GAP) / 2.0;
    assert!((layout.tiles[0].rect.width() - want_w).abs() < 0.01);
    assert_eq!(layout.tiles[0].rect.width(), layout.tiles[1].rect.width());
    assert!((layout.tiles[1].rect.min.x - layout.tiles[0].rect.max.x - lw::GAP).abs() < 0.01);

    let one = lw::layout(shell, &[Widget::Activity], &HashMap::new());
    assert_eq!(one.tiles.len(), 1);
    assert!((one.tiles[0].rect.min.x - lw::INSET).abs() < 0.01);
    assert!((one.tiles[0].rect.max.x - (ui::WIDTH - lw::INSET)).abs() < 0.01);

    assert!(lw::layout(shell, &[] as &[Widget], &HashMap::new()).tiles.is_empty());
}

#[test]
fn generic_twelve_unit_packing_keeps_legacy_default_rects_for_one_to_four_widgets() {
    let shell = Rect::from_min_size(Pos2::ZERO, Vec2::new(ui::WIDTH, 1000.0));
    let usable = ui::WIDTH - 2.0 * lw::INSET;
    let top = lw::HEADER_H + lw::GAP;

    let one = lw::pack_tile_rects(shell, &[12]);
    assert_eq!(one.len(), 1);
    assert_rect_near(one[0], Rect::from_min_size(Pos2::new(lw::INSET, top), Vec2::new(usable, lw::TILE_H)), "one 12u");

    let two = lw::pack_tile_rects(shell, &[6, 6]);
    let w2 = (usable - lw::GAP) / 2.0;
    assert_rect_near(two[0], Rect::from_min_size(Pos2::new(lw::INSET, top), Vec2::new(w2, lw::TILE_H)), "two first");
    assert_rect_near(two[1], Rect::from_min_size(Pos2::new(lw::INSET + w2 + lw::GAP, top), Vec2::new(w2, lw::TILE_H)), "two second");

    let three = lw::pack_tile_rects(shell, &[4, 4, 4]);
    let w3 = (usable - 2.0 * lw::GAP) / 3.0;
    for (i, r) in three.iter().enumerate() {
        let want = Rect::from_min_size(Pos2::new(lw::INSET + i as f32 * (w3 + lw::GAP), top), Vec2::new(w3, lw::TILE_H));
        assert_rect_near(*r, want, "three");
    }

    let four = lw::pack_tile_rects(shell, &[6, 6, 6, 6]);
    assert_eq!(four.len(), 4);
    let w4 = (usable - lw::GAP) / 2.0;
    let row2 = top + lw::TILE_H + lw::GAP;
    let wanted = [
        Rect::from_min_size(Pos2::new(lw::INSET, top), Vec2::new(w4, lw::TILE_H)),
        Rect::from_min_size(Pos2::new(lw::INSET + w4 + lw::GAP, top), Vec2::new(w4, lw::TILE_H)),
        Rect::from_min_size(Pos2::new(lw::INSET, row2), Vec2::new(w4, lw::TILE_H)),
        Rect::from_min_size(Pos2::new(lw::INSET + w4 + lw::GAP, row2), Vec2::new(w4, lw::TILE_H)),
    ];
    for (i, (got, want)) in four.iter().zip(wanted.iter()).enumerate() {
        assert_rect_near(*got, *want, &format!("four[{i}]"));
    }
}

#[test]
fn legacy_default_layouts_paint_identical_tile_rects_for_one_to_four_widgets() {
    let usable = ui::WIDTH - 2.0 * lw::INSET;
    let top = lw::HEADER_H + lw::GAP;
    for count in 1..=4 {
        let mut app = widget_app(Widgets::new(Widget::ALL[..count].iter().copied()));
        let _ = compact_texts(&mut app, vec![]);
        let hook = lw::hook(&app.ctx).expect("compact home hook");
        let cols = if count <= 3 { count } else { 2 };
        let width = (usable - lw::GAP * (cols - 1) as f32) / cols as f32;
        assert_eq!(hook.tiles.len(), count);
        assert_eq!(hook.shell.height(), lw::shell_height(&legacy_widths(count)));
        for (i, (widget, rect)) in hook.tiles.iter().enumerate() {
            assert_eq!(*widget, Widget::ALL[i]);
            let col = i % cols;
            let row = i / cols;
            let want = Rect::from_min_size(
                Pos2::new(lw::INSET + col as f32 * (width + lw::GAP), top + row as f32 * (lw::TILE_H + lw::GAP)),
                Vec2::new(width, lw::TILE_H),
            );
            assert_rect_near(*rect, want, &format!("legacy paint count={count} index={i}"));
        }
    }
}

#[test]
fn unit_widths_pack_proportionally_with_gaps() {
    let shell = Rect::from_min_size(Pos2::ZERO, Vec2::new(ui::WIDTH, 1000.0));
    let usable = ui::WIDTH - 2.0 * lw::INSET;
    let top = lw::HEADER_H + lw::GAP;
    for widths in [&[6u8, 6][..], &[4, 4, 4], &[8, 4], &[12], &[3, 3, 3, 3]] {
        assert_eq!(lw::row_count(widths), 1, "{widths:?}");
    }

    let sixes = lw::pack_tile_rects(shell, &[6, 6]);
    let w6 = (usable - lw::GAP) / 2.0;
    for (i, r) in sixes.iter().enumerate() {
        let want = Rect::from_min_size(Pos2::new(lw::INSET + i as f32 * (w6 + lw::GAP), top), Vec2::new(w6, lw::TILE_H));
        assert_rect_near(*r, want, "6+6");
    }

    let thirds = lw::pack_tile_rects(shell, &[4, 4, 4]);
    let w4 = (usable - 2.0 * lw::GAP) / 3.0;
    for (i, r) in thirds.iter().enumerate() {
        let want = Rect::from_min_size(Pos2::new(lw::INSET + i as f32 * (w4 + lw::GAP), top), Vec2::new(w4, lw::TILE_H));
        assert_rect_near(*r, want, "4+4+4");
    }

    let eight_four = lw::pack_tile_rects(shell, &[8, 4]);
    let avail = usable - lw::GAP;
    let w8 = avail * 8.0 / 12.0;
    let w4u = avail * 4.0 / 12.0;
    assert_rect_near(eight_four[0], Rect::from_min_size(Pos2::new(lw::INSET, top), Vec2::new(w8, lw::TILE_H)), "8u");
    assert_rect_near(eight_four[1], Rect::from_min_size(Pos2::new(lw::INSET + w8 + lw::GAP, top), Vec2::new(w4u, lw::TILE_H)), "4u");
    assert!((eight_four[1].max.x - (ui::WIDTH - lw::INSET)).abs() < 0.02, "8+4 fills its row");

    let full = lw::pack_tile_rects(shell, &[12]);
    assert_rect_near(full[0], Rect::from_min_size(Pos2::new(lw::INSET, top), Vec2::new(usable, lw::TILE_H)), "12u");

    let quarters = lw::pack_tile_rects(shell, &[3, 3, 3, 3]);
    let avail4 = usable - 3.0 * lw::GAP;
    let w3 = avail4 * 3.0 / 12.0;
    for (i, r) in quarters.iter().enumerate() {
        assert!((r.width() - w3).abs() < 0.02, "{r:?}");
        assert!((r.min.x - (lw::INSET + i as f32 * (w3 + lw::GAP))).abs() < 0.02, "{r:?}");
        assert!((r.min.y - top).abs() < 0.02, "{r:?}");
    }
}

#[test]
fn wrapped_rows_leave_leftover_units_empty() {
    let shell = Rect::from_min_size(Pos2::ZERO, Vec2::new(ui::WIDTH, 1000.0));
    let usable = ui::WIDTH - 2.0 * lw::INSET;
    let top = lw::HEADER_H + lw::GAP;
    let row2 = top + lw::TILE_H + lw::GAP;

    assert_eq!(lw::row_count(&[8, 6]), 2);
    let eight_six = lw::pack_tile_rects(shell, &[8, 6]);
    assert_rect_near(eight_six[0], Rect::from_min_size(Pos2::new(lw::INSET, top), Vec2::new(usable * 8.0 / 12.0, lw::TILE_H)), "8u row");
    assert_rect_near(eight_six[1], Rect::from_min_size(Pos2::new(lw::INSET, row2), Vec2::new(usable * 6.0 / 12.0, lw::TILE_H)), "6u row");
    assert!(
        (eight_six[0].max.x - (ui::WIDTH - lw::INSET) + usable * 4.0 / 12.0).abs() < 0.02,
        "the 8u row leaves 4 units empty: {:?}",
        eight_six[0]
    );

    assert_eq!(lw::row_count(&[9, 4]), 2);
    let nine_four = lw::pack_tile_rects(shell, &[9, 4]);
    assert_rect_near(nine_four[0], Rect::from_min_size(Pos2::new(lw::INSET, top), Vec2::new(usable * 9.0 / 12.0, lw::TILE_H)), "9u row");
    assert_rect_near(nine_four[1], Rect::from_min_size(Pos2::new(lw::INSET, row2), Vec2::new(usable * 4.0 / 12.0, lw::TILE_H)), "4u row");
    assert!(
        (nine_four[0].max.x - (ui::WIDTH - lw::INSET) + usable * 3.0 / 12.0).abs() < 0.02,
        "the 9u row leaves 3 units empty: {:?}",
        nine_four[0]
    );

    assert_eq!(lw::row_count(&[4, 4, 6]), 2);
    let small_row = lw::pack_tile_rects(shell, &[4, 4, 6]);
    let avail = usable - lw::GAP;
    let w4 = avail * 4.0 / 12.0;
    assert_rect_near(small_row[0], Rect::from_min_size(Pos2::new(lw::INSET, top), Vec2::new(w4, lw::TILE_H)), "4+4 first");
    assert_rect_near(small_row[1], Rect::from_min_size(Pos2::new(lw::INSET + w4 + lw::GAP, top), Vec2::new(w4, lw::TILE_H)), "4+4 second");
    assert_rect_near(
        small_row[2],
        Rect::from_min_size(Pos2::new(lw::INSET, row2), Vec2::new(usable * 6.0 / 12.0, lw::TILE_H)),
        "wrapped 6u",
    );
    assert!(
        (small_row[1].max.x - (ui::WIDTH - lw::INSET) + avail * 4.0 / 12.0).abs() < 0.02,
        "the 4+4 row leaves its remaining units empty: {:?}",
        small_row[1]
    );
}

#[test]
fn shell_and_edit_shell_height_follow_packed_rows() {
    let one_row = lw::shell_height(&[4, 4, 4]);
    let two_rows = lw::shell_height(&[8, 6]);
    assert_eq!(one_row, lw::HEADER_H + lw::GAP + lw::TILE_H + lw::BOTTOM_INSET);
    assert_eq!(two_rows, lw::HEADER_H + lw::GAP + 2.0 * lw::TILE_H + lw::GAP + lw::BOTTOM_INSET);
    assert_eq!(lw::row_count(&[4, 4, 4]), 1);
    assert_eq!(lw::row_count(&[8, 6]), 2);
    assert_eq!(lw::row_count(&[9, 4]), 2);
    assert_eq!(lw::edit_shell_height(&[8, 6]), two_rows + lw::HINT_GAP + lw::HINT_H);
    assert_eq!(lw::edit_shell_height(&[4, 4, 4]), one_row + lw::HINT_GAP + lw::HINT_H);
    assert_eq!(lw::shell_height(&[]), lw::HEADER_H);
    assert_eq!(lw::edit_shell_height(&[]), lw::HEADER_H);

    let mut app = widget_app(Widgets::new([Widget::Weather, Widget::Notes]));
    app.settings.launcher_widget_widths = HashMap::from([("weather".to_string(), 8), ("notes".to_string(), 4)]);
    assert_eq!(app.window_height(), one_row, "8+4 shares one row");
    app.settings.launcher_widget_widths = HashMap::from([("weather".to_string(), 8), ("notes".to_string(), 6)]);
    assert_eq!(app.window_height(), two_rows, "8+6 wraps to two rows");
    app.widget_runtime.edit = true;
    assert_eq!(app.window_height(), two_rows + lw::HINT_GAP + lw::HINT_H, "edit mode reserves its hint under the rows");
}

#[test]
fn custom_widths_render_and_click_still_hit_the_resized_card() {
    let mut app = widget_app(Widgets::new([Widget::Weather, Widget::Notes]));
    app.settings.launcher_widget_widths = HashMap::from([("weather".to_string(), 8), ("notes".to_string(), 4)]);
    let _ = compact_texts(&mut app, vec![]);
    let hook = lw::hook(&app.ctx).expect("compact hook");
    assert_eq!(app.window_height(), lw::shell_height(&[8, 4]));
    let expected = lw::pack_tile_rects(hook.shell, &[8, 4]);
    assert_eq!(hook.tiles.len(), 2);
    for ((widget, got), want) in hook.tiles.iter().zip(expected.iter()) {
        assert_rect_near(*got, *want, &format!("{widget:?}"));
    }
    let weather = tile_rect(&app, Widget::Weather);
    let notes = tile_rect(&app, Widget::Notes);
    assert!(weather.width() > notes.width() * 1.5, "8u card is wider than 4u: {weather:?} vs {notes:?}");
    assert!((weather.min.y - notes.min.y).abs() < 0.01, "8+4 share one row");
    click_compact(&mut app, notes.center());
    frame(&mut app);
    assert_eq!(lw::hook(&app.ctx).unwrap().detail, Some(Widget::Notes), "click hits the resized Notes card");
}

#[test]
fn narrow_three_unit_and_mixed_width_cards_clip_content_inside_tiles() {
    let mut app = rich_widget_app(Widgets::new([Widget::Weather, Widget::NowPlaying, Widget::Markets, Widget::Notes]), true);
    app.settings.launcher_widget_widths =
        HashMap::from([("weather".to_string(), 3), ("now_playing".to_string(), 3), ("markets".to_string(), 4), ("notes".to_string(), 6)]);
    let h = app.window_height();
    assert_eq!(h, lw::shell_height(&[3, 3, 4, 6]));
    assert_eq!(lw::row_count(&[3, 3, 4, 6]), 2);
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(ui::WIDTH, h))), ..Default::default() };
    let ctx = app.ctx.clone();
    let mut output = ctx.run_ui(input, |ui| app.draw(ui));
    output.textures_delta.clear();
    let hook = lw::hook(&app.ctx).expect("compact hook");
    assert_eq!(hook.tiles.len(), 4);
    let expected = lw::pack_tile_rects(hook.shell, &[3, 3, 4, 6]);
    let tiles: Vec<Rect> = hook.tiles.iter().map(|(_, r)| *r).collect();
    for (got, want) in tiles.iter().zip(expected.iter()) {
        assert_rect_near(*got, *want, "narrow mixed");
        assert!(got.min.x >= lw::INSET - 0.01 && got.max.x <= ui::WIDTH - lw::INSET + 0.01, "{got:?}");
        assert!(got.max.y <= h - lw::BOTTOM_INSET + 0.01, "{got:?} outside shell height {h}");
    }
    for clipped in &output.shapes {
        let bounds = clipped.shape.visual_bounding_rect();
        if bounds.is_finite() && bounds.width() < ui::WIDTH * 0.5 && bounds.height() < h * 0.5 {
            if let Some(tile) = tiles.iter().find(|tile| tile.contains(bounds.center())) {
                assert!(
                    tile.expand(0.5).contains_rect(clipped.clip_rect),
                    "shape {bounds:?} inside tile {tile:?} is clipped to {:?} instead of the tile",
                    clipped.clip_rect
                );
            }
        }
    }
}

#[test]
fn extension_widget_entries_are_preserved_but_ignored_by_native_home_layout() {
    let ext = WidgetRef::extension("acme", "board").unwrap();
    let mut app = widget_app(Widgets::new([WidgetRef::native(Widget::RecentCommand), ext.clone(), WidgetRef::native(Widget::Notes)]));
    let _ = render_compact(&mut app, vec![]);
    let hook = lw::hook(&app.ctx).expect("compact home hook");
    assert_eq!(hook.tiles.iter().filter_map(|(w, _)| w.as_native()).collect::<Vec<_>>(), vec![Widget::RecentCommand, Widget::Notes]);
    assert_eq!(app.window_height(), lw::shell_height(&legacy_widths(2)), "ignored extension entries do not reserve an empty tile row");
    app.settings.launcher_widgets.remove(Widget::RecentCommand);
    assert!(app.settings.launcher_widgets.contains(ext.clone()), "managing native cards keeps persisted extension entries");
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[ext, WidgetRef::native(Widget::Notes)]);
}

#[test]
fn compact_home_condition_and_sizing_are_shared() {
    let mut app = fixture();
    assert!(!app.compact_home());
    assert_eq!(app.window_height(), ui::HEIGHT, "expanded mode keeps its height");
    app.settings.compact_mode = true;
    assert!(app.compact_home(), "empty root in compact mode is the widget home");
    assert_eq!(app.window_height(), lw::shell_height(&legacy_widths(3)));
    app.query = "tim".into();
    assert!(!app.compact_home(), "typing leaves the widget home");
    assert_eq!(app.window_height(), ui::HEIGHT);
    app.query.clear();
    let item = app.base[0].clone();
    app.open_panel(item);
    assert!(!app.compact_home(), "the actions panel is not the widget home");
    assert_eq!(app.window_height(), ui::HEIGHT);
    app.panel = None;
    app.push(View::Settings);
    assert!(!app.compact_home(), "nested views never become the widget home");
    assert_eq!(app.window_height(), ui::HEIGHT);
    app.pop();
    app.settings.launcher_widgets = Widgets::empty();
    assert!(app.compact_home());
    assert_eq!(app.window_height(), lw::HEADER_H, "no selected widgets leaves only the single search header");
}

#[test]
fn compact_results_expand_the_search_bar_without_changing_the_shell() {
    let mut app = compact_app();
    app.settings.file_search_in_root = false;
    app.frecency.record("builtin:timers", "", now_secs());
    app.query = "tim".into();
    assert_eq!(app.window_height(), ui::HEIGHT, "typing keeps the expanded window height");
    let _ = compact_texts(&mut app, vec![]);
    let base = lw::hook(&app.ctx).expect("compact typing header hook");
    assert_eq!(base.search.height(), lw::SEARCH_H);
    assert_eq!(base.header.height(), lw::HEADER_H);
    let Some(face) = tall_installed_face() else {
        eprintln!("no tall optional font installed: skipped compact expansion");
        return;
    };
    let settings = Settings { launcher_font: face, launcher_text_percent: 150, ..app.settings.clone() };
    app.commit_settings(settings);
    let start = Instant::now();
    loop {
        let _ = compact_texts(&mut app, vec![]);
        if crate::fonts::settled(&app.ctx) || start.elapsed() > Duration::from_secs(5) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = compact_texts(&mut app, vec![]);
    assert_eq!(app.window_height(), ui::HEIGHT, "compact typing shell height stays independent of the search bar");
    let hook = lw::hook(&app.ctx).expect("compact typing header hook");
    assert!(hook.search.height() > lw::SEARCH_H, "tall font expands the compact search bar: {:?}", hook.search);
    assert_eq!(hook.header.height(), lw::TOP_PAD * 2.0 + hook.search.height());
    assert!(hook.search.contains_rect(hook.logo), "brand mark stays inside the expanded bar");
    assert!(hook.search.contains_rect(hook.usage), "usage pill stays inside the expanded bar");
    assert!(hook.search.contains_rect(hook.quick_ai), "Quick AI stays inside the expanded bar");

    // the widget home shell height is driven by its cards, never by the taller search bar
    app.query.clear();
    let _ = compact_texts(&mut app, vec![]);
    let home = lw::hook(&app.ctx).expect("compact home hook");
    assert_eq!(home.shell.height(), lw::shell_height(&legacy_widths(app.settings.launcher_widgets.len())));
    assert_eq!(app.window_height(), lw::shell_height(&legacy_widths(app.settings.launcher_widgets.len())));
    assert!(home.search.height() > lw::SEARCH_H, "compact home search bar also expands: {:?}", home.search);
    assert!(home.search.height() <= lw::HEADER_H - lw::TOP_PAD, "compact home expansion stays inside the fixed header: {:?}", home.search);
    assert!(home.search.contains_rect(home.logo) && home.search.contains_rect(home.usage) && home.search.contains_rect(home.quick_ai));
}

#[test]
fn compact_home_renders_branded_header_focus_and_tiles() {
    let mut app = compact_app();
    app.frecency.record("builtin:timers", "", now_secs());
    let texts = compact_texts(&mut app, vec![]);
    let hook = lw::hook(&app.ctx).expect("compact home drew its hook");
    assert_eq!(hook.shell.width(), ui::WIDTH);
    assert_eq!(hook.shell.height(), lw::shell_height(&legacy_widths(3)));
    assert!(hook.logo.width() > 24.0 && hook.logo.max.x < 70.0, "brand mark at the left inside the bar: {:?}", hook.logo);
    assert!(hook.logo.min.y >= 0.0 && hook.logo.max.y <= lw::HEADER_H);
    assert!(hook.search.contains_rect(hook.logo), "the brand mark sits inside the search bar: {:?} in {:?}", hook.logo, hook.search);
    assert!(!has_text(&texts, "Ferrocast"), "the compact header has no wordmark text: {texts:?}");
    assert!(has_text(&texts, "3 of 4"), "usage pill shows count of max: {texts:?}");
    assert!(!has_text(&texts, "Edit widgets") && !has_text(&texts, "Done"), "the header has no edit action: {texts:?}");
    assert!(
        hook.quick_ai.max.x <= hook.search.max.x && hook.quick_ai.max.y <= lw::HEADER_H && hook.search.contains_rect(hook.quick_ai),
        "Quick AI inside the search bar: {:?}",
        hook.quick_ai
    );
    assert!(hook.search.contains_rect(hook.usage), "usage pill inside the search bar: {:?}", hook.usage);
    assert!(hook.logo.max.x < hook.usage.min.x && hook.usage.max.x < hook.quick_ai.min.x, "logo, usage and Quick AI stay clear");
    assert_eq!(hook.tiles.len(), 3);
    assert_eq!(hook.dots.len(), 3);
    assert!(has_text(&texts, "Quick AI"), "{texts:?}");
    assert!(has_text(&texts, "⌘↵"), "Quick AI shows its keycap: {texts:?}");
    assert!(has_text(&texts, "Recent command") || has_text(&texts, tr("Recent command").as_ref()), "{texts:?}");
    assert!(has_text(&texts, "Activity"));
    assert!(has_text(&texts, "Now Playing"));
    assert!(has_text(&texts, "Timers"), "recent command title is shown: {texts:?}");
    assert!(app.ctx.memory(|m| m.has_focus(Id::new("search"))), "the existing search TextEdit keeps focus");
}

#[test]
fn typing_keeps_compact_single_bar_results_and_expanded_mode_is_unchanged() {
    use egui::ThemePreference;
    for theme in [ThemePreference::Dark, ThemePreference::Light] {
        let dark = theme == ThemePreference::Dark;
        let mut app = compact_app();
        app.ctx.set_theme(theme);
        app.frecency.record("builtin:timers", "", now_secs());
        let home = compact_details(&mut app, vec![]);
        let home_hook = lw::hook(&app.ctx).expect("compact home hook");
        let home_shell_fill = rect_fill_and_radius(&home, home_hook.shell);
        let home_shell_rim = rect_rim_and_radius(&home, home_hook.shell);
        let home_search_fill = rect_fill_and_radius(&home, home_hook.search);
        let home_search_rim = rect_rim_and_radius(&home, home_hook.search);
        let home_usage_fill = rect_fill_and_radius(&home, home_hook.usage);
        let home_usage_rim = rect_rim_and_radius(&home, home_hook.usage);

        app.settings.file_search_in_root = false;
        app.query = "tim".into();
        assert!(!app.compact_home(), "typing leaves the widget home");
        assert_eq!(app.window_height(), ui::HEIGHT, "typing keeps expanded window height");
        let d = compact_details(&mut app, vec![]);
        let texts: Vec<String> = d.texts.iter().map(|(t, _, _)| t.clone()).collect();
        let hook = lw::hook(&app.ctx).expect("compact typing/results header hook");
        assert_eq!(
            hook.shell,
            Rect::from_min_size(Pos2::ZERO, Vec2::new(ui::WIDTH, ui::HEIGHT)),
            "dark={dark}: the results state uses the expanded-height glass shell"
        );
        assert_eq!(hook.header.height(), lw::HEADER_H);
        assert_eq!(hook.logo, home_hook.logo, "dark={dark}: logo inside bar identical to home");
        assert_eq!(hook.search, home_hook.search, "dark={dark}: search bar rect identical to home");
        assert_eq!(hook.usage, home_hook.usage, "dark={dark}: usage pill identical to home");
        assert_eq!(hook.quick_ai, home_hook.quick_ai, "dark={dark}: Quick AI identical to home");
        assert!(hook.search.contains_rect(hook.logo), "dark={dark}: logo inside search bar");
        assert!(hook.search.contains_rect(hook.usage) && hook.search.contains_rect(hook.quick_ai));
        assert!(hook.logo.max.x < hook.usage.min.x && hook.usage.max.x < hook.quick_ai.min.x);
        assert!(hook.tiles.is_empty() && hook.dots.is_empty(), "dark={dark}: widget cards hidden while typing");
        assert!(
            !d.texts.iter().any(|(t, r, _)| t == "Ferrocast" && (r.min.y < lw::HEADER_H || r.min.y >= ui::HEIGHT - ui::FOOTER_H)),
            "dark={dark}: no wordmark in the header or footer while typing: {:?}",
            d.texts.iter().map(|(t, r, _)| (t.as_str(), *r)).collect::<Vec<_>>()
        );
        assert!(texts.iter().any(|t| t == "3 of 4"), "dark={dark}: localized usage pill: {texts:?}");
        assert!(texts.iter().any(|t| t == "Quick AI") && texts.iter().any(|t| t == "⌘↵"), "dark={dark}: Quick AI in the row: {texts:?}");
        assert!(texts.iter().any(|t| t.contains("Timers")), "dark={dark}: results visible: {texts:?}");
        assert_eq!(rect_fill_and_radius(&d, hook.shell), home_shell_fill, "dark={dark}: shell fill/radius match home");
        assert_eq!(rect_rim_and_radius(&d, hook.shell), home_shell_rim, "dark={dark}: shell stroke/radius match home");
        assert_eq!(rect_fill_and_radius(&d, hook.search), home_search_fill, "dark={dark}: search fill/radius match home");
        assert_eq!(rect_rim_and_radius(&d, hook.search), home_search_rim, "dark={dark}: search stroke/radius match home");
        assert_eq!(rect_fill_and_radius(&d, hook.usage), home_usage_fill, "dark={dark}: usage fill/radius match home");
        assert_eq!(rect_rim_and_radius(&d, hook.usage), home_usage_rim, "dark={dark}: usage stroke/radius match home");
        let (result_rect, result_color) =
            d.texts.iter().find(|(t, _, _)| t.contains("Timers")).map(|(_, r, c)| (*r, *c)).expect("Timers result text");
        assert!(result_rect.min.y >= lw::HEADER_H, "dark={dark}: results sit below header: {result_rect:?}");
        let glass_text = if dark { Color32::from_rgb(243, 244, 247) } else { Color32::from_rgb(23, 24, 28) };
        assert_eq!(result_color, glass_text, "dark={dark}: results use Obsidian Glass text colour");
        assert!(app.ctx.memory(|m| m.has_focus(Id::new("search"))), "dark={dark}: search field keeps focus");
    }

    use ferrocast_core::i18n::{with_language, Lang};
    with_language(Lang::Es, || {
        let mut es = compact_app();
        es.settings.file_search_in_root = false;
        es.query = "tim".into();
        let texts = compact_texts(&mut es, vec![]);
        assert!(has_text(&texts, "3 de 4") && has_text(&texts, "IA rápida"), "Spanish typing header: {texts:?}");
        assert!(
            !texts.iter().any(|(t, r)| t == "Ferrocast" && (r.min.y < lw::HEADER_H || r.min.y >= ui::HEIGHT - ui::FOOTER_H)),
            "no wordmark in Spanish typing header/footer: {texts:?}"
        );
    });

    let mut expanded = fixture();
    assert!(!expanded.compact_home());
    let texts = compact_texts(&mut expanded, vec![]);
    assert_eq!(expanded.window_height(), ui::HEIGHT);
    assert!(lw::hook(&expanded.ctx).is_none(), "expanded mode keeps its own layout");
    assert!(has_text(&texts, "Ferrocast"), "expanded header keeps its title: {texts:?}");
    assert!(!has_text(&texts, "Quick AI"), "the branded compact header is compact-only");

    let mut expanded_typing = fixture();
    expanded_typing.settings.file_search_in_root = false;
    expanded_typing.query = "tim".into();
    let d = compact_details(&mut expanded_typing, vec![]);
    let texts: Vec<String> = d.texts.iter().map(|(t, _, _)| t.clone()).collect();
    let shell = Rect::from_min_size(Pos2::ZERO, Vec2::new(ui::WIDTH, ui::HEIGHT));
    assert!(
        d.rects.iter().any(|r| r.rect == shell && r.corner_radius == egui::CornerRadius::same(14)),
        "expanded typing keeps the 14 pt shell radius"
    );
    assert!(
        !d.rects.iter().any(|r| r.rect == shell && r.corner_radius == egui::CornerRadius::same(lw::SHELL_RADIUS as u8)),
        "expanded typing never uses the compact shell radius"
    );
    assert!(!texts.iter().any(|t| t == "Quick AI") && !texts.iter().any(|t| t == "3 of 4"), "no compact header controls");
    assert!(texts.iter().any(|t| t.contains("Timers")), "expanded search results still listed: {texts:?}");
    assert!(texts.iter().any(|t| t == "Ferrocast"), "expanded footer keeps its title: {texts:?}");
}

#[test]
fn compact_typing_filters_keyboard_navigation_and_escape_returns_home() {
    let mut app = compact_app();
    let _ = render_compact(&mut app, vec![Event::Text("s".into())]);
    frame(&mut app);
    assert_eq!(app.query, "s", "typing updates the shared search query");
    let sections = app.sections();
    let total: usize = sections.iter().map(|s| s.items.len()).sum();
    assert!(total > 1, "typing filters to a result list: {total}");
    let first = sections.iter().flat_map(|s| s.items.iter()).next().unwrap().title.clone();
    let second = sections.iter().flat_map(|s| s.items.iter()).nth(1).unwrap().title.clone();
    let texts = compact_texts(&mut app, vec![]);
    assert!(texts.iter().any(|(t, _)| t == &first), "filtered result visible: {texts:?}");
    assert!(lw::hook(&app.ctx).is_some(), "compact header stays while navigating results");
    assert_eq!(app.selected, 0);
    let _ = render_compact(
        &mut app,
        vec![Event::Key { key: Key::ArrowDown, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }],
    );
    frame(&mut app);
    assert_eq!(app.selected, 1, "ArrowDown moves result selection");
    let texts = compact_texts(&mut app, vec![]);
    assert!(texts.iter().any(|(t, _)| t == &second), "second result visible: {texts:?}");
    let _ = render_compact(
        &mut app,
        vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }],
    );
    frame(&mut app);
    assert!(app.query.is_empty(), "Escape clears the query");
    assert!(app.compact_home(), "Escape returns to the compact home");
    assert_eq!(app.window_height(), lw::shell_height(&legacy_widths(app.settings.launcher_widgets.len())));
    assert!(!lw::hook(&app.ctx).unwrap().tiles.is_empty(), "widget cards return on the home");

    let mut timers = compact_app();
    let _ = render_compact(&mut timers, vec![Event::Text("tim".into())]);
    frame(&mut timers);
    assert_eq!(timers.query, "tim");
    let _ = render_compact(
        &mut timers,
        vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }],
    );
    assert!(matches!(timers.view(), View::Timers), "Enter runs the selected result with the compact header active");

    let mut quick = compact_app();
    quick.query = "tim".into();
    frame(&mut quick);
    let quick_rect = lw::hook(&quick.ctx).unwrap().quick_ai;
    click_compact(&mut quick, quick_rect.center());
    assert!(matches!(quick.view(), View::Ai { .. }), "Quick AI stays clickable while typing results");
}

#[test]
fn update_badge_survives_in_the_compact_header_without_overlapping_quick_ai() {
    use ferrocast_core::update::Channel;
    let mut app = compact_app();
    set_update_env(&app, Channel::Direct, true);
    app.update_available = Some(fake_release("99.0.0"));
    app.ctx.data_mut(|d| d.remove::<Vec<(String, Id, Rect, bool)>>(Id::new("ctl-hits")));
    frame(&mut app);
    let badge = badge_rect(&app).expect("update badge still drawn in the compact header");
    let hook = lw::hook(&app.ctx).unwrap();
    assert!(badge.max.x <= ui::WIDTH && badge.max.y <= lw::HEADER_H, "{badge:?}");
    assert!(hook.quick_ai.max.x < badge.min.x, "Quick AI sits left of the badge: {:?} vs {badge:?}", hook.quick_ai);
    let clicked = text_rect(&compact_texts(&mut app, vec![]), "Update to 99.0.0");
    assert!(clicked.max.x <= ui::WIDTH);

    app.query = "tim".into();
    app.ctx.data_mut(|d| d.remove::<Vec<(String, Id, Rect, bool)>>(Id::new("ctl-hits")));
    frame(&mut app);
    let badge = badge_rect(&app).expect("update badge still drawn in the compact typing header");
    let hook = lw::hook(&app.ctx).expect("compact typing header hook");
    assert!(hook.search.contains_rect(badge), "badge stays inside the compact search bar: {badge:?} in {:?}", hook.search);
    assert!(hook.quick_ai.max.x < badge.min.x, "Quick AI sits left of the badge while typing: {:?} vs {badge:?}", hook.quick_ai);
    assert!(badge.max.x <= hook.search.max.x && badge.max.y <= lw::HEADER_H, "{badge:?}");
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Update to 99.0.0"), "badge label visible while typing: {texts:?}");
    assert!(!has_text(&texts, "Ferrocast"), "no wordmark while typing with a badge: {texts:?}");
}

#[test]
fn rapid_quick_ai_opens_ask_ai_by_click_and_cmd_enter() {
    let mut app = compact_app();
    frame(&mut app);
    let quick = lw::hook(&app.ctx).unwrap().quick_ai;
    click_compact(&mut app, quick.center());
    assert!(matches!(app.view(), View::Ai { .. }), "Quick AI uses the Ask AI dispatch: {:?}", app.view_title());

    let mut app = compact_app();
    frame(&mut app);
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(ui::WIDTH, app.window_height()))),
        events: vec![
            Event::ModifiersChanged(CMD),
            Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: CMD },
        ],
        ..Default::default()
    };
    let ctx = app.ctx.clone();
    let mut output = ctx.run_ui(input, |ui| app.draw(ui));
    output.textures_delta.clear();
    assert!(matches!(app.view(), View::Ai { .. }), "Command-Enter on the widget home opens Quick AI");
}

#[test]
fn recent_command_tile_shows_and_runs_only_when_clicked() {
    let mut app = compact_app();
    app.frecency.record("builtin:timers", "", now_secs() - 60);
    app.rebuild();
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Timers"), "{texts:?}");
    assert!(matches!(app.view(), View::Root) && app.frecency.items["builtin:timers"].count == 1, "rendering never runs it");
    assert!(fx_taken().is_empty(), "no side effect from rendering");
    let tile = lw::hook(&app.ctx).unwrap().tiles[0].1;
    click_compact(&mut app, tile.center());
    assert!(matches!(app.view(), View::Timers), "clicking the recent command runs it: {:?}", app.view_title());

    let mut app = compact_app();
    app.frecency.record("system:shut-down", "", now_secs());
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Shut Down"), "{texts:?}");
    assert!(matches!(app.view(), View::Root), "a sensitive recent command is never executed automatically");
    assert!(fx_taken().is_empty());
    let tile = lw::hook(&app.ctx).unwrap().tiles[0].1;
    click_compact(&mut app, tile.center());
    assert!(matches!(app.view(), View::Confirm { .. }), "clicking it still asks for confirmation: {:?}", app.view_title());
}

#[test]
fn activity_tile_shows_the_last_seven_days_and_ring() {
    let mut app = compact_app();
    let now = now_secs();
    let day = 86_400i64;
    for (id, ago) in [("builtin:settings", 0), ("builtin:about", 2 * day), ("builtin:quit", 6 * day)] {
        app.frecency.record(id, "", now - ago);
    }
    app.rebuild();
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Activity"), "{texts:?}");
    assert!(has_text(&texts, "3 of 7 days"), "{texts:?}");
    let hook = lw::hook(&app.ctx).unwrap();
    let (ring, fraction) = hook.ring.expect("activity ring drawn");
    assert!(ring.width() > 44.0 && ring.width() < 64.0, "larger ring: {:?}", ring);
    assert!(fraction > 3.0 / 7.0 - 0.001 && fraction < 3.0 / 7.0 + 0.001);
    assert!(has_text(&texts, "Last 7 days"), "{texts:?}");
}

#[test]
fn music_tile_respects_disabled_media_with_an_actionable_state() {
    let mut app = compact_app();
    assert!(!app.settings.now_playing);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Now Playing"));
    assert!(has_text(&texts, "Widget settings"), "{texts:?}");
    let hook = lw::hook(&app.ctx).unwrap();
    assert!(hook.play.is_none(), "no transport control while media is off");
    assert!(hook.artwork.is_some(), "the music tile still keeps its artwork slot");
    let tile = hook.tiles.iter().find(|(w, _)| *w == Widget::NowPlaying).unwrap().1;
    click_compact(&mut app, tile.center());
    assert!(matches!(app.view(), View::WidgetConfig { reference } if *reference == WidgetRef::Native(Widget::NowPlaying)));
    assert!(fx_taken().iter().all(|l| l != "np cmd PlayPause"), "no command is sent while disabled");

    let mut app = compact_app();
    app.settings.now_playing = true;
    let now = ferrocast_core::nowplaying::mono_secs();
    app.now_playing.set_enabled(true, now);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Nothing playing"), "{texts:?}");
    assert!(lw::hook(&app.ctx).unwrap().play.is_none());
}

#[test]
fn music_tile_controls_existing_media_snapshot_and_artwork() {
    let mut app = playing_app(PlayState::Playing);
    fx_taken();
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Song"), "{texts:?}");
    assert!(has_text(&texts, "Band"), "{texts:?}");
    let hook = lw::hook(&app.ctx).unwrap();
    let play = hook.play.expect("play/pause control shown");
    assert!(hook.artwork.is_some());
    assert_eq!(hook.playing, Some(true));
    assert!(matches!(app.view(), View::Root));
    assert!(fx_taken().is_empty(), "rendering media sends nothing and changes no notch state");
    click_compact(&mut app, play.center());
    let log = fx_taken();
    assert!(log.contains(&"np cmd PlayPause".to_string()), "{log:?}");
    assert!(matches!(app.view(), View::Root), "the widget stays on the home screen");

    let mut paused = playing_app(PlayState::Paused);
    let _ = compact_texts(&mut paused, vec![]);
    assert_eq!(lw::hook(&paused.ctx).unwrap().playing, Some(false));
}

#[test]
fn dots_menu_reorders_removes_and_opens_widget_settings() {
    let mut app = compact_app();
    let dots_for = |hook: &lw::HomeHook, want: Widget| hook.dots.iter().find(|(w, _)| *w == want).unwrap().1;

    // opening the menu does not run the recent command behind it
    app.frecency.record("builtin:timers", "", now_secs());
    frame(&mut app);
    let hook = lw::hook(&app.ctx).unwrap();
    click_compact(&mut app, dots_for(&hook, Widget::RecentCommand).center());
    assert!(matches!(app.view(), View::Root), "dots only open their menu");
    let texts = compact_texts(&mut app, vec![]);
    for label in ["Open", "Move left", "Move right", "Widget settings…", "Hide widget", "Manage widgets…"] {
        assert!(has_text(&texts, label), "missing `{label}`: {texts:?}");
    }
    let menu_hook = lw::hook(&app.ctx).unwrap();
    let item = |key: &str| {
        menu_hook
            .menu_items
            .iter()
            .find(|(k, _, _)| k == key)
            .map(|(_, r, enabled)| (*r, *enabled))
            .unwrap_or_else(|| panic!("no menu item `{key}`"))
    };
    assert!(item("open").1, "Open is enabled when the recent command runs");
    assert!(!item("move_left").1, "first tile cannot move left");
    assert!(item("move_right").1);
    assert!(
        menu_hook.menu_items.iter().any(|(k, _, enabled)| k == "widget_settings" && *enabled),
        "every widget menu exposes its settings entry"
    );

    // remove Activity
    let hook = lw::hook(&app.ctx).unwrap();
    click_compact(&mut app, dots_for(&hook, Widget::Activity).center());
    let texts = compact_texts(&mut app, vec![]);
    let remove = text_rect(&texts, "Hide widget");
    click_compact(&mut app, remove.center());
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::RecentCommand, Widget::NowPlaying]);
    let hooked = lw::hook(&app.ctx).unwrap();
    assert_eq!(hooked.tiles.iter().filter_map(|(w, _)| w.as_native()).collect::<Vec<_>>(), vec![Widget::RecentCommand, Widget::NowPlaying]);
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.launcher_widgets.as_slice(), &[Widget::RecentCommand, Widget::NowPlaying], "the change is persisted");

    // move Now Playing left
    let hook = lw::hook(&app.ctx).unwrap();
    click_compact(&mut app, dots_for(&hook, Widget::NowPlaying).center());
    let texts = compact_texts(&mut app, vec![]);
    let left = text_rect(&texts, "Move left");
    click_compact(&mut app, left.center());
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::NowPlaying, Widget::RecentCommand]);

    // Manage widgets opens Widgets, where the widget rows live
    let hook = lw::hook(&app.ctx).unwrap();
    click_compact(&mut app, dots_for(&hook, Widget::NowPlaying).center());
    let texts = compact_texts(&mut app, vec![]);
    let manage = text_rect(&texts, "Manage widgets…");
    click_compact(&mut app, manage.center());
    assert!(matches!(app.view(), View::Settings));
    assert_eq!(app.ctx.data(|d| d.get_temp::<usize>(Id::new("settings_tab"))), Some(1));
}

#[test]
fn activity_ring_sits_left_of_the_activity_text_without_touching_dots() {
    let mut app = compact_app();
    app.ctx.set_theme(egui::ThemePreference::Dark);
    app.frecency.record("builtin:settings", "", now_secs());
    app.rebuild();
    let d = compact_details(&mut app, vec![]);
    let hook = lw::hook(&app.ctx).unwrap();
    let tile = hook.tiles.iter().find(|(w, _)| *w == Widget::Activity).map(|(_, r)| *r).unwrap();
    let dots = hook.dots.iter().find(|(w, _)| *w == Widget::Activity).unwrap().1;
    let (ring, _) = hook.ring.expect("ring");
    let label = detail_text_rect(&d, "Activity");
    let days = detail_text_rect(&d, "1 of 7 days");
    assert!(ring.max.x <= days.min.x - 6.0, "ring must sit left of the days text: {ring:?} vs {days:?}");
    assert!(ring.min.x > tile.min.x && ring.max.x < tile.center().x, "ring in the left half of the tile: {ring:?} in {tile:?}");
    assert!(ring.min.y > label.max.y + 4.0, "ring sits below the title row: {ring:?} vs {label:?}");
    assert!(tile.contains_rect(dots), "dots stay inside the tile: {dots:?}");
    assert!(!dots.intersects(ring) && !dots.intersects(label) && !dots.intersects(days), "dots must stay clear: {dots:?}");
}

#[test]
fn music_play_circle_is_left_of_text_with_cover_right_and_dots_clear() {
    let mut app = playing_app(PlayState::Playing);
    app.ctx.set_theme(egui::ThemePreference::Dark);
    let d = compact_details(&mut app, vec![]);
    let hook = lw::hook(&app.ctx).unwrap();
    let tile = hook.tiles.iter().find(|(w, _)| *w == Widget::NowPlaying).unwrap().1;
    let dots = hook.dots.iter().find(|(w, _)| *w == Widget::NowPlaying).unwrap().1;
    let play = hook.play.expect("play/pause control");
    let art = hook.artwork.expect("cover");
    let title = detail_text_rect(&d, "Song");
    let artist = detail_text_rect(&d, "Band");
    assert!((play.width() - 24.0).abs() < 0.01 && (play.height() - 24.0).abs() < 0.01, "circular play target is square: {play:?}");
    assert!(art.min.x > tile.min.x && art.min.x < tile.center().x, "cover on the left half: {art:?} in {tile:?}");
    assert!(
        art.max.x <= title.min.x - 4.0 && art.max.x <= artist.min.x - 4.0,
        "cover sits left of title/artist: {art:?} vs {title:?} / {artist:?}"
    );
    assert!(play.min.x > art.max.x && play.max.x <= tile.max.x, "play controls sit right of the cover: {play:?} vs {art:?}");
    assert!(
        d.circles.iter().any(|(c, r)| (c.x - play.center().x).abs() < 0.6 && (c.y - play.center().y).abs() < 0.6 && (r - 12.0).abs() < 0.6),
        "play/pause draws a circle: {:?}",
        d.circles
    );
    assert!(tile.contains_rect(dots), "dots stay inside the tile: {dots:?}");
    assert!(
        !dots.intersects(art) && !dots.intersects(play) && !dots.intersects(title) && !dots.intersects(artist),
        "dots must stay clear: {dots:?}"
    );
    let (bar, frac) = hook.progress.expect("media progress bar");
    assert!((frac - 10.0 / 200.0).abs() < 0.001, "progress fraction from position/duration: {frac}");
    assert!(bar.width() > 100.0 && bar.height() < 8.0, "thin progress bar across the tile: {bar:?}");
    assert!(has_text(&compact_texts(&mut app, vec![]), "0:10"), "position time on tile");
    assert!(has_text(&compact_texts(&mut app, vec![]), "3:20"), "duration time on tile");
}

#[test]
fn tile_surface_is_lighter_in_dark_mode_with_softer_strokes() {
    for theme in [egui::ThemePreference::Dark, egui::ThemePreference::Light] {
        let dark = theme == egui::ThemePreference::Dark;
        let mut app = compact_app();
        app.ctx.set_theme(theme);
        let d = compact_details(&mut app, vec![]);
        let hook = lw::hook(&app.ctx).unwrap();
        let tile = hook.tiles.iter().find(|(w, _)| *w == Widget::RecentCommand).unwrap().1;
        let pal = ui::palette(dark);
        let fills: Vec<Color32> = d.rects.iter().filter(|r| r.rect == tile && r.fill.a() > 0).map(|r| r.fill).collect();
        let strokes: Vec<Stroke> = d.rects.iter().filter(|r| r.rect == tile && r.stroke.width > 0.0).map(|r| r.stroke).collect();
        assert!(
            fills.iter().any(|c| if dark { c.a() > pal.field.a() } else { c.r() >= 220 && c.a() >= 200 }),
            "dark={dark}: glass tile fill {:?} vs field {:?}",
            fills,
            pal.field
        );
        assert!(strokes.iter().any(|s| s.color.a() < pal.border.a()), "dark={dark}: tile stroke {:?} vs border {:?}", strokes, pal.border);
    }
}

#[test]
fn search_hint_is_closer_to_the_logo_and_more_legible() {
    for theme in [egui::ThemePreference::Dark, egui::ThemePreference::Light] {
        let dark = theme == egui::ThemePreference::Dark;
        let mut app = compact_app();
        app.ctx.set_theme(theme);
        let d = compact_details(&mut app, vec![]);
        let hook = lw::hook(&app.ctx).unwrap();
        let hint = detail_text_rect(&d, "Search apps, commands, files… or calculate");
        let gap = hint.min.x - hook.logo.max.x;
        assert!(
            (gap - 10.0).abs() <= 1.5,
            "dark={dark}: logo-to-hint gap should be about 10 pt, got {gap} ({:?} vs {:?})",
            hook.logo,
            hint
        );
        assert!(hook.search.contains_rect(hint), "hint sits inside the rounded search row: {hint:?} in {:?}", hook.search);
        let color = d.texts.iter().find(|(t, _, _)| t == "Search apps, commands, files… or calculate").unwrap().2;
        let want = if dark { Color32::from_rgb(184, 188, 199) } else { Color32::from_rgb(74, 77, 86) };
        assert_eq!(color, want, "dark={dark}: the hint uses the stronger muted glass text colour");
    }
}

#[test]
fn every_new_widget_string_is_translated_in_every_language() {
    use ferrocast_core::i18n::{take_misses, with_language, Lang};
    const KEYS: &[&str] = &[
        "Quick AI",
        "Recent command",
        "Activity",
        "Now Playing",
        "No recent command",
        "{n} of 7 days",
        "Nothing playing",
        "Widget settings",
        "Now playing",
        "Widget options",
        "Move left",
        "Move right",
        "Remove from launcher",
        "Hide widget",
        "Widget settings…",
        "Manage widgets…",
        "{count} of {max}",
        "Edit widgets",
        "Widget order",
        "Drag widgets to reorder them, or use the move buttons. Esc leaves edit mode.",
        "Edit mode · use the move buttons to reorder widgets",
        "Edit mode · drag a tile or use its move buttons to reorder · Esc exits",
        "Last run · {when}",
        "Repeat",
        "Playing",
        "Paused",
        "High {n}°",
        "Low {n}°",
        "Next · {time} {title}",
        "in {n} min",
        "in {n} h",
        "in {n} d",
        "Last 7 days",
        "Last answer · {when}",
    ];
    for lang in Lang::ALL.into_iter().filter(|l| *l != Lang::En) {
        for key in KEYS {
            assert_ne!(with_language(lang, || ferrocast_core::i18n::tr(key).into_owned()), *key, "{lang:?} missing {key:?}");
        }
        with_language(lang, || {
            let _ = take_misses();
            let mut app = compact_app();
            let _ = compact_texts(&mut app, vec![]);
            let misses: Vec<String> =
                take_misses().into_iter().filter(|m| !matches!(m.as_str(), "Ferrocast" | "Notion" | "Obsidian")).collect();
            assert!(misses.is_empty(), "{lang:?} widget strings without translation: {misses:?}");
        });
    }
}

// ---- T3: widget management in Settings → Widgets

fn widget_settings_app(widgets: Widgets) -> App {
    let mut app = settings_app(1, egui::ThemePreference::Dark);
    app.settings.launcher_widgets = widgets;
    app
}

fn settings_row_rect(app: &App, title: &str) -> Option<Rect> {
    settings_cards(app).iter().flat_map(|c| c.rows.iter()).find(|(t, _, _)| t == title).map(|(_, r, _)| *r)
}

fn reach_settings_row(app: &mut App, title: &str) -> Rect {
    render(app, vec![Event::PointerMoved(Pos2::new(500.0, 200.0))]);
    for _ in 0..80 {
        render(app, vec![]);
        let Some(r) = settings_row_rect(app, title) else {
            render(app, vec![]);
            continue;
        };
        let cy = r.center().y;
        if (80.0..ui::HEIGHT - 60.0).contains(&cy) {
            for _ in 0..10 {
                render(app, vec![]);
            }
            return settings_row_rect(app, title).expect("row after settling");
        }
        let delta = if cy < 80.0 { 90.0 } else { -90.0 };
        render(
            app,
            vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, delta),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
            }],
        );
        render(app, vec![]);
    }
    panic!("settings row `{title}` is not reachable");
}

fn row_button_rect(app: &mut App, row_title: &str, label: &str) -> Rect {
    reach_settings_row(app, row_title);
    let texts = render_texts(app, vec![]);
    let row = settings_row_rect(app, row_title).expect("row after render");
    let shown = tr(label).into_owned();
    texts.iter().filter(|(t, r)| (t == label || t == &shown) && row.expand(2.0).contains_rect(*r)).map(|(_, r)| *r).next().unwrap_or_else(
        || {
            panic!(
                "no `{label}` button in row `{row_title}`: {:?}",
                texts.iter().filter(|(_, r)| row.expand(2.0).intersects(*r)).map(|(t, r)| (t.as_str(), *r)).collect::<Vec<_>>()
            )
        },
    )
}

fn click_row_button(app: &mut App, row_title: &str, label: &str) {
    let r = row_button_rect(app, row_title, label);
    click_at(app, r.center());
}

#[test]
fn settings_general_adds_from_zero_removes_reorders_widgets_and_persists() {
    let mut app = widget_settings_app(Widgets::empty());
    settle(&mut app);
    let before = app.settings.clone();
    let rows = drawn_rows(&app);
    for title in ["Compact mode", "Recent command", "Activity", "Now Playing"] {
        assert!(rows.contains(&(1, title.to_string())), "Widgets draws `{title}`: {rows:?}");
    }
    assert_eq!(app.settings.launcher_widgets, Widgets::empty(), "drawing alone changes nothing");
    assert!(app.ctx.data(|d| d.get_temp::<Vec<(String, String)>>(Id::new("settings-row-disabled"))).unwrap_or_default().is_empty());

    // add from zero in the order the rows are clicked
    click_row_button(&mut app, "Recent command", "Add");
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::RecentCommand]);
    click_row_button(&mut app, "Activity", "Add");
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::RecentCommand, Widget::Activity]);
    click_row_button(&mut app, "Now Playing", "Add");
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::RecentCommand, Widget::Activity, Widget::NowPlaying]);
    // adding an already selected card is impossible: the row offers no Add button
    let row = reach_settings_row(&mut app, "Now Playing");
    let texts = render_texts(&mut app, vec![]);
    assert!(!texts.iter().any(|(t, r)| t == "Add" && row.expand(2.0).contains_rect(*r)), "selected widgets show no Add button");

    // reorder with both directions of Widgets::move_by
    click_row_button(&mut app, "Recent command", "Move right");
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::Activity, Widget::RecentCommand, Widget::NowPlaying]);
    click_row_button(&mut app, "Now Playing", "Move left");
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::Activity, Widget::NowPlaying, Widget::RecentCommand]);
    // edges hide the impossible direction
    let first = reach_settings_row(&mut app, "Activity");
    let first_texts = render_texts(&mut app, vec![]);
    assert!(!first_texts.iter().any(|(t, r)| t == "Move left" && first.expand(2.0).contains_rect(*r)));
    let last = reach_settings_row(&mut app, "Recent command");
    let last_texts = render_texts(&mut app, vec![]);
    assert!(!last_texts.iter().any(|(t, r)| t == "Move right" && last.expand(2.0).contains_rect(*r)));

    // remove, then add it back at the end
    click_row_button(&mut app, "Now Playing", "Remove");
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::Activity, Widget::RecentCommand]);
    click_row_button(&mut app, "Now Playing", "Add");
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::Activity, Widget::RecentCommand, Widget::NowPlaying]);
    click_row_button(&mut app, "Now Playing", "Remove");
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::Activity, Widget::RecentCommand]);

    assert_eq!(
        app.settings,
        Settings { launcher_widgets: Widgets::new([Widget::Activity, Widget::RecentCommand]), ..before },
        "managing widgets leaves every other setting alone"
    );
    app.flush_saves_now();
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.launcher_widgets.as_slice(), &[Widget::Activity, Widget::RecentCommand], "selection and order persist");
}

#[test]
fn settings_general_compact_mode_toggle_enables_the_widget_home_and_persists() {
    let mut app = widget_settings_app(Widgets::new([Widget::NowPlaying, Widget::RecentCommand]));
    let before = app.settings.clone();
    settle(&mut app);
    let row = reach_settings_row(&mut app, "Compact mode");
    let control = settings_cards(&app)
        .iter()
        .flat_map(|c| c.rows.iter())
        .find(|(t, _, _)| t == "Compact mode")
        .map(|(_, _, c)| *c)
        .expect("Compact mode control");
    assert!(row.contains_rect(control), "toggle sits in its row: {control:?} in {row:?}");
    click_at(&mut app, control.center());
    assert!(app.settings.compact_mode, "the same Widgets row turns compact mode on");
    assert_eq!(app.settings, Settings { compact_mode: true, ..before }, "only compact mode changes");
    app.flush_saves_now();
    let saved: Settings = app.store.load("settings.json");
    assert!(saved.compact_mode, "compact mode is persisted");
    assert_eq!(saved.launcher_widgets.as_slice(), &[Widget::NowPlaying, Widget::RecentCommand], "widget order is unchanged");

    app.stack.pop();
    let _ = render_compact(&mut app, vec![]);
    assert!(app.compact_home(), "turning it on from Settings enables the compact widget home");
    let hook = lw::hook(&app.ctx).expect("compact home draws its tiles");
    assert_eq!(hook.tiles.iter().filter_map(|(w, _)| w.as_native()).collect::<Vec<_>>(), vec![Widget::NowPlaying, Widget::RecentCommand]);
}

#[test]
fn widgets_reset_restores_widget_selection_and_compact_mode_without_touching_other_settings() {
    let mut app = fixture();
    app.settings = Settings {
        compact_mode: true,
        launcher_widgets: Widgets::empty(),
        launcher_widget_widths: HashMap::from([("notes".to_string(), 6)]),
        clipboard_enabled: false,
        ..Settings::default()
    };
    assert!(!app.reset_settings_tab(0), "General no longer resets widget fields");
    assert_eq!(app.settings.launcher_widgets, Widgets::empty());
    assert!(app.settings.compact_mode);
    assert_eq!(app.settings.launcher_widget_widths, HashMap::from([("notes".to_string(), 6)]));
    assert!(app.reset_settings_tab(1), "Widgets reset owns the widget fields");
    assert_eq!(app.settings.launcher_widgets, Widgets::all());
    assert!(!app.settings.compact_mode);
    assert!(app.settings.launcher_widget_widths.is_empty(), "width overrides reset with the widget tab");
    assert!(!app.settings.clipboard_enabled, "another tab's setting stays");
}

#[test]
fn settings_search_finds_the_widget_management_rows_in_english_and_spanish() {
    use ferrocast_core::i18n::{with_language, Lang};
    let titles = result_titles(&searching(1, "widgets"));
    for want in ["Recent command", "Activity", "Now Playing"] {
        assert!(titles.contains(&want.to_string()), "`widgets` finds {want}: {titles:?}");
    }
    let titles = result_titles(&searching(1, "compact mode"));
    assert_eq!(titles.first().map(String::as_str), Some("Compact mode"));
    with_language(Lang::Es, || {
        let es = tr("Recent command").into_owned();
        let titles = result_titles(&searching(1, &es));
        assert!(titles.contains(&"Recent command".to_string()), "`{es}` finds the row in Spanish: {titles:?}");
        let titles = result_titles(&searching(1, "widgets"));
        assert!(titles.contains(&"Now Playing".to_string()), "English keywords still work in Spanish: {titles:?}");
    });
}

#[test]
fn widget_management_strings_are_translated_and_rendered_in_every_language() {
    use ferrocast_core::i18n::{take_misses, with_language, Lang};
    const KEYS: &[&str] = &[
        "Launcher widgets",
        "Show the search bar and selected widgets until you type.",
        "Runs your most recent command when clicked.",
        "Shows how many of the last 7 days you used Ferrocast.",
        "Shows what is playing with previous, play/pause and next. Needs Now playing in the notch.",
        "Shown under the search bar while Compact mode is on. Add, remove or reorder the cards here.",
        "Drag widgets to reorder them, or use the move buttons. Esc leaves edit mode.",
        "Widget order",
    ];
    for lang in Lang::ALL.into_iter().filter(|l| *l != Lang::En) {
        for key in KEYS {
            assert_ne!(with_language(lang, || tr(key).into_owned()), *key, "{lang:?} missing {key:?}");
        }
        with_language(lang, || {
            let _ = take_misses();
            let mut app = widget_settings_app(Widgets::all());
            settle(&mut app);
            let _ = render_texts(&mut app, vec![]);
            let misses: Vec<String> = take_misses()
                .into_iter()
                .filter(|m| !matches!(m.as_str(), "Ferrocast" | "Notion" | "Obsidian") && !m.starts_with("http"))
                .collect();
            assert!(misses.is_empty(), "{lang:?} widget management strings without translation: {misses:?}");
        });
    }
    with_language(Lang::Es, || {
        let mut app = widget_settings_app(Widgets::all());
        settle(&mut app);
        reach_settings_row(&mut app, "Now Playing");
        let texts: Vec<String> = render_texts(&mut app, vec![]).into_iter().map(|(t, _)| t).collect();
        for key in [
            "Now Playing",
            "Shows what is playing with previous, play/pause and next. Needs Now playing in the notch.",
            "Remove",
            "Move left",
        ] {
            let want = tr(key).into_owned();
            assert!(texts.contains(&want), "Spanish Settings draws `{want}`: {texts:?}");
        }
    });
}

#[test]
fn manage_widgets_from_the_launcher_dots_leads_to_widgets_widget_management() {
    let mut app = compact_app();
    frame(&mut app);
    let hook = lw::hook(&app.ctx).unwrap();
    let dots = hook.dots.iter().find(|(w, _)| *w == Widget::Activity).unwrap().1;
    click_compact(&mut app, dots.center());
    let texts = compact_texts(&mut app, vec![]);
    let manage = text_rect(&texts, "Manage widgets…");
    click_compact(&mut app, manage.center());
    assert!(matches!(app.view(), View::Settings));
    assert_eq!(tab_of(&app), Some(1), "it opens Widgets, where the widget rows live");
    render(&mut app, vec![]);
    render(&mut app, vec![]);
    let rows = drawn_rows(&app);
    for want in ["Compact mode", "Recent command", "Activity", "Now Playing"] {
        assert!(rows.contains(&(1, want.to_string())), "Widgets draws `{want}`: {rows:?}");
    }
    let texts: Vec<String> = render_texts(&mut app, vec![]).into_iter().map(|(t, _)| t).collect();
    assert!(texts.contains(&"Compact mode".to_string()), "{texts:?}");
    assert!(texts.contains(&"Show the search bar and selected widgets until you type.".to_string()), "{texts:?}");
}

// ---- T8: useful-parity widgets, detail panels, weather, calendar and settings

use ferrocast_core::calendar::{AccessStatus, CalendarError, CalendarEvent};
use ferrocast_core::models::{Chat, Note};
use ferrocast_core::weather::{CurrentWeather, HourlyForecast, Weather, WeatherCondition, WeatherError};
use ferrocast_core::widgets::{TemperatureUnit, WeatherConfig, WeatherLocation};

fn widget_app(widgets: Widgets) -> App {
    let mut app = compact_app();
    app.settings.launcher_widgets = widgets;
    frame(&mut app);
    app
}

fn open_detail(app: &mut App, widget: Widget) {
    frame(app);
    let hook = lw::hook(&app.ctx).expect("compact hook");
    let rect = hook
        .tiles
        .iter()
        .find(|(w, _)| *w == widget)
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("no tile for {widget:?}: {:?}", hook.tiles));
    click_compact(app, rect.center());
    frame(app);
    assert_eq!(lw::hook(&app.ctx).unwrap().detail, Some(widget), "detail panel did not open for {widget:?}");
}

fn detail_row(app: &App, key: &str) -> Rect {
    let hook = lw::hook(&app.ctx).expect("compact hook");
    hook.detail_rows
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("no detail row `{key}`: {:?}", hook.detail_rows.iter().map(|(k, _)| k).collect::<Vec<_>>()))
}

fn has_detail_row(app: &App, key: &str) -> bool {
    let hook = lw::hook(&app.ctx).expect("compact hook");
    hook.detail_rows.iter().any(|(k, r)| k == key && r.width() > 0.0 && r.height() > 0.0)
}

fn click_detail(app: &mut App, key: &str) {
    let r = detail_row(app, key);
    click_compact(app, r.center());
    frame(app);
}

fn madrid() -> WeatherLocation {
    WeatherLocation { latitude: 40.4168, longitude: -3.7038, timezone: "Europe/Madrid".into() }
}

fn madrid_config(unit: TemperatureUnit) -> WeatherConfig {
    WeatherConfig { city: "Madrid".into(), location: Some(madrid()), unit }
}

fn weather_fixture(now: i64, unit: TemperatureUnit) -> Weather {
    let hourly = (0..24)
        .map(|h| HourlyForecast {
            time: now + h * 3600,
            temperature: 18.0 + h as f64,
            condition: if h % 2 == 0 { WeatherCondition::Clear } else { WeatherCondition::Rain },
        })
        .collect();
    Weather {
        location: madrid(),
        unit,
        current: CurrentWeather { time: now, temperature: 21.5, condition: WeatherCondition::PartlyCloudy },
        hourly,
    }
}

fn note_fixture(id: &str, text: &str, modified: i64, pinned_at: Option<i64>) -> Note {
    Note { id: id.into(), text: text.into(), created: 0, modified, pinned_at, deleted_at: None }
}

fn chat_fixture(id: &str, title: &str, updated: i64) -> Chat {
    Chat { id: id.into(), title: title.into(), turns: vec![("Question".into(), "Answer".into())], updated }
}

fn event_fixture(id: &str, title: &str, start: i64, end: i64, meeting: Option<&str>) -> CalendarEvent {
    CalendarEvent {
        id: id.into(),
        title: title.into(),
        start,
        end,
        all_day: false,
        location: None,
        meeting_url: meeting.map(str::to_string),
        calendar: None,
    }
}

fn local_ts(date: chrono::NaiveDate, h: u32, min: u32) -> i64 {
    use chrono::TimeZone;
    chrono::Local.from_local_datetime(&date.and_hms_opt(h, min, 0).unwrap()).single().expect("unambiguous local time").timestamp()
}

fn freeze_home_now(app: &mut App, now: i64) {
    app.ctx.data_mut(|d| d.insert_temp(Id::new("widget-now"), now));
}

#[test]
fn four_widgets_use_a_stable_2x2_grid_and_dynamic_shell_height() {
    assert_eq!(lw::row_count(&legacy_widths(0)), 0);
    assert_eq!(lw::row_count(&legacy_widths(1)), 1);
    assert_eq!(lw::row_count(&legacy_widths(3)), 1);
    assert_eq!(lw::row_count(&legacy_widths(4)), 2);
    assert_eq!(lw::shell_height(&legacy_widths(4)), lw::HEADER_H + lw::GAP + 2.0 * lw::TILE_H + lw::GAP + lw::BOTTOM_INSET);
    let shell = Rect::from_min_size(Pos2::ZERO, Vec2::new(ui::WIDTH, lw::shell_height(&legacy_widths(4))));
    let layout = lw::layout(shell, &Widget::ALL[..4], &HashMap::new());
    assert_eq!(layout.tiles.len(), 4);
    let want_w = (ui::WIDTH - 2.0 * lw::INSET - lw::GAP) / 2.0;
    for slot in &layout.tiles {
        assert!((slot.rect.width() - want_w).abs() < 0.01, "{:?}", slot.rect);
        assert!((slot.rect.height() - lw::TILE_H).abs() < 0.01);
    }
    let top = lw::HEADER_H + lw::GAP;
    assert!((layout.tiles[0].rect.min.y - top).abs() < 0.01);
    assert!((layout.tiles[1].rect.min.y - top).abs() < 0.01);
    assert!((layout.tiles[0].rect.min.x - lw::INSET).abs() < 0.01);
    assert!((layout.tiles[1].rect.max.x - (ui::WIDTH - lw::INSET)).abs() < 0.01);
    assert!((layout.tiles[1].rect.min.x - layout.tiles[0].rect.max.x - lw::GAP).abs() < 0.01);
    assert!((layout.tiles[2].rect.min.y - (top + lw::TILE_H + lw::GAP)).abs() < 0.01);
    assert!((layout.tiles[2].rect.min.x - lw::INSET).abs() < 0.01);
    assert!((layout.tiles[3].rect.max.x - (ui::WIDTH - lw::INSET)).abs() < 0.01);
    assert!((layout.tiles[2].rect.max.y - (shell.max.y - lw::BOTTOM_INSET)).abs() < 0.01);

    let mut app = widget_app(Widgets::new([Widget::Weather, Widget::Notes, Widget::RecentChats, Widget::NextEvent]));
    assert_eq!(app.window_height(), lw::shell_height(&legacy_widths(4)));
    let _ = compact_texts(&mut app, vec![]);
    let hook = lw::hook(&app.ctx).unwrap();
    assert_eq!(hook.tiles.len(), 4);
    assert_eq!(hook.shell.height(), lw::shell_height(&legacy_widths(4)));
    for (i, (w, r)) in hook.tiles.iter().enumerate() {
        assert_eq!(*w, [Widget::Weather, Widget::Notes, Widget::RecentChats, Widget::NextEvent][i]);
        assert!(r.max.x <= ui::WIDTH && r.max.y <= lw::shell_height(&legacy_widths(4)));
    }
    // Expanded mode and typing keep the normal height
    app.settings.compact_mode = false;
    assert_eq!(app.window_height(), ui::HEIGHT);
}

#[test]
fn notes_tile_and_panel_show_pinned_and_recent_by_edit_and_open_by_id() {
    let mut app = widget_app(Widgets::new([Widget::Notes]));
    app.notes = vec![
        note_fixture("p1", "Pinned note", 10, Some(5)),
        note_fixture("r1", "Recent note", 200, None),
        note_fixture("r2", "Older note", 100, None),
    ];
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Notes"), "{texts:?}");
    assert!(has_text(&texts, "Pinned note"), "tile summarises the first pinned/recent note: {texts:?}");

    open_detail(&mut app, Widget::Notes);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Pinned"), "{texts:?}");
    assert!(has_text(&texts, "Recent"), "{texts:?}");
    assert!(has_text(&texts, "Pinned note") && has_text(&texts, "Recent note") && has_text(&texts, "Older note"), "{texts:?}");
    assert!(!texts.iter().any(|(t, _)| t.to_lowercase().contains("recently opened")), "never label as recently opened");
    assert!(has_detail_row(&app, "note:r2"));
    click_detail(&mut app, "note:r2");
    assert_eq!(app.notes_ctl.current.as_deref(), Some("r2"), "clicking a note opens that existing note by id");
}

#[test]
fn recent_chats_tile_and_panel_list_and_open_existing_chat_by_id() {
    let mut app = widget_app(Widgets::new([Widget::RecentChats]));
    app.chats = vec![chat_fixture("c-old", "Older chat", 100), chat_fixture("c-new", "Newer chat", 300)];
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Recent chats"), "{texts:?}");
    assert!(has_text(&texts, "Newer chat"), "{texts:?}");
    open_detail(&mut app, Widget::RecentChats);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Newer chat") && has_text(&texts, "Older chat"), "{texts:?}");
    click_detail(&mut app, "chat:c-old");
    assert!(matches!(app.view(), View::Ai { history, .. } if history.len() == 1), "opening chat view: {:?}", app.view_title());
    assert_eq!(app.ai_chat.as_deref(), Some("c-old"), "existing chat id is restored");
}

#[test]
fn now_playing_detail_has_three_controls_progress_and_ignores_pill_visibility() {
    let mut app = playing_app(PlayState::Playing);
    app.settings.launcher_widgets = Widgets::new([Widget::NowPlaying]);
    frame(&mut app);
    fx_taken();
    open_detail(&mut app, Widget::NowPlaying);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Song") && has_text(&texts, "Band"), "{texts:?}");
    assert!(has_text(&texts, "0:10") && has_text(&texts, "3:20"), "elapsed and duration shown: {texts:?}");
    assert!(has_detail_row(&app, "play-prev") && has_detail_row(&app, "play-pause") && has_detail_row(&app, "play-next"));

    // Even with the notch pill hidden by fullscreen, the local snapshot stays actionable.
    let now = ferrocast_core::nowplaying::mono_secs();
    app.now_playing.set_fullscreen(now + 1.0, true);
    click_detail(&mut app, "play-prev");
    click_detail(&mut app, "play-pause");
    click_detail(&mut app, "play-next");
    let log = fx_taken();
    assert!(log.contains(&"np cmd Previous".to_string()), "{log:?}");
    assert!(log.contains(&"np cmd PlayPause".to_string()), "{log:?}");
    assert!(log.contains(&"np cmd Next".to_string()), "{log:?}");

    // Disabled media stays actionable from the tile and the detail.
    let mut disabled = widget_app(Widgets::new([Widget::NowPlaying]));
    disabled.settings.now_playing = false;
    frame(&mut disabled);
    let texts = compact_texts(&mut disabled, vec![]);
    assert!(has_text(&texts, "Widget settings"), "{texts:?}");
    let tile = lw::hook(&disabled.ctx).unwrap().tiles[0].1;
    click_compact(&mut disabled, tile.center());
    assert!(matches!(disabled.view(), View::WidgetConfig { reference } if *reference == WidgetRef::Native(Widget::NowPlaying)));
}

#[test]
fn weather_states_are_actionable_and_detail_shows_current_and_24_hourly_rows() {
    // Unconfigured tile opens Settings.
    let mut app = widget_app(Widgets::new([Widget::Weather]));
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Set a city in this widget's settings"), "{texts:?}");
    let tile = lw::hook(&app.ctx).unwrap().tiles[0].1;
    click_compact(&mut app, tile.center());
    assert!(matches!(app.view(), View::WidgetConfig { reference } if *reference == WidgetRef::Native(Widget::Weather)));

    // Unresolved saved city asks to save it, and clicking opens Settings.
    let mut app = widget_app(Widgets::new([Widget::Weather]));
    app.settings.weather = WeatherConfig { city: "Nowhere".into(), location: None, unit: TemperatureUnit::Celsius };
    frame(&mut app);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Save the city in this widget's settings"), "{texts:?}");

    // Loading and error states are actionable.
    let mut app = widget_app(Widgets::new([Widget::Weather]));
    app.settings.weather = madrid_config(TemperatureUnit::Celsius);
    app.widget_runtime.weather.loading = true;
    frame(&mut app);
    assert!(has_text(&compact_texts(&mut app, vec![]), "Loading…"));
    app.widget_runtime.weather.loading = false;
    app.widget_runtime.weather.error = Some(WeatherError::Offline);
    frame(&mut app);
    assert!(has_text(&compact_texts(&mut app, vec![]), "Weather service unreachable"));
    fx_taken();
    open_detail(&mut app, Widget::Weather);
    assert!(has_text(&compact_texts(&mut app, vec![]), "Weather service unreachable"));
    click_detail(&mut app, "weather-retry");
    assert!(fx_taken().iter().any(|l| l.starts_with("weather fetch ")), "retry starts an async fetch off the UI thread");

    // Loaded tile shows temperature, city and condition; detail shows current + 24 hours.
    let now = 1_700_000_000;
    let mut app = widget_app(Widgets::new([Widget::Weather]));
    app.settings.weather = madrid_config(TemperatureUnit::Celsius);
    app.widget_runtime.weather.weather = Some(weather_fixture(now, TemperatureUnit::Celsius));
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Weather · Madrid"), "{texts:?}");
    assert!(has_text(&texts, "22°"), "{texts:?}");
    assert!(has_text(&texts, "Partly cloudy"), "{texts:?}");
    assert!(has_text(&texts, "High 41°") && has_text(&texts, "Low 18°"), "derived high/low: {texts:?}");
    open_detail(&mut app, Widget::Weather);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Next 24 hours"), "{texts:?}");
    assert!(has_text(&texts, "22°C"), "hero temperature with unit: {texts:?}");
    assert!(has_text(&texts, "Partly cloudy"), "hero condition: {texts:?}");
    let hook = lw::hook(&app.ctx).unwrap();
    assert_eq!(hook.detail_hourly.len(), 24, "all 24 hourly cards are drawn");
    assert!(has_text(&texts, "18°") && has_text(&texts, "41°"), "hourly temperatures: {texts:?}");
}

#[test]
fn weather_settings_validate_resolve_persist_and_refetch_without_live_network() {
    let mut app = settings_app(1, egui::ThemePreference::Dark);
    settle(&mut app);
    fx_taken();

    // Invalid city validation, no request.
    app.weather_save_city(&"a".repeat(101));
    assert_eq!(app.widget_runtime.weather.resolve_error, Some(WeatherError::InvalidCity));
    assert!(fx_taken().is_empty());

    // Valid city starts async geocoding only.
    app.weather_save_city("Madrid");
    assert_eq!(fx_taken(), vec!["weather resolve 1 Madrid".to_string()]);
    assert_eq!(app.settings.weather.location, None);
    app.bus.send(Msg::WeatherResolved { request: 1, city: "Madrid".into(), result: Ok(madrid()) });
    app.drain();
    assert_eq!(app.settings.weather.city, "Madrid");
    assert_eq!(app.settings.weather.location, Some(madrid()), "resolved location persisted");
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.weather.location, Some(madrid()), "resolved location persisted to disk");
    let log = fx_taken();
    assert!(log.iter().any(|l| l.starts_with("weather fetch ")), "successful resolve fetches the forecast: {log:?}");
    app.bus.send(Msg::WeatherLoaded { request: 1, result: Ok(weather_fixture(1_700_000_000, TemperatureUnit::Celsius)) });
    app.drain();

    // The inline Weather form is gone from Settings → Widgets; its handlers stay available.
    settle(&mut app);
    let rows = drawn_rows(&app);
    assert!(
        !rows.iter().any(|(t, n)| *t == 1 && (n == "Weather city" || n == "Weather unit")),
        "Widgets no longer draws the inline Weather form: {rows:?}"
    );
    let mut s = app.settings.clone();
    s.weather.unit = TemperatureUnit::Fahrenheit;
    app.commit_settings(s);
    app.flush_saves_now();
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.weather.unit, TemperatureUnit::Fahrenheit, "temperature unit persisted");

    // Geocoding failure is a validation state and never panics.
    app.weather_save_city("Nowhere");
    let req = app.widget_runtime.weather.resolve_request;
    app.bus.send(Msg::WeatherResolved { request: req, city: "Nowhere".into(), result: Err(WeatherError::NoMatches) });
    app.drain();
    assert_eq!(app.widget_runtime.weather.resolve_error, Some(WeatherError::NoMatches));

    // Empty city clears the persisted configuration.
    app.weather_save_city("   ");
    assert_eq!(app.settings.weather.city, "");
    assert_eq!(app.settings.weather.location, None);
}

#[test]
fn calendar_status_is_prompt_free_on_startup_and_permission_states_are_localized_and_actionable() {
    use ferrocast_core::i18n::{with_language, Lang};
    // Startup queries status only; notDetermined never requests events (so never prompts).
    let mut app = widget_app(Widgets::new([Widget::MySchedule]));
    fx_taken();
    app.widget_tick(Instant::now());
    assert_eq!(fx_taken(), vec!["calendar status 1".to_string()], "startup only queries status");

    app.bus.send(Msg::CalendarStatus { request: 1, result: Ok(AccessStatus::NotDetermined) });
    app.drain();
    assert!(fx_taken().is_empty(), "notDetermined must not request events on its own");
    assert_eq!(app.widget_runtime.calendar.status, Some(AccessStatus::NotDetermined));

    // Explicit connect is the only path that requests events while notDetermined.
    app.widget_runtime.calendar.started = true;
    open_detail(&mut app, Widget::MySchedule);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Allow Ferrocast to read your calendars to show upcoming events"), "{texts:?}");
    click_detail(&mut app, "calendar-connect");
    assert_eq!(fx_taken(), vec!["calendar events 1".to_string()], "explicit connect prompts via the helper");

    // Authorized status fetches events automatically in the background.
    let mut app = widget_app(Widgets::new([Widget::MySchedule]));
    fx_taken();
    app.widget_tick(Instant::now());
    fx_taken();
    app.bus.send(Msg::CalendarStatus { request: 1, result: Ok(AccessStatus::Authorized) });
    app.drain();
    assert_eq!(fx_taken(), vec!["calendar events 1".to_string()]);

    // Denied, restricted, unavailable and error states render with actionable controls.
    for (status, expected) in [
        (AccessStatus::Denied, "Calendar access is denied"),
        (AccessStatus::Restricted, "Calendar access is restricted on this Mac"),
        (AccessStatus::Unavailable, "Calendar is not available on this Mac"),
    ] {
        let mut app = widget_app(Widgets::new([Widget::MySchedule]));
        app.widget_runtime.calendar.started = true;
        app.widget_runtime.calendar.status = Some(status);
        app.widget_runtime.calendar.events_loaded = true;
        open_detail(&mut app, Widget::MySchedule);
        assert!(has_text(&compact_texts(&mut app, vec![]), expected), "{status:?}");
        if status == AccessStatus::Denied {
            notion_io::take_opened();
            click_detail(&mut app, "calendar-settings");
            assert_eq!(
                notion_io::take_opened(),
                vec!["x-apple.systempreferences:com.apple.preference.security?Privacy_Calendars".to_string()]
            );
        }
    }
    let mut app = widget_app(Widgets::new([Widget::MySchedule]));
    app.widget_runtime.calendar.started = true;
    app.widget_runtime.calendar.error = Some(CalendarError::Other("boom".into()));
    open_detail(&mut app, Widget::MySchedule);
    assert!(has_text(&compact_texts(&mut app, vec![]), "Could not read calendars"));
    fx_taken();
    click_detail(&mut app, "calendar-retry");
    assert!(fx_taken().starts_with(&["calendar status 1".to_string()]), "retry queries status off the UI thread");

    with_language(Lang::Es, || {
        let mut app = widget_app(Widgets::new([Widget::MySchedule]));
        app.widget_runtime.calendar.started = true;
        app.widget_runtime.calendar.status = Some(AccessStatus::Denied);
        open_detail(&mut app, Widget::MySchedule);
        let texts: Vec<String> = compact_texts(&mut app, vec![]).into_iter().map(|(t, _)| t).collect();
        assert!(texts.contains(&tr("Calendar access is denied").into_owned()), "{texts:?}");
        assert!(texts.contains(&tr("Open System Settings").into_owned()), "{texts:?}");
    });
}

#[test]
fn schedule_groups_by_local_day_and_next_event_opens_only_safe_meeting_urls() {
    use chrono::Local;
    use ferrocast_core::i18n::tr;
    let today = Local::now().date_naive();
    let tomorrow = today.succ_opt().unwrap();
    let now = local_ts(today, 12, 0);
    let e_today = event_fixture("today", "Design review", local_ts(today, 15, 0), local_ts(today, 16, 0), Some("https://meet.example/ok"));
    let e_tomorrow = event_fixture("tom", "Planning", local_ts(tomorrow, 10, 0), local_ts(tomorrow, 11, 0), None);
    let ongoing = event_fixture("now", "Standup", now - 120, now + 600, Some("javascript:alert(1)"));

    let mut app = widget_app(Widgets::new([Widget::MySchedule, Widget::NextEvent]));
    freeze_home_now(&mut app, now);
    app.widget_runtime.calendar.started = true;
    app.widget_runtime.calendar.status = Some(AccessStatus::Authorized);
    app.widget_runtime.calendar.events_loaded = true;
    app.widget_runtime.calendar.events = vec![e_today.clone(), e_tomorrow.clone()];
    frame(&mut app);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "2 upcoming events"), "{texts:?}");

    open_detail(&mut app, Widget::MySchedule);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Today") && has_text(&texts, "Tomorrow"), "grouped by local day: {texts:?}");
    assert!(has_text(&texts, "Design review") && has_text(&texts, "Planning"), "{texts:?}");
    assert!(has_detail_row(&app, "meeting:today"), "safe meeting link has a Join button");
    assert!(!lw::hook(&app.ctx).unwrap().detail_rows.iter().any(|(k, _)| k == "meeting:tom"), "no meeting button when absent");
    notion_io::take_opened();
    click_detail(&mut app, "meeting:today");
    assert_eq!(notion_io::take_opened(), vec!["https://meet.example/ok".to_string()]);

    // Next Event prefers an ongoing event, shows its local time, and hides unsafe meeting links.
    let mut app = widget_app(Widgets::new([Widget::NextEvent]));
    freeze_home_now(&mut app, now);
    app.widget_runtime.calendar.started = true;
    app.widget_runtime.calendar.status = Some(AccessStatus::Authorized);
    app.widget_runtime.calendar.events_loaded = true;
    app.widget_runtime.calendar.events = vec![e_today.clone(), ongoing.clone()];
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Next Event"), "{texts:?}");
    assert!(has_text(&texts, "Standup"), "ongoing event title: {texts:?}");
    assert!(texts.iter().any(|(t, _)| t.contains("Now")), "ongoing event with local time: {texts:?}");
    open_detail(&mut app, Widget::NextEvent);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Standup"), "{texts:?}");
    assert!(texts.iter().any(|(t, _)| t.contains(&tr("Now").into_owned())), "{texts:?}");
    assert!(!lw::hook(&app.ctx).unwrap().detail_rows.iter().any(|(k, _)| k.starts_with("meeting:")), "unsafe scheme gets no link");
    let _ = e_tomorrow.id.as_str();
}

#[test]
fn settings_manages_all_nine_widgets_enforces_four_and_explains_the_cap() {
    let mut app = widget_settings_app(Widgets::all());
    settle(&mut app);
    let rows = drawn_rows(&app);
    for want in ["Recent command", "Activity", "Now Playing", "Notes", "Recent chats", "Weather", "My Schedule", "Next Event", "Markets"] {
        assert!(rows.contains(&(1, want.to_string())), "Widgets lists `{want}`: {rows:?}");
    }
    // Add the fourth.
    click_row_button(&mut app, "Notes", "Add");
    assert_eq!(app.settings.launcher_widgets.len(), 4);
    assert!(app.settings.launcher_widgets.contains(Widget::Notes));
    // The fifth cannot be added: the Add control is disabled and explains the cap.
    let row = reach_settings_row(&mut app, "Weather");
    let texts = render_texts(&mut app, vec![]);
    let add =
        texts.iter().find(|(t, r)| t == "Add" && row.expand(2.0).contains_rect(*r)).map(|(_, r)| *r).expect("Add button drawn disabled");
    click_at(&mut app, add.center());
    assert_eq!(app.settings.launcher_widgets.len(), 4, "a fifth widget is rejected");
    assert!(!app.settings.launcher_widgets.contains(Widget::Weather));
    let mut explained = false;
    for _ in 0..24 {
        let texts: Vec<String> = render_texts(&mut app, vec![]).into_iter().map(|(t, _)| t).collect();
        if texts.iter().any(|t| t.contains("Up to four widgets are shown at once.")) {
            explained = true;
            break;
        }
        render(
            &mut app,
            vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, -150.0),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
            }],
        );
        render(&mut app, vec![]);
    }
    assert!(explained, "the cap is explained in the widget management section");
    // Removing one makes room again.
    scroll_panel(&mut app, 1200.0);
    click_row_button(&mut app, "Notes", "Remove");
    click_row_button(&mut app, "Weather", "Add");
    assert_eq!(app.settings.launcher_widgets.len(), 4);
    assert!(app.settings.launcher_widgets.contains(Widget::Weather));
}

#[test]
fn widgets_reset_restores_weather_configuration_too() {
    let weather = madrid_config(TemperatureUnit::Fahrenheit);
    let mut app = fixture();
    app.settings = Settings { compact_mode: true, launcher_widgets: Widgets::empty(), weather: weather.clone(), ..Settings::default() };
    assert!(!app.reset_settings_tab(0), "General no longer resets weather");
    assert_eq!(app.settings.weather, weather);
    assert!(app.reset_settings_tab(1));
    assert_eq!(app.settings.launcher_widgets, Widgets::all());
    assert!(!app.settings.compact_mode);
    assert_eq!(app.settings.weather, WeatherConfig::default());
}

#[test]
fn four_widget_home_preserves_branding_badge_and_nested_settings() {
    use ferrocast_core::update::Channel;
    let mut app = widget_app(Widgets::new([Widget::RecentCommand, Widget::Activity, Widget::NowPlaying, Widget::Weather]));
    set_update_env(&app, Channel::Direct, true);
    app.update_available = Some(fake_release("99.0.0"));
    app.ctx.data_mut(|d| d.remove::<Vec<(String, Id, Rect, bool)>>(Id::new("ctl-hits")));
    frame(&mut app);
    let hook = lw::hook(&app.ctx).unwrap();
    assert_eq!(hook.tiles.len(), 4);
    assert!(app.app_icon.is_some());
    let badge = badge_rect(&app).expect("update badge still drawn");
    assert!(hook.quick_ai.max.x < badge.min.x && badge.max.y <= lw::HEADER_H);
    app.push(View::Settings);
    assert!(!app.compact_home());
    assert_eq!(app.window_height(), ui::HEIGHT);
    app.pop();
    assert!(app.compact_home());
    assert_eq!(app.window_height(), lw::shell_height(&legacy_widths(4)));
}

#[test]
fn all_new_widgets_and_panels_are_translated_in_every_language() {
    use ferrocast_core::i18n::{take_misses, with_language, Lang};
    for lang in Lang::ALL.into_iter().filter(|l| *l != Lang::En) {
        with_language(lang, || {
            let mut app = widget_app(Widgets::new([Widget::Notes, Widget::RecentChats, Widget::Weather, Widget::MySchedule]));
            app.notes = vec![note_fixture("n", "Note", 10, Some(1))];
            app.chats = vec![chat_fixture("c", "Chat", 10)];
            app.settings.weather = madrid_config(TemperatureUnit::Celsius);
            app.widget_runtime.weather.weather = Some(weather_fixture(1_700_000_000, TemperatureUnit::Celsius));
            app.widget_runtime.calendar.started = true;
            app.widget_runtime.calendar.status = Some(AccessStatus::NotDetermined);
            let _ = take_misses();
            let _ = render_compact(&mut app, vec![]);
            for widget in [Widget::Notes, Widget::RecentChats, Widget::Weather, Widget::MySchedule] {
                app.widget_runtime.detail = Some(widget);
                let _ = render_compact(&mut app, vec![]);
            }
            app.widget_runtime.detail = None;
            app.widget_runtime.calendar.status = Some(AccessStatus::Authorized);
            app.widget_runtime.calendar.events_loaded = true;
            app.widget_runtime.calendar.events =
                vec![event_fixture("e", "Event", 1_700_000_000, 1_700_003_600, Some("https://meet.example/x"))];
            app.widget_runtime.detail = Some(Widget::NextEvent);
            let _ = render_compact(&mut app, vec![]);
            app.widget_runtime.markets.snapshot = Some(markets_snapshot(1_700_000_000));
            app.widget_runtime.detail = Some(Widget::Markets);
            let _ = render_compact(&mut app, vec![]);
            let misses: Vec<String> = take_misses()
                .into_iter()
                .filter(|m| !matches!(m.as_str(), "Ferrocast" | "Notion" | "Obsidian") && !m.starts_with("http"))
                .collect();
            assert!(misses.is_empty(), "{lang:?} widget/detail strings without translation: {misses:?}");
        });
    }
}

// ---- Follow-up regressions: timezone labels and stale weather responses

#[test]
fn weather_hourly_labels_use_the_city_timezone_instead_of_system_local() {
    let now = 1_700_000_000; // 2023-11-14 22:13:20 UTC
    for (timezone, expected) in [("Pacific/Kiritimati", "12:13"), ("Pacific/Pago_Pago", "11:13")] {
        let mut app = widget_app(Widgets::new([Widget::Weather]));
        let loc = WeatherLocation { latitude: 0.0, longitude: 0.0, timezone: timezone.into() };
        app.settings.weather = WeatherConfig { city: timezone.into(), location: Some(loc.clone()), unit: TemperatureUnit::Celsius };
        let mut weather = weather_fixture(now, TemperatureUnit::Celsius);
        weather.location = loc;
        app.widget_runtime.weather.weather = Some(weather);
        open_detail(&mut app, Widget::Weather);
        let texts = compact_texts(&mut app, vec![]);
        assert!(has_text(&texts, expected), "{timezone}: expected city-timezone hour `{expected}` in {texts:?}");
        assert!(has_text(&texts, "18°") && has_text(&texts, "Clear sky"), "{timezone}: first card data in {texts:?}");
        let hook = lw::hook(&app.ctx).unwrap();
        assert_eq!(hook.detail_hourly.len(), 24, "{timezone}: 24 hourly cards");
        let first = hook.detail_hourly[0];
        assert!(first.contains_rect(text_rect(&texts, expected)), "{timezone}: first card time label");
        assert!(first.contains_rect(text_rect(&texts, "18°")), "{timezone}: first card temperature");
    }
}

#[test]
fn stale_weather_fetch_is_ignored_after_a_new_city_resolves_and_fresh_weather_is_used() {
    let mut app = widget_app(Widgets::new([Widget::Weather]));
    app.settings.weather = madrid_config(TemperatureUnit::Celsius);
    app.widget_tick(Instant::now());
    let old_request = app.widget_runtime.weather.request;
    assert!(app.widget_runtime.weather.loading);
    fx_taken();

    let barcelona = WeatherLocation { latitude: 41.3874, longitude: 2.1686, timezone: "Europe/Madrid".into() };
    app.weather_save_city("Barcelona");
    let resolve_request = app.widget_runtime.weather.resolve_request;
    app.bus.send(Msg::WeatherResolved { request: resolve_request, city: "Barcelona".into(), result: Ok(barcelona.clone()) });
    app.drain();
    assert_eq!(app.settings.weather.city, "Barcelona");
    assert_eq!(app.settings.weather.location, Some(barcelona.clone()));
    let new_request = app.widget_runtime.weather.request;
    assert_ne!(new_request, old_request, "resolved config invalidates the old in-flight fetch");
    assert!(app.widget_runtime.weather.loading, "the fresh fetch starts immediately");
    let log = fx_taken();
    assert!(log.iter().any(|l| l == &format!("weather fetch {new_request} Barcelona")), "{log:?}");

    let old_weather = weather_fixture(1_700_000_000, TemperatureUnit::Celsius);
    app.bus.send(Msg::WeatherLoaded { request: old_request, result: Ok(old_weather) });
    app.drain();
    assert!(app.widget_runtime.weather.weather.is_none(), "late response for the old config is ignored");
    assert!(app.widget_runtime.weather.loading);
    let texts = compact_texts(&mut app, vec![]);
    assert!(!texts.iter().any(|(t, _)| t.contains("22°") || t.contains("Weather · Madrid")), "no stale weather rendered: {texts:?}");
    assert!(has_text(&texts, "Loading…"), "{texts:?}");

    let mut fresh = weather_fixture(1_700_000_000, TemperatureUnit::Celsius);
    fresh.location = barcelona;
    fresh.current.temperature = 30.0;
    app.bus.send(Msg::WeatherLoaded { request: new_request, result: Ok(fresh) });
    app.drain();
    assert!(app.widget_runtime.weather.weather.is_some());
    assert!(!app.widget_runtime.weather.loading);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Weather · Barcelona"), "{texts:?}");
    assert!(has_text(&texts, "30°") && has_text(&texts, "Partly cloudy"), "{texts:?}");
}

#[test]
fn stale_weather_fetch_is_ignored_after_clearing_the_city() {
    let mut app = widget_app(Widgets::new([Widget::Weather]));
    app.settings.weather = madrid_config(TemperatureUnit::Celsius);
    app.widget_tick(Instant::now());
    let old_request = app.widget_runtime.weather.request;
    assert!(app.widget_runtime.weather.loading);
    fx_taken();

    app.weather_save_city("   ");
    assert_eq!(app.settings.weather.city, "");
    assert_eq!(app.settings.weather.location, None);
    assert_ne!(app.widget_runtime.weather.request, old_request, "clearing invalidates the in-flight fetch");
    assert!(!app.widget_runtime.weather.loading);
    assert!(fx_taken().is_empty(), "no fetch starts for an empty city");

    app.bus.send(Msg::WeatherLoaded { request: old_request, result: Ok(weather_fixture(1_700_000_000, TemperatureUnit::Celsius)) });
    app.drain();
    assert!(app.widget_runtime.weather.weather.is_none(), "late response is ignored after clearing");
    assert!(!app.widget_runtime.weather.loading);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Set a city in this widget's settings"), "{texts:?}");
    assert!(!texts.iter().any(|(t, _)| t.contains("22°") || t.contains("Weather · Madrid")), "no stale weather rendered: {texts:?}");
}

#[test]
fn stale_weather_fetch_is_ignored_after_a_config_change_and_fresh_fetch_starts() {
    let mut app = widget_app(Widgets::new([Widget::Weather]));
    app.settings.weather = madrid_config(TemperatureUnit::Celsius);
    app.widget_tick(Instant::now());
    let old_request = app.widget_runtime.weather.request;
    assert!(app.widget_runtime.weather.loading);
    fx_taken();

    app.settings.weather.unit = TemperatureUnit::Fahrenheit;
    app.widget_tick(Instant::now());
    let new_request = app.widget_runtime.weather.request;
    assert_ne!(new_request, old_request, "config change invalidates the old in-flight fetch");
    assert!(app.widget_runtime.weather.loading, "fresh fetch starts immediately for the new unit");
    let log = fx_taken();
    assert!(log.iter().any(|l| l == &format!("weather fetch {new_request} Madrid")), "{log:?}");

    app.bus.send(Msg::WeatherLoaded { request: old_request, result: Ok(weather_fixture(1_700_000_000, TemperatureUnit::Celsius)) });
    app.drain();
    assert!(app.widget_runtime.weather.weather.is_none(), "late Celsius response is ignored after switching to Fahrenheit");
    assert!(app.widget_runtime.weather.loading);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Loading…"), "{texts:?}");
    assert!(!texts.iter().any(|(t, _)| t.contains("22°")), "no stale Celsius weather rendered: {texts:?}");

    app.bus.send(Msg::WeatherLoaded { request: new_request, result: Ok(weather_fixture(1_700_000_000, TemperatureUnit::Fahrenheit)) });
    app.drain();
    assert_eq!(app.widget_runtime.weather.weather.as_ref().map(|w| w.unit), Some(TemperatureUnit::Fahrenheit));
    assert!(!app.widget_runtime.weather.loading);
}

#[test]
fn stale_weather_fetch_is_ignored_when_config_seen_detects_a_reset_config() {
    let mut app = widget_app(Widgets::new([Widget::Weather]));
    app.settings.weather = madrid_config(TemperatureUnit::Celsius);
    app.widget_tick(Instant::now());
    let old_request = app.widget_runtime.weather.request;
    assert!(app.widget_runtime.weather.loading);

    // A config change applied outside weather_save_city (for example a reset) is detected by the tick.
    app.settings.weather = WeatherConfig::default();
    app.widget_tick(Instant::now());
    assert_ne!(app.widget_runtime.weather.request, old_request, "config_seen change invalidates the old fetch");
    assert!(!app.widget_runtime.weather.loading);
    app.bus.send(Msg::WeatherLoaded { request: old_request, result: Ok(weather_fixture(1_700_000_000, TemperatureUnit::Celsius)) });
    app.drain();
    assert!(app.widget_runtime.weather.weather.is_none(), "late response is ignored after the config reset");
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Set a city in this widget's settings"), "{texts:?}");
    assert!(!texts.iter().any(|(t, _)| t.contains("22°")), "no stale weather rendered: {texts:?}");
}

// ---- Follow-up regressions: first-time calendar connect and denied retry

fn calendar_events(status: AccessStatus, events: Vec<CalendarEvent>) -> ferrocast_core::calendar::CalendarEvents {
    ferrocast_core::calendar::CalendarEvents { status, events }
}

#[test]
fn first_time_connect_refetches_once_after_empty_authorized_prompt_response() {
    let mut app = widget_app(Widgets::new([Widget::MySchedule]));
    freeze_home_now(&mut app, 1_700_000_000);
    app.widget_runtime.calendar.started = true;
    app.widget_runtime.calendar.status = Some(AccessStatus::NotDetermined);
    app.widget_runtime.calendar.status_loading = false;
    open_detail(&mut app, Widget::MySchedule);
    fx_taken();

    click_detail(&mut app, "calendar-connect");
    assert_eq!(fx_taken(), vec!["calendar events 1".to_string()], "explicit connect sends the prompt-capable events request");
    // EventKit's prompt response reports Authorized but no events yet.
    app.bus.send(Msg::CalendarEvents { request: 1, result: Ok(calendar_events(AccessStatus::Authorized, vec![])) });
    app.drain();
    assert_eq!(fx_taken(), vec!["calendar events 2".to_string()], "transition refreshes immediately without waiting for TTL");
    assert!(app.widget_runtime.calendar.events_loading, "fresh authorized fetch is in flight");

    let event = event_fixture("e1", "Standup", 1_700_000_100, 1_700_003_600, None);
    app.bus.send(Msg::CalendarEvents { request: 2, result: Ok(calendar_events(AccessStatus::Authorized, vec![event])) });
    app.drain();
    assert!(!app.widget_runtime.calendar.events_loading);
    assert_eq!(app.widget_runtime.calendar.events.len(), 1);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Standup"), "fresh authorized events populate the schedule: {texts:?}");
    assert!(!has_text(&texts, "No upcoming events"), "{texts:?}");
}

#[test]
fn genuinely_empty_authorized_calendar_does_not_retry_forever() {
    let mut app = widget_app(Widgets::new([Widget::MySchedule]));
    app.widget_runtime.calendar.started = true;
    app.widget_runtime.calendar.status = Some(AccessStatus::NotDetermined);
    app.widget_runtime.calendar.status_loading = false;
    open_detail(&mut app, Widget::MySchedule);
    fx_taken();

    click_detail(&mut app, "calendar-connect");
    assert_eq!(fx_taken(), vec!["calendar events 1".to_string()]);
    app.bus.send(Msg::CalendarEvents { request: 1, result: Ok(calendar_events(AccessStatus::Authorized, vec![])) });
    app.drain();
    assert_eq!(fx_taken(), vec!["calendar events 2".to_string()], "one immediate refresh after the prompt transition");
    app.bus.send(Msg::CalendarEvents { request: 2, result: Ok(calendar_events(AccessStatus::Authorized, vec![])) });
    app.drain();
    assert!(fx_taken().is_empty(), "an empty authorized calendar must not trigger another immediate fetch");
    assert!(!app.widget_runtime.calendar.events_loading);
    assert!(has_text(&compact_texts(&mut app, vec![]), "No upcoming events"));
    // The periodic TTL path is not due yet, so a tick does not loop either.
    app.widget_tick(Instant::now());
    assert!(fx_taken().is_empty(), "no immediate tick retry for a genuinely empty calendar");
}

#[test]
fn denied_gate_offers_retry_that_requeries_status_and_populates_after_grant() {
    let mut app = widget_app(Widgets::new([Widget::MySchedule]));
    freeze_home_now(&mut app, 1_700_000_000);
    app.widget_runtime.calendar.started = true;
    app.widget_runtime.calendar.status = Some(AccessStatus::Denied);
    app.widget_runtime.calendar.status_loading = false;
    open_detail(&mut app, Widget::MySchedule);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Calendar access is denied"), "{texts:?}");
    assert!(has_detail_row(&app, "calendar-retry"), "Denied gate exposes Retry / Check again");
    fx_taken();

    click_detail(&mut app, "calendar-retry");
    assert_eq!(fx_taken(), vec!["calendar status 1".to_string()], "retry re-queries prompt-free status");
    app.bus.send(Msg::CalendarStatus { request: 1, result: Ok(AccessStatus::Authorized) });
    app.drain();
    assert_eq!(fx_taken(), vec!["calendar events 1".to_string()], "authorized status fetches events");
    let event = event_fixture("e2", "Planning", 1_700_000_100, 1_700_003_600, None);
    app.bus.send(Msg::CalendarEvents { request: 1, result: Ok(calendar_events(AccessStatus::Authorized, vec![event])) });
    app.drain();
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Planning"), "calendar populates after access is granted: {texts:?}");
}

// ---- T2: Obsidian Glass native redesign, rich tiles and detail sheets

#[test]
fn header_is_one_search_row_with_logo_inside_usage_and_quick_ai() {
    let mut app = compact_app();
    app.settings.launcher_widgets = Widgets::new([Widget::RecentCommand, Widget::Activity]);
    frame(&mut app);
    let texts = compact_texts(&mut app, vec![]);
    let hook = lw::hook(&app.ctx).unwrap();
    let header = lw::header_layout(hook.shell);
    assert_eq!(hook.logo, header.mark);
    assert_eq!(hook.search, header.search);
    assert_eq!(hook.header.height(), lw::HEADER_H);
    assert!((header.search.min.y - (hook.shell.min.y + lw::TOP_PAD)).abs() < 0.01);
    assert_eq!(header.search.height(), lw::SEARCH_H);
    assert!(hook.search.contains_rect(hook.logo), "logo sits inside the search bar: {:?} in {:?}", hook.logo, hook.search);
    assert!(
        hook.logo.min.x > hook.search.min.x && hook.logo.min.x - hook.search.min.x < 20.0,
        "logo sits on the left inside the search bar: {:?}",
        hook.logo
    );
    assert!((hook.logo.center().y - hook.search.center().y).abs() < 0.01, "logo vertically centred in the bar");
    assert!(!has_text(&texts, "Ferrocast"), "the compact header drops the wordmark text: {texts:?}");
    assert!(has_text(&texts, "2 of 4"), "usage pill: {texts:?}");
    assert!(!has_text(&texts, "Edit widgets") && !has_text(&texts, "Done"), "the header has no edit action: {texts:?}");
    let d = compact_details(&mut app, vec![]);
    let usage = detail_text_rect(&d, "2 of 4");
    assert!(hook.usage.contains_rect(usage), "usage pill rect contains its text: {usage:?} in {:?}", hook.usage);
    assert!(hook.search.contains_rect(hook.usage), "usage pill sits inside the search bar: {:?}", hook.usage);
    assert!(hook.search.contains_rect(hook.quick_ai), "Quick AI sits inside the search bar: {:?}", hook.quick_ai);
    assert!(hook.logo.max.x < hook.usage.min.x && hook.usage.max.x < hook.quick_ai.min.x, "logo, usage and Quick AI stay clear");
    assert!(has_text(&texts, "Quick AI") && has_text(&texts, "⌘↵"), "{texts:?}");
    assert!(hook.quick_ai.max.x <= hook.search.max.x - 6.0);
    assert!(hook.hint.is_none(), "the normal compact home has no footer hint row");
    assert!(!has_text(&texts, "Use … for options · Edit widgets in Settings"), "old footer hint removed: {texts:?}");
    assert!(!texts.iter().any(|(t, _)| t.contains("Prototipo")), "no prototype copy in production: {texts:?}");
    let labels = accessibility_labels(&mut app);
    assert!(!labels.iter().any(|l| l == "Edit widgets" || l == "Done"), "no header edit control accessibility nodes: {labels:?}");
    use ferrocast_core::i18n::{with_language, Lang};
    with_language(Lang::Es, || {
        let mut es = compact_app();
        es.settings.launcher_widgets = Widgets::new([Widget::RecentCommand, Widget::Activity]);
        let texts = compact_texts(&mut es, vec![]);
        assert!(has_text(&texts, "2 de 4"), "Spanish usage pill: {texts:?}");
        assert!(!has_text(&texts, "Ferrocast"), "no Spanish wordmark either: {texts:?}");
        assert!(!has_text(&texts, "Editar widgets") && !has_text(&texts, "Hecho"), "no header edit action: {texts:?}");
    });
}

#[test]
fn compact_home_drops_the_normal_footer_hint_and_keeps_the_edit_hint() {
    let mut app = compact_app();
    assert_eq!(app.settings.launcher_widgets.len(), 3);
    let texts = compact_texts(&mut app, vec![]);
    let hook = lw::hook(&app.ctx).unwrap();
    assert!(hook.hint.is_none(), "normal compact home has no hint rect");
    assert!(!has_text(&texts, "Use … for options · Edit widgets in Settings"), "{texts:?}");
    let normal_h = lw::HEADER_H + lw::GAP + lw::TILE_H + lw::BOTTOM_INSET;
    assert_eq!(app.window_height(), normal_h, "normal home omits the hint row and space");
    assert_eq!(hook.shell.height(), normal_h);

    app.widget_runtime.edit = true;
    frame(&mut app);
    let texts = compact_texts(&mut app, vec![]);
    let edit_hint = "Edit mode · drag a tile or use its move buttons to reorder · Esc exits";
    assert!(has_text(&texts, edit_hint), "edit mode keeps its hint: {texts:?}");
    let hook = lw::hook(&app.ctx).unwrap();
    let hint = hook.hint.expect("edit hint rect");
    let edit_h = normal_h + lw::HINT_GAP + lw::HINT_H;
    assert_eq!(app.window_height(), edit_h, "edit mode reserves the hint row");
    assert_eq!(hook.shell.height(), edit_h);
    assert!((hint.min.y - (hook.tiles[0].1.max.y + lw::HINT_GAP)).abs() < 0.01);

    app.widget_runtime.edit = false;
    frame(&mut app);
    let texts = compact_texts(&mut app, vec![]);
    assert!(!has_text(&texts, edit_hint) && !has_text(&texts, "Use … for options · Edit widgets in Settings"));
    assert_eq!(app.window_height(), normal_h);
}

#[test]
fn settings_has_a_widgets_tab_with_only_widget_sections_and_general_keeps_non_widget_rows() {
    use ferrocast_core::i18n::{tr_in, Lang};
    let mut app = fixture();
    app.settings.launcher_widgets = Widgets::all();
    app.stack = vec![View::Root, View::Settings];
    settle(&mut app);
    let (items, _) = sidebar_marks(&app);
    let names: Vec<&str> = items.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(&names[..3], &["General", "Widgets", "Clipboard"], "Widgets sits right after General: {names:?}");
    assert_eq!(SETTINGS_TABS[1].0, "Widgets");
    assert_eq!(tr_in("Widgets", Lang::En), "Widgets");
    for lang in Lang::ALL.into_iter().skip(1) {
        assert!(!tr_in("Widgets", lang).is_empty(), "{lang:?} Widgets tab localization");
    }
    assert_ne!(tr_in("Widgets", Lang::Ja), "Widgets");
    assert_ne!(tr_in("Widgets", Lang::ZhHans), "Widgets");

    app.ctx.data_mut(|d| d.insert_temp(Id::new("settings_tab"), 0usize));
    settle(&mut app);
    let rows = drawn_rows(&app);
    for title in [
        "Compact mode",
        "Widget order",
        "Recent command",
        "Activity",
        "Now Playing",
        "Weather city",
        "Weather unit",
        "Markets settings",
        "Stock symbols",
        "Crypto assets",
    ] {
        assert!(!rows.iter().any(|(t, n)| *t == 0 && n == title), "General still draws widget row `{title}`: {rows:?}");
    }
    for title in ["Launcher hotkey", "Launch at login", "Language", "Sensitivity"] {
        assert!(rows.iter().any(|(t, n)| *t == 0 && n == title), "General keeps non-widget row `{title}`: {rows:?}");
    }
    assert!(
        !rows.iter().any(|(t, n)| *t == 0 && n == "Now playing in the notch"),
        "General no longer draws the moved NowPlaying option row: {rows:?}"
    );

    app.ctx.data_mut(|d| d.insert_temp(Id::new("settings_tab"), 1usize));
    settle(&mut app);
    let rows = drawn_rows(&app);
    for title in [
        "Compact mode",
        "Widget order",
        "Recent command",
        "Activity",
        "Now Playing",
        "Notes",
        "Recent chats",
        "Weather",
        "My Schedule",
        "Next Event",
        "Markets",
    ] {
        assert!(rows.iter().any(|(t, n)| *t == 1 && n == title), "Widgets missing row `{title}`: {rows:?}");
    }
    for gone in ["Weather city", "Weather unit", "Markets settings", "Stock symbols", "Crypto assets"] {
        assert!(!rows.iter().any(|(t, n)| *t == 1 && n == gone), "Widgets no longer draws inline option row `{gone}`: {rows:?}");
    }
    for title in ["Appearance", "Launcher hotkey", "Launch at login", "Drop wheel", "Sensitivity"] {
        assert!(!rows.iter().any(|(t, n)| *t == 1 && n == title), "Widgets draws non-widget row `{title}`: {rows:?}");
    }
}

#[test]
fn settings_edit_control_shows_move_buttons_and_reorders_with_existing_move_action() {
    let mut app = compact_app();
    frame(&mut app);
    let hook = lw::hook(&app.ctx).unwrap();
    assert!(hook.move_buttons.is_empty(), "no edit controls before entering edit mode");
    enter_widget_edit_from_settings(&mut app);
    assert!(app.widget_runtime.edit, "the Settings pencil control enables edit mode");
    assert!(app.compact_home(), "Settings returns to the compact launcher home");
    let texts = compact_texts(&mut app, vec![]);
    assert!(!has_text(&texts, "Done") && !has_text(&texts, "Edit widgets"), "the header has no Done/Edit control: {texts:?}");
    assert!(has_text(&texts, "Edit mode · drag a tile or use its move buttons to reorder · Esc exits"), "edit hint: {texts:?}");
    let hook = lw::hook(&app.ctx).unwrap();
    assert!(hook.move_buttons.len() >= 4, "move buttons for each tile edge: {:?}", hook.move_buttons);
    assert!(
        !hook.move_buttons.iter().any(|(w, d, _)| *w == Widget::RecentCommand && *d == -1),
        "first tile has no enabled move-left button"
    );
    assert!(!hook.move_buttons.iter().any(|(w, d, _)| *w == Widget::NowPlaying && *d == 1), "last tile has no enabled move-right button");
    let right =
        hook.move_buttons.iter().find(|(w, d, _)| *w == Widget::RecentCommand && *d == 1).map(|(_, _, r)| *r).expect("right move button");
    click_compact(&mut app, right.center());
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::Activity, Widget::RecentCommand, Widget::NowPlaying]);
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.launcher_widgets.as_slice(), &[Widget::Activity, Widget::RecentCommand, Widget::NowPlaying]);
    frame(&mut app);
    let hook = lw::hook(&app.ctx).unwrap();
    let left =
        hook.move_buttons.iter().find(|(w, d, _)| *w == Widget::RecentCommand && *d == -1).map(|(_, _, r)| *r).expect("left move button");
    click_compact(&mut app, left.center());
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::RecentCommand, Widget::Activity, Widget::NowPlaying]);
    let _ = render_compact(
        &mut app,
        vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }],
    );
    assert!(!app.widget_runtime.edit, "Esc exits edit mode");
    frame(&mut app);
    assert!(lw::hook(&app.ctx).unwrap().move_buttons.is_empty());
    let texts = compact_texts(&mut app, vec![]);
    assert!(!has_text(&texts, "Use … for options · Edit widgets in Settings"), "the normal home stays clean after edit mode: {texts:?}");
}

// ---- S3: Edit widgets lives in Settings → Widgets → Launcher widgets

#[test]
fn settings_edit_widgets_button_is_localized_and_accessible_in_every_language() {
    use ferrocast_core::i18n::{with_language, Lang};
    for lang in Lang::ALL {
        with_language(lang, || {
            let normal = tr("Edit widgets").into_owned();
            let done = tr("Done").into_owned();
            let mut app = widget_app(Widgets::new([Widget::RecentCommand, Widget::Activity]));
            let edit = open_widget_settings(&mut app);
            assert!((edit.height() - 28.0).abs() < 0.01, "{lang:?}: 28 pt Settings button: {edit:?}");
            assert!(edit.width() > 60.0, "{lang:?}: pencil button carries its localized label: {edit:?}");
            let texts = render_texts(&mut app, vec![]);
            assert!(
                texts.iter().any(|(t, r)| t == &normal && edit.expand(2.0).contains_rect(*r)),
                "{lang:?}: visible localized `{normal}` label inside the control: {texts:?}"
            );
            let labels = accessibility_labels(&mut app);
            assert!(labels.iter().any(|l| l == &normal), "{lang:?}: accessible label `{normal}` missing: {labels:?}");

            app.ctx.memory_mut(|m| m.set_everything_is_visible(true));
            let _ = render_texts(&mut app, vec![]);
            let texts = render_texts(&mut app, vec![]);
            let tips: Vec<Rect> = texts.iter().filter(|(t, _)| t == &normal).map(|(_, r)| *r).collect();
            assert!(
                tips.iter().any(|r| !edit.expand(2.0).contains_rect(*r)),
                "{lang:?}: tooltip `{normal}` appears outside the button: {tips:?} in {edit:?}"
            );

            app.ctx.memory_mut(|m| m.set_everything_is_visible(false));
            app.widget_runtime.edit = true;
            let edit_active = open_widget_settings(&mut app);
            let texts = render_texts(&mut app, vec![]);
            assert!(
                texts.iter().any(|(t, r)| t == &done && edit_active.expand(2.0).contains_rect(*r)),
                "{lang:?}: edit active shows localized `{done}` inside the control: {texts:?}"
            );
            let labels = accessibility_labels(&mut app);
            assert!(labels.iter().any(|l| l == &done), "{lang:?}: edit accessible label `{done}` missing: {labels:?}");
            app.ctx.memory_mut(|m| m.set_everything_is_visible(true));
            let _ = render_texts(&mut app, vec![]);
            let texts = render_texts(&mut app, vec![]);
            let tips: Vec<Rect> = texts.iter().filter(|(t, _)| t == &done).map(|(_, r)| *r).collect();
            assert!(
                tips.iter().any(|r| !edit_active.expand(2.0).contains_rect(*r)),
                "{lang:?}: edit tooltip `{done}` appears outside the button: {tips:?} in {edit_active:?}"
            );

            // The compact header never carries an edit/Done control node in any language.
            let mut compact = compact_app();
            let texts = compact_texts(&mut compact, vec![]);
            assert!(!has_text(&texts, normal.as_str()) && !has_text(&texts, done.as_str()), "{lang:?}: no header edit text: {texts:?}");
            let labels = accessibility_labels(&mut compact);
            assert!(!labels.iter().any(|l| l == &normal || l == &done), "{lang:?}: no header edit accessibility node: {labels:?}");
        });
    }
}

#[test]
fn settings_edit_control_switches_pencil_to_accent_check_and_exits_edit() {
    let mut app = widget_app(Widgets::new([Widget::RecentCommand, Widget::Activity]));
    app.ctx.set_theme(egui::ThemePreference::Dark);
    let accent = ui::palette(true).accent;
    let edit = open_widget_settings(&mut app);
    let d = compact_details(&mut app, vec![]);
    let normal_fill = d.rects.iter().find(|r| r.rect == edit && r.fill.a() > 0).map(|r| r.fill).expect("pencil button fill");
    let normal_stroke = d.rects.iter().find(|r| r.rect == edit && r.stroke.width > 0.0).map(|r| r.stroke).expect("pencil button rim");
    let normal_path =
        d.paths.iter().find(|p| p.points.iter().all(|pt| edit.contains(*pt))).expect("pencil glyph drawn inside the Settings button");
    assert!(normal_path.closed && normal_path.points.len() == 5, "normal icon is the pencil: {normal_path:?}");

    click_at(&mut app, edit.center());
    assert!(app.widget_runtime.edit, "clicking the pencil enters edit mode");
    assert!(app.compact_home(), "Settings closes back to the compact launcher home");
    frame(&mut app);
    let hook = lw::hook(&app.ctx).unwrap();
    assert!(!hook.move_buttons.is_empty(), "edit mode move buttons visible at once");
    let texts = compact_texts(&mut app, vec![]);
    assert!(!has_text(&texts, "Done") && !has_text(&texts, "Edit widgets"), "no header Done/check: {texts:?}");

    let edit = open_widget_settings(&mut app);
    let d = compact_details(&mut app, vec![]);
    let edit_fill = d.rects.iter().find(|r| r.rect == edit && r.fill.a() > 0).map(|r| r.fill).expect("check button fill");
    let edit_stroke = d.rects.iter().find(|r| r.rect == edit && r.stroke.width > 0.0).map(|r| r.stroke).expect("check button rim");
    assert_ne!(normal_fill, edit_fill, "normal and active edit fills differ");
    assert_ne!(normal_stroke, edit_stroke, "normal and active edit rims differ");
    assert_eq!(edit_fill, accent, "active edit mode uses the accent fill");
    let check_path =
        d.paths.iter().find(|p| p.points.iter().all(|pt| edit.contains(*pt))).expect("check glyph drawn inside the Settings button");
    assert!(!check_path.closed && check_path.points.len() == 3, "active edit icon is the check mark: {check_path:?}");

    click_at(&mut app, edit.center());
    assert!(!app.widget_runtime.edit, "clicking the active control exits edit mode");
    assert!(app.compact_home(), "it returns to the compact launcher home");
    frame(&mut app);
    assert!(lw::hook(&app.ctx).unwrap().move_buttons.is_empty());
}

#[test]
fn empty_widget_list_offers_no_dead_edit_action() {
    let mut app = widget_settings_app(Widgets::empty());
    app.settings.compact_mode = true;
    settle(&mut app);
    let rows = drawn_rows(&app);
    assert!(!rows.iter().any(|(t, title)| *t == 1 && title == "Widget order"), "no Widget order row without widgets: {rows:?}");
    let texts = render_texts(&mut app, vec![]);
    assert!(!texts.iter().any(|(t, _)| t == "Edit widgets" || t == "Done"), "no dead edit control: {texts:?}");
    let hits: Vec<(String, Id, Rect, bool)> = app.ctx.data(|d| d.get_temp(Id::new("ctl-hits"))).unwrap_or_default();
    assert!(!hits.iter().any(|(k, _, _, _)| k == "settings-edit-widgets"), "no dead Settings edit control");

    let mut compact = compact_app();
    compact.settings.launcher_widgets = Widgets::empty();
    frame(&mut compact);
    assert_eq!(compact.window_height(), lw::HEADER_H);
    let texts = compact_texts(&mut compact, vec![]);
    assert!(has_text(&texts, "0 of 4"), "{texts:?}");
    assert!(
        !has_text(&texts, "Edit widgets") && !has_text(&texts, "Done") && !has_text(&texts, "Manage widgets…"),
        "empty compact home offers no dead edit action: {texts:?}"
    );
    let hook = lw::hook(&compact.ctx).unwrap();
    assert!(hook.search.contains_rect(hook.logo), "the single row keeps the logo inside the search bar");
    let labels = accessibility_labels(&mut compact);
    assert!(!labels.iter().any(|l| l == "Edit widgets" || l == "Done"), "no header edit accessibility node: {labels:?}");
}

#[test]
fn settings_edit_widgets_turns_compact_mode_on_so_edit_mode_is_visible() {
    let mut app = widget_settings_app(Widgets::new([Widget::RecentCommand, Widget::Activity]));
    assert!(!app.settings.compact_mode);
    let control = open_widget_settings(&mut app);
    click_at(&mut app, control.center());
    assert!(app.widget_runtime.edit);
    assert!(app.settings.compact_mode, "entering edit mode enables the compact launcher so the user sees it");
    assert!(app.compact_home());
    app.flush_saves_now();
    let saved: Settings = app.store.load("settings.json");
    assert!(saved.compact_mode);
    assert!(!app.settings.launcher_widgets.is_empty());
}

#[test]
fn recent_command_tile_shows_relative_last_run_and_repeat_affordance() {
    let now = now_secs();
    let mut app = compact_app();
    freeze_home_now(&mut app, now);
    app.settings.launcher_widgets = Widgets::new([Widget::RecentCommand]);
    app.frecency.record("builtin:timers", "", now - 120);
    app.rebuild();
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Timers"), "{texts:?}");
    assert!(has_text(&texts, "Last run · 2 min ago"), "relative last-used subtitle: {texts:?}");
    assert!(has_text(&texts, "Command"), "command chip: {texts:?}");
    assert!(has_text(&texts, "Repeat"), "repeat hint: {texts:?}");
    assert!(has_text(&texts, "↵"), "keycap hint: {texts:?}");

    for (ago, want) in [(7200, "Last run · 2 h ago"), (3 * 86_400, "Last run · 3 d ago")] {
        let mut app = compact_app();
        freeze_home_now(&mut app, now);
        app.settings.launcher_widgets = Widgets::new([Widget::RecentCommand]);
        app.frecency.record("builtin:timers", "", now - ago);
        app.rebuild();
        assert!(has_text(&compact_texts(&mut app, vec![]), want), "missing `{want}`");
    }

    let mut empty = widget_app(Widgets::new([Widget::RecentCommand]));
    let texts = compact_texts(&mut empty, vec![]);
    assert!(has_text(&texts, "No recent command"), "{texts:?}");
    assert!(!has_text(&texts, "Repeat"), "empty state keeps the repeat hint hidden: {texts:?}");
}

#[test]
fn weather_tile_shows_high_low_sparkline_and_city_timezone_labels() {
    let now = 1_700_000_000;
    for tz in ["Pacific/Kiritimati", "Pacific/Pago_Pago"] {
        let mut app = widget_app(Widgets::new([Widget::Weather]));
        let loc = WeatherLocation { latitude: 0.0, longitude: 0.0, timezone: tz.into() };
        app.settings.weather = WeatherConfig { city: tz.into(), location: Some(loc.clone()), unit: TemperatureUnit::Celsius };
        let mut weather = weather_fixture(now, TemperatureUnit::Celsius);
        weather.location = loc;
        app.widget_runtime.weather.weather = Some(weather);
        let texts = compact_texts(&mut app, vec![]);
        assert!(has_text(&texts, "High 41°"), "{tz}: derived high: {texts:?}");
        assert!(has_text(&texts, "Low 18°"), "{tz}: derived low: {texts:?}");
        let want_hours: [&str; 5] =
            if tz == "Pacific/Kiritimati" { ["12", "13", "14", "15", "16"] } else { ["11", "12", "13", "14", "15"] };
        for hour in want_hours {
            assert!(has_text(&texts, hour), "{tz}: city-timezone hour label `{hour}` in {texts:?}");
        }
        let hook = lw::hook(&app.ctx).unwrap();
        let points = hook.sparkline.expect("sparkline from real hourly temperatures");
        assert_eq!(points.len(), 5);
        for pair in points.windows(2) {
            assert!(pair[1].x > pair[0].x, "points advance left to right: {points:?}");
            assert!(pair[1].y < pair[0].y, "warmer hours sit higher: {points:?}");
        }
    }
    let mut app = widget_app(Widgets::new([Widget::Weather]));
    app.settings.weather = madrid_config(TemperatureUnit::Celsius);
    let mut weather = weather_fixture(now, TemperatureUnit::Celsius);
    weather.hourly.clear();
    weather.current.temperature = 19.0;
    app.widget_runtime.weather.weather = Some(weather);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "No hourly forecast"), "{texts:?}");
    assert!(has_text(&texts, "High 19°") && has_text(&texts, "Low 19°"), "{texts:?}");
}

#[test]
fn schedule_tile_shows_next_event_strip_timeline_and_next_after() {
    use chrono::{Local, TimeZone};
    let today = Local::now().date_naive();
    let tomorrow = today.succ_opt().unwrap();
    let now = local_ts(today, 10, 6);
    let next = event_fixture("next", "Design review", local_ts(today, 10, 30), local_ts(today, 11, 0), None);
    let after = event_fixture("after", "Team lunch", local_ts(today, 12, 30), local_ts(today, 13, 0), None);
    let later = event_fixture("later", "Planning", local_ts(tomorrow, 10, 0), local_ts(tomorrow, 11, 0), None);
    let mut app = widget_app(Widgets::new([Widget::MySchedule]));
    freeze_home_now(&mut app, now);
    app.widget_runtime.calendar.started = true;
    app.widget_runtime.calendar.status = Some(AccessStatus::Authorized);
    app.widget_runtime.calendar.events_loaded = true;
    app.widget_runtime.calendar.events = vec![next, after, later];
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Design review"), "next event title: {texts:?}");
    assert!(has_text(&texts, "10:30–11:00 · in 24 min"), "local time + countdown: {texts:?}");
    assert!(has_text(&texts, "Next · 12:30 Team lunch"), "next-after event: {texts:?}");
    let hook = lw::hook(&app.ctx).unwrap();
    assert_eq!(hook.strip.len(), 5, "five-day strip");
    let today_dt = Local.from_local_datetime(&today.and_hms_opt(12, 0, 0).unwrap()).single().unwrap();
    let wd = ferrocast_core::placeholders::format_unicode(&today_dt, "EEE");
    assert!(has_text(&texts, &wd), "localized weekday `{wd}`: {texts:?}");
    assert!(
        hook.schedule_blocks.iter().any(|(f0, f1)| (f0 - 1.5 / 9.0).abs() < 0.005 && (f1 - 2.0 / 9.0).abs() < 0.005),
        "Design review block in the 09:00-18:00 window: {:?}",
        hook.schedule_blocks
    );
    assert!(
        hook.schedule_blocks.iter().any(|(f0, f1)| (f0 - 3.5 / 9.0).abs() < 0.005 && (f1 - 4.0 / 9.0).abs() < 0.005),
        "Team lunch block: {:?}",
        hook.schedule_blocks
    );
    let now_f = hook.schedule_now.expect("now marker inside the working window");
    assert!((now_f - ((10.0 + 6.0 / 60.0) - 9.0) / 9.0).abs() < 0.005, "now fraction {now_f}");
}

#[test]
fn schedule_timeline_clamps_to_working_window_and_handles_all_day_events() {
    use chrono::Local;
    let today = Local::now().date_naive();
    let tomorrow = today.succ_opt().unwrap();
    let now = local_ts(today, 12, 0);
    let all_day =
        CalendarEvent { all_day: true, ..event_fixture("allday", "Offsite", local_ts(today, 0, 0), local_ts(today, 23, 59), None) };
    let mut app = widget_app(Widgets::new([Widget::MySchedule]));
    freeze_home_now(&mut app, now);
    app.widget_runtime.calendar.started = true;
    app.widget_runtime.calendar.status = Some(AccessStatus::Authorized);
    app.widget_runtime.calendar.events_loaded = true;
    app.widget_runtime.calendar.events = vec![all_day];
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Offsite"), "{texts:?}");
    assert!(has_text(&texts, "All day"), "all-day event label: {texts:?}");
    let hook = lw::hook(&app.ctx).unwrap();
    assert!(hook.schedule_blocks.is_empty(), "all-day events do not break the timeline: {:?}", hook.schedule_blocks);
    assert_eq!(hook.strip.len(), 5);

    let early = event_fixture("early", "Early", local_ts(today, 8, 0), local_ts(today, 10, 0), None);
    let late = event_fixture("late", "Late", local_ts(today, 19, 0), local_ts(today, 20, 0), None);
    let crossing = event_fixture("cross", "Cross", local_ts(today, 17, 30), local_ts(today, 20, 0), None);
    let mut app = widget_app(Widgets::new([Widget::MySchedule]));
    freeze_home_now(&mut app, now);
    app.widget_runtime.calendar.started = true;
    app.widget_runtime.calendar.status = Some(AccessStatus::Authorized);
    app.widget_runtime.calendar.events_loaded = true;
    app.widget_runtime.calendar.events = vec![early, late, crossing];
    let _ = compact_texts(&mut app, vec![]);
    let blocks = lw::hook(&app.ctx).unwrap().schedule_blocks;
    assert_eq!(blocks.len(), 2, "event outside the window has no block: {blocks:?}");
    assert!(blocks.iter().any(|(f0, f1)| f0.abs() < 0.005 && (f1 - 1.0 / 9.0).abs() < 0.005), "early event clamped at 09:00: {blocks:?}");
    assert!(
        blocks.iter().any(|(f0, f1)| (f0 - 8.5 / 9.0).abs() < 0.005 && (f1 - 1.0).abs() < 0.005),
        "event crossing 18:00 is clamped: {blocks:?}"
    );

    let mut app = widget_app(Widgets::new([Widget::NextEvent]));
    freeze_home_now(&mut app, now);
    app.widget_runtime.calendar.started = true;
    app.widget_runtime.calendar.status = Some(AccessStatus::Authorized);
    app.widget_runtime.calendar.events_loaded = true;
    app.widget_runtime.calendar.events = vec![
        event_fixture("n1", "Design review", local_ts(today, 15, 0), local_ts(today, 16, 0), None),
        event_fixture("n2", "Planning", local_ts(tomorrow, 10, 0), local_ts(tomorrow, 11, 0), None),
    ];
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Design review"), "{texts:?}");
    assert!(has_text(&texts, "15:00–16:00 · in 3 h"), "time + countdown: {texts:?}");
    assert!(has_text(&texts, "Today"), "day tag: {texts:?}");
    assert!(has_text(&texts, "2 upcoming events"), "count line: {texts:?}");
}

#[test]
fn now_playing_tile_shows_progress_times_state_and_controls() {
    let mut app = playing_app(PlayState::Playing);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Song") && has_text(&texts, "Band") && has_text(&texts, "Record"), "{texts:?}");
    assert!(has_text(&texts, "Playing"), "{texts:?}");
    assert!(has_text(&texts, "0:10") && has_text(&texts, "3:20"), "progress times: {texts:?}");
    let hook = lw::hook(&app.ctx).unwrap();
    let (bar, frac) = hook.progress.expect("progress bar");
    assert!((frac - 0.05).abs() < 0.001, "position/duration fraction: {frac}");
    assert!(bar.width() > 100.0 && bar.height() < 8.0, "{bar:?}");
    assert!(hook.play.is_some() && hook.playing == Some(true));

    let mut paused = playing_app(PlayState::Paused);
    let texts = compact_texts(&mut paused, vec![]);
    assert!(has_text(&texts, "Paused"), "{texts:?}");
    assert_eq!(lw::hook(&paused.ctx).unwrap().playing, Some(false));
    fx_taken();
    let play = lw::hook(&paused.ctx).unwrap().play.expect("play control");
    click_compact(&mut paused, play.center());
    assert!(fx_taken().contains(&"np cmd PlayPause".to_string()), "play/pause control stays actionable");
}

fn markets_snapshot(now: i64) -> ferrocast_core::widgets::MarketsSnapshot {
    use ferrocast_core::widgets::{CryptoQuote, MarketsSnapshot, StockQuote};
    MarketsSnapshot {
        stocks: vec![
            StockQuote {
                symbol: "AAPL".into(),
                name: "Apple Inc.".into(),
                price: 190.25,
                change_percent: 1.25,
                currency: "USD".into(),
                sparkline: vec![188.0, 189.0, 189.5, 190.0, 190.25],
            },
            StockQuote {
                symbol: "MSFT".into(),
                name: "Microsoft Corporation".into(),
                price: 420.10,
                change_percent: -0.75,
                currency: "USD".into(),
                sparkline: vec![421.0, 422.0, 421.5, 420.8, 420.1],
            },
        ],
        crypto: vec![
            CryptoQuote {
                id: "bitcoin".into(),
                symbol: "btc".into(),
                name: "Bitcoin".into(),
                price: 65000.5,
                change_percent_24h: 2.5,
                sparkline: vec![64000.0, 64500.0, 64800.0, 65000.5],
            },
            CryptoQuote {
                id: "ethereum".into(),
                symbol: "eth".into(),
                name: "Ethereum".into(),
                price: 3200.0,
                change_percent_24h: -1.1,
                sparkline: vec![3250.0, 3230.0, 3210.0, 3200.0],
            },
        ],
        fetched_at: now,
    }
}

fn rich_widget_app(widgets: Widgets, dark: bool) -> App {
    use chrono::Local;
    let today = Local::now().date_naive();
    let tomorrow = today.succ_opt().unwrap();
    let now = local_ts(today, 10, 0);
    let mut app = widget_app(widgets);
    app.settings.now_playing = true;
    app.settings.weather = madrid_config(TemperatureUnit::Celsius);
    freeze_home_now(&mut app, now);
    let mono = ferrocast_core::nowplaying::mono_secs();
    app.now_playing.set_enabled(true, mono);
    app.now_playing.on_media(
        mono,
        Some(Snapshot {
            bundle_id: "com.example.player".into(),
            state: PlayState::Playing,
            title: "Midnight City".into(),
            artist: "M83".into(),
            album: "Hurry Up".into(),
            duration: 243.0,
            position: 161.0,
            artwork: Some(std::sync::Arc::new(png_art())),
        }),
    );
    app.widget_runtime.weather.weather = Some(weather_fixture(now, TemperatureUnit::Celsius));
    app.widget_runtime.calendar.started = true;
    app.widget_runtime.calendar.status = Some(AccessStatus::Authorized);
    app.widget_runtime.calendar.events_loaded = true;
    app.widget_runtime.calendar.events = vec![
        event_fixture("e1", "Design review", local_ts(today, 10, 30), local_ts(today, 11, 0), None),
        event_fixture("e2", "Planning", local_ts(tomorrow, 10, 0), local_ts(tomorrow, 11, 0), None),
    ];
    app.widget_runtime.markets.snapshot = Some(markets_snapshot(now));
    app.widget_runtime.markets.error = None;
    app.widget_runtime.markets.last_attempt = Some(Instant::now());
    app.notes = vec![note_fixture("p1", "Pinned note", 10, Some(5)), note_fixture("r1", "Recent note", 200, None)];
    app.chats = vec![chat_fixture("c-new", "Newer chat", now - 120), chat_fixture("c-old", "Older chat", now - 7200)];
    app.frecency.record("builtin:timers", "", now - 120);
    app.rebuild();
    app.ctx.set_theme(if dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
    app
}

fn assert_card_content(texts: &[(String, Rect)], widget: Widget, dark: bool) {
    let want: Vec<&str> = match widget {
        Widget::RecentCommand => vec!["Timers", "Last run · 2 min ago"],
        Widget::Activity => vec!["1 of 7 days", "Last 7 days"],
        Widget::NowPlaying => vec!["Midnight City", "M83", "Playing"],
        Widget::Notes => vec!["Pinned note", "Recent note"],
        Widget::RecentChats => vec!["Newer chat", "Last answer · 2 min ago"],
        Widget::Weather => vec!["High 41°", "Low 18°", "Partly cloudy"],
        Widget::MySchedule => vec!["Design review", "Next · 10:00 Planning"],
        Widget::NextEvent => vec!["Design review", "Today"],
        Widget::Markets => vec!["AAPL", "BTC", "MSFT", "$190.25"],
        Widget::GitHubPullRequests | Widget::GitHubNotifications | Widget::GitHubRepositories => vec![],
    };
    for w in want {
        assert!(
            has_text(texts, w),
            "dark={dark} {widget:?}: missing `{w}` in {:?}",
            texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
        );
    }
}

#[test]
fn all_nine_widgets_render_in_three_across_and_four_in_2x2_in_both_themes() {
    for dark in [true, false] {
        let groups_3 = [
            vec![Widget::RecentCommand, Widget::Activity, Widget::NowPlaying],
            vec![Widget::Notes, Widget::RecentChats, Widget::Weather],
            vec![Widget::MySchedule, Widget::NextEvent, Widget::Markets],
        ];
        for group in groups_3 {
            let mut app = rich_widget_app(Widgets::new(group.clone()), dark);
            let texts = compact_texts(&mut app, vec![]);
            let hook = lw::hook(&app.ctx).unwrap();
            assert_eq!(hook.tiles.len(), group.len());
            let row_y = hook.tiles[0].1.min.y;
            let want_w = (ui::WIDTH - 2.0 * lw::INSET - lw::GAP * (group.len() as f32 - 1.0)) / group.len() as f32;
            for (w, r) in &hook.tiles {
                assert!((r.min.y - row_y).abs() < 0.01, "dark={dark}: one equal row: {:?}", hook.tiles);
                assert!((r.width() - want_w).abs() < 0.01, "dark={dark}: equal widths: {:?}", hook.tiles);
                assert!((r.height() - lw::TILE_H).abs() < 0.01);
                assert!(r.max.x <= ui::WIDTH - lw::INSET + 0.01);
                let native_w = w.as_native().expect("native widget tile");
                let title = match native_w {
                    Widget::Weather => "Weather · Madrid".to_string(),
                    other => lw::widget_label(other).to_string(),
                };
                assert!(has_text(&texts, &title), "dark={dark} {w:?}: missing `{title}`");
                assert_card_content(&texts, w.as_native().expect("native widget tile"), dark);
            }
        }
        let groups_4 = [
            vec![Widget::RecentCommand, Widget::Activity, Widget::NowPlaying, Widget::Notes],
            vec![Widget::RecentChats, Widget::Weather, Widget::MySchedule, Widget::NextEvent],
            vec![Widget::Weather, Widget::NowPlaying, Widget::Notes, Widget::Markets],
        ];
        for group in groups_4 {
            let mut app = rich_widget_app(Widgets::new(group.clone()), dark);
            let texts = compact_texts(&mut app, vec![]);
            let hook = lw::hook(&app.ctx).unwrap();
            assert_eq!(hook.tiles.len(), 4);
            assert_eq!(hook.shell.height(), lw::shell_height(&legacy_widths(4)));
            let want_w = (ui::WIDTH - 2.0 * lw::INSET - lw::GAP) / 2.0;
            let top = hook.tiles[0].1.min.y;
            for (i, (w, r)) in hook.tiles.iter().enumerate() {
                assert!((r.width() - want_w).abs() < 0.01, "dark={dark}: 2x2 width {:?}", hook.tiles);
                let expected_y = top + (i / 2) as f32 * (lw::TILE_H + lw::GAP);
                assert!((r.min.y - expected_y).abs() < 0.01, "dark={dark}: 2x2 row for index {i}");
                let native_w = w.as_native().expect("native widget tile");
                let title = match native_w {
                    Widget::Weather => "Weather · Madrid".to_string(),
                    other => lw::widget_label(other).to_string(),
                };
                assert!(has_text(&texts, &title), "dark={dark} {w:?}: missing `{title}`");
                assert_card_content(&texts, w.as_native().expect("native widget tile"), dark);
            }
        }
    }
}

#[test]
fn detail_sheets_are_restyled_acrylic_and_preserve_rows() {
    let mut app = playing_app(PlayState::Playing);
    app.settings.launcher_widgets = Widgets::new([Widget::NowPlaying]);
    open_detail(&mut app, Widget::NowPlaying);
    let d = compact_details(&mut app, vec![]);
    let hook = lw::hook(&app.ctx).unwrap();
    let panel = hook.detail_panel.expect("restyled detail panel");
    assert!(panel.min.y >= lw::HEADER_H, "panel below the two-row header: {panel:?}");
    assert!(panel.min.x >= lw::INSET && panel.max.x <= ui::WIDTH - lw::INSET);
    let fills: Vec<Color32> = d.rects.iter().filter(|r| r.rect == panel).map(|r| r.fill).collect();
    assert!(fills.iter().any(|c| c.a() > 200), "dark acrylic sheet fill: {fills:?}");
    assert!(d.rects.iter().any(|r| r.rect == panel && r.stroke.width > 0.0), "rim stroke on the sheet");
    assert!(has_detail_row(&app, "play-prev") && has_detail_row(&app, "play-pause") && has_detail_row(&app, "play-next"));
    for (key, r) in &hook.detail_rows {
        assert!(panel.contains_rect(*r), "row `{key}` inside the sheet: {r:?} vs {panel:?}");
    }
    click_detail(&mut app, "back");
    assert!(lw::hook(&app.ctx).unwrap().detail.is_none());
}

// ---- T3: polished widget menus and persisted pointer drag reorder

#[test]
fn drag_reorders_same_row_and_across_rows_with_threshold_and_persistence() {
    // Same row: Recent command -> Now Playing.
    let mut app = compact_app();
    app.widget_runtime.edit = true;
    frame(&mut app);
    let (start, source) = begin_drag(&mut app, Widget::RecentCommand);
    let target = tile_rect(&app, Widget::NowPlaying);
    // Below the drag threshold: no lift, no ghost, no target.
    pointer_pos(&mut app, start + Vec2::new(2.0, 0.0));
    let hook = lw::hook(&app.ctx).unwrap();
    assert!(hook.drag_ghost.is_none() && hook.drag_lifted.is_none() && hook.drop_target.is_none(), "small jitter must not lift: {hook:?}");
    pointer_pos(&mut app, target.center());
    let hook = lw::hook(&app.ctx).unwrap();
    assert_eq!(hook.drag_widget.as_ref().and_then(|w| w.as_native()), Some(Widget::RecentCommand));
    assert_eq!(hook.drag_ghost, Some(source), "the original slot shows the dashed placeholder");
    let lifted = hook.drag_lifted.expect("dragged tile has a lifted clone");
    assert!((lifted.center() - target.center()).length() < 0.6, "clone follows the pointer: {lifted:?} vs {:?}", target.center());
    assert_eq!(
        hook.drop_target.as_ref().map(|(w, _)| w).and_then(|w| w.as_native()),
        Some(Widget::NowPlaying),
        "hovered slot is highlighted"
    );
    drag_release(&mut app, target.center());
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::Activity, Widget::NowPlaying, Widget::RecentCommand]);
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.launcher_widgets.as_slice(), &[Widget::Activity, Widget::NowPlaying, Widget::RecentCommand]);
    assert!(!lw::widget_interaction_active(&app.ctx), "drag state is cleaned up");

    // 2x2 grid: top row -> bottom row, still capped at four unique widgets.
    let mut app = widget_app(Widgets::new([Widget::RecentCommand, Widget::Activity, Widget::Weather, Widget::Notes]));
    app.widget_runtime.edit = true;
    frame(&mut app);
    let (_, source) = begin_drag(&mut app, Widget::RecentCommand);
    let target = tile_rect(&app, Widget::Weather);
    pointer_pos(&mut app, target.center());
    let hook = lw::hook(&app.ctx).unwrap();
    assert_eq!(hook.drag_ghost, Some(source));
    assert_eq!(hook.drop_target.as_ref().map(|(w, _)| w).and_then(|w| w.as_native()), Some(Widget::Weather));
    drag_release(&mut app, target.center());
    assert_eq!(
        app.settings.launcher_widgets.as_slice(),
        &[Widget::Activity, Widget::Weather, Widget::RecentCommand, Widget::Notes],
        "top row can drop onto the bottom row"
    );
    assert_eq!(app.settings.launcher_widgets.len(), 4, "the four-widget cap stays");
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.launcher_widgets.as_slice(), &[Widget::Activity, Widget::Weather, Widget::RecentCommand, Widget::Notes]);
}

#[test]
fn drag_escape_and_release_outside_cancel_without_persisting() {
    let mut app = compact_app();
    app.widget_runtime.edit = true;
    frame(&mut app);
    let before = app.settings.launcher_widgets.clone();
    let (_, _) = begin_drag(&mut app, Widget::RecentCommand);
    let target = tile_rect(&app, Widget::NowPlaying);
    pointer_pos(&mut app, target.center());
    assert!(lw::hook(&app.ctx).unwrap().drag_lifted.is_some(), "drag is active");
    let _ = render_compact(
        &mut app,
        vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }],
    );
    frame(&mut app);
    assert_eq!(app.settings.launcher_widgets, before, "Escape cancels the drag");
    assert!(!lw::widget_interaction_active(&app.ctx));
    assert!(lw::hook(&app.ctx).unwrap().drag_lifted.is_none());
    pointer_button(&mut app, target.center(), false);
    frame(&mut app);
    assert_eq!(app.settings.launcher_widgets, before, "releasing after Escape keeps the order");

    // Release outside any slot does not reorder.
    let mut app = compact_app();
    app.widget_runtime.edit = true;
    frame(&mut app);
    let before = app.settings.launcher_widgets.clone();
    begin_drag(&mut app, Widget::RecentCommand);
    let target = tile_rect(&app, Widget::NowPlaying);
    pointer_pos(&mut app, target.center());
    assert!(lw::hook(&app.ctx).unwrap().drop_target.is_some());
    let outside = Pos2::new(lw::hook(&app.ctx).unwrap().shell.center().x, 40.0);
    pointer_pos(&mut app, outside);
    let hook = lw::hook(&app.ctx).unwrap();
    assert!(hook.drop_target.is_none(), "leaving the slots clears the drop highlight");
    drag_release(&mut app, outside);
    assert_eq!(app.settings.launcher_widgets, before, "a release outside the slots changes nothing");
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.launcher_widgets, before, "nothing is persisted on cancel");
}

#[test]
fn drag_does_nothing_outside_edit_mode() {
    let mut app = compact_app();
    assert!(!app.widget_runtime.edit);
    frame(&mut app);
    let before = app.settings.launcher_widgets.clone();
    let source = tile_rect(&app, Widget::RecentCommand);
    let target = tile_rect(&app, Widget::NowPlaying);
    pointer_pos(&mut app, source.center());
    pointer_button(&mut app, source.center(), true);
    pointer_pos(&mut app, target.center());
    let hook = lw::hook(&app.ctx).unwrap();
    assert!(hook.drag_ghost.is_none() && hook.drag_lifted.is_none() && hook.drop_target.is_none(), "no drag chrome outside edit mode");
    drag_release(&mut app, target.center());
    assert_eq!(app.settings.launcher_widgets, before);
    assert!(app.widget_runtime.detail.is_none(), "the moved pointer cancels the body click");
}

#[test]
fn drag_state_is_cleared_on_query_view_and_widget_removal() {
    let mut app = compact_app();
    app.widget_runtime.edit = true;
    frame(&mut app);
    begin_drag(&mut app, Widget::RecentCommand);
    let target = tile_rect(&app, Widget::NowPlaying).center();
    pointer_pos(&mut app, target);
    assert!(lw::hook(&app.ctx).unwrap().drag_lifted.is_some());
    let before = app.settings.launcher_widgets.clone();
    app.query = "tim".into();
    let _ = compact_texts(&mut app, vec![]);
    assert!(!lw::widget_interaction_active(&app.ctx), "typing clears the drag state");
    app.query.clear();
    let _ = compact_texts(&mut app, vec![]);
    assert!(lw::hook(&app.ctx).unwrap().drag_lifted.is_none(), "no stuck ghost after clearing the query");
    assert_eq!(app.settings.launcher_widgets, before);

    begin_drag(&mut app, Widget::RecentCommand);
    let target = tile_rect(&app, Widget::NowPlaying).center();
    pointer_pos(&mut app, target);
    assert!(lw::widget_interaction_active(&app.ctx));
    app.push(View::Settings);
    assert!(!lw::widget_interaction_active(&app.ctx), "leaving to a view clears the drag state");
    app.pop();
    frame(&mut app);
    assert!(lw::hook(&app.ctx).unwrap().drag_lifted.is_none());

    begin_drag(&mut app, Widget::RecentCommand);
    let target = tile_rect(&app, Widget::NowPlaying).center();
    pointer_pos(&mut app, target);
    assert!(lw::widget_interaction_active(&app.ctx));
    app.apply_home_action(lw::HomeAction::RemoveWidget(Widget::Activity.into()));
    assert!(!lw::widget_interaction_active(&app.ctx), "removing a widget clears the drag state");
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::RecentCommand, Widget::NowPlaying]);
}

// ---- T3 S1: edge drag-resize with snapped live preview and persisted widths

#[test]
fn resize_handles_hover_cursor_and_release_affordance_without_starting_drag() {
    let mut app = widget_app(Widgets::new([Widget::Notes, Widget::RecentChats]));
    frame(&mut app);
    let notes = tile_rect(&app, Widget::Notes);
    let chats = tile_rect(&app, Widget::RecentChats);
    for (widget, rect) in [(Widget::Notes, notes), (Widget::RecentChats, chats)] {
        for right in [false, true] {
            for offset in [4.0f32, 7.0] {
                let pos = Pos2::new(if right { rect.max.x - offset } else { rect.min.x + offset }, rect.center().y);
                let cursor = render_cursor(&mut app, vec![Event::PointerMoved(pos)]);
                assert_eq!(
                    cursor,
                    egui::CursorIcon::ResizeHorizontal,
                    "{widget:?} right={right} offset={offset} should show the resize cursor"
                );
                assert!(!lw::widget_interaction_active(&app.ctx), "hovering a resize handle starts nothing");
            }
        }
        for pos in [Pos2::new(rect.min.x + 12.0, rect.center().y), Pos2::new(rect.max.x - 12.0, rect.center().y)] {
            let cursor = render_cursor(&mut app, vec![Event::PointerMoved(pos)]);
            assert_ne!(cursor, egui::CursorIcon::ResizeHorizontal, "{widget:?} body centre is not a resize handle");
        }
        let dots = dots_rect(&app, widget);
        let cursor = render_cursor(&mut app, vec![Event::PointerMoved(dots.center())]);
        assert_eq!(cursor, egui::CursorIcon::PointingHand, "{widget:?} dots keep their own cursor");

        // Leaving the handle clears the affordance again.
        let cursor = render_cursor(&mut app, vec![Event::PointerMoved(Pos2::new(ui::WIDTH / 2.0, 4.0))]);
        assert_ne!(cursor, egui::CursorIcon::ResizeHorizontal, "cursor resets after leaving the handle");
    }
    assert!(app.settings.launcher_widget_widths.is_empty());
}

#[test]
fn right_edge_drag_snaps_live_and_persists_width_override_on_release() {
    let mut app = widget_app(Widgets::new([Widget::Notes, Widget::Weather, Widget::RecentChats]));
    frame(&mut app);
    assert!(app.settings.launcher_widget_widths.is_empty());
    let (_, start, unit) = begin_edge_resize(&mut app, Widget::Notes, 4, true);
    assert!(lw::widget_interaction_active(&app.ctx), "primary press on the right edge starts a resize");

    // 4 -> 6 units: the row reflows to [6, 4], [4] and the shell grows live.
    pointer_pos(&mut app, Pos2::new(start.x + 2.0 * unit, start.y));
    assert_tiles_pack(&app, &[6, 4, 4], "right drag 4->6");
    assert_eq!(app.window_height(), lw::shell_height(&[6, 4, 4]), "window height follows the preview");
    assert!(app.settings.launcher_widget_widths.is_empty(), "preview does not mutate settings");

    // 4 -> 8 units.
    pointer_pos(&mut app, Pos2::new(start.x + 4.0 * unit, start.y));
    assert_tiles_pack(&app, &[8, 4, 4], "right drag 4->8");
    assert!(app.settings.launcher_widget_widths.is_empty());

    // 4 -> 12 units: three packed rows, still prefixed by the persisted default.
    pointer_pos(&mut app, Pos2::new(start.x + 8.0 * unit, start.y));
    assert_tiles_pack(&app, &[12, 4, 4], "right drag 4->12");
    assert_eq!(app.window_height(), lw::shell_height(&[12, 4, 4]));
    let saved_before: Settings = app.store.load("settings.json");
    assert!(saved_before.launcher_widget_widths.is_empty(), "settings.json is untouched while dragging");

    pointer_button(&mut app, Pos2::new(start.x + 8.0 * unit, start.y), false);
    frame(&mut app);
    assert!(!lw::widget_interaction_active(&app.ctx), "release clears the resize state");
    assert_eq!(app.settings.launcher_widget_widths.get("notes"), Some(&12));
    assert_eq!(app.settings.launcher_widget_widths.len(), 1);
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.launcher_widget_widths, app.settings.launcher_widget_widths, "width is persisted in settings.json");
    assert_tiles_pack(&app, &[12, 4, 4], "persisted right resize");
    assert!(lw::hook(&app.ctx).unwrap().detail.is_none(), "resizing must not trigger the card click/detail");

    let cursor = render_cursor(&mut app, vec![Event::PointerMoved(Pos2::new(ui::WIDTH / 2.0, 4.0))]);
    assert_ne!(cursor, egui::CursorIcon::ResizeHorizontal, "cursor resets after the drag");
}

#[test]
fn left_edge_drag_left_increases_width_and_both_edges_clamp_to_allowed_sizes() {
    let mut app = widget_app(Widgets::new([Widget::Notes, Widget::Weather, Widget::RecentChats]));
    frame(&mut app);
    let (_, start, unit) = begin_edge_resize(&mut app, Widget::Notes, 4, false);
    assert!(lw::widget_interaction_active(&app.ctx));

    // Left edge dragged left by 2 units grows 4 -> 6.
    pointer_pos(&mut app, Pos2::new(start.x - 2.0 * unit, start.y));
    assert_tiles_pack(&app, &[6, 4, 4], "left drag increases");

    // Dragging far right clamps at the minimum 3 units.
    pointer_pos(&mut app, Pos2::new(start.x + 20.0 * unit, start.y));
    assert_tiles_pack(&app, &[3, 4, 4], "clamped minimum");
    pointer_pos(&mut app, Pos2::new(start.x + 40.0 * unit, start.y));
    assert_tiles_pack(&app, &[3, 4, 4], "minimum stays 3");

    // Dragging far left clamps at the maximum 12 units.
    pointer_pos(&mut app, Pos2::new(start.x - 20.0 * unit, start.y));
    assert_tiles_pack(&app, &[12, 4, 4], "clamped maximum");
    pointer_pos(&mut app, Pos2::new(start.x - 40.0 * unit, start.y));
    assert_tiles_pack(&app, &[12, 4, 4], "maximum stays 12");
    assert!(app.settings.launcher_widget_widths.is_empty(), "clamped preview stays temporary");

    let end = Pos2::new(start.x - 40.0 * unit, start.y);
    pointer_button(&mut app, end, false);
    frame(&mut app);
    assert_eq!(app.settings.launcher_widget_widths.get("notes"), Some(&12));
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.launcher_widget_widths.get("notes"), Some(&12));
}

#[test]
fn live_preview_shrinks_and_grows_the_shell_when_rows_wrap() {
    let mut app = widget_app(Widgets::new([Widget::Notes, Widget::RecentChats]));
    app.settings.launcher_widget_widths = HashMap::from([("notes".to_string(), 8), ("recent_chats".to_string(), 6)]);
    frame(&mut app);
    let two_rows = lw::shell_height(&[8, 6]);
    assert_eq!(app.window_height(), two_rows);
    let (_, start, unit) = begin_edge_resize(&mut app, Widget::Notes, 8, true);

    // 8 -> 6 fits 6 + 6 in one row, shrinking the shell live.
    pointer_pos(&mut app, Pos2::new(start.x - 2.0 * unit, start.y));
    let one_row = lw::shell_height(&[6, 6]);
    assert_tiles_pack(&app, &[6, 6], "narrowed to one row");
    let hook = lw::hook(&app.ctx).unwrap();
    assert_eq!(hook.shell.height(), one_row);
    assert_eq!(app.window_height(), one_row);
    assert!(one_row < two_rows, "narrowing unwraps the row and shrinks the shell");
    assert_eq!(app.settings.launcher_widget_widths.get("notes"), Some(&8), "persisted width waits for release");

    // 8 -> 12 wraps to two rows, growing the shell live again.
    pointer_pos(&mut app, Pos2::new(start.x + 4.0 * unit, start.y));
    assert_tiles_pack(&app, &[12, 6], "widened to two rows");
    assert_eq!(app.window_height(), lw::shell_height(&[12, 6]));

    pointer_button(&mut app, Pos2::new(start.x + 4.0 * unit, start.y), false);
    frame(&mut app);
    assert_eq!(app.settings.launcher_widget_widths.get("notes"), Some(&12));
    assert_eq!(app.settings.launcher_widget_widths.get("recent_chats"), Some(&6));
}

#[test]
fn unchanged_resize_release_writes_no_override_and_keeps_existing_map() {
    let mut app = widget_app(Widgets::new([Widget::Notes, Widget::RecentChats]));
    frame(&mut app);
    let (_, start, unit) = begin_edge_resize(&mut app, Widget::Notes, 6, true);
    pointer_pos(&mut app, Pos2::new(start.x + 0.2 * unit, start.y));
    assert_tiles_pack(&app, &[6, 6], "tiny drag stays 6");
    pointer_button(&mut app, Pos2::new(start.x + 0.2 * unit, start.y), false);
    frame(&mut app);
    assert!(!lw::widget_interaction_active(&app.ctx));
    assert!(app.settings.launcher_widget_widths.is_empty(), "an unchanged drag writes no override");
    let saved: Settings = app.store.load("settings.json");
    assert!(saved.launcher_widget_widths.is_empty(), "settings.json gets no override from an unchanged drag");

    let mut app = widget_app(Widgets::new([Widget::Notes, Widget::RecentChats]));
    app.settings.launcher_widget_widths = HashMap::from([("notes".to_string(), 8), ("recent_chats".to_string(), 4)]);
    frame(&mut app);
    let (_, start, _) = begin_edge_resize(&mut app, Widget::Notes, 8, true);
    pointer_pos(&mut app, Pos2::new(start.x + 0.5, start.y));
    pointer_button(&mut app, Pos2::new(start.x + 0.5, start.y), false);
    frame(&mut app);
    assert_eq!(
        app.settings.launcher_widget_widths,
        HashMap::from([("notes".to_string(), 8), ("recent_chats".to_string(), 4)]),
        "an unchanged drag leaves the existing override map intact"
    );
}

#[test]
fn escape_cancels_a_resize_without_persisting_and_restores_the_layout() {
    let mut app = widget_app(Widgets::new([Widget::Notes, Widget::Weather, Widget::RecentChats]));
    frame(&mut app);
    let (_, start, unit) = begin_edge_resize(&mut app, Widget::Notes, 4, true);
    pointer_pos(&mut app, Pos2::new(start.x + 4.0 * unit, start.y));
    assert_tiles_pack(&app, &[8, 4, 4], "preview before Escape");
    assert!(lw::widget_interaction_active(&app.ctx));
    let _ = render_compact(
        &mut app,
        vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }],
    );
    frame(&mut app);
    assert!(!lw::widget_interaction_active(&app.ctx), "Escape clears the resize state");
    assert_tiles_pack(&app, &[4, 4, 4], "Escape restores the persisted widths");
    assert!(app.settings.launcher_widget_widths.is_empty(), "Escape does not persist");
    pointer_button(&mut app, Pos2::new(start.x + 4.0 * unit, start.y), false);
    frame(&mut app);
    assert!(app.settings.launcher_widget_widths.is_empty(), "releasing after Escape still persists nothing");
    let saved: Settings = app.store.load("settings.json");
    assert!(saved.launcher_widget_widths.is_empty());
}

#[test]
fn resize_coexists_with_body_click_dots_menu_and_edit_reorder() {
    // Card body click still opens its detail panel, including just outside the left handle strip.
    let mut app = widget_app(Widgets::new([Widget::Notes, Widget::RecentChats]));
    frame(&mut app);
    let rect = tile_rect(&app, Widget::Notes);
    click_compact(&mut app, Pos2::new(rect.min.x + 12.0, rect.center().y));
    frame(&mut app);
    assert_eq!(lw::hook(&app.ctx).unwrap().detail, Some(Widget::Notes), "body click outside the handle opens detail");

    // Dots menu still opens and keeps priority over the nearby right edge.
    let mut app = widget_app(Widgets::new([Widget::Notes, Widget::RecentChats]));
    frame(&mut app);
    let dots = dots_rect(&app, Widget::Notes);
    click_compact(&mut app, dots.center());
    frame(&mut app);
    let hook = lw::hook(&app.ctx).unwrap();
    assert_eq!(hook.menu.as_ref().and_then(|w| w.as_native()), Some(Widget::Notes), "dots open the widget menu");
    assert_tiles_pack(&app, &[6, 6], "clicking dots does not resize");
    assert!(app.settings.launcher_widget_widths.is_empty());

    // Edit-mode body drag still reorders.
    let mut app = widget_app(Widgets::new([Widget::Notes, Widget::Weather, Widget::RecentChats]));
    app.widget_runtime.edit = true;
    frame(&mut app);
    let (_, source) = begin_drag(&mut app, Widget::Notes);
    let target = tile_rect(&app, Widget::Weather).center();
    pointer_pos(&mut app, target);
    let hook = lw::hook(&app.ctx).unwrap();
    assert_eq!(hook.drag_ghost, Some(source));
    drag_release(&mut app, target);
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::Weather, Widget::Notes, Widget::RecentChats]);
    assert!(app.settings.launcher_widget_widths.is_empty(), "reordering does not create width overrides");

    // Pressing the resize edge in edit mode resizes instead of starting a reorder drag.
    let mut app = widget_app(Widgets::new([Widget::Notes, Widget::Weather, Widget::RecentChats]));
    app.widget_runtime.edit = true;
    frame(&mut app);
    let (_, start, unit) = begin_edge_resize(&mut app, Widget::Notes, 4, true);
    pointer_pos(&mut app, Pos2::new(start.x + 2.0 * unit, start.y));
    let hook = lw::hook(&app.ctx).unwrap();
    assert!(
        hook.drag_ghost.is_none() && hook.drag_lifted.is_none() && hook.drop_target.is_none(),
        "edge resize does not start a reorder drag"
    );
    assert_tiles_pack(&app, &[6, 4, 4], "edit-mode edge resize preview");
    let end = Pos2::new(start.x + 2.0 * unit, start.y);
    pointer_button(&mut app, end, false);
    frame(&mut app);
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::Notes, Widget::Weather, Widget::RecentChats], "order stays");
    assert_eq!(app.settings.launcher_widget_widths.get("notes"), Some(&6));
    assert!(lw::hook(&app.ctx).unwrap().detail.is_none(), "resizing in edit mode does not open detail");
}

#[test]
fn resize_state_clears_on_menu_query_removal_hide_and_widgets_reset() {
    // Open menu blocks the edge: the dismissing press must not start a resize.
    let mut app = widget_app(Widgets::new([Widget::Notes, Widget::RecentChats]));
    frame(&mut app);
    open_widget_menu(&mut app, Widget::Notes);
    let rect = tile_rect(&app, Widget::Notes);
    let edge = edge_handle_point(rect, true);
    pointer_pos(&mut app, edge);
    pointer_button(&mut app, edge, true);
    pointer_pos(&mut app, edge + Vec2::new(40.0, 0.0));
    assert_tiles_pack(&app, &[6, 6], "a press that dismisses the menu does not resize");
    assert!(app.settings.launcher_widget_widths.is_empty());
    pointer_button(&mut app, edge + Vec2::new(40.0, 0.0), false);
    frame(&mut app);

    // Typing a query clears an active resize without persisting.
    let mut app = widget_app(Widgets::new([Widget::Notes, Widget::Weather, Widget::RecentChats]));
    frame(&mut app);
    let (_, start, unit) = begin_edge_resize(&mut app, Widget::Notes, 4, true);
    pointer_pos(&mut app, Pos2::new(start.x + 4.0 * unit, start.y));
    assert!(lw::widget_interaction_active(&app.ctx));
    app.query = "tim".into();
    let _ = compact_texts(&mut app, vec![]);
    assert!(!lw::widget_interaction_active(&app.ctx), "typing clears the resize state");
    app.query.clear();
    let _ = compact_texts(&mut app, vec![]);
    assert_tiles_pack(&app, &[4, 4, 4], "query cleanup restores the persisted widths");
    assert!(app.settings.launcher_widget_widths.is_empty());

    // Removing a widget clears an active resize.
    begin_edge_resize(&mut app, Widget::Notes, 4, true);
    pointer_pos(&mut app, Pos2::new(start.x + 4.0 * unit, start.y));
    assert!(lw::widget_interaction_active(&app.ctx));
    app.apply_home_action(lw::HomeAction::RemoveWidget(Widget::RecentChats.into()));
    assert!(!lw::widget_interaction_active(&app.ctx), "removing a widget clears the resize state");
    assert!(app.settings.launcher_widget_widths.is_empty());

    // Hiding the launcher clears an active resize.
    let mut app = widget_app(Widgets::new([Widget::Notes, Widget::Weather, Widget::RecentChats]));
    frame(&mut app);
    let (_, start, unit) = begin_edge_resize(&mut app, Widget::Notes, 4, true);
    pointer_pos(&mut app, Pos2::new(start.x + 4.0 * unit, start.y));
    assert!(lw::widget_interaction_active(&app.ctx));
    app.hide();
    assert!(!lw::widget_interaction_active(&app.ctx), "hiding the launcher clears the resize state");
    assert!(app.settings.launcher_widget_widths.is_empty());

    // Resetting the Widgets tab clears both the widths and any stale resize state.
    let mut app = widget_app(Widgets::new([Widget::Notes, Widget::RecentChats]));
    app.settings.launcher_widget_widths = HashMap::from([("notes".to_string(), 8), ("recent_chats".to_string(), 6)]);
    frame(&mut app);
    let (_, start, unit) = begin_edge_resize(&mut app, Widget::Notes, 8, true);
    pointer_pos(&mut app, Pos2::new(start.x - 2.0 * unit, start.y));
    assert!(lw::widget_interaction_active(&app.ctx));
    assert!(app.reset_settings_tab(1), "Widgets tab reset");
    assert!(!lw::widget_interaction_active(&app.ctx), "resetting widgets clears the resize state");
    assert!(app.settings.launcher_widget_widths.is_empty(), "resetting widgets clears the width map");

    // Opening a menu while resizing cancels the preview and clears the state.
    let mut app = widget_app(Widgets::new([Widget::Notes, Widget::RecentChats]));
    frame(&mut app);
    let (_, start, unit) = begin_edge_resize(&mut app, Widget::Notes, 6, true);
    pointer_pos(&mut app, Pos2::new(start.x + 2.0 * unit, start.y));
    assert_tiles_pack(&app, &[8, 6], "preview before menu opens");
    lw::test_open_widget_menu(&app.ctx, Widget::Notes);
    frame(&mut app);
    assert!(lw::hook(&app.ctx).unwrap().resize_state.is_none(), "opening the menu clears the resize state");
    assert_tiles_pack(&app, &[6, 6], "opening the menu restores the persisted widths");
    assert!(app.settings.launcher_widget_widths.is_empty());
    assert!(lw::close_widget_menu(&app.ctx));
    frame(&mut app);
    assert!(!lw::widget_interaction_active(&app.ctx));

    // Leaving for Settings (where edit mode is toggled) clears an active resize too.
    let mut app = widget_app(Widgets::new([Widget::Notes, Widget::RecentChats]));
    frame(&mut app);
    let (_, start, unit) = begin_edge_resize(&mut app, Widget::Notes, 6, true);
    pointer_pos(&mut app, Pos2::new(start.x + 2.0 * unit, start.y));
    assert!(lw::widget_interaction_active(&app.ctx));
    app.apply_home_action(lw::HomeAction::OpenWidgetsSettings);
    assert!(!lw::widget_interaction_active(&app.ctx), "opening widget settings clears the resize state");
    assert!(app.settings.launcher_widget_widths.is_empty());
}

#[test]
fn menu_rows_order_disabled_states_and_clamped_anchor() {
    let mut app = rich_widget_app(Widgets::new([Widget::Weather, Widget::Activity, Widget::NowPlaying, Widget::MySchedule]), true);
    app.widget_runtime.calendar.started = true;
    app.widget_runtime.calendar.status = Some(AccessStatus::NotDetermined);
    frame(&mut app);
    open_widget_menu(&mut app, Widget::MySchedule);
    let hook = lw::hook(&app.ctx).unwrap();
    assert_eq!(hook.menu.as_ref().and_then(|w| w.as_native()), Some(Widget::MySchedule));
    let keys: Vec<&str> = hook.menu_items.iter().map(|(k, _, _)| k.as_str()).collect();
    assert_eq!(keys, vec!["open", "move_left", "move_right", "widget_settings", "hide", "manage"]);
    let items: Vec<(&str, bool)> = hook.menu_items.iter().map(|(k, _, e)| (k.as_str(), *e)).collect();
    assert_eq!(
        items,
        vec![("open", true), ("move_left", true), ("move_right", false), ("widget_settings", true), ("hide", true), ("manage", true),]
    );
    let menu_rect = hook.menu_rect.expect("menu rect hook");
    let dots = dots_rect(&app, Widget::MySchedule);
    let shell = hook.shell;
    assert!(shell.contains_rect(menu_rect), "menu stays inside the shell: {menu_rect:?} in {shell:?}");
    assert!(menu_rect.min.x >= shell.min.x + 8.0 && menu_rect.max.x <= shell.max.x - 8.0);
    assert!(menu_rect.min.y >= shell.min.y + 8.0 && menu_rect.max.y <= shell.max.y - 8.0);
    assert!(menu_rect.max.y <= dots.min.y - 8.0 + 0.01, "bottom-row dots flip the menu upward: {menu_rect:?} vs {dots:?}");

    // Small 3-widget shell: the menu clamps inside the window instead of clipping.
    let mut app = compact_app();
    frame(&mut app);
    open_widget_menu(&mut app, Widget::RecentCommand);
    let hook = lw::hook(&app.ctx).unwrap();
    let rect = hook.menu_rect.expect("menu rect");
    assert!(hook.shell.contains_rect(rect), "clamped inside the shell: {rect:?} in {:?}", hook.shell);
    assert!(rect.min.y >= hook.shell.min.y + 8.0 && rect.max.y <= hook.shell.max.y - 8.0);
    assert!(rect.min.x >= hook.shell.min.x + 8.0 && rect.max.x <= hook.shell.max.x - 8.0);
    let texts = compact_texts(&mut app, vec![]);
    for label in ["Open", "Move left", "Move right", "Hide widget", "Manage widgets…"] {
        assert!(has_text(&texts, label), "missing `{label}`: {texts:?}");
    }
}

#[test]
fn menu_open_matches_tile_body_actions_for_all_widgets() {
    // Recent command with nothing to run: Open is disabled and does nothing.
    let mut app = widget_app(Widgets::new([Widget::RecentCommand]));
    open_widget_menu(&mut app, Widget::RecentCommand);
    assert!(!menu_item(&app, "open").1, "Open is disabled without a recent command");
    let (open_rect, _) = menu_item(&app, "open");
    click_compact(&mut app, open_rect.center());
    assert!(matches!(app.view(), View::Root));

    // Recent command with an item runs it.
    let mut app = compact_app();
    app.frecency.record("builtin:timers", "", now_secs());
    app.rebuild();
    open_widget_menu(&mut app, Widget::RecentCommand);
    click_menu_item(&mut app, "open");
    assert!(matches!(app.view(), View::Timers), "Open runs the recent command: {:?}", app.view_title());

    // Now Playing: disabled media opens its config screen; enabled media opens the detail sheet.
    let mut app = compact_app();
    open_widget_menu(&mut app, Widget::NowPlaying);
    click_menu_item(&mut app, "open");
    assert!(matches!(app.view(), View::WidgetConfig { reference } if *reference == WidgetRef::Native(Widget::NowPlaying)));
    let mut app = playing_app(PlayState::Playing);
    open_widget_menu(&mut app, Widget::NowPlaying);
    click_menu_item(&mut app, "open");
    assert_eq!(lw::hook(&app.ctx).unwrap().detail, Some(Widget::NowPlaying));

    // Weather: unconfigured opens its config screen; configured opens the detail sheet.
    let mut app = widget_app(Widgets::new([Widget::Weather]));
    open_widget_menu(&mut app, Widget::Weather);
    click_menu_item(&mut app, "open");
    assert!(matches!(app.view(), View::WidgetConfig { reference } if *reference == WidgetRef::Native(Widget::Weather)));
    let mut app = widget_app(Widgets::new([Widget::Weather]));
    app.settings.weather = madrid_config(TemperatureUnit::Celsius);
    app.widget_runtime.weather.weather = Some(weather_fixture(1_700_000_000, TemperatureUnit::Celsius));
    open_widget_menu(&mut app, Widget::Weather);
    click_menu_item(&mut app, "open");
    assert_eq!(lw::hook(&app.ctx).unwrap().detail, Some(Widget::Weather));

    // Every other widget opens its detail sheet.
    for widget in [Widget::Activity, Widget::Notes, Widget::RecentChats, Widget::MySchedule, Widget::NextEvent, Widget::Markets] {
        let mut app = widget_app(Widgets::new([widget]));
        app.widget_runtime.calendar.started = true;
        app.widget_runtime.calendar.status = Some(AccessStatus::Authorized);
        app.widget_runtime.calendar.events_loaded = true;
        open_widget_menu(&mut app, widget);
        click_menu_item(&mut app, "open");
        assert_eq!(lw::hook(&app.ctx).unwrap().detail, Some(widget), "Open opens the detail for {widget:?}");
    }
}

#[test]
fn every_widget_menu_exposes_settings_that_opens_its_config_screen() {
    for widget in Widget::ALL {
        let mut app = widget_app(Widgets::new([widget]));
        app.widget_runtime.calendar.started = true;
        app.widget_runtime.calendar.status = Some(AccessStatus::NotDetermined);
        open_widget_menu(&mut app, widget);
        assert!(
            lw::hook(&app.ctx).unwrap().menu_items.iter().any(|(k, _, e)| k == "widget_settings" && *e),
            "{widget:?} exposes an enabled widget settings row"
        );
        notion_io::take_opened();
        click_menu_item(&mut app, "widget_settings");
        assert!(
            matches!(app.view(), View::WidgetConfig { reference } if *reference == WidgetRef::Native(widget)),
            "{widget:?} settings opens its config screen: {:?}",
            app.view_title()
        );
        assert_eq!(notion_io::take_opened(), Vec::<String>::new(), "the menu never opens a Settings tab or System Settings directly");
        assert!(app.widget_runtime.detail.is_none(), "{widget:?}: stale detail state cleared");
        assert_eq!(app.window_height(), ui::HEIGHT, "config screen uses the full window");
        assert!(!app.compact_home(), "config screen is not the compact home");
        // Esc returns to the root compact home.
        let _ = render_compact(
            &mut app,
            vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }],
        );
        frame(&mut app);
        assert!(matches!(app.view(), View::Root), "{widget:?}: Esc returns to root");
        assert!(app.compact_home());
        let _ = std::fs::remove_dir_all(&app.store.root);
    }
}

#[test]
fn menu_escape_and_outside_click_close_and_return_focus_to_dots() {
    let mut app = compact_app();
    frame(&mut app);
    open_widget_menu(&mut app, Widget::Activity);
    assert!(lw::hook(&app.ctx).unwrap().menu.is_some());
    let _ = render_compact(
        &mut app,
        vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }],
    );
    frame(&mut app);
    assert!(lw::hook(&app.ctx).unwrap().menu.is_none(), "Escape closes the menu");
    let dots_id = Id::new(("widget-dots", 1usize, Widget::Activity));
    assert!(app.ctx.memory(|m| m.has_focus(dots_id)), "focus returns to the dots button");

    open_widget_menu(&mut app, Widget::Activity);
    assert!(lw::hook(&app.ctx).unwrap().menu.is_some());
    click_compact(&mut app, Pos2::new(400.0, 290.0));
    frame(&mut app);
    assert!(lw::hook(&app.ctx).unwrap().menu.is_none(), "clicking outside closes the menu");
    assert!(
        app.ctx.memory(|m| m.has_focus(dots_id)),
        "focus returns to the dots button after outside click (focused={:?}, want={:?})",
        app.ctx.memory(|m| m.focused()),
        dots_id
    );
}

#[test]
fn hiding_the_last_widget_from_its_menu_leaves_edit_mode_and_no_header_edit_action() {
    let mut app = widget_app(Widgets::new([Widget::Notes]));
    app.widget_runtime.edit = true;
    frame(&mut app);
    open_widget_menu(&mut app, Widget::Notes);
    click_menu_item(&mut app, "hide");
    assert!(app.settings.launcher_widgets.is_empty());
    assert!(!app.widget_runtime.edit, "edit mode is turned off when no tiles remain");
    let saved: Settings = app.store.load("settings.json");
    assert!(saved.launcher_widgets.is_empty());
    frame(&mut app);
    let texts = compact_texts(&mut app, vec![]);
    assert!(
        !has_text(&texts, "Done") && !has_text(&texts, "Edit widgets") && !has_text(&texts, "Manage widgets…"),
        "empty shell offers no header edit action: {texts:?}"
    );
    assert!(has_text(&texts, "0 of 4"), "usage pill reflects the empty list: {texts:?}");
    let labels = accessibility_labels(&mut app);
    assert!(!labels.iter().any(|l| l == "Edit widgets" || l == "Done"), "no stale header edit node: {labels:?}");
}

#[test]
fn menu_and_drag_copy_is_translated_in_every_language() {
    use ferrocast_core::i18n::{take_misses, with_language, Lang};
    for lang in Lang::ALL.into_iter().filter(|l| *l != Lang::En) {
        with_language(lang, || {
            let mut app = widget_app(Widgets::new([Widget::Weather, Widget::Notes]));
            app.settings.weather = madrid_config(TemperatureUnit::Celsius);
            app.widget_runtime.weather.weather = Some(weather_fixture(1_700_000_000, TemperatureUnit::Celsius));
            app.widget_runtime.edit = true;
            let _ = take_misses();
            frame(&mut app);
            open_widget_menu(&mut app, Widget::Weather);
            let misses: Vec<String> = take_misses()
                .into_iter()
                .filter(|m| !matches!(m.as_str(), "Ferrocast" | "Notion" | "Obsidian") && !m.starts_with("http"))
                .collect();
            assert!(misses.is_empty(), "{lang:?} widget menu/drag strings without translation: {misses:?}");
        });
    }
    with_language(Lang::Es, || {
        let mut app = widget_app(Widgets::new([Widget::Weather]));
        app.settings.weather = madrid_config(TemperatureUnit::Celsius);
        app.widget_runtime.weather.weather = Some(weather_fixture(1_700_000_000, TemperatureUnit::Celsius));
        app.widget_runtime.edit = true;
        open_widget_menu(&mut app, Widget::Weather);
        let texts = compact_texts(&mut app, vec![]);
        for label in ["Abrir", "Ajustes del widget…", "Ocultar widget", "Gestionar widgets…", "Mover a la izquierda", "Mover a la derecha"]
        {
            assert!(has_text(&texts, label), "Spanish menu missing `{label}`: {texts:?}");
        }
        assert!(has_text(&texts, "Modo edición · arrastra una tarjeta o usa sus botones de mover para reordenar · Esc sale"), "{texts:?}");
    });
}

fn save_widget_shot(dir: &std::path::Path, name: &str, app: &mut App, dark: bool, height: f32) {
    app.ctx.set_theme(if dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
    app.ctx.set_pixels_per_point(2.0);
    crate::fonts::load_blocking(&app.ctx, false, crate::fonts::SYSTEM_FONT);
    let mut shot = super::shots::Shot::new();
    let size = Vec2::new(ui::WIDTH, height);
    let bg = if dark { Color32::from_gray(40) } else { Color32::from_gray(222) };
    for _ in 0..24 {
        shot.frame(app, size, false, bg);
    }
    let img = shot.frame(app, size, true, bg).expect("painted frame");
    img.save(dir.join(format!("{name}-{}.png", if dark { "dark" } else { "light" }))).unwrap();
}

#[test]
fn launcher_widget_shots() {
    let Some(dir) = super::shots::dir() else { return };
    let widgets = Widgets::new([Widget::RecentCommand, Widget::NowPlaying, Widget::Weather, Widget::MySchedule]);
    let shell_h = lw::shell_height(&legacy_widths(4));
    for dark in [true, false] {
        let mut app = rich_widget_app(widgets.clone(), dark);
        save_widget_shot(&dir, "launcher", &mut app, dark, shell_h);
    }
    for dark in [true, false] {
        let mut edit = rich_widget_app(widgets.clone(), dark);
        edit.widget_runtime.edit = true;
        save_widget_shot(&dir, "launcher-edit", &mut edit, dark, shell_h);
    }
    for dark in [true, false] {
        let mut typing = rich_widget_app(widgets.clone(), dark);
        typing.query = "tim".into();
        save_widget_shot(&dir, "launcher-typing", &mut typing, dark, ui::HEIGHT);
    }
    for dark in [true, false] {
        let mut menu = rich_widget_app(widgets.clone(), dark);
        frame(&mut menu);
        lw::test_open_widget_menu(&menu.ctx, Widget::Weather);
        save_widget_shot(&dir, "launcher-menu", &mut menu, dark, shell_h);

        let mut drag = rich_widget_app(widgets.clone(), dark);
        drag.widget_runtime.edit = true;
        frame(&mut drag);
        let hook = lw::hook(&drag.ctx).unwrap();
        let source = hook.tiles.iter().find(|(w, _)| *w == Widget::RecentCommand).unwrap().1;
        let target = hook.tiles.iter().find(|(w, _)| *w == Widget::Weather).unwrap().1;
        let grab_offset = source.center() - source.min;
        let target_index = widgets.iter().position(|w| *w == Widget::Weather).unwrap();
        lw::test_drag_preview(&drag.ctx, Widget::RecentCommand, 0, grab_offset, target.center(), target_index);
        save_widget_shot(&dir, "launcher-drag", &mut drag, dark, shell_h);
    }
    for (name, widget) in [("detail-weather", Widget::Weather), ("detail-schedule", Widget::MySchedule)] {
        let mut app = rich_widget_app(widgets.clone(), true);
        app.widget_runtime.detail = Some(widget);
        save_widget_shot(&dir, name, &mut app, true, ui::HEIGHT);
    }
    for dark in [true, false] {
        let mut markets = rich_widget_app(Widgets::new([Widget::Markets]), dark);
        save_widget_shot(&dir, "launcher-markets", &mut markets, dark, lw::shell_height(&legacy_widths(1)));
    }
    for dark in [true, false] {
        let mut app = rich_widget_app(Widgets::new([Widget::Markets]), dark);
        app.widget_runtime.detail = Some(Widget::Markets);
        save_widget_shot(&dir, "detail-markets", &mut app, dark, ui::HEIGHT);
    }
}

// ---- T5: redesigned widget detail sheets

#[test]
fn weather_detail_hero_hourly_cards_settings_and_state_cards() {
    use ferrocast_core::weather::WeatherError;
    let now = 1_700_000_000;
    let mut app = widget_app(Widgets::new([Widget::Weather]));
    app.settings.weather = madrid_config(TemperatureUnit::Fahrenheit);
    app.widget_runtime.weather.weather = Some(weather_fixture(now, TemperatureUnit::Fahrenheit));
    app.widget_runtime.weather.error = Some(WeatherError::Offline);
    open_detail(&mut app, Widget::Weather);
    let d = compact_details(&mut app, vec![]);
    let texts = compact_texts(&mut app, vec![]);
    for want in [
        "22°F",
        "Partly cloudy",
        "Madrid",
        "High 41°",
        "Low 18°",
        "Could not refresh · showing cached weather",
        "Weather settings",
        "Next 24 hours",
    ] {
        assert!(has_text(&texts, want), "weather hero missing `{want}`: {texts:?}");
    }
    assert!(has_text(&texts, "23:13"), "hero hourly time uses city timezone");
    let hook = lw::hook(&app.ctx).unwrap();
    assert_eq!(hook.detail_hourly.len(), 24, "24 hourly glass cards");
    let first = hook.detail_hourly[0];
    let second = hook.detail_hourly[1];
    let max_stroke_alpha =
        |rect: Rect| d.rects.iter().filter(|r| r.rect == rect && r.stroke.width > 0.0).map(|r| r.stroke.color.a()).max().unwrap_or(0);
    assert!(
        max_stroke_alpha(first) > max_stroke_alpha(second),
        "first hourly card gets the accent rim: {} vs {}",
        max_stroke_alpha(first),
        max_stroke_alpha(second)
    );
    let settings = detail_row(&app, "weather-settings");
    let next24 = detail_text_rect(&d, "Next 24 hours");
    assert!(settings.max.y < next24.min.y, "Weather settings sits in the hero, not below 24 hours: {settings:?} vs {next24:?}");

    // Empty hourly forecast keeps its existing copy.
    app.widget_runtime.weather.weather.as_mut().unwrap().hourly.clear();
    frame(&mut app);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "No hourly forecast"), "{texts:?}");
    assert!(lw::hook(&app.ctx).unwrap().detail_hourly.is_empty());

    // Loading, error and unconfigured states are designed state cards with their actions.
    let mut loading = widget_app(Widgets::new([Widget::Weather]));
    loading.settings.weather = madrid_config(TemperatureUnit::Celsius);
    loading.widget_runtime.weather.loading = true;
    open_detail(&mut loading, Widget::Weather);
    let texts = compact_texts(&mut loading, vec![]);
    assert!(has_text(&texts, "Loading weather…"), "{texts:?}");
    let hook = lw::hook(&loading.ctx).unwrap();
    assert!(hook.detail_state.is_some(), "loading weather is a state card");
    assert!(has_detail_row(&loading, "weather-settings"));
    click_detail(&mut loading, "weather-settings");
    assert!(
        matches!(loading.view(), View::WidgetConfig { reference } if *reference == WidgetRef::Native(Widget::Weather)),
        "weather detail settings opens the Weather config screen"
    );

    let mut unconfigured = widget_app(Widgets::new([Widget::Weather]));
    unconfigured.settings.weather = WeatherConfig { city: "Nowhere".into(), location: None, unit: TemperatureUnit::Celsius };
    unconfigured.widget_runtime.detail = Some(Widget::Weather);
    frame(&mut unconfigured);
    let texts = compact_texts(&mut unconfigured, vec![]);
    assert!(has_text(&texts, "Save the city in this widget's settings to load the weather"), "{texts:?}");
    assert!(lw::hook(&unconfigured.ctx).unwrap().detail_state.is_some());
    assert!(has_detail_row(&unconfigured, "weather-settings"));
}

#[test]
fn now_playing_detail_hero_controls_and_state_cards() {
    let mut app = playing_app(PlayState::Playing);
    app.settings.launcher_widgets = Widgets::new([Widget::NowPlaying]);
    frame(&mut app);
    open_detail(&mut app, Widget::NowPlaying);
    let texts = compact_texts(&mut app, vec![]);
    for want in ["Song", "Band", "Record", "Playing", "0:10", "3:20"] {
        assert!(has_text(&texts, want), "now playing hero missing `{want}`: {texts:?}");
    }
    let hook = lw::hook(&app.ctx).unwrap();
    let art = hook.detail_artwork.expect("large hero artwork");
    assert!(art.width() >= 130.0 && art.height() >= 130.0, "large glowing artwork: {art:?}");
    let (bar, frac) = hook.detail_progress.expect("gradient progress bar");
    assert!((frac - 0.05).abs() < 0.001, "progress fraction: {frac}");
    assert!(bar.width() > 200.0 && bar.height() < 8.0, "progress bar geometry: {bar:?}");
    let prev = detail_row(&app, "play-prev");
    let play = detail_row(&app, "play-pause");
    let next = detail_row(&app, "play-next");
    assert!(play.width() > prev.width() && play.width() > next.width(), "play/pause is the large accent control");
    let d = compact_details(&mut app, vec![]);
    assert!(
        d.circles.iter().any(|(c, r)| (c.x - play.center().x).abs() < 0.6 && (c.y - play.center().y).abs() < 0.6 && (r - 24.0).abs() < 0.6),
        "play/pause draws the large circular control: {:?}",
        d.circles
    );
    for (key, size) in [("play-prev", prev), ("play-pause", play), ("play-next", next)] {
        assert!(has_detail_row(&app, key), "missing key {key}");
        assert!(hook.detail_panel.unwrap().contains_rect(size));
    }

    let mut paused = playing_app(PlayState::Paused);
    paused.settings.launcher_widgets = Widgets::new([Widget::NowPlaying]);
    frame(&mut paused);
    open_detail(&mut paused, Widget::NowPlaying);
    assert!(has_text(&compact_texts(&mut paused, vec![]), "Paused"));

    // Disabled media shows a designed state card with the settings action.
    let mut disabled = widget_app(Widgets::new([Widget::NowPlaying]));
    disabled.widget_runtime.detail = Some(Widget::NowPlaying);
    frame(&mut disabled);
    let texts = compact_texts(&mut disabled, vec![]);
    assert!(has_text(&texts, "Enable Now playing in this widget's settings to control the track here"), "{texts:?}");
    assert!(lw::hook(&disabled.ctx).unwrap().detail_state.is_some(), "disabled media is a state card");
    assert!(!has_detail_row(&disabled, "play-pause"));
    assert!(has_detail_row(&disabled, "media-settings"));
    click_detail(&mut disabled, "media-settings");
    assert!(
        matches!(disabled.view(), View::WidgetConfig { reference } if *reference == WidgetRef::Native(Widget::NowPlaying)),
        "now playing detail settings opens the Now Playing config screen"
    );
    assert!(disabled.widget_runtime.detail.is_none());

    // Enabled with nothing playing keeps its empty state card and no transport controls.
    let mut idle = widget_app(Widgets::new([Widget::NowPlaying]));
    idle.settings.now_playing = true;
    idle.widget_runtime.detail = Some(Widget::NowPlaying);
    frame(&mut idle);
    let texts = compact_texts(&mut idle, vec![]);
    assert!(has_text(&texts, "Nothing playing"), "{texts:?}");
    let hook = lw::hook(&idle.ctx).unwrap();
    assert!(hook.detail_state.is_some());
    assert!(!has_detail_row(&idle, "play-pause") && !has_detail_row(&idle, "media-settings"));
}

#[test]
fn schedule_detail_day_cards_metadata_and_meeting_actions() {
    use chrono::Local;
    let today = Local::now().date_naive();
    let tomorrow = today.succ_opt().unwrap();
    let now = local_ts(today, 12, 0);
    let mut timed =
        event_fixture("today", "Design review", local_ts(today, 15, 0), local_ts(today, 16, 0), Some("https://meet.example/ok"));
    timed.location = Some("Room 2".into());
    timed.calendar = Some("Work".into());
    let tomorrow_event = event_fixture("tom", "Planning", local_ts(tomorrow, 10, 0), local_ts(tomorrow, 11, 0), None);
    let all_day =
        CalendarEvent { all_day: true, ..event_fixture("allday", "Offsite", local_ts(today, 0, 0), local_ts(today, 23, 59), None) };
    let mut app = widget_app(Widgets::new([Widget::MySchedule]));
    freeze_home_now(&mut app, now);
    app.widget_runtime.calendar.started = true;
    app.widget_runtime.calendar.status = Some(AccessStatus::Authorized);
    app.widget_runtime.calendar.events_loaded = true;
    app.widget_runtime.calendar.events = vec![timed, tomorrow_event, all_day];
    open_detail(&mut app, Widget::MySchedule);
    let texts = compact_texts(&mut app, vec![]);
    for want in ["Today", "Tomorrow", "All day", "Room 2", "Work", "Design review", "Planning", "Offsite", "Join meeting"] {
        assert!(has_text(&texts, want), "schedule detail missing `{want}`: {texts:?}");
    }
    let hook = lw::hook(&app.ctx).unwrap();
    let has_key = |key: &str| hook.detail_rows.iter().any(|(k, _)| k == key);
    assert!(has_key("event:today") && has_key("event:tom") && has_key("event:allday"), "event card hooks: {:?}", hook.detail_rows);
    assert!(has_key("meeting:today"), "safe meeting action inside the event card");
    assert!(!has_key("meeting:tom"), "no meeting action without a safe URL");
    let today_row = detail_row(&app, "event:today");
    let tomorrow_row = detail_row(&app, "event:tom");
    assert!(today_row.max.y < tomorrow_row.min.y, "day sections stack in chronological order");
    notion_io::take_opened();
    click_detail(&mut app, "meeting:today");
    assert_eq!(notion_io::take_opened(), vec!["https://meet.example/ok".to_string()]);

    // Gate/empty/loading states share the centered state card design.
    let mut empty = widget_app(Widgets::new([Widget::MySchedule]));
    freeze_home_now(&mut empty, now);
    empty.widget_runtime.calendar.started = true;
    empty.widget_runtime.calendar.status = Some(AccessStatus::Authorized);
    empty.widget_runtime.calendar.events_loaded = true;
    open_detail(&mut empty, Widget::MySchedule);
    assert!(has_text(&compact_texts(&mut empty, vec![]), "No upcoming events"));
    assert!(lw::hook(&empty.ctx).unwrap().detail_state.is_some());

    let mut loading = widget_app(Widgets::new([Widget::MySchedule]));
    freeze_home_now(&mut loading, now);
    loading.widget_runtime.calendar.started = true;
    loading.widget_runtime.calendar.status = Some(AccessStatus::Authorized);
    loading.widget_runtime.calendar.events_loading = true;
    open_detail(&mut loading, Widget::MySchedule);
    assert!(has_text(&compact_texts(&mut loading, vec![]), "Loading…"));
    assert!(lw::hook(&loading.ctx).unwrap().detail_state.is_some());
}

#[test]
fn next_event_detail_hero_keys_countdown_and_states() {
    use chrono::Local;
    let today = Local::now().date_naive();
    let now = local_ts(today, 12, 0);
    let mut event =
        event_fixture("next", "Design review", local_ts(today, 15, 0), local_ts(today, 16, 0), Some("https://meet.example/next"));
    event.location = Some("Room 2".into());
    event.calendar = Some("Work".into());
    let mut app = widget_app(Widgets::new([Widget::NextEvent]));
    freeze_home_now(&mut app, now);
    app.widget_runtime.calendar.started = true;
    app.widget_runtime.calendar.status = Some(AccessStatus::Authorized);
    app.widget_runtime.calendar.events_loaded = true;
    app.widget_runtime.calendar.events = vec![event];
    open_detail(&mut app, Widget::NextEvent);
    let texts = compact_texts(&mut app, vec![]);
    for want in ["Design review", "15:00–16:00 · in 3 h", "Today", "Room 2", "Work", "Join meeting"] {
        assert!(has_text(&texts, want), "next event hero missing `{want}`: {texts:?}");
    }
    assert!(has_detail_row(&app, "event:next") && has_detail_row(&app, "meeting:next"));
    notion_io::take_opened();
    click_detail(&mut app, "meeting:next");
    assert_eq!(notion_io::take_opened(), vec!["https://meet.example/next".to_string()]);

    // Unsafe links get no Join action.
    let mut unsafe_app = widget_app(Widgets::new([Widget::NextEvent]));
    freeze_home_now(&mut unsafe_app, now);
    unsafe_app.widget_runtime.calendar.started = true;
    unsafe_app.widget_runtime.calendar.status = Some(AccessStatus::Authorized);
    unsafe_app.widget_runtime.calendar.events_loaded = true;
    let mut unsafe_event = event_fixture("u", "Standup", now - 120, now + 600, Some("javascript:alert(1)"));
    unsafe_event.title = "Standup".into();
    unsafe_app.widget_runtime.calendar.events = vec![unsafe_event];
    open_detail(&mut unsafe_app, Widget::NextEvent);
    let texts = compact_texts(&mut unsafe_app, vec![]);
    assert!(texts.iter().any(|(t, _)| t.contains(&tr("Now").into_owned())), "ongoing event shows Now: {texts:?}");
    assert!(!has_detail_row(&unsafe_app, "meeting:u"), "unsafe meeting URL gets no action");

    let mut empty = widget_app(Widgets::new([Widget::NextEvent]));
    freeze_home_now(&mut empty, now);
    empty.widget_runtime.calendar.started = true;
    empty.widget_runtime.calendar.status = Some(AccessStatus::Authorized);
    empty.widget_runtime.calendar.events_loaded = true;
    open_detail(&mut empty, Widget::NextEvent);
    assert!(has_text(&compact_texts(&mut empty, vec![]), "No upcoming events"));
    assert!(lw::hook(&empty.ctx).unwrap().detail_state.is_some());

    let mut denied = widget_app(Widgets::new([Widget::NextEvent]));
    denied.widget_runtime.calendar.started = true;
    denied.widget_runtime.calendar.status = Some(AccessStatus::Denied);
    open_detail(&mut denied, Widget::NextEvent);
    let texts = compact_texts(&mut denied, vec![]);
    assert!(has_text(&texts, "Calendar access is denied"), "{texts:?}");
    assert!(lw::hook(&denied.ctx).unwrap().detail_state.is_some());
    assert!(has_detail_row(&denied, "calendar-settings") && has_detail_row(&denied, "calendar-retry"));
}

#[test]
fn notes_and_chats_detail_cards_open_and_empty_states() {
    let mut notes = widget_app(Widgets::new([Widget::Notes]));
    notes.notes = vec![note_fixture("p1", "Pinned note", 10, Some(5)), note_fixture("r1", "Recent note", 200, None)];
    open_detail(&mut notes, Widget::Notes);
    let texts = compact_texts(&mut notes, vec![]);
    for want in ["Pinned", "Recent", "Pinned note", "Recent note"] {
        assert!(has_text(&texts, want), "{texts:?}");
    }
    assert!(detail_row(&notes, "note:p1").width() > 500.0 && detail_row(&notes, "note:r1").width() > 500.0, "glass cards span the sheet");

    let mut empty_notes = widget_app(Widgets::new([Widget::Notes]));
    open_detail(&mut empty_notes, Widget::Notes);
    let texts = compact_texts(&mut empty_notes, vec![]);
    assert!(has_text(&texts, "No notes yet"), "{texts:?}");
    assert!(lw::hook(&empty_notes.ctx).unwrap().detail_state.is_some(), "empty notes is a state card");
    assert!(has_detail_row(&empty_notes, "open-notes"));
    click_detail(&mut empty_notes, "open-notes");
    assert!(lw::hook(&empty_notes.ctx).unwrap().detail.is_none(), "Open Notes action remains wired");

    let mut chats = widget_app(Widgets::new([Widget::RecentChats]));
    let now = now_secs();
    freeze_home_now(&mut chats, now);
    chats.chats = vec![chat_fixture("c-new", "Newer chat", now - 120)];
    open_detail(&mut chats, Widget::RecentChats);
    let texts = compact_texts(&mut chats, vec![]);
    assert!(has_text(&texts, "Newer chat"), "{texts:?}");
    assert!(texts.iter().any(|(t, _)| t == "2 min ago"), "relative updated time on the chat card: {texts:?}");
    assert!(detail_row(&chats, "chat:c-new").width() > 500.0);

    let mut empty_chats = widget_app(Widgets::new([Widget::RecentChats]));
    open_detail(&mut empty_chats, Widget::RecentChats);
    assert!(has_text(&compact_texts(&mut empty_chats, vec![]), "No recent chats"));
    assert!(lw::hook(&empty_chats.ctx).unwrap().detail_state.is_some());
}

#[test]
fn activity_detail_ring_days_and_zero_state() {
    let mut app = widget_app(Widgets::new([Widget::Activity]));
    let now = now_secs();
    freeze_home_now(&mut app, now);
    let day = 86_400i64;
    for (id, ago) in [("builtin:settings", 0), ("builtin:about", 2 * day), ("builtin:quit", 6 * day)] {
        app.frecency.record(id, "", now - ago);
    }
    app.rebuild();
    open_detail(&mut app, Widget::Activity);
    let d = compact_details(&mut app, vec![]);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "3 of 7 days"), "{texts:?}");
    assert!(has_text(&texts, "Last 7 days"), "{texts:?}");
    let hook = lw::hook(&app.ctx).unwrap();
    let (ring, fraction) = hook.detail_ring.expect("large activity ring");
    assert!(ring.width() > 100.0, "detail ring is scaled up: {ring:?}");
    assert!((fraction - 3.0 / 7.0).abs() < 0.001);
    assert_eq!(hook.detail_days.len(), 7, "seven day cells");
    let active_cells = hook
        .detail_days
        .iter()
        .filter(|cell| d.rects.iter().any(|r| r.rect == **cell && r.stroke.width > 0.0 && r.stroke.color.a() > 60))
        .count();
    assert_eq!(active_cells, 3, "three recorded days are accented, four inactive");

    let mut zero = compact_app();
    zero.settings.launcher_widgets = Widgets::new([Widget::Activity]);
    zero.frecency = Default::default();
    zero.rebuild();
    open_detail(&mut zero, Widget::Activity);
    let texts = compact_texts(&mut zero, vec![]);
    assert!(has_text(&texts, "0 of 7 days"), "{texts:?}");
    assert!(has_text(&texts, "No activity recorded in the last 7 days"), "{texts:?}");
    let hook = lw::hook(&zero.ctx).unwrap();
    assert_eq!(hook.detail_days.len(), 7);
    assert!(hook.detail_state.is_some(), "zero activity adds the explanatory state card");
}

#[test]
fn detail_back_and_escape_close_and_header_geometry() {
    let mut app = rich_widget_app(Widgets::new([Widget::Notes]), true);
    open_detail(&mut app, Widget::Notes);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Back") && has_text(&texts, "Notes"), "{texts:?}");
    let hook = lw::hook(&app.ctx).unwrap();
    let panel = hook.detail_panel.unwrap();
    let back = detail_row(&app, "back");
    assert!(panel.contains_rect(back), "Back pill sits inside the sheet header: {back:?} vs {panel:?}");
    assert!(back.min.x <= panel.min.x + 20.0 && back.min.y <= panel.min.y + 30.0, "Back pill at the sheet top-left");

    click_detail(&mut app, "back");
    assert!(lw::hook(&app.ctx).unwrap().detail.is_none(), "Back closes the detail");

    open_detail(&mut app, Widget::Notes);
    let _ = render_compact(
        &mut app,
        vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }],
    );
    frame(&mut app);
    assert!(lw::hook(&app.ctx).unwrap().detail.is_none(), "Escape closes the detail");
}

#[test]
fn detail_screens_render_in_dark_and_light_with_glass_cards() {
    for dark in [true, false] {
        for widget in [
            Widget::Notes,
            Widget::RecentChats,
            Widget::Weather,
            Widget::MySchedule,
            Widget::NextEvent,
            Widget::NowPlaying,
            Widget::Activity,
            Widget::Markets,
        ] {
            let mut app = rich_widget_app(Widgets::new([widget]), dark);
            open_detail(&mut app, widget);
            let d = compact_details(&mut app, vec![]);
            let texts = compact_texts(&mut app, vec![]);
            let hook = lw::hook(&app.ctx).unwrap();
            let panel = hook.detail_panel.expect("detail panel");
            assert!(has_text(&texts, "Back"), "dark={dark} {widget:?}: Back pill");
            assert!(has_text(&texts, lw::widget_label(widget)), "dark={dark} {widget:?}: header title");
            for (key, r) in &hook.detail_rows {
                assert!(panel.contains_rect(*r), "dark={dark} {widget:?}: row `{key}` outside sheet: {r:?} vs {panel:?}");
            }
            assert!(d.rects.iter().any(|r| r.rect == panel && r.fill.a() > 200), "dark={dark} {widget:?}: glass sheet fill");
            assert!(d.rects.iter().any(|r| r.rect == panel && r.stroke.width > 0.0), "dark={dark} {widget:?}: sheet rim stroke");
        }
    }
}

#[test]
fn detail_sheet_copy_is_complete_in_all_seven_languages() {
    use ferrocast_core::i18n::{take_misses, tr_in, with_language, Lang};
    const KEYS: &[&str] = &[
        "No activity recorded in the last 7 days",
        "Last 7 days",
        "Next 24 hours",
        "Weather settings",
        "Join meeting",
        "Playing",
        "Paused",
        "No notes yet",
        "Open Notes",
        "No recent chats",
        "Recent chats",
        "Pinned",
        "Recent",
        "All day",
        "Today",
        "Tomorrow",
        "Enable Now playing in this widget's settings to control the track here",
        "Nothing playing",
        "High {n}°",
        "Low {n}°",
        "{n} of 7 days",
        "No hourly forecast",
    ];
    for lang in Lang::ALL {
        for key in KEYS {
            let translated = tr_in(key, lang);
            if lang == Lang::En {
                assert_eq!(translated.as_ref(), *key, "English source key");
            } else {
                assert_ne!(translated.as_ref(), *key, "{lang:?} missing {key:?}");
            }
        }
        if lang == Lang::En {
            continue;
        }
        with_language(lang, || {
            let _ = take_misses();
            let mut app = rich_widget_app(Widgets::new([Widget::Weather, Widget::Notes, Widget::RecentChats, Widget::NowPlaying]), false);
            for widget in [
                Widget::Weather,
                Widget::NowPlaying,
                Widget::MySchedule,
                Widget::NextEvent,
                Widget::Notes,
                Widget::RecentChats,
                Widget::Activity,
            ] {
                app.widget_runtime.detail = Some(widget);
                let _ = render_compact(&mut app, vec![]);
            }
            // Empty and media states.
            app.notes.clear();
            app.chats.clear();
            app.widget_runtime.detail = Some(Widget::Notes);
            let _ = render_compact(&mut app, vec![]);
            app.widget_runtime.detail = Some(Widget::RecentChats);
            let _ = render_compact(&mut app, vec![]);
            app.widget_runtime.detail = Some(Widget::Activity);
            app.frecency = Default::default();
            app.settings.now_playing = false;
            app.widget_runtime.detail = Some(Widget::NowPlaying);
            let _ = render_compact(&mut app, vec![]);
            // Weather loading/error/unconfigured/empty-hourly states.
            app.widget_runtime.detail = Some(Widget::Weather);
            app.widget_runtime.weather.loading = true;
            app.widget_runtime.weather.weather = None;
            let _ = render_compact(&mut app, vec![]);
            app.widget_runtime.weather.loading = false;
            app.widget_runtime.weather.error = Some(WeatherError::Offline);
            let _ = render_compact(&mut app, vec![]);
            app.widget_runtime.weather.error = None;
            let mut empty_hourly = weather_fixture(1_700_000_000, TemperatureUnit::Celsius);
            empty_hourly.hourly.clear();
            app.widget_runtime.weather.weather = Some(empty_hourly);
            let _ = render_compact(&mut app, vec![]);
            app.settings.weather = WeatherConfig::default();
            app.widget_runtime.weather.weather = None;
            let _ = render_compact(&mut app, vec![]);
            // Calendar gate/empty/hero states with a safe meeting link.
            app.widget_runtime.detail = Some(Widget::MySchedule);
            app.widget_runtime.calendar.started = true;
            app.widget_runtime.calendar.status = Some(AccessStatus::NotDetermined);
            let _ = render_compact(&mut app, vec![]);
            app.widget_runtime.calendar.status = Some(AccessStatus::Denied);
            let _ = render_compact(&mut app, vec![]);
            app.widget_runtime.calendar.status = Some(AccessStatus::Authorized);
            app.widget_runtime.calendar.events_loaded = true;
            app.widget_runtime.calendar.events.clear();
            let _ = render_compact(&mut app, vec![]);
            let now = 1_700_000_000;
            app.ctx.data_mut(|d| d.insert_temp(Id::new("widget-now"), now));
            let meeting = event_fixture("meet", "Event", now + 3600, now + 7200, Some("https://meet.example/x"));
            app.widget_runtime.calendar.events = vec![meeting];
            app.widget_runtime.detail = Some(Widget::NextEvent);
            let _ = render_compact(&mut app, vec![]);
            app.widget_runtime.markets.snapshot = Some(markets_snapshot(1_700_000_000));
            app.widget_runtime.detail = Some(Widget::Markets);
            let _ = render_compact(&mut app, vec![]);
            let misses: Vec<String> = take_misses()
                .into_iter()
                .filter(|m| !matches!(m.as_str(), "Ferrocast" | "Notion" | "Obsidian") && !m.starts_with("http"))
                .collect();
            assert!(misses.is_empty(), "{lang:?} detail strings without translation: {misses:?}");
        });
    }
}

// ---- T3: Markets widget tile, detail, settings and localization

fn open_market_detail(app: &mut App) {
    app.widget_runtime.detail = Some(Widget::Markets);
    frame(app);
}

#[test]
fn markets_tile_shows_stock_and_crypto_quotes_changes_sparklines_without_overlap() {
    let now = 1_700_000_000;
    let mut app = widget_app(Widgets::new([Widget::Markets]));
    freeze_home_now(&mut app, now);
    app.widget_runtime.markets.snapshot = Some(markets_snapshot(now));
    app.widget_runtime.markets.last_attempt = Some(Instant::now());
    let d = compact_details(&mut app, vec![]);
    let texts = compact_texts(&mut app, vec![]);
    for want in ["Markets", "AAPL", "BTC", "MSFT", "$190.25", "$65,000.50", "$420.10", "▲ +1.25%", "▲ +2.50%", "▼ -0.75%"] {
        assert!(has_text(&texts, want), "Markets tile missing `{want}`: {texts:?}");
    }
    let hook = lw::hook(&app.ctx).unwrap();
    let tile = tile_rect(&app, Widget::Markets);
    let dots = dots_rect(&app, Widget::Markets);
    assert_eq!(hook.market_sparklines.len(), 3, "one sparkline per preview quote with data");
    for spark in &hook.market_sparklines {
        assert!(tile.contains_rect(*spark), "sparkline inside the tile: {spark:?} vs {tile:?}");
        assert!(!spark.intersects(dots), "sparkline never touches the dots menu: {spark:?} vs {dots:?}");
    }
    for want in ["AAPL", "$190.25", "▲ +1.25%"] {
        let r = text_rect(&texts, want);
        assert!(tile.contains_rect(r), "quote text `{want}` inside tile: {r:?} vs {tile:?}");
        assert!(!r.intersects(dots), "quote text `{want}` clear of dots: {r:?} vs {dots:?}");
        for spark in &hook.market_sparklines {
            assert!(!r.intersects(*spark), "quote text `{want}` does not overlap sparkline: {r:?} vs {spark:?}");
        }
    }
    let pos = d.texts.iter().find(|(t, _, _)| t == "▲ +1.25%").unwrap().2;
    let neg = d.texts.iter().find(|(t, _, _)| t == "▼ -0.75%").unwrap().2;
    assert_ne!(pos, neg, "positive and negative changes use distinct colours");
    assert!(pos.g() > pos.r(), "positive change is green-tinted: {pos:?}");
    assert!(neg.r() > neg.g(), "negative change is red-tinted: {neg:?}");
}

#[test]
fn markets_detail_shows_sections_quotes_refresh_settings_and_states() {
    let now = 1_700_000_000;
    let mut app = widget_app(Widgets::new([Widget::Markets]));
    freeze_home_now(&mut app, now);
    app.widget_runtime.markets.snapshot = Some(markets_snapshot(now));
    app.widget_runtime.markets.error = Some(MarketsError::Offline);
    app.widget_runtime.markets.last_attempt = Some(Instant::now());
    open_detail(&mut app, Widget::Markets);
    let d = compact_details(&mut app, vec![]);
    let texts = compact_texts(&mut app, vec![]);
    for want in [
        "Back",
        "Markets",
        "Stocks",
        "Crypto",
        "AAPL",
        "Apple Inc.",
        "$190.25",
        "▲ +1.25%",
        "MSFT",
        "Microsoft Corporation",
        "$420.10",
        "▼ -0.75%",
        "BTC",
        "Bitcoin",
        "$65,000.50",
        "▲ +2.50%",
        "ETH",
        "Ethereum",
        "$3,200.00",
        "▼ -1.10%",
        "Updated just now",
        "Could not refresh · showing cached markets",
        "Refresh",
        "Markets settings",
    ] {
        assert!(has_text(&texts, want), "Markets detail missing `{want}`: {texts:?}");
    }
    let hook = lw::hook(&app.ctx).unwrap();
    assert_eq!(hook.detail_market_sparklines.len(), 4, "stock 5-day and crypto 7-day sparklines");
    for key in [
        "back",
        "markets-refresh",
        "markets-settings",
        "market:stock:AAPL",
        "market:stock:MSFT",
        "market:crypto:bitcoin",
        "market:crypto:ethereum",
    ] {
        assert!(has_detail_row(&app, key), "missing Markets detail row `{key}`");
    }
    let panel = hook.detail_panel.unwrap();
    for spark in &hook.detail_market_sparklines {
        assert!(panel.contains_rect(*spark), "detail sparkline inside sheet: {spark:?} vs {panel:?}");
    }
    let pos = d.texts.iter().find(|(t, _, _)| t == "▲ +1.25%").unwrap().2;
    let neg = d.texts.iter().find(|(t, _, _)| t == "▼ -0.75%").unwrap().2;
    assert_ne!(pos, neg, "detail changes keep positive/negative colours");

    // Refresh retry clears the cached error and attempt for the next tick.
    click_detail(&mut app, "markets-refresh");
    assert_eq!(app.widget_runtime.markets.error, None);
    assert_eq!(app.widget_runtime.markets.last_attempt, None);
    assert!(app.widget_runtime.markets.snapshot.is_some(), "cached snapshot stays visible while refreshing");
    // Settings opens the dedicated Markets configuration screen and closes the detail.
    app.widget_runtime.markets.error = Some(MarketsError::Offline);
    click_detail(&mut app, "markets-settings");
    assert!(
        matches!(app.view(), View::WidgetConfig { reference } if *reference == WidgetRef::Native(Widget::Markets)),
        "markets detail settings opens the Markets config screen"
    );
    assert_eq!(app.widget_runtime.detail, None);

    // A single non-empty category draws only its own section.
    let mut stocks_only = widget_app(Widgets::new([Widget::Markets]));
    let mut snap = markets_snapshot(now);
    snap.crypto.clear();
    stocks_only.widget_runtime.markets.snapshot = Some(snap);
    open_market_detail(&mut stocks_only);
    let texts = compact_texts(&mut stocks_only, vec![]);
    assert!(has_text(&texts, "Stocks") && has_text(&texts, "AAPL"), "{texts:?}");
    assert!(!has_text(&texts, "Crypto"), "empty crypto section omitted: {texts:?}");
    let mut crypto_only = widget_app(Widgets::new([Widget::Markets]));
    let mut snap = markets_snapshot(now);
    snap.stocks.clear();
    crypto_only.widget_runtime.markets.snapshot = Some(snap);
    open_market_detail(&mut crypto_only);
    let texts = compact_texts(&mut crypto_only, vec![]);
    assert!(has_text(&texts, "Crypto") && has_text(&texts, "Bitcoin"), "{texts:?}");
    assert!(!has_text(&texts, "Stocks"), "empty stocks section omitted: {texts:?}");
}

#[test]
fn markets_loading_error_empty_states_have_retry_and_settings_affordances() {
    // Loading state.
    let mut loading = widget_app(Widgets::new([Widget::Markets]));
    loading.widget_runtime.markets.request = 1;
    loading.widget_runtime.markets.last_attempt = Some(Instant::now());
    let texts = compact_texts(&mut loading, vec![]);
    assert!(has_text(&texts, "Loading markets…"), "{texts:?}");
    open_market_detail(&mut loading);
    assert!(lw::hook(&loading.ctx).unwrap().detail_state.is_some());
    assert!(has_text(&compact_texts(&mut loading, vec![]), "Loading markets…"));
    assert!(has_detail_row(&loading, "markets-settings"));
    click_detail(&mut loading, "markets-settings");
    assert!(matches!(loading.view(), View::WidgetConfig { reference } if *reference == WidgetRef::Native(Widget::Markets)));

    // Error tile: message + retry affordance clears the error/attempt.
    let mut error = widget_app(Widgets::new([Widget::Markets]));
    error.widget_runtime.markets.error = Some(MarketsError::Offline);
    error.widget_runtime.markets.last_attempt = Some(Instant::now());
    let texts = compact_texts(&mut error, vec![]);
    assert!(has_text(&texts, "Markets service unreachable"), "{texts:?}");
    assert!(has_text(&texts, "Retry"), "error tile has a retry affordance: {texts:?}");
    let retry = text_rect(&texts, "Retry");
    click_compact(&mut error, retry.center());
    assert_eq!(error.widget_runtime.markets.error, None, "tile retry clears the error");
    assert_eq!(error.widget_runtime.markets.last_attempt, None);
    let texts = compact_texts(&mut error, vec![]);
    assert!(has_text(&texts, "No market data yet"), "after retry the empty state is shown: {texts:?}");

    // Error detail: state card with retry and settings keys.
    error.widget_runtime.markets.error = Some(MarketsError::RateLimited);
    open_market_detail(&mut error);
    assert!(lw::hook(&error.ctx).unwrap().detail_state.is_some());
    let texts = compact_texts(&mut error, vec![]);
    assert!(has_text(&texts, "Markets service busy, try again later"), "{texts:?}");
    assert!(has_detail_row(&error, "markets-refresh") && has_detail_row(&error, "markets-settings"));
    click_detail(&mut error, "markets-refresh");
    assert_eq!(error.widget_runtime.markets.error, None);
    assert_eq!(error.widget_runtime.markets.last_attempt, None);

    // Empty detail: state card, no data message, retry and settings.
    let mut empty = widget_app(Widgets::new([Widget::Markets]));
    empty.widget_runtime.markets.snapshot = Some(ferrocast_core::widgets::MarketsSnapshot::default());
    open_market_detail(&mut empty);
    let texts = compact_texts(&mut empty, vec![]);
    assert!(has_text(&texts, "No market data yet"), "{texts:?}");
    assert!(lw::hook(&empty.ctx).unwrap().detail_state.is_some());
    assert!(has_detail_row(&empty, "markets-refresh") && has_detail_row(&empty, "markets-settings"));
}

#[test]
fn markets_settings_validate_normalize_persist_reset_and_invalidate_runtime_without_network() {
    let mut app = settings_app(1, egui::ThemePreference::Dark);
    settle(&mut app);
    let rows = drawn_rows(&app);
    assert!(rows.contains(&(1, "Markets".to_string())), "Widgets draws the Markets widget row");
    for gone in ["Markets settings", "Stock symbols", "Crypto assets"] {
        assert!(!rows.iter().any(|(t, n)| *t == 1 && n == gone), "Widgets no longer draws `{gone}`: {rows:?}");
    }

    // Invalid drafts change nothing and are kept as drafts for the user.
    let before = app.settings.clone();
    assert!(!app.markets_save_config("AAPL$", "btc"));
    assert!(!app.markets_save_config("", ""));
    assert!(!app.markets_save_config("A,B,C,D,E,F,G", "btc"));
    assert!(!app.markets_save_config("AAPL", "btc,eth,sol,bnb,xrp,ada,doge"));
    assert_eq!(app.settings, before, "invalid Markets settings are never persisted");
    assert_eq!(app.widget_runtime.markets_stocks_draft.as_deref(), Some("AAPL"));

    // Valid input normalizes case/order/aliases/dedup and persists through the debounced settings path.
    let now = 1_700_000_000;
    app.widget_runtime.markets.config_seen = Some(MarketsConfig::default());
    app.widget_runtime.markets.request = 7;
    app.widget_runtime.markets.last_attempt = Some(Instant::now());
    app.widget_runtime.markets.snapshot = Some(markets_snapshot(now));
    app.widget_runtime.markets.error = Some(MarketsError::Offline);
    assert!(app.markets_save_config(" aapl, msft, aapl, ^gspc ", "btc, ETH, bitcoin, sol"));
    assert_eq!(
        app.settings.markets,
        MarketsConfig {
            stocks: vec!["AAPL".into(), "MSFT".into(), "^GSPC".into()],
            crypto: vec!["bitcoin".into(), "ethereum".into(), "solana".into()],
        }
    );
    assert_eq!(app.widget_runtime.markets.config_seen, None, "config changes invalidate config_seen");
    assert_eq!(app.widget_runtime.markets.snapshot, None, "snapshot cleared so next tick refetches");
    assert_eq!(app.widget_runtime.markets.error, None, "fetch error cleared");
    assert_eq!(app.widget_runtime.markets.last_attempt, None, "last attempt cleared");
    assert_eq!(app.widget_runtime.markets.request, 7, "T2 fetch request counter remains owned by the runtime");
    assert!(app.widget_runtime.markets_stocks_draft.is_none() && app.widget_runtime.markets_crypto_draft.is_none());
    app.flush_saves_now();
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.markets, app.settings.markets, "normalized Markets config persisted to disk");

    // The same save path handles a fresh draft pair.
    app.widget_runtime.markets_stocks_draft = Some("tsla nvda".into());
    app.widget_runtime.markets_crypto_draft = Some("btc".into());
    assert!(app.markets_save_config("tsla nvda", "btc"));
    app.flush_saves_now();
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.markets, MarketsConfig { stocks: vec!["TSLA".into(), "NVDA".into()], crypto: vec!["bitcoin".into()] });
    assert!(app.widget_runtime.markets_stocks_draft.is_none() && app.widget_runtime.markets_crypto_draft.is_none());

    // Reset defaults restores defaults, persists and invalidates runtime.
    app.widget_runtime.markets.snapshot = Some(markets_snapshot(now));
    app.widget_runtime.markets.error = Some(MarketsError::Offline);
    app.widget_runtime.markets.config_seen = Some(saved.markets.clone());
    app.widget_runtime.markets.last_attempt = Some(Instant::now());
    app.markets_reset_defaults();
    app.flush_saves_now();
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.markets, MarketsConfig::default());
    assert_eq!(app.widget_runtime.markets.config_seen, None);
    assert_eq!(app.widget_runtime.markets.snapshot, None);
    assert_eq!(app.widget_runtime.markets.error, None);
    assert_eq!(app.widget_runtime.markets.last_attempt, None);

    // Widgets "Reset this tab" restores Markets defaults too; General no longer owns them.
    let mut reset = fixture();
    reset.settings.markets = MarketsConfig { stocks: vec!["TSLA".into()], crypto: vec!["bitcoin".into()] };
    assert!(!reset.reset_settings_tab(0), "General no longer resets markets");
    assert_eq!(reset.settings.markets, MarketsConfig { stocks: vec!["TSLA".into()], crypto: vec!["bitcoin".into()] });
    assert!(reset.reset_settings_tab(1));
    assert_eq!(reset.settings.markets, MarketsConfig::default());
    assert!(RESET_FIELDS.iter().any(|(tab, fields)| *tab == 1 && fields.contains(&"markets")), "Widgets reset includes markets");
    assert!(
        !RESET_FIELDS.iter().any(|(tab, fields)| *tab == 0
            && fields.iter().any(|f| ["compact_mode", "launcher_widgets", "launcher_widget_widths", "weather", "markets"].contains(f))),
        "General reset no longer includes widget fields"
    );
}

#[test]
fn markets_settings_search_and_all_seven_languages_render_localized_strings() {
    use ferrocast_core::i18n::{take_misses, tr_in, with_language, Lang};
    const KEYS: &[&str] = &[
        "Markets",
        "Stocks",
        "Crypto",
        "Markets settings",
        "Updated {when}",
        "Loading markets…",
        "No market data yet",
        "Could not refresh · showing cached markets",
        "Markets service unreachable",
        "Markets service busy, try again later",
        "Markets service error",
        "Could not read the market data",
        "No market data for these symbols",
        "Check stock and crypto symbols in this widget's settings",
        "Reset defaults",
        "Stock symbols",
        "Crypto assets",
        "Configure stock symbols and crypto assets for the Markets widget.",
        "Up to 6 comma-separated tickers. Default: AAPL, MSFT, NVDA.",
        "Up to 6 comma-separated CoinGecko ids or tickers. Default: bitcoin, ethereum, solana.",
        "The Markets widget shows stocks and crypto together. Use CoinGecko ids such as bitcoin or common tickers such as btc. At most 6 per category and at least one symbol in total.",
        "Enter valid symbols: 1-6 per category",
        "e.g. AAPL, MSFT, NVDA",
        "e.g. bitcoin, ethereum, solana",
        "Shows a few stock and crypto quotes with daily change and sparklines.",
    ];
    for lang in Lang::ALL {
        for key in KEYS {
            let translated = tr_in(key, lang);
            if lang == Lang::En {
                assert_eq!(translated.as_ref(), *key, "English source key");
            } else {
                assert_ne!(translated.as_ref(), *key, "{lang:?} missing {key:?}");
            }
        }
    }
    for lang in Lang::ALL.into_iter().filter(|l| *l != Lang::En) {
        with_language(lang, || {
            let now = 1_700_000_000;
            let _ = take_misses();
            let mut app = widget_app(Widgets::new([Widget::Markets]));
            freeze_home_now(&mut app, now);
            app.widget_runtime.markets.snapshot = Some(markets_snapshot(now));
            let _ = render_compact(&mut app, vec![]);
            app.widget_runtime.detail = Some(Widget::Markets);
            app.widget_runtime.markets.error = Some(MarketsError::Offline);
            let _ = render_compact(&mut app, vec![]);
            app.widget_runtime.markets.snapshot = None;
            app.widget_runtime.markets.error = None;
            app.widget_runtime.markets.last_attempt = Some(Instant::now());
            let _ = render_compact(&mut app, vec![]);
            app.widget_runtime.markets.last_attempt = None;
            app.widget_runtime.markets.error = Some(MarketsError::RateLimited);
            let _ = render_compact(&mut app, vec![]);
            app.widget_runtime.markets.error = None;
            let _ = render_compact(&mut app, vec![]);
            let _ = take_misses();
            let mut settings = widget_settings_app(Widgets::all());
            settle(&mut settings);
            let _ = render_texts(&mut settings, vec![]);
            let misses: Vec<String> = take_misses()
                .into_iter()
                .filter(|m| !matches!(m.as_str(), "Ferrocast" | "Notion" | "Obsidian") && !m.starts_with("http"))
                .collect();
            assert!(misses.is_empty(), "{lang:?} Markets strings without translation: {misses:?}");
        });
    }
    with_language(Lang::Es, || {
        let now = 1_700_000_000;
        let mut detail = widget_app(Widgets::new([Widget::Markets]));
        freeze_home_now(&mut detail, now);
        detail.widget_runtime.markets.snapshot = Some(markets_snapshot(now));
        open_detail(&mut detail, Widget::Markets);
        let texts: Vec<String> = compact_texts(&mut detail, vec![]).into_iter().map(|(t, _)| t).collect();
        for key in ["Markets", "Stocks", "Crypto", "Refresh", "Markets settings"] {
            let want = tr(key).into_owned();
            assert!(texts.contains(&want), "Spanish detail missing `{want}`: {texts:?}");
        }
        let mut settings = widget_settings_app(Widgets::all());
        settle(&mut settings);
        reach_settings_row(&mut settings, "Markets");
        let texts: Vec<String> = render_texts(&mut settings, vec![]).into_iter().map(|(t, _)| t).collect();
        for key in ["Markets", "Configure…"] {
            let want = tr(key).into_owned();
            assert!(texts.contains(&want), "Spanish settings missing `{want}`: {texts:?}");
        }
    });
    let titles = result_titles(&searching(1, "markets"));
    assert!(titles.contains(&"Markets".to_string()), "`markets` finds Markets: {titles:?}");
    with_language(Lang::Es, || {
        let titles = result_titles(&searching(1, "mercados"));
        assert!(titles.contains(&"Markets".to_string()), "`mercados` finds Markets in Spanish: {titles:?}");
    });
}

// ---- T2: Markets background fetch runtime and bus integration

thread_local! {
    static MARKETS_FETCH_LOG: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn recording_markets_fetch(_bus: &crate::services::Bus, request: u64, config: MarketsConfig, _now: i64) {
    MARKETS_FETCH_LOG.with(|l| {
        l.borrow_mut().push(format!("markets fetch {request} {} {}", config.stocks.join(","), config.crypto.join(",")));
    });
}

fn install_markets_fetch(app: &mut App) {
    app.widget_runtime.markets.markets_fetch = Some(recording_markets_fetch);
    MARKETS_FETCH_LOG.with(|l| l.borrow_mut().clear());
}

fn markets_fetch_log() -> Vec<String> {
    MARKETS_FETCH_LOG.with(|l| std::mem::take(&mut *l.borrow_mut()))
}

#[test]
fn markets_tick_fetches_only_when_selected_or_detail_open() {
    // Inactive: neither selected nor detail open never fetches.
    let mut inactive = widget_app(Widgets::new([Widget::Notes]));
    install_markets_fetch(&mut inactive);
    inactive.widget_tick(Instant::now());
    assert!(markets_fetch_log().is_empty(), "inactive Markets widget must not fetch");
    assert_eq!(inactive.widget_runtime.markets.request, 0);
    assert!(inactive.widget_runtime.markets.last_attempt.is_none());

    // Detail open without the tile selected still fetches.
    let mut detail = widget_app(Widgets::new([Widget::Notes]));
    install_markets_fetch(&mut detail);
    detail.widget_runtime.detail = Some(Widget::Markets);
    detail.widget_tick(Instant::now());
    assert_eq!(markets_fetch_log(), vec!["markets fetch 1 AAPL,MSFT,NVDA bitcoin,ethereum,solana".to_string()]);
    assert_eq!(detail.widget_runtime.markets.request, 1);
    assert!(detail.widget_runtime.markets.loading());

    // Selected tile fetches on the first tick.
    let mut selected = widget_app(Widgets::new([Widget::Markets]));
    install_markets_fetch(&mut selected);
    selected.widget_tick(Instant::now());
    assert_eq!(markets_fetch_log(), vec!["markets fetch 1 AAPL,MSFT,NVDA bitcoin,ethereum,solana".to_string()]);
    assert_eq!(selected.widget_runtime.markets.request, 1);
    assert!(selected.widget_runtime.markets.loading());
    assert!(selected.widget_runtime.markets.last_attempt.is_some());
}

#[test]
fn markets_success_snapshot_renders_tile_and_detail() {
    let now = 1_700_000_000;
    let mut app = widget_app(Widgets::new([Widget::Markets]));
    install_markets_fetch(&mut app);
    freeze_home_now(&mut app, now);
    app.widget_tick(Instant::now());
    let request = app.widget_runtime.markets.request;
    assert_eq!(markets_fetch_log().len(), 1);
    app.bus.send(Msg::MarketsLoaded { request, result: Ok(markets_snapshot(now)) });
    app.drain();
    assert!(app.widget_runtime.markets.snapshot.is_some());
    assert_eq!(app.widget_runtime.markets.error, None);
    assert!(!app.widget_runtime.markets.loading());

    let texts = compact_texts(&mut app, vec![]);
    for want in ["Markets", "AAPL", "$190.25", "BTC", "$65,000.50"] {
        assert!(has_text(&texts, want), "Markets tile missing `{want}`: {texts:?}");
    }
    open_detail(&mut app, Widget::Markets);
    let texts = compact_texts(&mut app, vec![]);
    for want in ["Stocks", "Crypto", "Apple Inc.", "Bitcoin", "$190.25", "$65,000.50"] {
        assert!(has_text(&texts, want), "Markets detail missing `{want}`: {texts:?}");
    }
}

#[test]
fn markets_error_sets_state_and_retries_after_sixty_seconds() {
    let mut app = widget_app(Widgets::new([Widget::Markets]));
    install_markets_fetch(&mut app);
    app.widget_tick(Instant::now());
    let first_request = app.widget_runtime.markets.request;
    let first_attempt = app.widget_runtime.markets.last_attempt.expect("attempt tracked");
    assert_eq!(markets_fetch_log().len(), 1);

    app.bus.send(Msg::MarketsLoaded { request: first_request, result: Err(MarketsError::Offline) });
    app.drain();
    assert_eq!(app.widget_runtime.markets.snapshot, None);
    assert_eq!(app.widget_runtime.markets.error, Some(MarketsError::Offline));
    assert!(!app.widget_runtime.markets.loading(), "error state is not loading");

    app.widget_tick(first_attempt + Duration::from_secs(59));
    assert!(markets_fetch_log().is_empty(), "no retry before the 60s error delay");
    assert_eq!(app.widget_runtime.markets.request, first_request);

    app.widget_tick(first_attempt + Duration::from_secs(60));
    let log = markets_fetch_log();
    assert_eq!(log.len(), 1, "retry starts after the 60s error delay: {log:?}");
    assert_eq!(app.widget_runtime.markets.request, first_request + 1);
    assert_eq!(app.widget_runtime.markets.error, None);
    assert!(app.widget_runtime.markets.loading());
}

#[test]
fn markets_snapshot_refreshes_after_five_minute_ttl() {
    let now = 1_700_000_000;
    let mut app = widget_app(Widgets::new([Widget::Markets]));
    install_markets_fetch(&mut app);
    freeze_home_now(&mut app, now);
    app.widget_tick(Instant::now());
    let first_request = app.widget_runtime.markets.request;
    app.bus.send(Msg::MarketsLoaded { request: first_request, result: Ok(markets_snapshot(now)) });
    app.drain();
    let first_attempt = app.widget_runtime.markets.last_attempt.expect("attempt tracked");
    assert!(app.widget_runtime.markets.snapshot.is_some());
    let _ = markets_fetch_log();

    app.widget_tick(first_attempt + Duration::from_secs(4 * 60 + 59));
    assert!(markets_fetch_log().is_empty(), "cached snapshot is reused inside the 5m TTL");
    assert_eq!(app.widget_runtime.markets.request, first_request);

    app.widget_tick(first_attempt + Duration::from_secs(5 * 60));
    let log = markets_fetch_log();
    assert_eq!(log, vec!["markets fetch 2 AAPL,MSFT,NVDA bitcoin,ethereum,solana".to_string()]);
    assert_eq!(app.widget_runtime.markets.request, first_request + 1);
    assert!(app.widget_runtime.markets.snapshot.is_some(), "cached snapshot stays visible while refreshing");
    assert_eq!(app.widget_runtime.markets.error, None);
}

#[test]
fn markets_config_change_invalidates_and_ignores_stale_result() {
    let now = 1_700_000_000;
    let mut app = widget_app(Widgets::new([Widget::Markets]));
    install_markets_fetch(&mut app);
    freeze_home_now(&mut app, now);
    app.widget_tick(Instant::now());
    let old_request = app.widget_runtime.markets.request;
    assert_eq!(markets_fetch_log().len(), 1);

    assert!(app.markets_save_config("TSLA", "btc"));
    assert!(markets_fetch_log().is_empty(), "saving only invalidates until the next tick");
    assert_eq!(app.widget_runtime.markets.config_seen, None);
    app.widget_tick(Instant::now());
    let new_request = app.widget_runtime.markets.request;
    assert!(new_request > old_request, "config change bumps the request id");
    assert_eq!(markets_fetch_log(), vec![format!("markets fetch {new_request} TSLA bitcoin")], "next tick refetches with the saved config");

    app.bus.send(Msg::MarketsLoaded { request: old_request, result: Ok(markets_snapshot(now)) });
    app.drain();
    assert!(app.widget_runtime.markets.snapshot.is_none(), "late response for old config is ignored");
    assert!(app.widget_runtime.markets.loading(), "fresh request is still pending");

    app.bus.send(Msg::MarketsLoaded { request: new_request, result: Ok(markets_snapshot(now + 60)) });
    app.drain();
    assert_eq!(app.widget_runtime.markets.snapshot.as_ref().map(|s| s.fetched_at), Some(now + 60));
    assert_eq!(app.widget_runtime.markets.error, None);
    assert!(!app.widget_runtime.markets.loading());
}

#[test]
fn markets_manual_retry_bumps_request_and_ignores_stale_result() {
    let now = 1_700_000_000;
    let mut app = widget_app(Widgets::new([Widget::Markets]));
    install_markets_fetch(&mut app);
    freeze_home_now(&mut app, now);
    app.widget_tick(Instant::now());
    let old_request = app.widget_runtime.markets.request;
    app.bus.send(Msg::MarketsLoaded { request: old_request, result: Err(MarketsError::RateLimited) });
    app.drain();
    assert_eq!(app.widget_runtime.markets.error, Some(MarketsError::RateLimited));
    let _ = markets_fetch_log();

    app.apply_home_action(lw::HomeAction::RetryMarkets);
    assert_eq!(app.widget_runtime.markets.error, None);
    assert_eq!(app.widget_runtime.markets.last_attempt, None);
    assert!(app.widget_runtime.markets.request > old_request, "manual retry bumps the request id");
    assert!(markets_fetch_log().is_empty(), "retry waits for the tick to start the fetch");

    app.bus.send(Msg::MarketsLoaded { request: old_request, result: Ok(markets_snapshot(now)) });
    app.drain();
    assert!(app.widget_runtime.markets.snapshot.is_none(), "stale response after retry is ignored");

    app.widget_tick(Instant::now());
    let retry_request = app.widget_runtime.markets.request;
    assert!(retry_request > old_request);
    assert_eq!(
        markets_fetch_log(),
        vec![format!("markets fetch {retry_request} AAPL,MSFT,NVDA bitcoin,ethereum,solana")],
        "manual retry refetches on the tick"
    );
    assert!(app.widget_runtime.markets.loading());
    app.bus.send(Msg::MarketsLoaded { request: retry_request, result: Ok(markets_snapshot(now + 120)) });
    app.drain();
    assert_eq!(app.widget_runtime.markets.snapshot.as_ref().map(|s| s.fetched_at), Some(now + 120));
    assert_eq!(app.widget_runtime.markets.error, None);
}

#[test]
fn markets_save_and_reset_trigger_refetch() {
    let now = 1_700_000_000;
    let mut app = widget_app(Widgets::new([Widget::Markets]));
    install_markets_fetch(&mut app);
    freeze_home_now(&mut app, now);
    app.widget_tick(Instant::now());
    let first_request = app.widget_runtime.markets.request;
    app.bus.send(Msg::MarketsLoaded { request: first_request, result: Ok(markets_snapshot(now)) });
    app.drain();
    let _ = markets_fetch_log();

    // Saving a new configuration invalidates the cached snapshot and refetches on the next tick.
    assert!(app.markets_save_config("tsla,nvda", "eth"));
    assert_eq!(app.widget_runtime.markets.snapshot, None);
    assert_eq!(app.widget_runtime.markets.error, None);
    assert_eq!(app.widget_runtime.markets.last_attempt, None);
    app.widget_tick(Instant::now());
    let saved_request = app.widget_runtime.markets.request;
    assert!(saved_request > first_request);
    assert_eq!(markets_fetch_log(), vec![format!("markets fetch {saved_request} TSLA,NVDA ethereum")], "saved config is fetched");
    app.flush_saves_now();
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.markets, MarketsConfig { stocks: vec!["TSLA".into(), "NVDA".into()], crypto: vec!["ethereum".into()] });

    // Reset defaults invalidates and refetches with the default symbols.
    app.markets_reset_defaults();
    assert_eq!(app.widget_runtime.markets.config_seen, None);
    assert_eq!(app.widget_runtime.markets.snapshot, None);
    assert_eq!(app.widget_runtime.markets.last_attempt, None);
    app.widget_tick(Instant::now());
    let reset_request = app.widget_runtime.markets.request;
    assert!(reset_request > saved_request);
    assert_eq!(
        markets_fetch_log(),
        vec![format!("markets fetch {reset_request} AAPL,MSFT,NVDA bitcoin,ethereum,solana")],
        "reset defaults refetches"
    );
    app.flush_saves_now();
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.markets, MarketsConfig::default());
    assert_eq!(app.settings.markets, MarketsConfig::default());
}

#[test]
fn compact_search_bar_expands_for_large_system_text_without_resizing_shell() {
    let mut app = compact_app();
    app.settings.file_search_in_root = false;
    app.frecency.record("builtin:timers", "", now_secs());
    app.query = "tim".into();
    app.commit_settings(Settings { launcher_font: crate::fonts::SYSTEM_FONT.into(), launcher_text_percent: 150, ..app.settings.clone() });
    let _ = compact_texts(&mut app, vec![]);
    assert_eq!(app.window_height(), ui::HEIGHT);
    let hook = lw::hook(&app.ctx).expect("compact typing header hook");
    assert!(hook.search.height() > lw::SEARCH_H);
    assert_eq!(hook.header.height(), lw::TOP_PAD * 2.0 + hook.search.height());
    assert!(hook.search.contains_rect(hook.logo) && hook.search.contains_rect(hook.usage) && hook.search.contains_rect(hook.quick_ai));
    app.query.clear();
    let _ = compact_texts(&mut app, vec![]);
    let home = lw::hook(&app.ctx).expect("compact home hook");
    assert_eq!(home.shell.height(), lw::shell_height(&legacy_widths(app.settings.launcher_widgets.len())));
    assert_eq!(app.window_height(), lw::shell_height(&legacy_widths(app.settings.launcher_widgets.len())));
    assert!(home.search.height() > lw::SEARCH_H);
    assert!(home.search.height() <= lw::HEADER_H - lw::TOP_PAD);
}

// ---- T6: native GitHub widgets

use crate::secrets::GitHubTokenSource;
use ferrocast_core::github::{GitHubError, NotificationThread, PullRequestItem, Repository, SearchPage};

fn github_pr(number: u64, title: &str) -> PullRequestItem {
    PullRequestItem {
        number,
        title: title.to_string(),
        repo: "octo/repo".to_string(),
        html_url: format!("https://github.com/octo/repo/pull/{number}"),
        author: "me".to_string(),
        updated_at: "2026-01-01T00:00:00Z".to_string(),
        draft: false,
        state: "open".to_string(),
    }
}

fn github_page(items: Vec<PullRequestItem>) -> SearchPage {
    SearchPage { total_count: items.len() as u64, incomplete_results: false, items }
}

fn github_thread(id: &str, title: &str) -> NotificationThread {
    NotificationThread {
        id: id.to_string(),
        repo: "octo/repo".to_string(),
        title: title.to_string(),
        kind: "Issue".to_string(),
        reason: "mention".to_string(),
        unread: true,
        updated_at: "2026-01-01T00:00:00Z".to_string(),
        html_url: format!("https://github.com/octo/repo/issues/{id}"),
    }
}

fn github_repo(name: &str) -> Repository {
    Repository {
        full_name: name.to_string(),
        html_url: format!("https://github.com/{name}"),
        description: Some("Widget engine".to_string()),
        private: true,
        stargazers_count: 42,
        language: Some("Rust".to_string()),
        updated_at: "2026-01-01T00:00:00Z".to_string(),
        open_issues_count: 3,
    }
}

/// mode: 0 = no data, 1 = empty successful data, 2 = populated fixture.
fn set_github_state(app: &mut App, widget: Widget, mode: u8, error: Option<GitHubError>, loading: bool, token_source: GitHubTokenSource) {
    match widget {
        Widget::GitHubPullRequests => {
            let state = &mut app.github.pull_requests;
            state.data = match mode {
                0 => None,
                1 => Some(github_page(vec![])),
                _ => Some(github_page(vec![github_pr(7, "Fix login bug")])),
            };
            state.error = error;
            state.loading = loading;
            state.token_source = token_source;
        }
        Widget::GitHubNotifications => {
            let state = &mut app.github.notifications;
            state.data = match mode {
                0 => None,
                1 => Some(vec![]),
                _ => Some(vec![github_thread("n1", "Mention in issue")]),
            };
            state.error = error;
            state.loading = loading;
            state.token_source = token_source;
        }
        Widget::GitHubRepositories => {
            let state = &mut app.github.repositories;
            state.data = match mode {
                0 => None,
                1 => Some(vec![]),
                _ => Some(vec![github_repo("octo/repo")]),
            };
            state.error = error;
            state.loading = loading;
            state.token_source = token_source;
        }
        _ => panic!("not a GitHub widget: {widget:?}"),
    }
}

const GITHUB_LABEL_PULL_REQUESTS: &str = "GitHub Pull Requests";
const GITHUB_LABEL_NOTIFICATIONS: &str = "GitHub Notifications";
const GITHUB_LABEL_REPOSITORIES: &str = "GitHub Repositories";
const GITHUB_SIGNED_OUT: &str = "Sign in to GitHub in this widget's settings";

#[test]
fn github_widgets_fetch_only_when_selected_or_detail_open_and_reload_after_token_clear() {
    crate::secrets::reset_test_github();
    let now = Instant::now();

    let mut inactive = widget_app(Widgets::new([Widget::Notes]));
    FX_LOG.with(|l| l.borrow_mut().clear());
    inactive.widget_tick(now);
    let log = fx_taken();
    assert!(log.iter().all(|l| !l.starts_with("github ")), "inactive GitHub widgets must not fetch: {log:?}");
    assert_eq!(inactive.github.pull_requests.request, 0);
    assert_eq!(inactive.github.notifications.request, 0);
    assert_eq!(inactive.github.repositories.request, 0);
    assert!(!inactive.github.pull_requests.active);

    let mut selected = widget_app(Widgets::new([Widget::GitHubPullRequests]));
    FX_LOG.with(|l| l.borrow_mut().clear());
    selected.widget_tick(now);
    let log = fx_taken();
    assert!(log.iter().any(|l| l == "github pull_requests 1"), "selected pull request widget fetches: {log:?}");
    assert!(selected.github.pull_requests.loading && selected.github.pull_requests.active);
    assert_eq!(selected.github.notifications.request, 0, "unselected sources are not fetched");
    assert_eq!(selected.github.repositories.request, 0);
    selected.widget_tick(now);
    let log = fx_taken();
    assert!(log.iter().all(|l| !l.starts_with("github pull_requests")), "loading dedupe on the next tick: {log:?}");
    let req = selected.github.pull_requests.request;
    selected.bus.send(Msg::GitHubPullRequestsLoaded {
        request: req,
        token_source: GitHubTokenSource::Keychain,
        result: Ok(github_page(vec![])),
    });
    selected.drain();
    let attempt = selected.github.pull_requests.last_attempt.expect("attempt tracked");
    selected.widget_tick(attempt + Duration::from_secs(5 * 60));
    let log = fx_taken();
    assert!(log.iter().any(|l| l == "github pull_requests 2"), "TTL refresh on tick: {log:?}");

    for (widget, spawn, source) in [
        (Widget::GitHubNotifications, "github notifications 1", "notifications"),
        (Widget::GitHubRepositories, "github repositories 1", "repositories"),
    ] {
        let mut app = widget_app(Widgets::new([widget]));
        FX_LOG.with(|l| l.borrow_mut().clear());
        app.widget_tick(now);
        let log = fx_taken();
        assert!(log.iter().any(|l| l == spawn), "{source} selected widget fetches: {log:?}");
        assert!(app.github.is_active(match widget {
            Widget::GitHubNotifications => crate::github_ctl::GitHubSourceKind::Notifications,
            _ => crate::github_ctl::GitHubSourceKind::Repositories,
        }));
    }

    let mut detail = widget_app(Widgets::new([Widget::Notes]));
    detail.widget_runtime.detail = Some(Widget::GitHubRepositories);
    FX_LOG.with(|l| l.borrow_mut().clear());
    detail.widget_tick(now);
    let log = fx_taken();
    assert!(log.iter().any(|l| l == "github repositories 1"), "detail open fetches even when not selected: {log:?}");

    // Clearing the stored token invalidates cached data and the next tick reloads selected widgets.
    let mut token = widget_app(Widgets::new([Widget::GitHubPullRequests]));
    FX_LOG.with(|l| l.borrow_mut().clear());
    token.widget_tick(now);
    let req = token.github.pull_requests.request;
    token.bus.send(Msg::GitHubPullRequestsLoaded {
        request: req,
        token_source: GitHubTokenSource::Keychain,
        result: Ok(github_page(vec![github_pr(1, "Cached PR")])),
    });
    token.drain();
    assert!(token.github.pull_requests.data.is_some());
    assert!(token.github_clear_token());
    assert!(token.github.pull_requests.data.is_none(), "token clear invalidates cached widget data");
    FX_LOG.with(|l| l.borrow_mut().clear());
    token.widget_tick(Instant::now());
    let log = fx_taken();
    assert!(log.iter().any(|l| l.starts_with("github pull_requests ")), "next tick reloads after clear: {log:?}");
    assert!(token.github.pull_requests.request > req);
    crate::secrets::reset_test_github();
}

#[test]
fn github_cards_render_loading_signed_out_unauthorized_error_empty_and_populated_states() {
    let now = 1_700_000_000;
    let widgets = [Widget::GitHubPullRequests, Widget::GitHubNotifications, Widget::GitHubRepositories];
    for widget in widgets {
        let (label, loading_key, empty_key, populated) = match widget {
            Widget::GitHubPullRequests => (
                GITHUB_LABEL_PULL_REQUESTS,
                "Loading GitHub pull requests…",
                "No open pull requests",
                vec!["Fix login bug", "octo/repo #7"],
            ),
            Widget::GitHubNotifications => (
                GITHUB_LABEL_NOTIFICATIONS,
                "Loading GitHub notifications…",
                "No unread notifications",
                vec!["Mention in issue", "octo/repo · mention"],
            ),
            Widget::GitHubRepositories => (
                GITHUB_LABEL_REPOSITORIES,
                "Loading GitHub repositories…",
                "No recently updated repositories",
                vec!["octo/repo", "Rust · ★ 42 · Private"],
            ),
            _ => unreachable!(),
        };

        // Loading (no cached data).
        let mut app = widget_app(Widgets::new([widget]));
        freeze_home_now(&mut app, now);
        set_github_state(&mut app, widget, 0, None, true, GitHubTokenSource::None);
        let texts = compact_texts(&mut app, vec![]);
        assert!(has_text(&texts, label), "{widget:?} header: {texts:?}");
        assert!(has_text(&texts, loading_key), "{widget:?} loading state: {texts:?}");

        // Signed out: no token source, no data/error/loading.
        let mut app = widget_app(Widgets::new([widget]));
        freeze_home_now(&mut app, now);
        let texts = compact_texts(&mut app, vec![]);
        assert!(has_text(&texts, label), "{widget:?}");
        assert!(has_text(&texts, GITHUB_SIGNED_OUT), "{widget:?} signed-out state: {texts:?}");

        // Unauthorized error is treated as signed out, not as the raw error sentence.
        let mut app = widget_app(Widgets::new([widget]));
        freeze_home_now(&mut app, now);
        set_github_state(&mut app, widget, 0, Some(GitHubError::Unauthorized), false, GitHubTokenSource::None);
        let texts = compact_texts(&mut app, vec![]);
        assert!(has_text(&texts, GITHUB_SIGNED_OUT), "{widget:?} unauthorized state: {texts:?}");
        assert!(
            !texts.iter().any(|(t, _)| t.starts_with("Not signed in to GitHub or the token is invalid")),
            "{widget:?} must not show the raw unauthorized error: {texts:?}"
        );

        // Other errors show the localized message and a Retry affordance.
        let mut app = widget_app(Widgets::new([widget]));
        freeze_home_now(&mut app, now);
        let err = GitHubError::Transport("offline".into());
        let message = crate::github_ctl::error_message(&err);
        set_github_state(&mut app, widget, 0, Some(err), false, GitHubTokenSource::None);
        let texts = compact_texts(&mut app, vec![]);
        assert!(has_text(&texts, &message), "{widget:?} error message `{message}`: {texts:?}");
        assert!(has_text(&texts, "Retry"), "{widget:?} error retry affordance: {texts:?}");
        let retry = text_rect(&texts, "Retry");
        click_compact(&mut app, retry.center());
        assert!(app.github.pull_requests.error.is_none() || !matches!(widget, Widget::GitHubPullRequests));
        assert!(lw::hook(&app.ctx).unwrap().tiles.iter().any(|(w, _)| *w == widget));

        // Empty successful data.
        let mut app = widget_app(Widgets::new([widget]));
        freeze_home_now(&mut app, now);
        set_github_state(&mut app, widget, 1, None, false, GitHubTokenSource::Keychain);
        let texts = compact_texts(&mut app, vec![]);
        assert!(has_text(&texts, empty_key), "{widget:?} empty state: {texts:?}");

        // Populated data.
        let mut app = widget_app(Widgets::new([widget]));
        freeze_home_now(&mut app, now);
        set_github_state(&mut app, widget, 2, None, false, GitHubTokenSource::Keychain);
        let texts = compact_texts(&mut app, vec![]);
        for want in &populated {
            assert!(has_text(&texts, want), "{widget:?} card missing `{want}`: {texts:?}");
        }

        // Cached data stays visible while a background refresh is loading.
        set_github_state(&mut app, widget, 2, None, true, GitHubTokenSource::Keychain);
        let texts = compact_texts(&mut app, vec![]);
        assert!(has_text(&texts, populated[0]), "{widget:?} keeps cached data while refreshing: {texts:?}");
    }
}

#[test]
fn github_cards_clip_at_three_units_and_resize_with_existing_keys() {
    let now = 1_700_000_000;
    let mut app = widget_app(Widgets::new([Widget::GitHubPullRequests, Widget::GitHubNotifications, Widget::GitHubRepositories]));
    freeze_home_now(&mut app, now);
    let mut long_page = github_page(vec![github_pr(7, "A very long pull request title that must be clipped safely")]);
    long_page.items[0].repo = "very-long-owner/very-long-repository".into();
    app.github.pull_requests.data = Some(long_page);
    app.github.pull_requests.token_source = GitHubTokenSource::Keychain;
    app.github.notifications.data = Some(vec![github_thread("n1", "A long notification title that should not overflow the card")]);
    app.github.notifications.token_source = GitHubTokenSource::Keychain;
    app.github.repositories.data = Some(vec![github_repo("octo/repo")]);
    app.github.repositories.token_source = GitHubTokenSource::Keychain;
    app.settings.launcher_widget_widths = HashMap::from([
        ("github_pull_requests".to_string(), 3),
        ("github_notifications".to_string(), 3),
        ("github_repositories".to_string(), 3),
    ]);
    frame(&mut app);
    assert_eq!(app.window_height(), lw::shell_height(&[3, 3, 3]));
    assert_tiles_pack(&app, &[3, 3, 3], "three-unit GitHub cards");
    let texts = compact_texts(&mut app, vec![]);
    let hook = lw::hook(&app.ctx).unwrap();
    for (widget, tile) in &hook.tiles {
        for (text, rect) in &texts {
            if tile.contains(rect.center()) {
                assert!(tile.expand(0.5).contains_rect(*rect), "{widget:?} text `{text}` spills out of {tile:?}: {rect:?}");
                assert!(!rect.intersects(dots_rect(&app, widget.clone())), "{widget:?} text `{text}` overlaps dots");
            }
        }
    }
    assert!(texts.iter().any(|(t, _)| t.ends_with('…')), "narrow GitHub cards elide long rows: {texts:?}");

    // Existing edge-resize gesture persists under the GitHub widget key.
    let mut single = widget_app(Widgets::new([Widget::GitHubPullRequests]));
    frame(&mut single);
    let (_, start, unit) = begin_edge_resize(&mut single, Widget::GitHubPullRequests, 12, true);
    let end = Pos2::new(start.x - 6.0 * unit, start.y);
    pointer_pos(&mut single, end);
    assert_tiles_pack(&single, &[6], "live GitHub resize preview");
    pointer_button(&mut single, end, false);
    frame(&mut single);
    assert_eq!(single.settings.launcher_widget_widths.get("github_pull_requests"), Some(&6));
    let saved: Settings = single.store.load("settings.json");
    assert_eq!(saved.launcher_widget_widths.get("github_pull_requests"), Some(&6));
}

#[test]
fn github_detail_lists_items_and_actions_open_copy_refresh_and_settings() {
    crate::secrets::reset_test_github();
    let now = 1_700_000_000;

    // Pull requests: list is bounded to 20, refresh keeps detail open, copy/open act on the row URL.
    let mut app = widget_app(Widgets::new([Widget::GitHubPullRequests]));
    freeze_home_now(&mut app, now);
    let items: Vec<_> = (1..=25).map(|i| github_pr(i, &format!("PR title {i}"))).collect();
    app.github.pull_requests.data = Some(github_page(items));
    app.github.pull_requests.token_source = GitHubTokenSource::Keychain;
    app.github.pull_requests.last_attempt = Some(Instant::now());
    open_detail(&mut app, Widget::GitHubPullRequests);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "PR title 1"), "{texts:?}");
    assert!(has_text(&texts, "octo/repo #1 · me · just now"), "PR row subtitle: {texts:?}");
    let hook = lw::hook(&app.ctx).unwrap();
    assert_eq!(
        hook.detail_rows.iter().filter(|(k, _)| k.starts_with("github-open:")).count(),
        20,
        "detail lists up to 20 items: {:?}",
        hook.detail_rows.iter().map(|(k, _)| k).collect::<Vec<_>>()
    );
    assert!(has_detail_row(&app, "github-open:pr:octo/repo:1"));
    assert!(has_detail_row(&app, "github-copy:pr:octo/repo:1"));
    assert!(has_detail_row(&app, "github-refresh"));

    FX_LOG.with(|l| l.borrow_mut().clear());
    let before = app.github.pull_requests.request;
    click_detail(&mut app, "github-refresh");
    let log = fx_taken();
    assert!(log.iter().any(|l| l.starts_with("github pull_requests ")), "refresh retries GitHub: {log:?}");
    assert!(app.github.pull_requests.request > before);
    assert_eq!(lw::hook(&app.ctx).unwrap().detail, Some(Widget::GitHubPullRequests), "refresh keeps detail open");

    let _ = crate::notion_io::take_copied();
    click_detail(&mut app, "github-copy:pr:octo/repo:1");
    assert_eq!(crate::notion_io::take_copied(), vec!["https://github.com/octo/repo/pull/1".to_string()], "Copy URL copies the item URL");
    assert_eq!(lw::hook(&app.ctx).unwrap().detail, Some(Widget::GitHubPullRequests), "copy keeps detail open");

    let _ = crate::notion_io::take_opened();
    click_detail(&mut app, "github-open:pr:octo/repo:1");
    assert_eq!(
        crate::notion_io::take_opened(),
        vec!["https://github.com/octo/repo/pull/1".to_string()],
        "Open on GitHub opens the item URL"
    );
    assert!(!app.visible, "opening on GitHub hides the launcher");
    assert!(app.widget_runtime.detail.is_none(), "opening resets to root");

    // Notifications: readable row and open action.
    let mut notif = widget_app(Widgets::new([Widget::GitHubNotifications]));
    freeze_home_now(&mut notif, now);
    notif.github.notifications.data = Some(vec![github_thread("n1", "Mention in issue")]);
    notif.github.notifications.token_source = GitHubTokenSource::Keychain;
    open_detail(&mut notif, Widget::GitHubNotifications);
    let texts = compact_texts(&mut notif, vec![]);
    assert!(has_text(&texts, "Mention in issue"), "{texts:?}");
    assert!(has_text(&texts, "octo/repo · Issue · mention · just now"), "notification row subtitle: {texts:?}");
    assert!(has_detail_row(&notif, "github-open:n1") && has_detail_row(&notif, "github-copy:n1"));
    let _ = crate::notion_io::take_opened();
    click_detail(&mut notif, "github-open:n1");
    assert_eq!(crate::notion_io::take_opened(), vec!["https://github.com/octo/repo/issues/n1".to_string()]);

    // Repositories: description, language, stars and private marker plus copy action.
    let mut repos = widget_app(Widgets::new([Widget::GitHubRepositories]));
    freeze_home_now(&mut repos, now);
    repos.github.repositories.data = Some(vec![github_repo("octo/repo")]);
    repos.github.repositories.token_source = GitHubTokenSource::Keychain;
    open_detail(&mut repos, Widget::GitHubRepositories);
    let texts = compact_texts(&mut repos, vec![]);
    assert!(has_text(&texts, "octo/repo"), "{texts:?}");
    assert!(has_text(&texts, "Widget engine · Rust · ★ 42 · Private"), "repository row subtitle: {texts:?}");
    assert!(has_detail_row(&repos, "github-open:repo:octo/repo") && has_detail_row(&repos, "github-copy:repo:octo/repo"));
    let _ = crate::notion_io::take_copied();
    click_detail(&mut repos, "github-copy:repo:octo/repo");
    assert_eq!(crate::notion_io::take_copied(), vec!["https://github.com/octo/repo".to_string()]);

    // Generic error detail: localized error + Retry action retries the right source.
    let mut err = widget_app(Widgets::new([Widget::GitHubPullRequests]));
    let error = GitHubError::Forbidden { message: "missing scope".into() };
    err.github.pull_requests.error = Some(error.clone());
    err.github.pull_requests.token_source = GitHubTokenSource::Keychain;
    open_detail(&mut err, Widget::GitHubPullRequests);
    let texts = compact_texts(&mut err, vec![]);
    assert!(has_text(&texts, &crate::github_ctl::error_message(&error)), "{texts:?}");
    assert!(has_detail_row(&err, "github-retry") && has_detail_row(&err, "github-settings"));
    FX_LOG.with(|l| l.borrow_mut().clear());
    click_detail(&mut err, "github-retry");
    let log = fx_taken();
    assert!(log.iter().any(|l| l.starts_with("github pull_requests ")), "{log:?}");
    assert!(err.github.pull_requests.error.is_none());
    assert_eq!(lw::hook(&err.ctx).unwrap().detail, Some(Widget::GitHubPullRequests), "retry keeps detail open");

    // Signed-out detail shows the actionable setup state and opens the GitHub config screen.
    let mut signed_out = widget_app(Widgets::new([Widget::GitHubRepositories]));
    signed_out.widget_runtime.detail = Some(Widget::GitHubRepositories);
    frame(&mut signed_out);
    assert!(has_text(&compact_texts(&mut signed_out, vec![]), GITHUB_SIGNED_OUT));
    assert!(has_detail_row(&signed_out, "github-settings"));
    click_detail(&mut signed_out, "github-settings");
    assert!(
        matches!(signed_out.view(), View::WidgetConfig { reference } if *reference == WidgetRef::Native(Widget::GitHubRepositories)),
        "GitHub detail settings opens the widget config screen"
    );
    assert!(signed_out.widget_runtime.detail.is_none());

    // Clicking a signed-out GitHub tile opens its config screen too.
    let mut tile = widget_app(Widgets::new([Widget::GitHubPullRequests]));
    frame(&mut tile);
    let rect = tile_rect(&tile, Widget::GitHubPullRequests);
    click_compact(&mut tile, rect.center());
    assert!(matches!(tile.view(), View::WidgetConfig { reference } if *reference == WidgetRef::Native(Widget::GitHubPullRequests)));
}

#[test]
fn settings_catalog_lists_adds_caps_and_removes_github_widgets_in_every_language() {
    use ferrocast_core::i18n::{tr_in, with_language, Lang};
    let labels = [GITHUB_LABEL_PULL_REQUESTS, GITHUB_LABEL_NOTIFICATIONS, GITHUB_LABEL_REPOSITORIES];
    let descs = [
        "Shows your open GitHub pull requests and review requests.",
        "Shows your unread GitHub notifications.",
        "Shows your recently updated GitHub repositories.",
    ];
    for lang in Lang::ALL {
        for key in labels.iter().chain(descs.iter()) {
            let got = tr_in(key, lang);
            if lang == Lang::En {
                assert_eq!(got.as_ref(), *key);
            } else {
                assert_ne!(got.as_ref(), *key, "{lang:?} missing translation for {key:?}");
            }
        }
        with_language(lang, || {
            let mut app = widget_settings_app(Widgets::empty());
            settle(&mut app);
            let rows = drawn_rows(&app);
            for label in labels {
                assert!(rows.contains(&(1, label.to_string())), "{lang:?} Widgets missing `{label}`: {rows:?}");
            }
            for (label, desc) in labels.iter().zip(descs.iter()) {
                reach_settings_row(&mut app, label);
                let texts: Vec<String> = render_texts(&mut app, vec![]).into_iter().map(|(t, _)| t).collect();
                for key in [label, desc] {
                    let want = tr(key).into_owned();
                    assert!(texts.contains(&want), "{lang:?} Settings missing translated `{want}`: {texts:?}");
                }
            }
            for label in labels {
                click_row_button(&mut app, label, "Add");
            }
            assert_eq!(
                app.settings.launcher_widgets.as_slice(),
                &[Widget::GitHubPullRequests, Widget::GitHubNotifications, Widget::GitHubRepositories]
            );
            click_row_button(&mut app, "Weather", "Add");
            assert!(app.settings.launcher_widgets.is_full(), "cap of four applies to GitHub widgets too");
            let selection = app.settings.launcher_widgets.clone();
            let mut capped = widget_settings_app(selection.clone());
            settle(&mut capped);
            click_row_button(&mut capped, "Notes", "Add");
            assert_eq!(
                capped.settings.launcher_widgets.as_slice(),
                selection.as_slice(),
                "a fifth widget is rejected at the cap in {lang:?}"
            );
            let mut cleanup = widget_settings_app(selection);
            settle(&mut cleanup);
            for label in labels {
                click_row_button(&mut cleanup, label, "Remove");
            }
            assert_eq!(cleanup.settings.launcher_widgets.as_slice(), &[Widget::Weather], "GitHub widgets are removable in {lang:?}");
        });
    }
    let titles = result_titles(&searching(1, "github"));
    for want in labels {
        assert!(titles.contains(&want.to_string()), "`github` search finds {want}: {titles:?}");
    }
}

#[test]
fn github_widget_copy_is_translated_and_rendered_in_every_language() {
    use ferrocast_core::i18n::{take_misses, tr_in, with_language, Lang};
    const KEYS: &[&str] = &[
        GITHUB_LABEL_PULL_REQUESTS,
        GITHUB_LABEL_NOTIFICATIONS,
        GITHUB_LABEL_REPOSITORIES,
        "Shows your open GitHub pull requests and review requests.",
        "Shows your unread GitHub notifications.",
        "Shows your recently updated GitHub repositories.",
        GITHUB_SIGNED_OUT,
        "GitHub settings",
        "Open on GitHub",
        "Copy URL",
        "Loading GitHub pull requests…",
        "Loading GitHub notifications…",
        "Loading GitHub repositories…",
        "No open pull requests",
        "No unread notifications",
        "No recently updated repositories",
        "Private",
    ];
    let now = 1_700_000_000;
    for lang in Lang::ALL {
        for key in KEYS {
            let got = tr_in(key, lang);
            if lang == Lang::En {
                assert_eq!(got.as_ref(), *key, "English source key");
            } else {
                assert_ne!(got.as_ref(), *key, "{lang:?} missing translation for {key:?}");
            }
        }
        if lang == Lang::En {
            continue;
        }
        with_language(lang, || {
            let _ = take_misses();
            for widget in [Widget::GitHubPullRequests, Widget::GitHubNotifications, Widget::GitHubRepositories] {
                // Card states: signed out, unauthorized, loading, error, empty, populated.
                let mut app = widget_app(Widgets::new([widget]));
                freeze_home_now(&mut app, now);
                let _ = compact_texts(&mut app, vec![]);
                set_github_state(&mut app, widget, 0, Some(GitHubError::Unauthorized), false, GitHubTokenSource::None);
                let _ = compact_texts(&mut app, vec![]);
                set_github_state(&mut app, widget, 0, None, true, GitHubTokenSource::None);
                let _ = compact_texts(&mut app, vec![]);
                let error = GitHubError::Transport("offline".into());
                set_github_state(&mut app, widget, 0, Some(error.clone()), false, GitHubTokenSource::None);
                let _ = compact_texts(&mut app, vec![]);
                assert_ne!(crate::github_ctl::error_message(&error), "");
                set_github_state(&mut app, widget, 1, None, false, GitHubTokenSource::Keychain);
                let _ = compact_texts(&mut app, vec![]);
                set_github_state(&mut app, widget, 2, None, false, GitHubTokenSource::Keychain);
                let _ = compact_texts(&mut app, vec![]);

                // Detail states: populated, empty, error, loading and signed out.
                app.widget_runtime.detail = Some(widget);
                let _ = compact_texts(&mut app, vec![]);
                set_github_state(&mut app, widget, 1, None, false, GitHubTokenSource::Keychain);
                let _ = compact_texts(&mut app, vec![]);
                let error = GitHubError::Forbidden { message: "scope".into() };
                set_github_state(&mut app, widget, 0, Some(error), false, GitHubTokenSource::Keychain);
                let _ = compact_texts(&mut app, vec![]);
                set_github_state(&mut app, widget, 0, None, true, GitHubTokenSource::None);
                let _ = compact_texts(&mut app, vec![]);
                set_github_state(&mut app, widget, 0, None, false, GitHubTokenSource::None);
                let _ = compact_texts(&mut app, vec![]);
            }
            let misses: Vec<String> = take_misses()
                .into_iter()
                .filter(|m| !matches!(m.as_str(), "Ferrocast" | "Notion" | "Obsidian") && !m.starts_with("http"))
                .collect();
            assert!(misses.is_empty(), "{lang:?} GitHub widget strings without translation: {misses:?}");
        });
    }
}

// ---- T10: Raycast extension widgets in the launcher and Settings

use crate::ext_widgets::{SpawnRequest, WidgetProcess, WidgetSpawner};
use ferrocast_core::extensions::manifest::{self, Manifest};
use ferrocast_core::extensions::node::NodeInfo;
use ferrocast_core::extensions::protocol::{HostMsg, Node, RuntimeMsg};
use ferrocast_core::extensions::sidecar::Event as ExtEvent;
use ferrocast_core::extensions::storage;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

struct ExtTestDir(PathBuf);

impl ExtTestDir {
    fn new(prefix: &str) -> Self {
        let p = std::env::temp_dir().join(format!("fc-t10-{prefix}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&p).unwrap();
        ExtTestDir(p)
    }
}

impl Drop for ExtTestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone, Default)]
struct ExtHub {
    launched: Arc<Mutex<Vec<SpawnRequest>>>,
    sent: Arc<Mutex<std::collections::HashMap<u64, Vec<HostMsg>>>>,
    alive: Arc<Mutex<std::collections::HashSet<u64>>>,
}

impl ExtHub {
    fn spawner(&self) -> Box<dyn WidgetSpawner> {
        Box::new(ExtSpawner { hub: self.clone() })
    }
    fn launches(&self) -> Vec<SpawnRequest> {
        self.launched.lock().unwrap().clone()
    }
    fn sent(&self, id: u64) -> Vec<HostMsg> {
        self.sent.lock().unwrap().get(&id).cloned().unwrap_or_default()
    }
}

struct ExtSpawner {
    hub: ExtHub,
}

struct ExtProcess {
    id: u64,
    hub: ExtHub,
}

impl WidgetSpawner for ExtSpawner {
    fn spawn(&mut self, req: SpawnRequest) -> Result<Box<dyn WidgetProcess>, String> {
        let id = req.session_id;
        self.hub.launched.lock().unwrap().push(req);
        self.hub.sent.lock().unwrap().entry(id).or_default();
        self.hub.alive.lock().unwrap().insert(id);
        Ok(Box::new(ExtProcess { id, hub: self.hub.clone() }))
    }
}

impl WidgetProcess for ExtProcess {
    fn send(&mut self, msg: &HostMsg) -> Result<(), String> {
        if !self.hub.alive.lock().unwrap().contains(&self.id) {
            return Err("closed".into());
        }
        self.hub.sent.lock().unwrap().entry(self.id).or_default().push(msg.clone());
        Ok(())
    }
}

impl Drop for ExtProcess {
    fn drop(&mut self) {
        self.hub.alive.lock().unwrap().remove(&self.id);
    }
}

fn t10_node(t: &str, props: Value, children: Vec<Node>) -> Node {
    Node { t: t.into(), p: props.as_object().cloned().unwrap_or_default(), c: children }
}

fn t10_manifest(dir: &ExtTestDir, body: &str, files: &[(&str, &str)]) -> Manifest {
    std::fs::write(dir.0.join("package.json"), body).unwrap();
    for (name, content) in files {
        let p = dir.0.join(name);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(p, content).unwrap();
    }
    let mut m = manifest::parse_manifest(body).unwrap();
    m.dir = dir.0.clone();
    m
}

fn t10_pkg(widget_name: &str, widget_title: &str, widget_extra: &str) -> String {
    format!(
        r#"{{"name":"ext","title":"Tools","widgets":[{{"name":"{widget_name}","title":"{widget_title}","description":"Board card","icon":"icon.png"{widget_extra}}}]}}"#
    )
}

struct ExtFixture {
    app: App,
    hub: ExtHub,
    reference: WidgetRef,
    _dir: ExtTestDir,
    widget: String,
}

impl ExtFixture {
    fn new(prefix: &str, pkg: &str, files: &[(&str, &str)], widget: &str) -> Self {
        let dir = ExtTestDir::new(prefix);
        let manifest = t10_manifest(&dir, pkg, files);
        let mut app = compact_app();
        app.ext.test_set_manifests(vec![manifest]);
        app.ext.test_set_node(Some(NodeInfo { path: PathBuf::from("/nonexistent/node"), version: (22, 1, 0) }));
        app.settings.run_raycast_extensions = true;
        app.settings.compact_mode = true;
        let reference = WidgetRef::extension("ext", widget).unwrap();
        app.settings.launcher_widgets = Widgets::new([reference.clone()]);
        let hub = ExtHub::default();
        app.ext.widgets.set_spawner(hub.spawner());
        ExtFixture { app, hub, reference, _dir: dir, widget: widget.to_string() }
    }

    fn start(&mut self, now: Instant) -> u64 {
        self.app.ext_widgets_tick(now);
        self.app.ext_widget_state(&self.reference).expect("state").session.expect("session")
    }

    fn send_card(&mut self, session: u64, tree: Node, now: Instant) {
        self.app.ext_widget_event_at(session, ExtEvent::Msg(RuntimeMsg::Widget { widget: self.widget.clone(), tree }), now);
    }

    fn width(&mut self, units: u8) {
        let key = self.reference.key();
        self.app.settings.launcher_widget_widths.insert(key, units);
    }

    fn render(&mut self) -> Vec<(String, Rect)> {
        compact_texts(&mut self.app, vec![])
    }

    fn text(&self, texts: &[(String, Rect)], want: &str) -> Option<Rect> {
        texts.iter().find(|(t, _)| t == want).map(|(_, r)| *r)
    }
}

fn t10_status(title: &str, subtitle: &str) -> Node {
    t10_node("Widget.Status", json!({"isLoading": false, "title": title, "subtitle": subtitle, "icon": "star"}), vec![])
}

fn t10_card_action(id: &str, title: &str) -> Node {
    t10_node("Action", json!({"_id": id, "title": title}), vec![])
}

#[test]
fn t10_mixed_row_layout_resize_reorder_remove_and_height() {
    let pkg = t10_pkg("board", "Board", "");
    let mut f = ExtFixture::new("mixed", &pkg, &[("board.js", "//")], "board");
    f.app.settings.launcher_widgets =
        Widgets::new([WidgetRef::Native(Widget::RecentCommand), f.reference.clone(), WidgetRef::Native(Widget::Notes)]);
    let now = Instant::now();
    let session = f.start(now);
    f.send_card(session, t10_status("Board Title", "Sub"), now + Duration::from_millis(10));
    let _ = f.render();
    let hook = lw::hook(&f.app.ctx).expect("compact hook");
    assert_eq!(hook.tiles.len(), 3, "mixed native+extension row renders every card");
    assert_eq!(hook.tiles[1].0, f.reference, "extension card sits in selection order");
    let widths = [4u8, 4, 4];
    assert_tiles_pack(&f.app, &widths, "mixed row");
    let texts = f.render();
    assert!(f.text(&texts, "Board Title").is_some(), "extension card content drawn: {texts:?}");

    // Resize the extension card through the same edge-drag pipeline; the key is the WidgetRef key.
    let rect = tile_rect(&f.app, f.reference.clone());
    assert_eq!(rect, hook.tiles[1].1);
    let pos = edge_handle_point(rect, true);
    let unit = rect.width() / 4.0;
    pointer_pos(&mut f.app, pos);
    pointer_button(&mut f.app, pos, true);
    pointer_pos(&mut f.app, Pos2::new(pos.x + 2.0 * unit, pos.y));
    pointer_button(&mut f.app, Pos2::new(pos.x + 2.0 * unit, pos.y), false);
    frame(&mut f.app);
    let ext_key = f.reference.key();
    assert_eq!(f.app.settings.launcher_widget_widths.get(&ext_key), Some(&6), "extension resize persists under WidgetRef::key");

    // Reorder via the dots menu; move right then hide removes it and clears interaction state.
    open_widget_menu(&mut f.app, f.reference.clone());
    assert!(menu_item(&f.app, "move_right").1, "move right enabled for middle card");
    click_menu_item(&mut f.app, "move_right");
    assert_eq!(
        f.app.settings.launcher_widgets.as_slice(),
        &[WidgetRef::Native(Widget::RecentCommand), WidgetRef::Native(Widget::Notes), f.reference.clone(),]
    );
    open_widget_menu(&mut f.app, f.reference.clone());
    assert!(menu_item(&f.app, "hide").1, "hide enabled for extension card");
    click_menu_item(&mut f.app, "hide");
    assert!(!f.app.settings.launcher_widgets.contains(f.reference.clone()), "extension card removed from selection");
    assert!(!lw::widget_interaction_active(&f.app.ctx), "interaction state cleared on selection change");
    let _ = std::fs::remove_dir_all(&f.app.store.root);
}

#[test]
fn t10_settings_widgets_catalog_adds_moves_caps_disabled_and_removes_missing() {
    let dir = ExtTestDir::new("catalog");
    let body = t10_pkg("board", "Board", r#","preferences":[{"name":"token","type":"password","title":"API token"}]"#);
    let manifest = t10_manifest(&dir, &body, &[("board.js", "//")]);
    let mut app = widget_settings_app(Widgets::empty());
    app.settings.run_raycast_extensions = true;
    app.ext.test_set_manifests(vec![manifest]);
    settle(&mut app);
    let texts: Vec<String> = render_texts(&mut app, vec![]).into_iter().map(|(t, _)| t).collect();
    assert!(texts.iter().any(|t| t == "Tools · Board"), "catalog lists extension + widget title: {texts:?}");
    assert!(texts.iter().any(|t| t == "Board card"), "catalog shows extension description: {texts:?}");

    click_row_button(&mut app, "Tools · Board", "Add");
    let ext = WidgetRef::extension("ext", "board").unwrap();
    assert_eq!(app.settings.launcher_widgets.as_slice(), std::slice::from_ref(&ext));
    click_row_button(&mut app, "Recent command", "Add");
    render(&mut app, vec![]);
    click_row_button(&mut app, "Tools · Board", "Move right");
    assert_eq!(
        app.settings.launcher_widgets.as_slice(),
        &[WidgetRef::Native(Widget::RecentCommand), ext.clone()],
        "extension move uses WidgetRef keys"
    );
    // cap four mixed cards
    click_row_button(&mut app, "Activity", "Add");
    click_row_button(&mut app, "Now Playing", "Add");
    assert_eq!(app.settings.launcher_widgets.len(), 4);
    let row = reach_settings_row(&mut app, "Notes");
    let texts = render_texts(&mut app, vec![]);
    let add_rect =
        texts.iter().find(|(t, r)| t == "Add" && row.expand(2.0).contains_rect(*r)).map(|(_, r)| *r).expect("fifth row draws disabled Add");
    click_at(&mut app, add_rect.center());
    assert_eq!(app.settings.launcher_widgets.len(), 4, "mixed cap four rejects a fifth card");

    // disabled extension still listed with a clear hint, selected entry still removable
    click_row_button(&mut app, "Tools · Board", "Remove");
    assert!(!app.settings.launcher_widgets.contains(ext.clone()));
    let mut app2 = widget_settings_app(Widgets::new([ext.clone()]));
    app2.settings.run_raycast_extensions = true;
    app2.settings.raycast_extensions_disabled = vec!["ext".into()];
    app2.ext.test_set_manifests(vec![t10_manifest(&dir, &body, &[("board.js", "//")])]);
    settle(&mut app2);
    let hint = tr("This extension is turned off in Settings → Integrations.").into_owned();
    let texts: Vec<String> = render_texts(&mut app2, vec![]).into_iter().map(|(t, _)| t).collect();
    assert!(texts.contains(&hint), "disabled extension hint visible: {texts:?}");
    click_row_button(&mut app2, "Tools · Board", "Remove");
    assert!(app2.settings.launcher_widgets.is_empty(), "disabled selected extension remains removable");

    // missing selected extension entry remains visible and removable
    let gone = WidgetRef::extension("gone", "card").unwrap();
    let mut app3 = widget_settings_app(Widgets::new([gone.clone()]));
    app3.settings.run_raycast_extensions = true;
    settle(&mut app3);
    let texts: Vec<String> = render_texts(&mut app3, vec![]).into_iter().map(|(t, _)| t).collect();
    let unavailable = tr("Unavailable: the extension or widget is not installed.").into_owned();
    assert!(texts.iter().any(|t| t == "gone · card"), "missing extension row title: {texts:?}");
    assert!(texts.contains(&unavailable), "missing extension row hint: {texts:?}");
    click_row_button(&mut app3, "gone · card", "Remove");
    assert!(app3.settings.launcher_widgets.is_empty());
    let _ = std::fs::remove_dir_all(&app.store.root);
    let _ = std::fs::remove_dir_all(&app2.store.root);
    let _ = std::fs::remove_dir_all(&app3.store.root);
}

#[test]
fn t10_display_states_loading_setup_error_missing_disabled_and_cached() {
    // Loading placeholder uses the manifest title.
    let pkg = t10_pkg("board", "Board Widget", "");
    let mut load = ExtFixture::new("loading", &pkg, &[("board.js", "//")], "board");
    let now = Instant::now();
    load.app.ext_widgets_tick(now);
    let texts = load.render();
    assert!(load.text(&texts, "Board Widget").is_some(), "manifest title on loading card: {texts:?}");
    assert!(load.text(&texts, "Loading…").is_some(), "loading state localized: {texts:?}");

    // SetupRequired offers Configure and opens the dedicated extension widget config screen.
    let pkg_req = t10_pkg("board", "Board", r#","preferences":[{"name":"token","type":"password","title":"API token","required":true}]"#);
    let mut setup = ExtFixture::new("setup", &pkg_req, &[("board.js", "//")], "board");
    setup.app.ext_widgets_tick(now);
    let texts = setup.render();
    assert!(setup.text(&texts, "Setup required").is_some(), "setup required title: {texts:?}");
    let configure = setup.text(&texts, "Configure…").expect("Configure button");
    click_compact(&mut setup.app, configure.center());
    assert!(
        matches!(setup.app.view(), View::WidgetConfig { reference } if *reference == setup.reference),
        "Configure opens the extension widget config screen: {:?}",
        setup.app.view_title()
    );

    // Runtime error offers Retry / Show error; Retry relaunches.
    let mut err = ExtFixture::new("runtime-error", &pkg, &[("board.js", "//")], "board");
    let session = err.start(now);
    err.send_card(session, t10_status("Old", ""), now + Duration::from_millis(5));
    err.app.ext_widget_event_at(
        session,
        ExtEvent::Msg(RuntimeMsg::WidgetError { widget: "board".into(), message: "boom".into() }),
        now + Duration::from_millis(20),
    );
    let texts = err.render();
    assert!(err.text(&texts, "Widget error").is_some(), "runtime error title: {texts:?}");
    let retry = err.text(&texts, "Retry").expect("Retry button");
    assert!(err.text(&texts, "Show error").is_some(), "Show error affordance");
    let launches_before = err.hub.launches().len();
    click_compact(&mut err.app, retry.center());
    assert!(err.hub.launches().len() > launches_before, "Retry starts a fresh run");

    // Missing extension shows unavailable state and can be removed from its dots menu.
    let mut missing = ExtFixture::new("missing", &pkg, &[("board.js", "//")], "board");
    missing.app.ext.test_set_manifests(vec![]);
    missing.app.ext_widgets_tick(now);
    let texts = missing.render();
    assert!(missing.text(&texts, "Extension not installed").is_some(), "missing state: {texts:?}");
    open_widget_menu(&mut missing.app, missing.reference.clone());
    assert!(menu_item(&missing.app, "hide").1);

    // Turned-off extension: clear disabled card, no spawn.
    let mut disabled = ExtFixture::new("disabled", &pkg, &[("board.js", "//")], "board");
    disabled.app.settings.raycast_extensions_disabled = vec!["ext".into()];
    disabled.app.ext_widgets_tick(now);
    assert!(disabled.hub.launches().is_empty(), "disabled extension never spawns a widget process");
    let texts = disabled.render();
    assert!(disabled.text(&texts, "Extension turned off").is_some(), "disabled card: {texts:?}");
    assert!(
        disabled.text(&texts, &tr("Enable Raycast extensions in Settings → Integrations to use this widget.")).is_some(),
        "disabled hint: {texts:?}"
    );

    // Cached non-live card renders but refuses actions with a localized toast.
    let mut cached = ExtFixture::new("cached", &pkg, &[("board.js", "//")], "board");
    let session = cached.start(now);
    cached.send_card(
        session,
        t10_node(
            "Widget.Status",
            json!({"isLoading": false, "title": "Cached Card"}),
            vec![t10_node("ActionPanel", json!({}), vec![t10_card_action("card:0", "Run")])],
        ),
        now + Duration::from_millis(5),
    );
    cached.app.ext.widgets.stop_visible_sessions();
    let texts = cached.render();
    assert!(cached.text(&texts, "Cached Card").is_some(), "cached card content stays visible: {texts:?}");
    assert!(cached.text(&texts, "Cached").is_some(), "cached marker shown");
    let tile = tile_rect(&cached.app, cached.reference.clone());
    click_compact(&mut cached.app, Pos2::new(tile.min.x + tile.width() * 0.5, tile.min.y + 80.0));
    assert!(
        !cached.hub.sent(session).iter().any(|m| matches!(m, HostMsg::Action { .. })),
        "cached non-live card must not dispatch actions"
    );
    assert!(cached.app.toast.as_ref().is_some_and(|t| t.0.contains("not running")), "localized refusal toast: {:?}", cached.app.toast);
    let _ = std::fs::remove_dir_all(&load.app.store.root);
    let _ = std::fs::remove_dir_all(&setup.app.store.root);
    let _ = std::fs::remove_dir_all(&err.app.store.root);
    let _ = std::fs::remove_dir_all(&missing.app.store.root);
    let _ = std::fs::remove_dir_all(&disabled.app.store.root);
    let _ = std::fs::remove_dir_all(&cached.app.store.root);
}

#[test]
fn t10_status_list_stats_gauges_render_at_three_and_twelve() {
    let pkg = t10_pkg("board", "Board", "");
    let mut f = ExtFixture::new("templates1", &pkg, &[("board.js", "//")], "board");
    let now = Instant::now();
    let session = f.start(now);
    let list_items = |layout: &str, labels: &[&str]| -> Node {
        let mut children = vec![t10_node("ActionPanel", json!({}), vec![])];
        for (i, label) in labels.iter().enumerate() {
            children.push(t10_node(
                "Widget.List.Item",
                json!({"id": format!("i{i}"), "title": label, "subtitle": {"value": format!("sub{i}"), "color": "green"},
                    "icon": "star.png", "accessories": [{"text": "9+"}]}),
                vec![],
            ));
        }
        t10_node("Widget.List", json!({"isLoading": false, "title": "Items", "layout": layout}), children)
    };
    // Status at 3 units and 12 units
    f.width(3);
    f.send_card(session, t10_status("StatusTitle", "StatusSub"), now + Duration::from_millis(5));
    let texts = f.render();
    assert!(f.text(&texts, "StatusTitle").is_some() && f.text(&texts, "StatusSub").is_some(), "status texts: {texts:?}");
    let tile = tile_rect(&f.app, f.reference.clone());
    for (t, r) in &texts {
        if tile.expand(1.0).contains(r.center()) {
            assert!(tile.expand(1.0).contains_rect(*r), "status text {t:?} at {r:?} escaped tile {tile:?}");
        }
    }
    f.width(12);
    let texts = f.render();
    assert!(f.text(&texts, "StatusTitle").is_some());

    // List tiles counts: 3 -> 1 item, 12 -> 4 items
    let labels: Vec<String> = (1..=10).map(|i| format!("Item{i}")).collect();
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    f.width(3);
    f.send_card(session, list_items("tiles", &refs), now + Duration::from_millis(10));
    let texts = f.render();
    assert!(f.text(&texts, "Item1").is_some(), "3-unit tiles shows first item");
    assert!(f.text(&texts, "Item2").is_none(), "3-unit tiles shows one tile: {texts:?}");
    assert!(f.text(&texts, "sub0").is_some() && f.text(&texts, "9+").is_some(), "subtitle and accessory drawn");
    f.width(12);
    let texts = f.render();
    for i in 1..=4 {
        assert!(f.text(&texts, &format!("Item{i}")).is_some(), "12-unit tiles shows item {i}");
    }
    assert!(f.text(&texts, "Item5").is_none(), "12-unit tiles shows four tiles max");

    // List rows counts: 3 -> 3, 12 -> 9
    f.width(3);
    f.send_card(session, list_items("rows", &refs), now + Duration::from_millis(15));
    let texts = f.render();
    for i in 1..=3 {
        assert!(f.text(&texts, &format!("Item{i}")).is_some(), "3-unit rows shows item {i}");
    }
    assert!(f.text(&texts, "Item4").is_none(), "3-unit rows max three: {texts:?}");
    f.width(12);
    let texts = f.render();
    for i in 1..=9 {
        assert!(f.text(&texts, &format!("Item{i}")).is_some(), "12-unit rows shows item {i}");
    }
    assert!(f.text(&texts, "Item10").is_none(), "12-unit rows max nine");

    // Empty list state uses Widget.EmptyState.
    let empty = t10_node(
        "Widget.List",
        json!({"isLoading": false, "layout": "rows"}),
        vec![t10_node("Widget.EmptyState", json!({"title": "Nothing here", "subtitle": "Add some items"}), vec![])],
    );
    f.send_card(session, empty, now + Duration::from_millis(20));
    let texts = f.render();
    assert!(f.text(&texts, "Nothing here").is_some() && f.text(&texts, "Add some items").is_some());

    // Stats 1..4 by width
    let stat_children = (1..=4)
        .map(|i| {
            t10_node(
                "Widget.Stats.Item",
                json!({"title": format!("Stat{i}"), "value": format!("V{i}"), "fraction": 0.5, "color": "red"}),
                vec![],
            )
        })
        .collect();
    let stats = t10_node("Widget.Stats", json!({"isLoading": false}), stat_children);
    f.width(3);
    f.send_card(session, stats.clone(), now + Duration::from_millis(25));
    let texts = f.render();
    assert!(f.text(&texts, "V1").is_some() && f.text(&texts, "Stat1").is_some());
    assert!(f.text(&texts, "V2").is_none(), "3-unit stats shows one stat: {texts:?}");
    f.width(12);
    let texts = f.render();
    for i in 1..=4 {
        assert!(f.text(&texts, &format!("V{i}")).is_some(), "12-unit stats shows stat {i}");
    }

    // Gauges ring + dial
    let gauges = |variant: &str| -> Node {
        t10_node(
            "Widget.Gauges",
            json!({"isLoading": false, "variant": variant}),
            vec![
                t10_node(
                    "Widget.Gauges.Item",
                    json!({"title": "Disk", "value": "75%", "subtitle": "used", "fraction": 0.75, "color": "blue"}),
                    vec![],
                ),
                t10_node(
                    "Widget.Gauges.Item",
                    json!({"title": "CPU", "value": "20%", "fraction": 0.2, "color": "green", "isStale": true}),
                    vec![],
                ),
            ],
        )
    };
    f.width(3);
    f.send_card(session, gauges("ring"), now + Duration::from_millis(30));
    let texts = f.render();
    assert!(f.text(&texts, "Disk").is_some() && f.text(&texts, "75%").is_some());
    assert!(f.text(&texts, "CPU").is_none(), "3-unit gauge shows one gauge");
    f.width(12);
    f.send_card(session, gauges("dial"), now + Duration::from_millis(35));
    let texts = f.render();
    assert!(f.text(&texts, "Disk").is_some() && f.text(&texts, "CPU").is_some(), "12-unit dial shows both gauges");
    let details = compact_details(&mut f.app, vec![]);
    assert!(!details.circles.is_empty() || !details.paths.is_empty(), "gauges draw arcs/needles");
    let _ = std::fs::remove_dir_all(&f.app.store.root);
}

#[test]
fn t10_charts_media_timer_and_clipping_render() {
    let pkg = t10_pkg("board", "Board", "");
    let mut f = ExtFixture::new("templates2", &pkg, &[("board.js", "//")], "board");
    let now_ms = 1_700_000_000_000i64;
    freeze_home_now(&mut f.app, 1_700_000_000);
    let now = Instant::now();
    let session = f.start(now);

    // Charts: plain gap, min/max/reference, color, accessories; 1 chart at 3 units, 2 at 12.
    let chart_children = |extra_title: &str| -> Vec<Node> {
        vec![
            t10_node(
                "Widget.Charts.Item",
                json!({"title": "ChartA", "points": [1.0, 2.0, null, 3.0, 4.0], "min": 0.0, "max": 4.0, "referenceLine": 2.0,
                    "color": "#FF0000", "accessories": ["acc"]}),
                vec![],
            ),
            t10_node(
                "Widget.Charts.Item",
                json!({"title": extra_title, "points": [{"time": now_ms - 2000, "value": 5.0}, {"time": now_ms, "value": 2.0}],
                    "color": "blue"}),
                vec![],
            ),
        ]
    };
    let charts = t10_node("Widget.Charts", json!({"isLoading": false}), chart_children("ChartB"));
    f.width(3);
    f.send_card(session, charts.clone(), now + Duration::from_millis(5));
    let texts = f.render();
    assert!(f.text(&texts, "ChartA").is_some(), "chart title drawn");
    assert!(f.text(&texts, "ChartB").is_none(), "3-unit chart shows one chart: {texts:?}");
    assert!(f.text(&texts, "acc").is_some(), "chart accessories line drawn");
    let details = compact_details(&mut f.app, vec![]);
    assert!(!details.paths.is_empty(), "chart line/gap/dashed reference draws paths");
    assert!(
        details.paths.iter().any(|p| p.stroke.color == egui::epaint::ColorMode::Solid(Color32::from_rgb(255, 0, 0))),
        "chart color parsed from hex"
    );
    f.width(12);
    let texts = f.render();
    assert!(f.text(&texts, "ChartA").is_some() && f.text(&texts, "ChartB").is_some(), "12-unit charts shows both");

    // Media playing extrapolates progress; controls dispatch media action ids.
    let media_tree = |playing: bool, with_media: bool| -> Node {
        let props = if with_media {
            json!({"isLoading": false, "media": {"title": "Track", "artist": "Artist", "position": 30.0,
                "observedAt": now_ms - 5000, "isPlaying": playing, "duration": 120.0, "artwork": "cover.png", "appIcon": "app.png"}})
        } else {
            json!({"isLoading": false})
        };
        let mut children = Vec::new();
        if !with_media {
            children.push(t10_node("Widget.EmptyState", json!({"title": "Nothing playing", "subtitle": "Play some music"}), vec![]));
        }
        children.push(t10_node(
            "ActionPanel",
            json!({}),
            vec![
                t10_node(
                    "Action.TogglePlayback",
                    json!({"_id": "media:toggle", "title": "Pause", "shortcut": {"modifiers": ["cmd"], "key": "p"}}),
                    vec![],
                ),
                t10_node("Action.NextTrack", json!({"_id": "media:next", "title": "Next Track"}), vec![]),
                t10_node("Action.PreviousTrack", json!({"_id": "media:previous", "title": "Previous Track"}), vec![]),
            ],
        ));
        t10_node("Widget.Media", props, children)
    };
    f.width(12);
    f.send_card(session, media_tree(true, true), now + Duration::from_millis(10));
    let texts = f.render();
    assert!(f.text(&texts, "Track").is_some() && f.text(&texts, "Artist").is_some(), "media texts: {texts:?}");
    assert!(f.text(&texts, "0:35 / 2:00").is_some(), "playing extrapolates 5s: {texts:?}");
    let hook = lw::hook(&f.app.ctx).expect("hook");
    let (_, frac) = hook.progress.expect("media progress");
    assert!((frac - 35.0 / 120.0).abs() < 0.02, "progress fraction {frac}");
    // click play/pause control (leftmost of the three controls, since they lay out right-to-left from previous)
    let control = hook.progress.expect("progress rect").0;
    let before = f.hub.sent(session).iter().filter(|m| matches!(m, HostMsg::Action { .. })).count();
    click_compact(&mut f.app, Pos2::new(control.min.x + 10.0, control.min.y - 2.0));
    let sent = f.hub.sent(session);
    assert!(
        sent.iter()
            .skip(before)
            .any(|m| matches!(m, HostMsg::Action { id, .. } if id == "media:toggle" || id == "media:next" || id == "media:previous")),
        "media control dispatches synthetic action id: {sent:?}"
    );
    // paused does not extrapolate
    f.send_card(session, media_tree(false, true), now + Duration::from_millis(15));
    let texts = f.render();
    assert!(f.text(&texts, "0:30 / 2:00").is_some(), "paused holds position: {texts:?}");
    // empty media state
    f.send_card(session, media_tree(false, false), now + Duration::from_millis(20));
    let texts = f.render();
    assert!(f.text(&texts, "Nothing playing").is_some() && f.text(&texts, "Play some music").is_some());

    // Timer countdown / stopwatch / paused / empty
    let timer = |props: Value, children: Vec<Node>| -> Node { t10_node("Widget.Timer", props, children) };
    f.send_card(
        session,
        timer(json!({"isLoading": false, "title": "Bake", "endsAt": now_ms + 65_000, "duration": 120.0, "color": "blue"}), vec![]),
        now + Duration::from_millis(25),
    );
    let texts = f.render();
    assert!(f.text(&texts, "Bake").is_some() && f.text(&texts, "1:05").is_some(), "countdown m:ss: {texts:?}");
    let details = compact_details(&mut f.app, vec![]);
    assert!(details.rects.iter().any(|r| r.rect.width() > 10.0 && r.rect.height() <= 6.0), "timer progress bar drawn");
    f.send_card(
        session,
        timer(json!({"isLoading": false, "title": "Run", "startedAt": now_ms - 3_661_000}), vec![]),
        now + Duration::from_millis(30),
    );
    let texts = f.render();
    assert!(f.text(&texts, "1:01:01").is_some(), "stopwatch h:mm:ss: {texts:?}");
    f.send_card(
        session,
        timer(json!({"isLoading": false, "title": "Run", "startedAt": now_ms - 3_661_000, "pausedAt": now_ms - 1000}), vec![]),
        now + Duration::from_millis(35),
    );
    let texts = f.render();
    assert!(f.text(&texts, "1:01:00").is_some(), "paused freezes: {texts:?}");
    f.send_card(
        session,
        timer(
            json!({"isLoading": false, "title": "Timer"}),
            vec![t10_node("Widget.EmptyState", json!({"title": "No timer", "subtitle": "Start one"}), vec![])],
        ),
        now + Duration::from_millis(40),
    );
    let texts = f.render();
    assert!(f.text(&texts, "No timer").is_some() && f.text(&texts, "Start one").is_some());

    // 3-unit clipping for long text.
    f.width(3);
    f.send_card(
        session,
        t10_status("A very long status title that cannot possibly fit", "And a very long subtitle too"),
        now + Duration::from_millis(45),
    );
    let texts = f.render();
    let tile = tile_rect(&f.app, f.reference.clone());
    for (t, r) in &texts {
        if tile.expand(1.5).contains(r.center()) {
            assert!(tile.expand(1.5).contains_rect(*r), "3-unit text {t:?} at {r:?} exceeds tile {tile:?}");
        }
    }
    let _ = std::fs::remove_dir_all(&f.app.store.root);
}

#[test]
fn t10_card_actions_items_hotkeys_submenu_menu_and_cached_disabled() {
    let pkg = t10_pkg("board", "Board", "");
    let mut f = ExtFixture::new("actions", &pkg, &[("board.js", "//")], "board");
    f.app.settings.launcher_widgets = Widgets::new([f.reference.clone(), WidgetRef::Native(Widget::Notes)]);
    let now = Instant::now();
    let session = f.start(now);
    let first = t10_node(
        "Widget.List.Item",
        json!({"id": "i1", "title": "First"}),
        vec![t10_node("ActionPanel", json!({}), vec![t10_card_action("card:1", "Do One")])],
    );
    let second = t10_node("Widget.List.Item", json!({"id": "i2", "title": "Second"}), vec![]);
    let tree = t10_node(
        "Widget.List",
        json!({"isLoading": false, "layout": "rows"}),
        vec![
            t10_node(
                "ActionPanel",
                json!({}),
                vec![
                    t10_card_action("card:0", "Card Action"),
                    t10_node("ActionPanel.Submenu", json!({"title": "More"}), vec![t10_card_action("sub:0", "Sub Action")]),
                ],
            ),
            first,
            second,
        ],
    );
    f.width(12);
    f.send_card(session, tree, now + Duration::from_millis(5));
    let texts = f.render();
    let actions = |hub: &ExtHub| -> Vec<String> {
        hub.sent(session)
            .into_iter()
            .filter_map(|m| match m {
                HostMsg::Action { id, .. } => Some(id),
                _ => None,
            })
            .collect()
    };
    assert!(actions(&f.hub).is_empty());
    // Item with actions runs its own first action.
    let first_rect = f.text(&texts, "First").expect("first row text");
    click_compact(&mut f.app, first_rect.center());
    assert_eq!(actions(&f.hub), vec!["card:1".to_string()], "item click dispatches item action");
    // Item without actions falls back to the card primary action.
    let texts = f.render();
    let second_rect = f.text(&texts, "Second").expect("second row text");
    click_compact(&mut f.app, second_rect.center());
    assert_eq!(actions(&f.hub), vec!["card:1".to_string(), "card:0".to_string()], "fallback card primary");

    // Cmd+1 while hovering the extension card dispatches the first item action.
    let tile = tile_rect(&f.app, f.reference.clone());
    let _ = render_compact(&mut f.app, vec![Event::PointerMoved(tile.center())]);
    let key_ev = Event::Key { key: Key::Num1, physical_key: Some(Key::Num1), pressed: true, repeat: false, modifiers: Modifiers::COMMAND };
    let _ = render_compact(&mut f.app, vec![Event::PointerMoved(tile.center()), key_ev]);
    assert_eq!(actions(&f.hub).last().map(String::as_str), Some("card:1"), "Cmd+1 dispatches first item action");

    // Dots menu lists card actions, submenu entries and built-in move/hide/manage; dispatch by id.
    open_widget_menu(&mut f.app, f.reference.clone());
    let texts = f.render();
    for label in ["Card Action", "More", "Sub Action"] {
        assert!(f.text(&texts, label).is_some(), "menu shows {label}: {texts:?}");
    }
    assert!(menu_item(&f.app, "card:0").1 && menu_item(&f.app, "sub:0").1);
    assert!(menu_item(&f.app, "move_left").1 || menu_item(&f.app, "move_right").1);
    assert!(menu_item(&f.app, "hide").1 && menu_item(&f.app, "manage").1);
    click_menu_item(&mut f.app, "sub:0");
    assert_eq!(actions(&f.hub).last().map(String::as_str), Some("sub:0"), "submenu action dispatches by id");

    // Cached: menu actions disabled and body clicks refused without sending.
    f.app.ext.widgets.stop_visible_sessions();
    let _ = f.render();
    open_widget_menu(&mut f.app, f.reference.clone());
    let _ = f.render();
    assert!(!menu_item(&f.app, "card:0").1, "cached card menu action disabled");
    assert!(!menu_item(&f.app, "sub:0").1, "cached submenu action disabled");
    let _ = render_compact(
        &mut f.app,
        vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }],
    );
    let _ = f.render();
    let before = actions(&f.hub).len();
    let cached_center = tile_rect(&f.app, f.reference.clone()).center();
    click_compact(&mut f.app, cached_center);
    assert_eq!(actions(&f.hub).len(), before, "cached click dispatches nothing");
    let _ = std::fs::remove_dir_all(&f.app.store.root);
}

#[test]
fn t10_widget_prefs_are_editable_saved_merged_and_reload_the_manager() {
    let pkg =
        t10_pkg("board", "Board", r#","preferences":[{"name":"widgetpref","type":"textfield","title":"Widget Pref","required":true}]"#);
    // Add an extension-level preference too.
    let pkg = pkg.replace(
        r#"{"name":"ext","title":"Tools","widgets""#,
        r#"{"name":"ext","title":"Tools","preferences":[{"name":"token","type":"password","title":"Ext Token","required":true}],"widgets""#,
    );
    let mut f = ExtFixture::new("prefs", &pkg, &[("board.js", "//")], "board");
    let now = Instant::now();
    f.app.ext_widgets_tick(now);
    let st = f.app.ext_widget_state(&f.reference).unwrap();
    assert_eq!(
        st.status,
        crate::ext_widgets::WidgetStatus::Error(crate::ext_widgets::WidgetErrorKind::SetupRequired(vec![
            "Ext Token".into(),
            "Widget Pref".into()
        ]))
    );
    assert!(f.hub.launches().is_empty());
    f.app.ext_open_prefs("ext", "");
    let edit = f.app.ext.prefs_edit().expect("prefs form");
    assert!(
        edit.values.contains_key("token") && !edit.values.contains_key("widgetpref"),
        "Settings keeps extension prefs and leaves widget-only prefs to the widget screen: {:?}",
        edit.values
    );
    f.app.ext.prefs_edit_mut().unwrap().values.insert("token".into(), json!("secret"));
    f.app.ext_save_prefs();
    let saved = storage::load_preferences(&f.app.store.root, "ext");
    assert_eq!(saved["token"], json!("secret"));
    // The dedicated widget screen saves only its own edited keys through the merge helper.
    let widget_values = serde_json::Map::from_iter([("widgetpref".to_string(), json!("board-x"))]);
    assert!(f.app.ext_save_widget_prefs("ext", widget_values));
    let saved = storage::load_preferences(&f.app.store.root, "ext");
    assert_eq!(saved["token"], json!("secret"));
    assert_eq!(saved["widgetpref"], json!("board-x"));
    // Saving prefs ticks the manager: missing required is cleared and a fresh launch carries merged values.
    let launch_count = f.hub.launches().len();
    assert!(launch_count >= 1, "prefs save triggers reload/launch: {launch_count}");
    let launches = f.hub.launches();
    let req = launches.last().unwrap();
    match &req.launch {
        HostMsg::Launch { preferences, .. } => {
            assert_eq!(preferences["token"], json!("secret"));
            assert_eq!(preferences["widgetpref"], json!("board-x"));
        }
        other => panic!("expected Launch, got {other:?}"),
    }
    let st = f.app.ext_widget_state(&f.reference).unwrap();
    assert!(!matches!(st.status, crate::ext_widgets::WidgetStatus::Error(crate::ext_widgets::WidgetErrorKind::SetupRequired(_))));
    let _ = std::fs::remove_dir_all(&f.app.store.root);
}

#[test]
fn t10_extension_widget_host_strings_are_translated_and_rendered_in_every_language() {
    use ferrocast_core::i18n::{take_misses, with_language, Lang};
    const KEYS: &[&str] = &[
        "Extension turned off",
        "Extension not installed",
        "Widget not found",
        "Widget file missing",
        "Setup required",
        "Widget timed out",
        "Widget error",
        "Could not start widget",
        "Widget stopped",
        "Configure…",
        "Show error",
        "Cached",
        "No items",
        "No media playing",
        "No timer set",
        "This extension is turned off in Settings → Integrations.",
        "Raycast widget extension",
        "Unavailable: the extension or widget is not installed.",
        "Enable Raycast extensions in Settings → Integrations to use this widget.",
        "That widget is not running yet",
        "Missing preferences: {names}",
    ];
    for lang in Lang::ALL.into_iter().filter(|l| *l != Lang::En) {
        for key in KEYS {
            assert_ne!(with_language(lang, || tr(key).into_owned()), *key, "{lang:?} missing {key:?}");
        }
        with_language(lang, || {
            let pkg =
                t10_pkg("board", "Board", r#","preferences":[{"name":"token","type":"password","title":"API token","required":true}]"#);
            let mut f = ExtFixture::new("i18n", &pkg, &[("board.js", "//")], "board");
            let _ = take_misses();
            f.app.ext_widgets_tick(Instant::now());
            let texts = f.render();
            assert!(f.text(&texts, &tr("Setup required")).is_some(), "{lang:?}: {texts:?}");
            assert!(f.text(&texts, &tr("Configure…")).is_some(), "{lang:?}: {texts:?}");
            open_widget_menu(&mut f.app, f.reference.clone());
            let _ = f.render();
            let _ = f.render();
            let misses: Vec<String> = take_misses()
                .into_iter()
                .filter(|m| !matches!(m.as_str(), "Ferrocast" | "Notion" | "Obsidian") && !m.starts_with("http"))
                .collect();
            assert!(misses.is_empty(), "{lang:?} extension widget strings without translation: {misses:?}");
            let _ = std::fs::remove_dir_all(&f.app.store.root);
        });
    }
}

// ---- T2: dedicated per-widget configuration screens and Settings cleanup

fn push_config(app: &mut App, reference: WidgetRef) {
    if !matches!(app.view(), View::WidgetConfig { .. }) {
        app.push(View::WidgetConfig { reference });
    }
    frame(app);
    frame(app);
}

fn config_texts(app: &mut App) -> Vec<(String, Rect)> {
    let _ = render_texts(app, vec![]);
    render_texts(app, vec![])
}

fn scroll_config_to(app: &mut App, label: &str) -> Rect {
    let body_top = 62.0;
    let body_bottom = ui::HEIGHT - ui::FOOTER_H - 6.0;
    for _ in 0..40 {
        let texts = render_texts(app, vec![]);
        if let Some(r) = texts
            .iter()
            .find(|(t, r)| t == label && r.center().y > body_top && r.center().y < body_bottom && r.center().x < ui::WIDTH - 20.0)
            .map(|(_, r)| *r)
        {
            return r;
        }
        render(app, vec![Event::PointerMoved(Pos2::new(ui::WIDTH * 0.5, ui::HEIGHT * 0.5))]);
        render(
            app,
            vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, -110.0),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
            }],
        );
        render(app, vec![]);
    }
    let texts = render_texts(app, vec![]);
    panic!(
        "no visible `{label}` on the config screen after scrolling: {:?}",
        texts.iter().map(|(t, r)| (t.as_str(), *r)).collect::<Vec<_>>()
    );
}

fn click_config_text(app: &mut App, label: &str) {
    let r = scroll_config_to(app, label);
    click_at(app, r.center());
    frame(app);
}

#[test]
fn t2_settings_widgets_rows_configure_opens_config_for_native_and_extension_and_hides_inline_forms() {
    let mut app = widget_settings_app(Widgets::new([Widget::NowPlaying]));
    settle(&mut app);
    let rows = drawn_rows(&app);
    for gone in ["Weather city", "Weather unit", "Markets settings", "Stock symbols", "Crypto assets"] {
        assert!(!rows.iter().any(|(t, n)| *t == 1 && n == gone), "Widgets hides inline row `{gone}`: {rows:?}");
    }
    click_row_button(&mut app, "Now Playing", "Configure…");
    frame(&mut app);
    frame(&mut app);
    assert!(
        matches!(app.view(), View::WidgetConfig { reference } if *reference == WidgetRef::Native(Widget::NowPlaying)),
        "selected native row Configure opens its config screen: {:?}",
        app.view_title()
    );
    // Esc returns to Settings → Widgets with the tab preserved.
    let _ = render_compact(
        &mut app,
        vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }],
    );
    frame(&mut app);
    frame(&mut app);
    assert!(matches!(app.view(), View::Settings), "Esc pops back to Settings");
    assert_eq!(tab_of(&app), Some(1), "the Widgets tab stays selected");
    let _ = std::fs::remove_dir_all(&app.store.root);

    // Extension rows expose Configure… and open the new config view, not Integrations prefs.
    let dir = ExtTestDir::new("t2settingscfg");
    let body = t10_pkg("board", "Board", "");
    let manifest = t10_manifest(&dir, &body, &[("board.js", "//")]);
    let ext = WidgetRef::extension("ext", "board").unwrap();
    let mut app = widget_settings_app(Widgets::new([WidgetRef::Native(Widget::NowPlaying), ext.clone()]));
    app.settings.run_raycast_extensions = true;
    app.ext.test_set_manifests(vec![manifest]);
    settle(&mut app);
    click_row_button(&mut app, "Tools · Board", "Configure…");
    frame(&mut app);
    frame(&mut app);
    assert!(
        matches!(app.view(), View::WidgetConfig { reference } if *reference == ext),
        "selected extension row Configure opens its config screen: {:?}",
        app.view_title()
    );
    let texts = config_texts(&mut app);
    for want in ["Board", "Board card", "Tools · ext"] {
        assert!(has_text(&texts, want), "extension config identity missing `{want}`: {texts:?}");
    }
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[test]
fn t2_config_back_and_escape_pop_to_previous_settings_or_root() {
    let mut app = widget_settings_app(Widgets::new([Widget::Notes]));
    settle(&mut app);
    click_row_button(&mut app, "Notes", "Configure…");
    frame(&mut app);
    frame(&mut app);
    assert!(matches!(app.view(), View::WidgetConfig { reference } if *reference == WidgetRef::Native(Widget::Notes)));
    // Click the header's Back arrow.
    let texts = config_texts(&mut app);
    let back = texts.iter().find(|(t, _)| t == "←").map(|(_, r)| *r).expect("header back arrow");
    click_at(&mut app, back.center());
    frame(&mut app);
    frame(&mut app);
    assert!(matches!(app.view(), View::Settings), "Back arrow pops to Settings");
    assert_eq!(tab_of(&app), Some(1));
    assert!(!app.compact_home());

    // Esc also returns to Settings, and then opening from the root returns to the compact home.
    let _ = std::fs::remove_dir_all(&app.store.root);
    let mut root = widget_app(Widgets::new([Widget::Notes]));
    open_widget_menu(&mut root, Widget::Notes);
    click_menu_item(&mut root, "widget_settings");
    frame(&mut root);
    frame(&mut root);
    assert!(matches!(root.view(), View::WidgetConfig { reference } if *reference == WidgetRef::Native(Widget::Notes)));
    let texts = config_texts(&mut root);
    let back = texts.iter().find(|(t, _)| t == "←").map(|(_, r)| *r).expect("header back arrow");
    click_at(&mut root, back.center());
    frame(&mut root);
    frame(&mut root);
    assert!(matches!(root.view(), View::Root), "Back from a home-opened config returns to root");
    assert!(root.compact_home(), "compact home is only for Root");
    let _ = std::fs::remove_dir_all(&root.store.root);
}

#[test]
fn t2_config_card_width_add_remove_persist_and_respect_the_four_widget_cap() {
    let mut app = widget_settings_app(Widgets::new([Widget::Notes]));
    settle(&mut app);
    click_row_button(&mut app, "Notes", "Configure…");
    frame(&mut app);
    frame(&mut app);
    let initial = config_texts(&mut app);
    assert!(has_text(&initial, "In launcher"), "selected widget shows its launcher state: {initial:?}");
    let _ = scroll_config_to(&mut app, "Width");
    let texts = config_texts(&mut app);
    for want in ["Card", "Width", "Default", "3", "4", "6", "8", "9", "12"] {
        assert!(has_text(&texts, want), "config Card section missing `{want}`: {texts:?}");
    }
    let _ = scroll_config_to(&mut app, "Remove");
    let texts = config_texts(&mut app);
    for want in ["Launcher", "Remove"] {
        assert!(has_text(&texts, want), "config Card section missing `{want}`: {texts:?}");
    }
    assert!(!has_text(&texts, "Add"), "a selected widget offers Remove, not Add");

    // Width override persists immediately under WidgetRef::key.
    click_config_text(&mut app, "9");
    assert_eq!(app.settings.launcher_widget_widths.get("notes"), Some(&9));
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.launcher_widget_widths.get("notes"), Some(&9), "width override saved to disk");

    // Default clears the override and persists.
    click_config_text(&mut app, "Default");
    assert!(!app.settings.launcher_widget_widths.contains_key("notes"));
    let saved: Settings = app.store.load("settings.json");
    assert!(!saved.launcher_widget_widths.contains_key("notes"), "Default removes the saved override");

    // Removing clears selection/interaction state and keeps the width override semantics.
    click_config_text(&mut app, "9");
    click_config_text(&mut app, "Remove");
    assert!(!app.settings.launcher_widgets.contains(Widget::Notes));
    assert_eq!(app.settings.launcher_widget_widths.get("notes"), Some(&9), "remove keeps width overrides like the launcher menu");
    assert!(matches!(app.view(), View::WidgetConfig { reference } if *reference == WidgetRef::Native(Widget::Notes)));
    assert!(!lw::widget_interaction_active(&app.ctx), "remove clears widget interaction state");
    let saved: Settings = app.store.load("settings.json");
    assert!(!saved.launcher_widgets.contains(Widget::Notes), "removal saved to disk");
    let _ = scroll_config_to(&mut app, "Add");
    let texts = config_texts(&mut app);
    assert!(has_text(&texts, "Add") && has_text(&texts, "Not in launcher"), "unselected screen offers Add: {texts:?}");

    // Adding persists and keeps the override.
    click_config_text(&mut app, "Add");
    assert!(app.settings.launcher_widgets.contains(Widget::Notes));
    assert_eq!(app.settings.launcher_widget_widths.get("notes"), Some(&9));
    let saved: Settings = app.store.load("settings.json");
    assert!(saved.launcher_widgets.contains(Widget::Notes));
    assert!(!lw::widget_interaction_active(&app.ctx), "add clears widget interaction state");
    let _ = std::fs::remove_dir_all(&app.store.root);

    // Full launcher: Add is disabled and the hint is shown; clicking it changes nothing.
    let full = Widgets::new([Widget::RecentCommand, Widget::Activity, Widget::NowPlaying, Widget::Weather]);
    let mut capped = widget_settings_app(full.clone());
    settle(&mut capped);
    push_config(&mut capped, WidgetRef::Native(Widget::Notes));
    let _ = scroll_config_to(&mut capped, "Add");
    let texts = config_texts(&mut capped);
    assert!(has_text(&texts, "Add"), "full screen still draws the disabled Add button: {texts:?}");
    assert!(
        has_text(&texts, "The launcher is full (4 widgets). Remove one before adding this one."),
        "full launcher hint is drawn: {texts:?}"
    );
    click_config_text(&mut capped, "Add");
    assert_eq!(capped.settings.launcher_widgets.as_slice(), full.as_slice(), "fifth widget is rejected at the cap");
    let _ = std::fs::remove_dir_all(&capped.store.root);
}

#[test]
fn t2_static_widget_config_screens_show_info_in_both_themes_and_no_fake_options() {
    for dark in [true, false] {
        for (widget, want) in [
            (Widget::RecentCommand, vec!["Timers"]),
            (Widget::Activity, vec!["1 of 7 days"]),
            (Widget::Notes, vec!["Pinned note", "Recent note"]),
            (Widget::RecentChats, vec!["Newer chat"]),
        ] {
            let mut app = rich_widget_app(Widgets::new([widget]), dark);
            app.settings.launcher_widgets = Widgets::new([widget]);
            push_config(&mut app, WidgetRef::Native(widget));
            let texts = config_texts(&mut app);
            assert!(has_text(&texts, "Overview"), "dark={dark} {widget:?}: missing Overview: {texts:?}");
            let row_label = if widget == Widget::Notes { "Pinned" } else { "Current" };
            assert!(has_text(&texts, row_label), "dark={dark} {widget:?}: missing info row `{row_label}`: {texts:?}");
            for w in want {
                assert!(has_text(&texts, w), "dark={dark} {widget:?}: missing info `{w}`: {texts:?}");
            }
            assert!(!has_text(&texts, "Save") && !has_text(&texts, "Reset defaults"), "static screens have no fake options");
            let _ = scroll_config_to(&mut app, "Width");
            let scrolled = config_texts(&mut app);
            for w in ["Card", "Width", "Default"] {
                assert!(has_text(&scrolled, w), "dark={dark} {widget:?}: missing `{w}`: {scrolled:?}");
            }
            for (t, r) in texts.iter().chain(scrolled.iter()) {
                assert!(r.min.x >= -0.5 && r.max.x <= ui::WIDTH + 0.5, "dark={dark} {widget:?}: text `{t}` clips horizontally: {r:?}");
                assert!(r.width() > 0.0 && r.height() > 0.0, "dark={dark} {widget:?}: text `{t}` has zero size");
            }
            let _ = std::fs::remove_dir_all(&app.store.root);
        }
    }
}

#[test]
fn t2_config_screen_scrolls_tall_static_content_and_keeps_controls_usable() {
    let mut app = widget_settings_app(Widgets::new([Widget::Notes]));
    let mut notes = Vec::new();
    for i in 0..5 {
        notes.push(note_fixture(
            &format!("p{i}"),
            &format!("Pinned note number {i} with a long title that wraps cleanly inside the overview card"),
            10 + i as i64,
            Some(i as i64 + 1),
        ));
        notes.push(note_fixture(
            &format!("r{i}"),
            &format!("Recent note number {i} with another long title that wraps without clipping anything"),
            200 + i as i64,
            None,
        ));
    }
    app.notes = notes;
    settle(&mut app);
    push_config(&mut app, WidgetRef::Native(Widget::Notes));
    let texts = config_texts(&mut app);
    for (t, r) in &texts {
        assert!(r.min.x >= -0.5 && r.max.x <= ui::WIDTH + 0.5, "text `{t}` clips horizontally: {r:?}");
    }
    let body_bottom = ui::HEIGHT - ui::FOOTER_H;
    // The tall overview pushes the Card controls below the fold; scrolling reaches them.
    let _ = scroll_config_to(&mut app, "Width");
    let texts = config_texts(&mut app);
    for (t, r) in &texts {
        assert!(r.min.x >= -0.5 && r.max.x <= ui::WIDTH + 0.5, "scrolled text `{t}` clips horizontally: {r:?}");
    }
    let width_label = texts.iter().find(|(t, _)| t == "Width").map(|(_, r)| *r).expect("Width label visible after scroll");
    let default_rect = texts.iter().find(|(t, _)| t == "Default").map(|(_, r)| *r).expect("Default visible after scroll");
    assert!(default_rect.center().y < body_bottom, "controls are scrolled inside the content area: {default_rect:?}");
    assert!(!width_label.intersects(default_rect), "width label and control do not overlap: {width_label:?} vs {default_rect:?}");
    let six = scroll_config_to(&mut app, "6");
    click_at(&mut app, six.center());
    frame(&mut app);
    assert_eq!(app.settings.launcher_widget_widths.get("notes"), Some(&6), "scrolled width control remains clickable");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[test]
fn t2_extension_config_screen_shows_manifest_identity_and_missing_extension_degrades_gracefully() {
    let pkg = t10_pkg("board", "Board", "");
    let mut f = ExtFixture::new("t2config", &pkg, &[("board.js", "//")], "board");
    f.app.settings.launcher_widgets = Widgets::new([f.reference.clone()]);
    let now = Instant::now();
    f.app.ext_widgets_tick(now);
    // Every extension card menu offers Configure… and opens its config screen.
    open_widget_menu(&mut f.app, f.reference.clone());
    assert!(menu_item(&f.app, "widget_settings").1, "extension menu exposes Configure…");
    click_menu_item(&mut f.app, "widget_settings");
    frame(&mut f.app);
    frame(&mut f.app);
    assert!(matches!(f.app.view(), View::WidgetConfig { reference } if *reference == f.reference));
    let texts = config_texts(&mut f.app);
    for want in ["Board", "Board card", "Tools · ext", "Extension", "State"] {
        assert!(has_text(&texts, want), "extension config missing `{want}`: {texts:?}");
    }
    let _ = scroll_config_to(&mut f.app, "Remove");
    let texts = config_texts(&mut f.app);
    for want in ["Card", "Width", "Default", "Remove"] {
        assert!(has_text(&texts, want), "extension config missing `{want}`: {texts:?}");
    }
    let _ = std::fs::remove_dir_all(&f.app.store.root);

    // Missing/disabled selected extension still opens its config screen gracefully and can be removed.
    let mut missing = ExtFixture::new("t2missing", &pkg, &[("board.js", "//")], "board");
    missing.app.ext.test_set_manifests(vec![]);
    missing.app.ext_widgets_tick(now);
    let _ = missing.render();
    open_widget_menu(&mut missing.app, missing.reference.clone());
    assert!(menu_item(&missing.app, "widget_settings").1, "missing extension menu still exposes Configure…");
    click_menu_item(&mut missing.app, "widget_settings");
    frame(&mut missing.app);
    frame(&mut missing.app);
    assert!(matches!(missing.app.view(), View::WidgetConfig { reference } if *reference == missing.reference));
    let texts = config_texts(&mut missing.app);
    assert!(has_text(&texts, "Extension") && has_text(&texts, "State"), "missing extension identity rows shown: {texts:?}");
    let _ = scroll_config_to(&mut missing.app, "Remove");
    let texts = config_texts(&mut missing.app);
    assert!(has_text(&texts, "Remove"), "missing selected extension can be removed from its config screen: {texts:?}");
    click_config_text(&mut missing.app, "Remove");
    assert!(missing.app.settings.launcher_widgets.is_empty(), "missing extension removed");
    let _ = std::fs::remove_dir_all(&missing.app.store.root);
}

#[test]
fn t2_widget_config_strings_are_translated_in_every_language() {
    use ferrocast_core::i18n::{take_misses, tr_in, with_language, Lang};
    const KEYS: &[&str] = &[
        "Widget settings",
        "Overview",
        "Current",
        "State",
        "Extension",
        "No extra options yet.",
        "Card",
        "Launcher",
        "Choose how many grid units the card takes. Default follows the number of cards in the row.",
        "Show this card in the compact launcher. Up to four widgets can be shown at once.",
        "The launcher is full (4 widgets). Remove one before adding this one.",
        "In launcher",
        "Not in launcher",
        "The card runs the command you used most recently.",
        "The ring shows the days you used Ferrocast in the last 7 days.",
        "The card shows pinned notes first, then your recently edited notes.",
        "The card shows your most recent Ask AI conversations.",
    ];
    for lang in Lang::ALL {
        for key in KEYS {
            let translated = tr_in(key, lang);
            if lang == Lang::En {
                assert_eq!(translated.as_ref(), *key, "English source key");
            } else {
                assert_ne!(translated.as_ref(), *key, "{lang:?} missing {key:?}");
            }
        }
    }
    for lang in Lang::ALL.into_iter().filter(|l| *l != Lang::En) {
        with_language(lang, || {
            let _ = take_misses();
            for widget in Widget::ALL {
                let mut app = widget_app(Widgets::new([widget]));
                push_config(&mut app, WidgetRef::Native(widget));
                let card = tr("Card").into_owned();
                let default = tr("Default").into_owned();
                let _ = t3_scroll_to(&mut app, &card);
                let texts = config_texts(&mut app);
                assert!(has_text(&texts, &card), "{lang:?} {widget:?}: localized Card section missing");
                assert!(has_text(&texts, &default), "{lang:?} {widget:?}: localized Default option missing");
                let _ = std::fs::remove_dir_all(&app.store.root);
            }
            let misses: Vec<String> = take_misses()
                .into_iter()
                .filter(|m| !matches!(m.as_str(), "Ferrocast" | "Notion" | "Obsidian") && !m.starts_with("http"))
                .collect();
            assert!(misses.is_empty(), "{lang:?} widget config strings without translation: {misses:?}");
        });
    }
}

// ---- T3: dedicated Markets and Weather configuration screens

fn t3_open_config(app: &mut App, reference: WidgetRef) {
    app.open_widget_config(reference);
    frame(app);
    frame(app);
}

fn t3_find_visible(texts: &[(String, Rect)], label: &str) -> Option<Rect> {
    let body_top = 62.0;
    let body_bottom = ui::HEIGHT - ui::FOOTER_H - 6.0;
    texts
        .iter()
        .find(|(t, r)| t == label && r.center().y > body_top && r.center().y < body_bottom && r.center().x < ui::WIDTH - 20.0)
        .map(|(_, r)| *r)
}

fn t3_settle_find(app: &mut App, label: &str) -> Option<Rect> {
    let texts = render_texts(app, vec![]);
    let mut prev = t3_find_visible(&texts, label)?;
    for _ in 0..6 {
        let next = render_texts(app, vec![]);
        let Some(cur) = t3_find_visible(&next, label) else { break };
        if (cur.min.y - prev.min.y).abs() < 0.25 && (cur.min.x - prev.min.x).abs() < 0.25 {
            return Some(cur);
        }
        prev = cur;
    }
    Some(prev)
}

fn t3_scroll_step(app: &mut App, dy: f32) {
    render_texts(app, vec![Event::PointerMoved(Pos2::new(25.0, ui::HEIGHT * 0.5))]);
    render_texts(
        app,
        vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: Vec2::new(0.0, dy),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
        }],
    );
    let _ = render_texts(app, vec![]);
}

fn t3_scroll_to(app: &mut App, label: &str) -> Rect {
    if let Some(r) = t3_settle_find(app, label) {
        return r;
    }
    for _ in 0..80 {
        t3_scroll_step(app, -110.0);
        if let Some(r) = t3_settle_find(app, label) {
            return r;
        }
    }
    for _ in 0..160 {
        t3_scroll_step(app, 110.0);
        if let Some(r) = t3_settle_find(app, label) {
            return r;
        }
    }
    let texts = render_texts(app, vec![]);
    panic!(
        "no visible `{label}` on the T3 config screen after scrolling: {:?}",
        texts.iter().map(|(t, r)| (t.as_str(), *r)).collect::<Vec<_>>()
    );
}

fn t3_click(app: &mut App, label: &str) {
    let r = t3_scroll_to(app, label);
    click_at(app, r.center());
    frame(app);
}

fn t3_type(app: &mut App, field_label: &str, text: &str) {
    let r = t3_scroll_to(app, field_label);
    click_at(app, Pos2::new(ui::WIDTH * 0.5, r.center().y));
    assert!(app.ctx.egui_wants_keyboard_input(), "clicking `{field_label}` at {r:?} focused no field");
    let _ = render_texts(app, vec![Event::Text(text.to_string())]);
    frame(app);
}

fn t3_assert_unclipped(app: &mut App, what: &str) {
    let input =
        egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(ui::WIDTH, ui::HEIGHT))), ..Default::default() };
    let ctx = app.ctx.clone();
    let mut output = ctx.run_ui(input, |ui| app.draw(ui));
    output.textures_delta.clear();
    fn walk(shape: &egui::Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
        match shape {
            egui::Shape::Text(t) => {
                let text = t.galley.text().to_string();
                let r = Rect::from_min_size(t.pos, t.galley.size());
                if !text.is_empty() && clip.contains_rect(r) {
                    out.push((text, r));
                }
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, clip, out)),
            _ => {}
        }
    }
    let mut texts = vec![];
    output.shapes.iter().for_each(|c| walk(&c.shape, c.clip_rect, &mut texts));
    for (t, r) in &texts {
        assert!(r.min.x >= -0.5 && r.max.x <= ui::WIDTH + 0.5, "{what}: text `{t}` clips horizontally: {r:?}");
        assert!(r.width() > 0.0 && r.height() > 0.0, "{what}: text `{t}` has zero size");
    }
    for (i, (a, ra)) in texts.iter().enumerate() {
        for (b, rb) in texts.iter().skip(i + 1) {
            assert!(!ra.intersects(*rb), "{what}: text `{a}` {ra:?} overlaps `{b}` {rb:?}");
        }
    }
}

fn t3_markets_app(dark: bool) -> App {
    let mut app = widget_settings_app(Widgets::new([Widget::Markets]));
    app.ctx.set_theme(if dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
    frame(&mut app);
    t3_open_config(&mut app, WidgetRef::Native(Widget::Markets));
    app
}

fn t3_weather_app(config: WeatherConfig, dark: bool) -> App {
    let mut app = widget_settings_app(Widgets::new([Widget::Weather]));
    app.settings.weather = config;
    app.ctx.set_theme(if dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
    frame(&mut app);
    t3_open_config(&mut app, WidgetRef::Native(Widget::Weather));
    app
}

#[test]
fn t3_markets_screen_renders_controls_in_both_themes_without_clipping() {
    for dark in [true, false] {
        let mut app = t3_markets_app(dark);
        let texts = render_texts(&mut app, vec![]);
        for want in ["Markets settings", "Saved: Stocks: AAPL, MSFT, NVDA · Crypto: bitcoin, ethereum, solana"] {
            assert!(
                has_text(&texts, want),
                "dark={dark}: Markets config missing `{want}`: {:?}",
                texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
            );
        }
        assert!(!has_text(&texts, "No extra options yet."), "dark={dark}: Markets placeholder is gone");
        assert!(!has_text(&texts, "Widget options"), "dark={dark}: Markets placeholder header is gone");
        t3_assert_unclipped(&mut app, &format!("markets dark={dark} top"));
        let _ = t3_scroll_to(&mut app, "3 of 6");
        let mid = render_texts(&mut app, vec![]);
        for want in [
            "You can select up to 6 per category. Remove one before adding another.",
            "Stocks",
            "Crypto",
            "Search stocks or ETFs…",
            "3 of 6",
            "AAPL · Apple Inc. ×",
        ] {
            assert!(
                has_text(&mid, want),
                "dark={dark}: Markets config missing `{want}`: {:?}",
                mid.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
            );
        }
        t3_assert_unclipped(&mut app, &format!("markets dark={dark} middle"));
        let _ = t3_scroll_to(&mut app, "Custom symbol");
        let low = render_texts(&mut app, vec![]);
        for want in ["Custom symbol", "Custom symbol or CoinGecko id"] {
            assert!(
                has_text(&low, want),
                "dark={dark}: Markets config missing `{want}`: {:?}",
                low.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
            );
        }
        let _ = t3_scroll_to(&mut app, "Save");
        let bottom = render_texts(&mut app, vec![]);
        for want in ["Save", "Reset defaults"] {
            assert!(
                has_text(&bottom, want),
                "dark={dark}: Markets config missing `{want}`: {:?}",
                bottom.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
            );
        }
        t3_assert_unclipped(&mut app, &format!("markets dark={dark} bottom"));
        let _ = std::fs::remove_dir_all(&app.store.root);
    }
}

#[test]
fn t3_markets_category_search_filters_results_and_switching_updates_hints() {
    let mut app = t3_markets_app(true);
    t3_type(&mut app, "Search stocks or ETFs…", "netfl");
    let texts = render_texts(&mut app, vec![]);
    assert!(
        has_text(&texts, "NFLX") && has_text(&texts, "Netflix, Inc."),
        "stock search shows match: {:?}",
        texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
    );
    assert!(!has_text(&texts, "AAPL"), "unmatched stock row is filtered out");
    t3_click(&mut app, "Crypto");
    let texts = render_texts(&mut app, vec![]);
    for want in ["Search crypto assets…", "BTC · Bitcoin ×", "3 of 6"] {
        assert!(has_text(&texts, want), "Crypto tab missing `{want}`: {:?}", texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>());
    }
    let _ = std::fs::remove_dir_all(&app.store.root);

    let mut crypto = t3_markets_app(false);
    t3_click(&mut crypto, "Crypto");
    t3_type(&mut crypto, "Search crypto assets…", "sol");
    let texts = render_texts(&mut crypto, vec![]);
    assert!(
        has_text(&texts, "SOL") && has_text(&texts, "Solana") && has_text(&texts, "solana"),
        "crypto search shows symbol, name and id: {:?}",
        texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
    );
    assert!(!has_text(&texts, "BTC"), "unmatched crypto row is filtered out");
    let _ = std::fs::remove_dir_all(&crypto.store.root);
}

#[test]
fn t3_markets_click_adds_chip_and_updates_count_and_clicking_selected_removes_it() {
    let mut app = t3_markets_app(true);
    t3_type(&mut app, "Search stocks or ETFs…", "netfl");
    t3_click(&mut app, "NFLX");
    let texts = render_texts(&mut app, vec![]);
    for want in ["4 of 6", "NFLX · Netflix, Inc. ×"] {
        assert!(has_text(&texts, want), "adding result shows `{want}`: {:?}", texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>());
    }
    t3_click(&mut app, "NFLX · Netflix, Inc. ×");
    let texts = render_texts(&mut app, vec![]);
    assert!(has_text(&texts, "3 of 6"), "removing chip updates count: {:?}", texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>());
    assert!(!has_text(&texts, "NFLX · Netflix, Inc. ×"), "removed chip disappears");
    assert_eq!(app.settings.markets, MarketsConfig::default(), "local selection does not persist before Save");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[test]
fn t3_markets_max_six_per_category_blocks_seventh_with_localized_hint() {
    let mut app = t3_markets_app(true);
    app.settings.markets = MarketsConfig {
        stocks: vec!["AAPL".into(), "MSFT".into(), "NVDA".into(), "TSLA".into(), "AMZN".into(), "GOOGL".into()],
        crypto: vec!["bitcoin".into()],
    };
    app.widget_runtime.markets.config_seen = Some(app.settings.markets.clone());
    frame(&mut app);
    t3_open_config(&mut app, WidgetRef::Native(Widget::Markets));
    let _ = t3_scroll_to(&mut app, "6 of 6");
    let texts = render_texts(&mut app, vec![]);
    assert!(has_text(&texts, "6 of 6"), "full category shows 6 of 6: {:?}", texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>());
    t3_type(&mut app, "Search stocks or ETFs…", "netfl");
    t3_click(&mut app, "NFLX");
    let _ = t3_scroll_to(&mut app, "You can select up to 6 per category. Remove one before adding another.");
    let texts = render_texts(&mut app, vec![]);
    assert!(
        has_text(&texts, "You can select up to 6 per category. Remove one before adding another."),
        "limit block shows hint: {:?}",
        texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
    );
    assert!(!has_text(&texts, "NFLX · Netflix, Inc. ×"), "seventh stock is not added");
    let _ = t3_scroll_to(&mut app, "6 of 6");
    assert!(has_text(&render_texts(&mut app, vec![]), "6 of 6"), "limit block keeps the 6 of 6 count");
    assert_eq!(
        app.settings.markets.stocks,
        ["AAPL", "MSFT", "NVDA", "TSLA", "AMZN", "GOOGL"],
        "draft limit does not change saved settings"
    );
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[test]
fn t3_markets_empty_selection_is_invalid_with_feedback() {
    let mut app = t3_markets_app(true);
    for chip in ["AAPL · Apple Inc. ×", "MSFT · Microsoft Corporation ×", "NVDA · NVIDIA Corporation ×"] {
        t3_click(&mut app, chip);
    }
    t3_click(&mut app, "Crypto");
    for chip in ["BTC · Bitcoin ×", "ETH · Ethereum ×", "SOL · Solana ×"] {
        t3_click(&mut app, chip);
    }
    let texts = render_texts(&mut app, vec![]);
    assert!(has_text(&texts, "0 of 6"), "all chips removed: {:?}", texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>());
    t3_click(&mut app, "Save");
    let texts = render_texts(&mut app, vec![]);
    assert!(
        has_text(&texts, "Select at least one stock or crypto asset."),
        "empty save shows feedback: {:?}",
        texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
    );
    assert_eq!(app.settings.markets, MarketsConfig::default(), "invalid empty save changes nothing");
    assert!(app.widget_runtime.markets_stocks_draft.is_none() && app.widget_runtime.markets_crypto_draft.is_none());
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[test]
fn t3_markets_save_persists_clears_drafts_updates_summary_and_reset_restores_defaults() {
    let mut app = t3_markets_app(true);
    app.widget_runtime.markets_stocks_draft = Some("STALE".into());
    app.widget_runtime.markets_crypto_draft = Some("STALE".into());
    app.widget_runtime.markets.snapshot = Some(markets_snapshot(1_700_000_000));
    app.widget_runtime.markets.error = Some(MarketsError::Offline);
    app.widget_runtime.markets.config_seen = Some(MarketsConfig::default());
    frame(&mut app);
    t3_click(&mut app, "NVDA · NVIDIA Corporation ×");
    t3_type(&mut app, "Search stocks or ETFs…", "netfl");
    t3_click(&mut app, "NFLX");
    t3_click(&mut app, "Save");
    let expected = MarketsConfig {
        stocks: vec!["AAPL".into(), "MSFT".into(), "NFLX".into()],
        crypto: vec!["bitcoin".into(), "ethereum".into(), "solana".into()],
    };
    assert_eq!(app.settings.markets, expected, "Save persists the normalized draft");
    assert!(app.widget_runtime.markets_stocks_draft.is_none() && app.widget_runtime.markets_crypto_draft.is_none(), "Save clears drafts");
    assert_eq!(app.widget_runtime.markets.config_seen, None, "Save invalidates runtime config");
    assert!(
        app.widget_runtime.markets.snapshot.is_none()
            && app.widget_runtime.markets.error.is_none()
            && app.widget_runtime.markets.last_attempt.is_none()
    );
    app.flush_saves_now();
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.markets, expected, "Save reaches disk");
    let _ = t3_scroll_to(&mut app, "Saved: Stocks: AAPL, MSFT, NFLX · Crypto: bitcoin, ethereum, solana");
    let texts = render_texts(&mut app, vec![]);
    assert!(
        has_text(&texts, "Saved: Stocks: AAPL, MSFT, NFLX · Crypto: bitcoin, ethereum, solana"),
        "saved summary updates: {:?}",
        texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
    );

    t3_click(&mut app, "Reset defaults");
    assert_eq!(app.settings.markets, MarketsConfig::default(), "Reset defaults restores defaults");
    assert_eq!(app.widget_runtime.markets.config_seen, None);
    app.flush_saves_now();
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.markets, MarketsConfig::default(), "Reset defaults persists");
    let _ = t3_scroll_to(&mut app, "Saved: Stocks: AAPL, MSFT, NVDA · Crypto: bitcoin, ethereum, solana");
    let texts = render_texts(&mut app, vec![]);
    assert!(
        has_text(&texts, "Saved: Stocks: AAPL, MSFT, NVDA · Crypto: bitcoin, ethereum, solana"),
        "saved summary shows defaults: {:?}",
        texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
    );
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[test]
fn t3_markets_custom_symbol_accepts_valid_and_rejects_invalid_input() {
    let mut app = t3_markets_app(true);
    t3_type(&mut app, "Custom symbol or CoinGecko id", "GME");
    t3_click(&mut app, "Add");
    let _ = t3_scroll_to(&mut app, "4 of 6");
    let texts = render_texts(&mut app, vec![]);
    for want in ["4 of 6", "GME ×"] {
        assert!(
            has_text(&texts, want),
            "custom symbol adds chip `{want}`: {:?}",
            texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
        );
    }
    t3_click(&mut app, "Save");
    assert_eq!(app.settings.markets.stocks, ["AAPL", "MSFT", "NVDA", "GME"], "custom symbol saves");
    let _ = std::fs::remove_dir_all(&app.store.root);

    let mut bad = t3_markets_app(true);
    t3_type(&mut bad, "Custom symbol or CoinGecko id", "AAPL$");
    t3_click(&mut bad, "Add");
    let _ = t3_scroll_to(&mut bad, "Enter a valid symbol.");
    let texts = render_texts(&mut bad, vec![]);
    assert!(
        has_text(&texts, "Enter a valid symbol."),
        "invalid custom symbol feedback: {:?}",
        texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
    );
    let _ = t3_scroll_to(&mut bad, "3 of 6");
    assert!(has_text(&render_texts(&mut bad, vec![]), "3 of 6"), "invalid custom symbol does not change selection");
    let _ = std::fs::remove_dir_all(&bad.store.root);
}

#[test]
fn t3_markets_state_survives_frames_and_resets_on_reopen_and_widget_switch() {
    let mut app = t3_markets_app(true);
    t3_type(&mut app, "Search stocks or ETFs…", "zzzz");
    let texts = render_texts(&mut app, vec![]);
    assert!(
        has_text(&texts, "No results"),
        "nonsense query shows empty state: {:?}",
        texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
    );
    t3_type(&mut app, "Custom symbol or CoinGecko id", "GME");
    t3_click(&mut app, "Add");
    for _ in 0..3 {
        frame(&mut app);
    }
    let texts = render_texts(&mut app, vec![]);
    assert!(
        has_text(&texts, "4 of 6") && has_text(&texts, "GME ×") && has_text(&texts, "zzzz"),
        "draft state survives frames: {:?}",
        texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
    );

    // Switching to another widget never shows Markets state, and reopening Markets resets it.
    let mut weather = t3_weather_app(madrid_config(TemperatureUnit::Celsius), true);
    assert!(!has_text(&render_texts(&mut weather, vec![]), "GME ×"), "Markets draft does not leak into Weather");
    app.pop();
    frame(&mut app);
    t3_open_config(&mut app, WidgetRef::Native(Widget::Markets));
    let texts = render_texts(&mut app, vec![]);
    assert!(
        has_text(&texts, "Search stocks or ETFs…"),
        "reopened search is empty: {:?}",
        texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
    );
    assert!(
        has_text(&texts, "3 of 6"),
        "reopened selection returns to saved config: {:?}",
        texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
    );
    assert!(!has_text(&texts, "No results") && !has_text(&texts, "GME ×"), "query and draft reset on reopen");
    let _ = std::fs::remove_dir_all(&app.store.root);
    let _ = std::fs::remove_dir_all(&weather.store.root);
}

#[test]
fn t3_weather_screen_renders_city_unit_search_and_results_in_both_themes_without_clipping() {
    for dark in [true, false] {
        let mut app = t3_weather_app(madrid_config(TemperatureUnit::Celsius), dark);
        let texts = render_texts(&mut app, vec![]);
        for want in [
            "Weather settings",
            "City for the Weather widget, found through Open-Meteo. No device location is used.",
            "Current",
            "Madrid, Spain",
            "Location saved",
            "Weather unit",
            "Temperature unit used by the Weather widget.",
            "Celsius",
            "Fahrenheit",
        ] {
            assert!(
                has_text(&texts, want),
                "dark={dark}: Weather config missing `{want}`: {:?}",
                texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
            );
        }
        assert!(!has_text(&texts, "No extra options yet."), "dark={dark}: Weather placeholder is gone");
        assert!(!has_text(&texts, "Widget options"), "dark={dark}: Weather placeholder header is gone");
        t3_assert_unclipped(&mut app, &format!("weather dark={dark} top"));
        let _ = t3_scroll_to(&mut app, "Weather city");
        let mid = render_texts(&mut app, vec![]);
        for want in ["Weather city", "Search cities…", "Madrid", "Spain"] {
            assert!(
                has_text(&mid, want),
                "dark={dark}: Weather config missing `{want}`: {:?}",
                mid.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
            );
        }
        t3_assert_unclipped(&mut app, &format!("weather dark={dark} middle"));
        let _ = t3_scroll_to(&mut app, "Add");
        let bottom = render_texts(&mut app, vec![]);
        for want in ["Custom city", "e.g. Madrid", "Add"] {
            assert!(
                has_text(&bottom, want),
                "dark={dark}: Weather config missing `{want}`: {:?}",
                bottom.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
            );
        }
        t3_assert_unclipped(&mut app, &format!("weather dark={dark} bottom"));
        let _ = std::fs::remove_dir_all(&app.store.root);
    }
}

#[test]
fn t3_weather_search_filters_bilingual_case_and_accent_insensitively() {
    let mut app = t3_weather_app(madrid_config(TemperatureUnit::Celsius), true);
    t3_type(&mut app, "Search cities…", "seville");
    let texts = render_texts(&mut app, vec![]);
    assert!(
        has_text(&texts, "Seville") && has_text(&texts, "Spain"),
        "English alias search finds Seville, Spain: {:?}",
        texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
    );
    assert!(!has_text(&texts, "Madrid"), "unmatched Madrid result row is filtered out");
    let _ = std::fs::remove_dir_all(&app.store.root);

    let mut lower = t3_weather_app(madrid_config(TemperatureUnit::Celsius), true);
    t3_type(&mut lower, "Search cities…", "MALAGA");
    let texts = render_texts(&mut lower, vec![]);
    assert!(
        has_text(&texts, "Malaga"),
        "case and accent insensitive query finds Malaga: {:?}",
        texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
    );
    let _ = std::fs::remove_dir_all(&lower.store.root);

    use ferrocast_core::i18n::{with_language, Lang};
    with_language(Lang::Es, || {
        let mut app = t3_weather_app(madrid_config(TemperatureUnit::Celsius), true);
        let hint = tr("Search cities…").into_owned();
        t3_type(&mut app, &hint, "malaga");
        let texts = render_texts(&mut app, vec![]);
        assert!(
            has_text(&texts, "Málaga") && has_text(&texts, "España"),
            "Spanish UI shows localized city and country: {:?}",
            texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
        );
        assert!(
            has_text(&texts, "Ubicación guardada"),
            "Spanish resolved status: {:?}",
            texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
        );
        let _ = std::fs::remove_dir_all(&app.store.root);
    });
}

#[test]
fn t3_weather_clicking_city_saves_resolves_and_shows_status() {
    let mut app = t3_weather_app(madrid_config(TemperatureUnit::Celsius), true);
    fx_taken();
    t3_type(&mut app, "Search cities…", "barcelona");
    t3_click(&mut app, "Barcelona");
    assert_eq!(fx_taken(), vec!["weather resolve 1 Barcelona".to_string()], "clicking a city calls the existing resolve path");
    assert!(app.widget_runtime.weather.resolving, "resolving state is set");
    let texts = render_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Resolving…"), "resolving status is shown: {:?}", texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>());
    let request = app.widget_runtime.weather.resolve_request;
    let barcelona = WeatherLocation { latitude: 41.3874, longitude: 2.1686, timezone: "Europe/Madrid".into() };
    app.bus.send(Msg::WeatherResolved { request, city: "Barcelona".into(), result: Ok(barcelona.clone()) });
    app.drain();
    frame(&mut app);
    assert_eq!(app.settings.weather.city, "Barcelona");
    assert_eq!(app.settings.weather.location, Some(barcelona));
    assert!(app.widget_runtime.city_draft.is_none());
    let texts = render_texts(&mut app, vec![]);
    for want in ["Location saved", "Barcelona, Spain"] {
        assert!(has_text(&texts, want), "resolved status shows `{want}`: {:?}", texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>());
    }
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[test]
fn t3_weather_unit_control_persists_fahrenheit_and_celsius() {
    let mut app = t3_weather_app(madrid_config(TemperatureUnit::Celsius), true);
    t3_click(&mut app, "Fahrenheit");
    assert_eq!(app.settings.weather.unit, TemperatureUnit::Fahrenheit, "Fahrenheit persists immediately");
    app.flush_saves_now();
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.weather.unit, TemperatureUnit::Fahrenheit, "Fahrenheit persisted to disk");
    t3_click(&mut app, "Celsius");
    assert_eq!(app.settings.weather.unit, TemperatureUnit::Celsius, "Celsius persists immediately");
    app.flush_saves_now();
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.weather.unit, TemperatureUnit::Celsius, "Celsius persisted to disk");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[test]
fn t3_weather_custom_city_fallback_and_localized_error_states() {
    let mut app = t3_weather_app(madrid_config(TemperatureUnit::Celsius), true);
    fx_taken();
    t3_type(&mut app, "e.g. Madrid", "Springfield");
    t3_click(&mut app, "Add");
    assert_eq!(fx_taken(), vec!["weather resolve 1 Springfield".to_string()], "custom city uses the existing resolve path");
    let request = app.widget_runtime.weather.resolve_request;
    let springfield = WeatherLocation { latitude: 37.209, longitude: -93.2923, timezone: "America/Chicago".into() };
    app.bus.send(Msg::WeatherResolved { request, city: "Springfield".into(), result: Ok(springfield.clone()) });
    app.drain();
    frame(&mut app);
    assert_eq!(app.settings.weather.city, "Springfield", "custom city is persisted when resolved");
    assert_eq!(app.settings.weather.location, Some(springfield));
    let _ = t3_scroll_to(&mut app, "Location saved");
    assert!(has_text(&render_texts(&mut app, vec![]), "Location saved"), "custom resolved status is shown");
    let _ = std::fs::remove_dir_all(&app.store.root);

    let mut bad = t3_weather_app(madrid_config(TemperatureUnit::Celsius), true);
    fx_taken();
    t3_click(&mut bad, "Add");
    let _ = t3_scroll_to(&mut bad, "Enter a city");
    let texts = render_texts(&mut bad, vec![]);
    assert!(
        has_text(&texts, "Enter a city"),
        "empty custom city shows localized validation: {:?}",
        texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
    );
    assert_eq!(bad.settings.weather.city, "Madrid", "empty custom city does not clear the saved city");
    assert!(fx_taken().is_empty(), "empty custom city starts no request");
    t3_type(&mut bad, "e.g. Madrid", "Nowhere");
    t3_click(&mut bad, "Add");
    let request = bad.widget_runtime.weather.resolve_request;
    bad.bus.send(Msg::WeatherResolved { request, city: "Nowhere".into(), result: Err(WeatherError::NoMatches) });
    bad.drain();
    frame(&mut bad);
    let _ = t3_scroll_to(&mut bad, "City not found");
    let texts = render_texts(&mut bad, vec![]);
    assert!(has_text(&texts, "City not found"), "resolve error is shown: {:?}", texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>());
    assert_eq!(bad.settings.weather.city, "Madrid", "failed resolve keeps saved city");
    bad.widget_runtime.weather.resolve_error = None;
    bad.widget_runtime.weather.error = Some(WeatherError::Offline);
    frame(&mut bad);
    let _ = t3_scroll_to(&mut bad, "Weather service unreachable");
    assert!(has_text(&render_texts(&mut bad, vec![]), "Weather service unreachable"), "fetch error is shown");
    bad.widget_runtime.weather.error = None;
    bad.widget_runtime.weather.loading = true;
    frame(&mut bad);
    let _ = t3_scroll_to(&mut bad, "Loading weather…");
    assert!(has_text(&render_texts(&mut bad, vec![]), "Loading weather…"), "loading status is shown");
    bad.widget_runtime.weather.resolve_error = Some(WeatherError::NoMatches);
    use ferrocast_core::i18n::{with_language, Lang};
    with_language(Lang::Es, || {
        let texts = render_texts(&mut bad, vec![]);
        assert!(
            has_text(&texts, "Ciudad no encontrada"),
            "Spanish error is localized: {:?}",
            texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
        );
    });
    let _ = std::fs::remove_dir_all(&bad.store.root);
}

#[test]
fn t3_weather_state_survives_frames_and_resets_on_reopen() {
    let mut app = t3_weather_app(madrid_config(TemperatureUnit::Celsius), true);
    t3_type(&mut app, "Search cities…", "zzzz");
    let texts = render_texts(&mut app, vec![]);
    assert!(
        has_text(&texts, "No results"),
        "nonsense city query shows empty state: {:?}",
        texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
    );
    for _ in 0..3 {
        frame(&mut app);
    }
    assert!(has_text(&render_texts(&mut app, vec![]), "zzzz"), "query survives frames");
    app.pop();
    frame(&mut app);
    t3_open_config(&mut app, WidgetRef::Native(Widget::Weather));
    let texts = render_texts(&mut app, vec![]);
    assert!(
        has_text(&texts, "Search cities…"),
        "reopened search is empty: {:?}",
        texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
    );
    assert!(!has_text(&texts, "No results") && !has_text(&texts, "zzzz"), "query resets on reopen");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[test]
fn t3_widget_config_markets_and_weather_strings_are_translated_in_every_language() {
    use ferrocast_core::i18n::{tr_in, Lang};
    const KEYS: &[&str] = &[
        "Search stocks or ETFs…",
        "Search crypto assets…",
        "Custom symbol",
        "Custom symbol or CoinGecko id",
        "You can select up to 6 per category. Remove one before adding another.",
        "Select at least one stock or crypto asset.",
        "Enter a valid symbol.",
        "That symbol is already selected.",
        "Search cities…",
        "Custom city",
        "Not resolved yet",
    ];
    for lang in Lang::ALL {
        for key in KEYS {
            let translated = tr_in(key, lang);
            if lang == Lang::En {
                assert_eq!(translated.as_ref(), *key, "English source key");
            } else {
                assert_ne!(translated.as_ref(), *key, "{lang:?} missing {key:?}");
            }
        }
    }
}

#[test]
fn t3_markets_status_hints_show_loading_and_error_states() {
    let mut app = t3_markets_app(true);
    app.widget_runtime.markets.last_attempt = Some(Instant::now());
    app.widget_runtime.markets.snapshot = None;
    app.widget_runtime.markets.error = None;
    frame(&mut app);
    let _ = t3_scroll_to(&mut app, "Loading markets…");
    assert!(has_text(&render_texts(&mut app, vec![]), "Loading markets…"), "loading status is shown");
    app.widget_runtime.markets.error = Some(MarketsError::Offline);
    frame(&mut app);
    let _ = t3_scroll_to(&mut app, "Markets service unreachable");
    assert!(has_text(&render_texts(&mut app, vec![]), "Markets service unreachable"), "error status is shown");
    app.widget_runtime.markets.snapshot = Some(markets_snapshot(1_700_000_000));
    frame(&mut app);
    let _ = t3_scroll_to(&mut app, "Could not refresh · showing cached markets");
    assert!(has_text(&render_texts(&mut app, vec![]), "Could not refresh · showing cached markets"), "stale cache warning is shown");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[test]
fn t3_weather_unresolved_city_and_retry_actions() {
    let mut unresolved = t3_weather_app(WeatherConfig { city: "Nowhere".into(), location: None, unit: TemperatureUnit::Celsius }, true);
    let texts = render_texts(&mut unresolved, vec![]);
    assert!(
        has_text(&texts, "Nowhere") && has_text(&texts, "Not resolved yet"),
        "unresolved city status is shown: {:?}",
        texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
    );
    let _ = std::fs::remove_dir_all(&unresolved.store.root);

    let mut fetch_retry = t3_weather_app(madrid_config(TemperatureUnit::Celsius), true);
    fetch_retry.widget_runtime.weather.error = Some(WeatherError::Offline);
    frame(&mut fetch_retry);
    fx_taken();
    let _ = t3_scroll_to(&mut fetch_retry, "Weather service unreachable");
    let _ = t3_scroll_to(&mut fetch_retry, "Retry");
    t3_click(&mut fetch_retry, "Retry");
    let log = fx_taken();
    assert!(log.iter().any(|l| l.starts_with("weather fetch ")), "Retry refetches the forecast: {log:?}");
    let _ = std::fs::remove_dir_all(&fetch_retry.store.root);

    let mut resolve_retry = t3_weather_app(madrid_config(TemperatureUnit::Celsius), true);
    resolve_retry.widget_runtime.weather.resolve_error = Some(WeatherError::NoMatches);
    frame(&mut resolve_retry);
    fx_taken();
    let _ = t3_scroll_to(&mut resolve_retry, "City not found");
    let _ = t3_scroll_to(&mut resolve_retry, "Retry");
    t3_click(&mut resolve_retry, "Retry");
    assert_eq!(fx_taken(), vec!["weather resolve 1 Madrid".to_string()], "Retry re-runs the city resolution path");
    assert!(resolve_retry.widget_runtime.weather.resolving, "Retry shows the resolving state");
    let _ = std::fs::remove_dir_all(&resolve_retry.store.root);
}

// ---- T4: GitHub, calendar, NowPlaying and static widget config bodies

fn t4_viewer(login: &str) -> ferrocast_core::github::Viewer {
    ferrocast_core::github::Viewer { login: login.to_string(), name: None, html_url: format!("https://github.com/{login}") }
}

fn t4_github_config_app(widget: Widget, dark: bool) -> App {
    crate::secrets::reset_test_github();
    let mut app = widget_settings_app(Widgets::new([widget]));
    app.ctx.data_mut(|d| d.remove::<bool>(Id::new("github_has_token")));
    app.ctx.set_theme(if dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
    frame(&mut app);
    t3_open_config(&mut app, WidgetRef::Native(widget));
    app
}

fn t4_widget_summary(widget: Widget) -> &'static str {
    match widget {
        Widget::GitHubPullRequests => "1 open pull request",
        Widget::GitHubNotifications => "1 unread notification",
        Widget::GitHubRepositories => "1 recently updated repository",
        _ => unreachable!(),
    }
}

fn t4_widget_empty(widget: Widget) -> &'static str {
    match widget {
        Widget::GitHubPullRequests => "No open pull requests",
        Widget::GitHubNotifications => "No unread notifications",
        Widget::GitHubRepositories => "No recently updated repositories",
        _ => unreachable!(),
    }
}

#[test]
fn t4_github_config_screens_render_account_states_and_summary_in_both_themes() {
    for dark in [true, false] {
        for widget in [Widget::GitHubPullRequests, Widget::GitHubNotifications, Widget::GitHubRepositories] {
            let mut app = t4_github_config_app(widget, dark);
            for want in [
                "GitHub account",
                "Not signed in",
                "Save a token below or sign in with the GitHub CLI.",
                "GitHub token",
                "Save token",
                "Clear token",
                "Token scopes: repo and notifications. Without a saved token, Ferrocast uses gh auth token.",
                "Overview",
                "Current",
                "Sign in to GitHub to load this widget. Save a token above or run gh auth login.",
            ] {
                let _ = t3_scroll_to(&mut app, want);
                let texts = render_texts(&mut app, vec![]);
                assert!(has_text(&texts, want), "dark={dark} {widget:?}: missing `{want}`: {texts:?}");
            }
            t3_assert_unclipped(&mut app, &format!("github signed-out dark={dark} {widget:?}"));

            // Connected viewer account.
            app.github.viewer.request = 1;
            app.github.viewer.loading = true;
            app.bus.send(Msg::GitHubViewerLoaded {
                request: 1,
                token_source: GitHubTokenSource::Keychain,
                result: Ok(t4_viewer("octocat")),
            });
            app.drain();
            frame(&mut app);
            let _ = t3_scroll_to(&mut app, "Connected as @octocat");
            let texts = render_texts(&mut app, vec![]);
            assert!(has_text(&texts, "Connected as @octocat"), "dark={dark} {widget:?}: {texts:?}");
            assert!(has_text(&texts, "GitHub widgets use this account."), "dark={dark} {widget:?}: {texts:?}");

            // CLI fallback account source.
            app.github.viewer.data = None;
            app.github.token_source = GitHubTokenSource::Cli;
            app.ctx.data_mut(|d| d.insert_temp(Id::new("github_has_token"), false));
            frame(&mut app);
            let _ = t3_scroll_to(&mut app, "Using GitHub CLI");
            let texts = render_texts(&mut app, vec![]);
            assert!(has_text(&texts, "Using GitHub CLI"), "dark={dark} {widget:?}: {texts:?}");
            assert!(has_text(&texts, "Using the token from gh auth token."), "dark={dark} {widget:?}: {texts:?}");

            // Viewer permission error.
            app.github.viewer.data = None;
            app.github.viewer.error = Some(GitHubError::Forbidden { message: "scope".into() });
            frame(&mut app);
            let _ = t3_scroll_to(&mut app, "Missing permissions");
            let texts = render_texts(&mut app, vec![]);
            assert!(has_text(&texts, "Missing permissions"), "dark={dark} {widget:?}: {texts:?}");
            app.github.viewer.error = None;

            // Populated data summary.
            set_github_state(&mut app, widget, 2, None, false, GitHubTokenSource::Keychain);
            frame(&mut app);
            let summary = t4_widget_summary(widget);
            let _ = t3_scroll_to(&mut app, summary);
            let texts = render_texts(&mut app, vec![]);
            assert!(has_text(&texts, summary), "dark={dark} {widget:?}: missing `{summary}`: {texts:?}");
            let _ = t3_scroll_to(&mut app, "Refresh");
            assert!(has_text(&render_texts(&mut app, vec![]), "Refresh"), "dark={dark} {widget:?}: Refresh action shown");
            t3_assert_unclipped(&mut app, &format!("github populated dark={dark} {widget:?}"));

            // Empty successful data and loading state.
            set_github_state(&mut app, widget, 1, None, false, GitHubTokenSource::Keychain);
            frame(&mut app);
            let empty = t4_widget_empty(widget);
            let _ = t3_scroll_to(&mut app, empty);
            assert!(has_text(&render_texts(&mut app, vec![]), empty), "dark={dark} {widget:?}: missing `{empty}`");
            let loading_key = match widget {
                Widget::GitHubPullRequests => "Loading GitHub pull requests…",
                Widget::GitHubNotifications => "Loading GitHub notifications…",
                _ => "Loading GitHub repositories…",
            };
            set_github_state(&mut app, widget, 0, None, true, GitHubTokenSource::Keychain);
            frame(&mut app);
            let _ = t3_scroll_to(&mut app, loading_key);
            assert!(has_text(&render_texts(&mut app, vec![]), loading_key), "dark={dark} {widget:?}: loading state");

            // Error state shows the localized message and Retry.
            let err = GitHubError::Transport("offline".into());
            let message = crate::github_ctl::error_message(&err);
            set_github_state(&mut app, widget, 0, Some(err), false, GitHubTokenSource::Keychain);
            frame(&mut app);
            let _ = t3_scroll_to(&mut app, &message);
            let texts = render_texts(&mut app, vec![]);
            assert!(has_text(&texts, &message), "dark={dark} {widget:?}: error `{message}`: {texts:?}");
            assert!(has_text(&texts, "Retry"), "dark={dark} {widget:?}: Retry action shown");
            t3_assert_unclipped(&mut app, &format!("github error dark={dark} {widget:?}"));
            let _ = std::fs::remove_dir_all(&app.store.root);
        }
    }
}

#[test]
fn t4_github_config_save_clear_uses_cached_token_seam_and_never_leaks_token() {
    crate::secrets::reset_test_github();
    crate::secrets::set_test_github_token(Some("ghp_saved"));
    let mut app = widget_settings_app(Widgets::new([Widget::GitHubPullRequests]));
    app.ctx.data_mut(|d| d.remove::<bool>(Id::new("github_has_token")));
    t3_open_config(&mut app, WidgetRef::Native(Widget::GitHubPullRequests));

    // The first frame caches the token presence; later frames do not re-read the Keychain.
    frame(&mut app);
    assert_eq!(app.ctx.data(|d| d.get_temp::<bool>(Id::new("github_has_token"))), Some(true));
    let _ = t3_scroll_to(&mut app, "Token saved");
    assert!(has_text(&render_texts(&mut app, vec![]), "Token saved"));
    crate::secrets::set_test_github_token(None);
    frame(&mut app);
    let _ = t3_scroll_to(&mut app, "Token saved");
    assert!(
        has_text(&render_texts(&mut app, vec![]), "Token saved"),
        "subsequent frames use the cached github_has_token seam rather than reading the Keychain"
    );
    app.ctx.data_mut(|d| d.remove::<bool>(Id::new("github_has_token")));
    frame(&mut app);
    let texts = render_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Not signed in"), "cache miss re-reads the Keychain seam: {texts:?}");
    assert_eq!(app.ctx.data(|d| d.get_temp::<bool>(Id::new("github_has_token"))), Some(false));

    // Save sends the trimmed token through the existing Keychain handler and clears the draft.
    app.github.pull_requests.data = Some(github_page(vec![github_pr(1, "Stale")]));
    app.github.pull_requests.token_source = GitHubTokenSource::Keychain;
    fx_taken();
    t3_type(&mut app, "ghp_…", "  ghp_secret  ");
    let texts = render_texts(&mut app, vec![]);
    assert!(!texts.iter().any(|(t, _)| t.contains("ghp_secret")), "the masked token field never paints the secret: {texts:?}");
    t3_click(&mut app, "Save token");
    assert_eq!(crate::secrets::test_github_token().as_deref(), Some("ghp_secret"));
    assert_eq!(toast_text(&app), "GitHub token saved to Keychain");
    assert!(!toast_text(&app).contains("ghp_secret"), "toast never leaks the token");
    assert!(app.github.pull_requests.data.is_none(), "saving invalidates cached GitHub data");
    assert!(app.github.viewer.loading, "saving triggers the viewer account check like Integrations");
    let log = fx_taken();
    assert!(log.iter().any(|l| l.starts_with("github viewer ")), "viewer check spawned: {log:?}");
    assert_eq!(app.ctx.data(|d| d.get_temp::<bool>(Id::new("github_has_token"))), Some(true));
    let texts = render_texts(&mut app, vec![]);
    assert!(!texts.iter().any(|(t, _)| t.contains("ghp_secret")), "saved token never appears in labels or fields: {texts:?}");
    // A cleared draft leaves no secret behind in the field.
    t3_click(&mut app, "Clear token");
    assert_eq!(crate::secrets::test_github_token(), None);
    assert_eq!(toast_text(&app), "GitHub token removed");
    assert!(app.github.viewer.data.is_none() && !app.github.viewer.loading, "clear invalidates GitHub runtime");
    assert_eq!(app.ctx.data(|d| d.get_temp::<bool>(Id::new("github_has_token"))), Some(false));
    let texts = render_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Not signed in"), "clearing shows the signed-out state: {texts:?}");
    assert!(!texts.iter().any(|(t, _)| t.contains("ghp_secret")), "cleared token is absent from the UI");
    crate::secrets::reset_test_github();
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[test]
fn t4_github_config_refresh_and_retry_invoke_existing_handlers() {
    for (widget, prefix) in [
        (Widget::GitHubPullRequests, "github pull_requests "),
        (Widget::GitHubNotifications, "github notifications "),
        (Widget::GitHubRepositories, "github repositories "),
    ] {
        let mut app = t4_github_config_app(widget, true);
        set_github_state(&mut app, widget, 2, None, false, GitHubTokenSource::Keychain);
        frame(&mut app);
        fx_taken();
        t3_click(&mut app, "Refresh");
        let log = fx_taken();
        assert!(log.iter().any(|l| l.starts_with(prefix)), "{widget:?}: Refresh spawns its source: {log:?}");

        set_github_state(&mut app, widget, 0, Some(GitHubError::Transport("offline".into())), false, GitHubTokenSource::Keychain);
        frame(&mut app);
        fx_taken();
        t3_click(&mut app, "Retry");
        let log = fx_taken();
        assert!(log.iter().any(|l| l.starts_with(prefix)), "{widget:?}: Retry spawns its source: {log:?}");
        let error_cleared = match widget {
            Widget::GitHubPullRequests => app.github.pull_requests.error.is_none(),
            Widget::GitHubNotifications => app.github.notifications.error.is_none(),
            _ => app.github.repositories.error.is_none(),
        };
        assert!(error_cleared, "{widget:?}: Retry clears the last error while reloading");
        let _ = std::fs::remove_dir_all(&app.store.root);
    }
}

#[test]
fn t4_calendar_config_screens_render_permission_states_and_dispatch_actions() {
    for widget in [Widget::MySchedule, Widget::NextEvent] {
        // NotDetermined: Connect Calendar requests events (the permission-capable helper).
        let mut app = widget_settings_app(Widgets::new([widget]));
        app.widget_runtime.calendar.started = true;
        app.widget_runtime.calendar.status = Some(AccessStatus::NotDetermined);
        frame(&mut app);
        t3_open_config(&mut app, WidgetRef::Native(widget));
        for want in [
            "Calendar access",
            "Calendar access not requested",
            "Allow Ferrocast to read your calendars to show upcoming events",
            "Connect Calendar",
        ] {
            let _ = t3_scroll_to(&mut app, want);
            let texts = render_texts(&mut app, vec![]);
            assert!(has_text(&texts, want), "{widget:?}: missing `{want}`: {texts:?}");
        }
        assert!(!has_text(&render_texts(&mut app, vec![]), "Retry"), "{widget:?}: no Retry while not determined");
        t3_assert_unclipped(&mut app, &format!("calendar not-determined {widget:?}"));
        fx_taken();
        t3_click(&mut app, "Connect Calendar");
        assert_eq!(fx_taken(), vec!["calendar events 1".to_string()], "{widget:?}: Connect dispatches the connect handler");
        let _ = std::fs::remove_dir_all(&app.store.root);

        // Denied: System Settings + Retry.
        let mut app = widget_settings_app(Widgets::new([widget]));
        app.widget_runtime.calendar.started = true;
        app.widget_runtime.calendar.status = Some(AccessStatus::Denied);
        frame(&mut app);
        t3_open_config(&mut app, WidgetRef::Native(widget));
        for want in
            ["Calendar access is denied", "Allow calendar access in System Settings, then try again.", "Open System Settings", "Retry"]
        {
            let _ = t3_scroll_to(&mut app, want);
            let texts = render_texts(&mut app, vec![]);
            assert!(has_text(&texts, want), "{widget:?}: missing `{want}`: {texts:?}");
        }
        t3_assert_unclipped(&mut app, &format!("calendar denied {widget:?}"));
        notion_io::take_opened();
        t3_click(&mut app, "Open System Settings");
        assert_eq!(
            notion_io::take_opened(),
            vec!["x-apple.systempreferences:com.apple.preference.security?Privacy_Calendars".to_string()],
            "{widget:?}: System Settings button dispatches the existing handler"
        );
        fx_taken();
        t3_click(&mut app, "Retry");
        assert_eq!(fx_taken(), vec!["calendar status 1".to_string()], "{widget:?}: Retry re-queries status");
        let _ = std::fs::remove_dir_all(&app.store.root);

        // Restricted and Unavailable: informational status with System Settings action.
        for (status, label, desc) in [
            (
                AccessStatus::Restricted,
                "Calendar access is restricted on this Mac",
                "Calendar access is controlled by this Mac's restrictions.",
            ),
            (AccessStatus::Unavailable, "Calendar is not available on this Mac", "This Mac does not provide calendar access to Ferrocast."),
        ] {
            let mut app = widget_settings_app(Widgets::new([widget]));
            app.widget_runtime.calendar.started = true;
            app.widget_runtime.calendar.status = Some(status);
            frame(&mut app);
            t3_open_config(&mut app, WidgetRef::Native(widget));
            for want in [label, desc, "Open System Settings"] {
                let _ = t3_scroll_to(&mut app, want);
                let texts = render_texts(&mut app, vec![]);
                assert!(has_text(&texts, want), "{widget:?} {status:?}: missing `{want}`: {texts:?}");
            }
            if status == AccessStatus::Restricted {
                assert!(!has_text(&render_texts(&mut app, vec![]), "Retry"), "Restricted has no retry");
            }
            t3_assert_unclipped(&mut app, &format!("calendar {status:?} {widget:?}"));
            let _ = std::fs::remove_dir_all(&app.store.root);
        }

        // Error status and helper error both offer Retry.
        for (status, error, label) in [
            (Some(AccessStatus::Error), None, "Could not read calendars"),
            (None, Some(CalendarError::Other("boom".into())), "Could not read calendars"),
            (None, Some(CalendarError::Unavailable), "Calendar is not available on this Mac"),
        ] {
            let mut app = widget_settings_app(Widgets::new([widget]));
            app.widget_runtime.calendar.started = true;
            app.widget_runtime.calendar.status = status;
            app.widget_runtime.calendar.error = error;
            frame(&mut app);
            t3_open_config(&mut app, WidgetRef::Native(widget));
            let _ = t3_scroll_to(&mut app, label);
            let texts = render_texts(&mut app, vec![]);
            assert!(has_text(&texts, label), "{widget:?}: missing `{label}`: {texts:?}");
            assert!(has_text(&texts, "Retry"), "{widget:?}: error offers Retry: {texts:?}");
            t3_assert_unclipped(&mut app, &format!("calendar error {widget:?}"));
            fx_taken();
            t3_click(&mut app, "Retry");
            assert_eq!(fx_taken(), vec!["calendar status 1".to_string()], "{widget:?}: error Retry re-queries status");
            let _ = std::fs::remove_dir_all(&app.store.root);
        }

        // Loading state has no actions.
        let mut app = widget_settings_app(Widgets::new([widget]));
        frame(&mut app);
        t3_open_config(&mut app, WidgetRef::Native(widget));
        let texts = render_texts(&mut app, vec![]);
        assert!(has_text(&texts, "Loading…") && has_text(&texts, "Checking calendar access…"), "{widget:?}: {texts:?}");
        assert!(
            !has_text(&texts, "Connect Calendar") && !has_text(&texts, "Retry") && !has_text(&texts, "Refresh"),
            "{widget:?}: loading exposes no actions: {texts:?}"
        );
        let _ = std::fs::remove_dir_all(&app.store.root);

        // Authorized: current summary and Refresh dispatch the existing background fetch.
        let mut app = widget_settings_app(Widgets::new([widget]));
        freeze_home_now(&mut app, 1_700_000_000);
        app.widget_runtime.calendar.started = true;
        app.widget_runtime.calendar.status = Some(AccessStatus::Authorized);
        app.widget_runtime.calendar.events_loaded = true;
        app.widget_runtime.calendar.events = vec![
            event_fixture("e1", "Design review", 1_700_000_100, 1_700_001_000, None),
            event_fixture("e2", "Planning", 1_700_002_000, 1_700_003_000, None),
        ];
        frame(&mut app);
        t3_open_config(&mut app, WidgetRef::Native(widget));
        let (status, summary) = if widget == Widget::MySchedule { ("Ready", "2 upcoming events") } else { ("Ready", "Design review") };
        for want in ["Ready", summary, "Refresh", "Ferrocast reads your calendars on this Mac to show your schedule."] {
            let _ = t3_scroll_to(&mut app, want);
            let texts = render_texts(&mut app, vec![]);
            assert!(has_text(&texts, want), "{widget:?}: missing `{want}`: {texts:?}");
        }
        assert_eq!(tr("Ready"), status, "authorized status is the localized Ready label");
        t3_assert_unclipped(&mut app, &format!("calendar authorized {widget:?}"));
        fx_taken();
        t3_click(&mut app, "Refresh");
        assert_eq!(fx_taken(), vec!["calendar events 1".to_string()], "{widget:?}: Refresh dispatches the events fetch");
        let _ = std::fs::remove_dir_all(&app.store.root);

        // Empty authorized events show the empty summary instead of inventing content.
        let mut empty = widget_settings_app(Widgets::new([widget]));
        freeze_home_now(&mut empty, 1_700_000_000);
        empty.widget_runtime.calendar.started = true;
        empty.widget_runtime.calendar.status = Some(AccessStatus::Authorized);
        empty.widget_runtime.calendar.events_loaded = true;
        frame(&mut empty);
        t3_open_config(&mut empty, WidgetRef::Native(widget));
        let _ = t3_scroll_to(&mut empty, "No upcoming events");
        assert!(has_text(&render_texts(&mut empty, vec![]), "No upcoming events"), "{widget:?}: empty summary");
        let _ = std::fs::remove_dir_all(&empty.store.root);
    }
}

#[test]
fn t4_now_playing_config_toggle_persists_refreshes_and_shows_media_status() {
    let mut app = widget_settings_app(Widgets::new([Widget::NowPlaying]));
    frame(&mut app);
    t3_open_config(&mut app, WidgetRef::Native(Widget::NowPlaying));
    for want in [
        "Now playing in the notch",
        "Shows what is playing on your Mac (browser, Spotify, Music, Podcasts, VLC…) in a pill at the notch. Hover it to open the player. Off by default.",
        "Not enabled",
        "Turn it on to use the Now Playing widget and the notch player.",
        "Off",
    ] {
        let _ = t3_scroll_to(&mut app, want);
        let texts = render_texts(&mut app, vec![]);
        assert!(has_text(&texts, want), "missing `{want}`: {texts:?}");
    }
    assert!(!app.settings.now_playing);
    t3_assert_unclipped(&mut app, "now playing disabled");
    fx_taken();
    t3_click(&mut app, "Off");
    assert!(app.settings.now_playing, "the switch enables now_playing");
    let saved: Settings = app.store.load("settings.json");
    assert!(saved.now_playing, "toggle persists immediately through the settings path");
    let log = fx_taken();
    assert!(log.iter().any(|l| l == "np spawn"), "enabling starts the notch player: {log:?}");
    let _ = t3_scroll_to(&mut app, "On");
    let texts = render_texts(&mut app, vec![]);
    assert!(has_text(&texts, "On"), "switch reflects enabled state: {texts:?}");
    assert!(has_text(&texts, "Nothing playing"), "no media status shown while idle: {texts:?}");

    // Current media status and track title.
    let now = ferrocast_core::nowplaying::mono_secs();
    app.now_playing.set_enabled(true, now);
    app.now_playing.on_media(
        now,
        Some(Snapshot {
            bundle_id: "com.example.player".into(),
            state: PlayState::Playing,
            title: "Song".into(),
            artist: "Band".into(),
            album: "Record".into(),
            duration: 200.0,
            position: 10.0,
            artwork: None,
        }),
    );
    frame(&mut app);
    let _ = t3_scroll_to(&mut app, "Playing");
    let texts = render_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Playing") && has_text(&texts, "Song"), "media status summary: {texts:?}");
    t3_assert_unclipped(&mut app, "now playing active");

    // Toggling off persists and stops the player.
    fx_taken();
    t3_click(&mut app, "On");
    assert!(!app.settings.now_playing);
    let saved: Settings = app.store.load("settings.json");
    assert!(!saved.now_playing, "toggle off persists immediately");
    let log = fx_taken();
    assert!(log.iter().any(|l| l == "np stop"), "disabling stops the notch player: {log:?}");
    assert!(app.np_poller.is_none(), "the poller handle is dropped when disabled");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[test]
fn t4_general_settings_drops_now_playing_row_and_index_entry_is_removed() {
    use ferrocast_core::settings_index::{search, ENTRIES};
    let mut app = settings_app(0, egui::ThemePreference::Dark);
    settle(&mut app);
    let rows = drawn_rows(&app);
    assert!(
        !rows.iter().any(|(t, n)| *t == 0 && n == "Now playing in the notch"),
        "General no longer draws the moved NowPlaying row: {rows:?}"
    );
    assert!(!ENTRIES.iter().any(|e| e.title == "Now playing in the notch"), "the removed General row is no longer indexed");
    let hits: Vec<(usize, &str)> = search("notch").iter().map(|e| (e.tab, e.title)).collect();
    assert!(hits.contains(&(1, "Now Playing")), "Settings search still finds the Now Playing widget row: {hits:?}");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[test]
fn t4_widget_config_strings_are_translated_in_every_language() {
    use ferrocast_core::i18n::{tr_in, Lang};
    const KEYS: &[&str] = &[
        "Sign in to GitHub in this widget's settings",
        "Sign in to GitHub to load this widget. Save a token above or run gh auth login.",
        "{n} open pull request",
        "{n} open pull requests",
        "{n} unread notification",
        "{n} unread notifications",
        "{n} recently updated repository",
        "{n} recently updated repositories",
        "No data yet",
        "Calendar access",
        "Calendar access not requested",
        "Ferrocast reads your calendars on this Mac to show your schedule.",
        "Allow calendar access in System Settings, then try again.",
        "Calendar access is controlled by this Mac's restrictions.",
        "This Mac does not provide calendar access to Ferrocast.",
        "Try again or check System Settings.",
        "Checking calendar access…",
        "{n} upcoming event",
        "{n} upcoming events",
        "On",
        "Not enabled",
        "Turn it on to use the Now Playing widget and the notch player.",
        "Enable Now playing in this widget's settings to control the track here",
        "Set a city in this widget's settings",
        "Save the city in this widget's settings",
        "Save the city in this widget's settings to load the weather",
        "Set a city in this widget's settings to see the weather",
        "Check stock and crypto symbols in this widget's settings",
        "Current temperature and the next 24 hours for a city you set in its widget settings.",
    ];
    for lang in Lang::ALL {
        for key in KEYS {
            let translated = tr_in(key, lang);
            if lang == Lang::En {
                assert_eq!(translated.as_ref(), *key, "English source key");
            } else {
                assert_ne!(translated.as_ref(), *key, "{lang:?} missing {key:?}");
            }
        }
    }
}

// ---- T5: extension widget configuration screens

fn t5_all_prefs_pkg() -> String {
    r#"{"name":"ext","title":"Tools",
      "preferences":[{"name":"host","type":"textfield","title":"Host","default":"localhost"}],
      "commands":[{"name":"cmd","title":"Cmd","mode":"view","preferences":[{"name":"cmdpref","type":"textfield","title":"Cmd Pref"}]}],
      "widgets":[{"name":"board","title":"Board","description":"Board card","icon":"icon.png","preferences":[
        {"name":"token","type":"password","title":"API token","required":true},
        {"name":"repo","type":"textfield","title":"Repo","description":"Repository to show"},
        {"name":"label","type":"textfield","title":"Label"},
        {"name":"folder","type":"directory","title":"Folder"},
        {"name":"private","type":"checkbox","title":"Private","default":false},
        {"name":"style","type":"dropdown","title":"Style","data":[{"title":"Compact","value":"compact"},{"title":"Detailed","value":"detailed"}],"default":"compact"}
      ]}]}"#
        .to_string()
}

fn t5_seed(f: &ExtFixture, pairs: &[(&str, Value)]) {
    let mut saved = serde_json::Map::new();
    for (k, v) in pairs {
        saved.insert((*k).to_string(), v.clone());
    }
    storage::save_preferences(&f.app.store.root, "ext", &saved).unwrap();
}

fn t5_open(f: &mut ExtFixture) {
    f.app.open_widget_config(f.reference.clone());
    let _ = config_texts(&mut f.app);
}

/// Scroll until the recorded control for `title` sits in the safe middle of the config body.
fn t5_scroll_to_field(app: &mut App, title: &str) -> Rect {
    let body_top = 62.0;
    let body_bottom = ui::HEIGHT - ui::FOOTER_H - 6.0;
    for _ in 0..80 {
        let _ = render_texts(app, vec![]);
        let rects: Vec<(String, Rect)> = app.ctx.data(|d| d.get_temp(Id::new("widget-config-ext-field-rects"))).unwrap_or_default();
        let Some((_, r)) = rects.iter().find(|(t, _)| t == title) else {
            panic!("no field `{title}` recorded: {:?}", rects.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>());
        };
        let cy = r.center().y;
        if cy > body_top + 60.0 && cy < body_bottom - 30.0 {
            for _ in 0..3 {
                let _ = render_texts(app, vec![]);
            }
            let settled: Vec<(String, Rect)> = app.ctx.data(|d| d.get_temp(Id::new("widget-config-ext-field-rects"))).unwrap_or_default();
            if let Some((_, r2)) = settled.iter().find(|(t, _)| t == title) {
                if r2.center().y > body_top + 50.0 && r2.center().y < body_bottom - 20.0 {
                    return *r2;
                }
            }
            continue;
        }
        let delta = if cy <= body_top + 60.0 { 70.0 } else { -70.0 };
        render_texts(app, vec![Event::PointerMoved(Pos2::new(ui::WIDTH * 0.5, ui::HEIGHT * 0.5))]);
        render_texts(
            app,
            vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, delta),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
            }],
        );
    }
    panic!("field `{title}` did not settle inside the visible config body");
}

fn t5_type_below(app: &mut App, title: &str, text: &str) {
    let r = t5_scroll_to_field(app, title);
    click_at(app, r.center());
    assert!(app.ctx.egui_wants_keyboard_input(), "clicking `{title}` at {r:?} focused no field");
    let _ = render_texts(app, vec![Event::Text(text.to_string())]);
    frame(app);
}

fn t5_texts_include(app: &mut App, want: &str) -> bool {
    let texts = config_texts(app);
    has_text(&texts, want)
}

#[test]
fn t5_extension_config_statuses_render_identity_details_and_actions_for_every_state() {
    let now = Instant::now();
    let pkg = t10_pkg("board", "Board", "");

    // Running: a live session in flight.
    let mut f = ExtFixture::new("t5run", &pkg, &[("board.js", "//")], "board");
    let session = f.start(now);
    f.send_card(session, t10_status("Live", ""), now + Duration::from_millis(5));
    t5_open(&mut f);
    let texts = config_texts(&mut f.app);
    for want in ["Board", "Board card", "Tools · ext", "Extension", "State", "Running", "The widget is running and up to date."] {
        assert!(has_text(&texts, want), "running config missing `{want}`: {texts:?}");
    }
    let _ = std::fs::remove_dir_all(&f.app.store.root);

    // Cached: a complete card from a stopped visible session.
    let mut f = ExtFixture::new("t5cached", &pkg, &[("board.js", "//")], "board");
    let session = f.start(now);
    f.send_card(session, t10_status("Old", ""), now + Duration::from_millis(5));
    f.app.ext.widgets.stop_visible_sessions();
    t5_open(&mut f);
    let texts = config_texts(&mut f.app);
    for want in ["Cached", "Showing the last saved card. It refreshes when the launcher is visible or on its interval."] {
        assert!(has_text(&texts, want), "cached config missing `{want}`: {texts:?}");
    }
    let _ = std::fs::remove_dir_all(&f.app.store.root);

    // Runtime error: localized title, extension detail and Retry.
    let mut f = ExtFixture::new("t5err", &pkg, &[("board.js", "//")], "board");
    let session = f.start(now);
    f.app.ext_widget_event_at(
        session,
        ExtEvent::Msg(RuntimeMsg::WidgetError { widget: "board".into(), message: "boom".into() }),
        now + Duration::from_millis(10),
    );
    t5_open(&mut f);
    let texts = config_texts(&mut f.app);
    for want in ["Widget error", "boom", "Retry"] {
        assert!(has_text(&texts, want), "error config missing `{want}`: {texts:?}");
    }
    let _ = std::fs::remove_dir_all(&f.app.store.root);

    // Setup required: missing required pref names and the setup action.
    let required = t10_pkg("board", "Board", r#","preferences":[{"name":"token","type":"password","title":"API token","required":true}]"#);
    let mut f = ExtFixture::new("t5setup", &required, &[("board.js", "//")], "board");
    f.app.ext_widgets_tick(now);
    t5_open(&mut f);
    let texts = config_texts(&mut f.app);
    for want in ["Setup required", "Missing preferences: API token", "Fill in the required preferences below.", "Set up preferences"] {
        assert!(has_text(&texts, want), "setup config missing `{want}`: {texts:?}");
    }
    let _ = std::fs::remove_dir_all(&f.app.store.root);

    // Disabled extension: localized disabled state and hint, no fake run action.
    let mut f = ExtFixture::new("t5disabled", &pkg, &[("board.js", "//")], "board");
    f.app.settings.raycast_extensions_disabled = vec!["ext".into()];
    f.app.ext_widgets_tick(now);
    t5_open(&mut f);
    let texts = config_texts(&mut f.app);
    for want in ["Extension turned off", "This extension is turned off in Settings → Integrations."] {
        assert!(has_text(&texts, want), "disabled config missing `{want}`: {texts:?}");
    }
    let _ = std::fs::remove_dir_all(&f.app.store.root);

    // Missing extension: identity fallback, hint and Card/Remove still available.
    let mut f = ExtFixture::new("t5missing", &pkg, &[("board.js", "//")], "board");
    f.app.ext.test_set_manifests(vec![]);
    f.app.ext_widgets_tick(now);
    t5_open(&mut f);
    let texts = config_texts(&mut f.app);
    for want in ["Extension not installed", "Install this extension or remove this widget from the launcher."] {
        assert!(has_text(&texts, want), "missing extension config missing `{want}`: {texts:?}");
    }
    let _ = scroll_config_to(&mut f.app, "Remove");
    let texts = config_texts(&mut f.app);
    assert!(
        has_text(&texts, "Card") && has_text(&texts, "Width") && has_text(&texts, "Remove"),
        "missing extension keeps Card options: {texts:?}"
    );
    let _ = std::fs::remove_dir_all(&f.app.store.root);

    // Missing widget declaration.
    let other = manifest::parse_manifest(&t10_pkg("other", "Other", "")).unwrap();
    let mut f = ExtFixture::new("t5nowidget", &pkg, &[("board.js", "//")], "board");
    f.app.ext.test_set_manifests(vec![other]);
    f.app.ext_widgets_tick(now);
    t5_open(&mut f);
    let texts = config_texts(&mut f.app);
    for want in ["Widget not found", "This extension no longer provides this widget."] {
        assert!(has_text(&texts, want), "missing widget config missing `{want}`: {texts:?}");
    }
    let _ = std::fs::remove_dir_all(&f.app.store.root);

    // Missing widget entry file.
    let mut f = ExtFixture::new("t5noentry", &pkg, &[], "board");
    f.app.ext_widgets_tick(now);
    t5_open(&mut f);
    let texts = config_texts(&mut f.app);
    for want in ["Widget file missing", "The widget file is missing from the extension folder."] {
        assert!(has_text(&texts, want), "missing entry config missing `{want}`: {texts:?}");
    }
    let _ = std::fs::remove_dir_all(&f.app.store.root);
}

#[test]
fn t5_extension_config_retry_and_setup_preferences_use_existing_paths() {
    let now = Instant::now();
    let pkg = t10_pkg("board", "Board", "");
    let mut f = ExtFixture::new("t5retry", &pkg, &[("board.js", "//")], "board");
    let session = f.start(now);
    f.app.ext_widget_event_at(
        session,
        ExtEvent::Msg(RuntimeMsg::WidgetError { widget: "board".into(), message: "boom".into() }),
        now + Duration::from_millis(10),
    );
    assert_eq!(f.hub.launches().len(), 1);
    t5_open(&mut f);
    click_config_text(&mut f.app, "Retry");
    for _ in 0..2 {
        frame(&mut f.app);
    }
    assert!(f.hub.launches().len() >= 2, "Retry dispatches the existing manager retry/launch path");
    assert!(
        !matches!(f.app.ext_widget_state(&f.reference).unwrap().status, crate::ext_widgets::WidgetStatus::Error(_)),
        "Retry clears the error state"
    );
    let _ = std::fs::remove_dir_all(&f.app.store.root);

    let required = t10_pkg("board", "Board", r#","preferences":[{"name":"token","type":"password","title":"API token","required":true}]"#);
    let mut setup = ExtFixture::new("t5setupaction", &required, &[("board.js", "//")], "board");
    setup.app.ext_widgets_tick(now);
    t5_open(&mut setup);
    click_config_text(&mut setup.app, "Set up preferences");
    for _ in 0..2 {
        frame(&mut setup.app);
    }
    assert!(matches!(setup.app.view(), View::WidgetConfig { .. }), "Setup preferences stays on the widget config screen");
    let _ = scroll_config_to(&mut setup.app, "API token (required)");
    let texts = config_texts(&mut setup.app);
    assert!(has_text(&texts, "API token (required)"), "Setup preferences scrolls to the widget preference form: {texts:?}");
    let _ = std::fs::remove_dir_all(&setup.app.store.root);
}

#[test]
fn t5_extension_config_prefs_form_renders_typed_controls_prefilled_masked_and_validates_required() {
    let now = Instant::now();
    let pkg = t5_all_prefs_pkg();
    let mut f = ExtFixture::new("t5form", &pkg, &[("board.js", "//")], "board");
    t5_seed(&f, &[("token", json!("s3cr3t")), ("repo", json!("saved-repo")), ("private", json!(true)), ("style", json!("detailed"))]);
    let _ = f.start(now);
    t5_open(&mut f);

    let _ = t5_scroll_to_field(&mut f.app, "Host");
    assert!(t5_texts_include(&mut f.app, "localhost"), "extension-level default pref is prefilled on the widget screen");
    let _ = t5_scroll_to_field(&mut f.app, "Repo");
    let texts = config_texts(&mut f.app);
    assert!(has_text(&texts, "saved-repo"), "saved text field is prefilled: {texts:?}");
    assert!(has_text(&texts, "Repository to show"), "pref description is shown: {texts:?}");
    let _ = t5_scroll_to_field(&mut f.app, "API token");
    let texts = config_texts(&mut f.app);
    assert!(has_text(&texts, "API token (required)"), "required marker shown: {texts:?}");
    assert!(!texts.iter().any(|(t, _)| t.contains("s3cr3t")), "password field never draws the saved secret: {texts:?}");
    let _ = t5_scroll_to_field(&mut f.app, "Folder");
    assert!(t5_texts_include(&mut f.app, "Path or name"), "directory pref maps to a path text field with the path hint");
    let _ = scroll_config_to(&mut f.app, "Private");
    assert!(t5_texts_include(&mut f.app, "On"), "checkbox reflects the saved true value");
    let _ = scroll_config_to(&mut f.app, "Detailed");
    assert!(t5_texts_include(&mut f.app, "Detailed"), "dropdown reflects the saved option title");
    let _ = std::fs::remove_dir_all(&f.app.store.root);

    // Empty required preference blocks Save with a clear error and leaves the file untouched.
    let mut g = ExtFixture::new("t5required", &pkg, &[("board.js", "//")], "board");
    g.app.ext_widgets_tick(now);
    t5_open(&mut g);
    click_config_text(&mut g.app, "Save");
    for _ in 0..2 {
        frame(&mut g.app);
    }
    assert!(
        g.app.toast.as_ref().is_none_or(|(t, _)| t != "Preferences saved"),
        "invalid Save does not show the saved toast: {:?}",
        g.app.toast
    );
    let saved = storage::load_preferences(&g.app.store.root, "ext");
    assert!(saved.get("token").is_none(), "invalid Save does not write preferences: {saved:?}");
    assert!(t5_texts_include(&mut g.app, "Missing preferences: API token"), "missing required pref is clearly shown");
    t5_type_below(&mut g.app, "API token", "typed-secret");
    click_config_text(&mut g.app, "Save");
    for _ in 0..2 {
        frame(&mut g.app);
    }
    assert_eq!(g.app.toast.as_ref().map(|(t, _)| t.as_str()), Some("Preferences saved"), "valid Save shows localized feedback");
    let saved = storage::load_preferences(&g.app.store.root, "ext");
    assert_eq!(saved["token"], json!("typed-secret"), "typed password is saved: {saved:?}");
    let _ = std::fs::remove_dir_all(&g.app.store.root);
}

#[test]
fn t5_extension_config_save_merges_preserves_unrelated_keys_reloads_and_toasts() {
    let now = Instant::now();
    let pkg = t5_all_prefs_pkg();
    let mut f = ExtFixture::new("t5save", &pkg, &[("board.js", "//")], "board");
    t5_seed(
        &f,
        &[
            ("cmdpref", json!("keep-cmd")),
            ("unrelated", json!("keep-me")),
            ("widget-other", json!("keep-widget")),
            ("token", json!("old-secret")),
            ("repo", json!("saved-repo")),
            ("host", json!("saved-host")),
            ("private", json!(false)),
            ("style", json!("compact")),
        ],
    );
    let _ = f.start(now);
    let launches_before = f.hub.launches().len();
    t5_open(&mut f);
    let _ = t5_scroll_to_field(&mut f.app, "Repo");
    assert!(t5_texts_include(&mut f.app, "saved-repo"));
    assert!(!config_texts(&mut f.app).iter().any(|(t, _)| t.contains("old-secret")), "saved password stays masked");
    let _ = scroll_config_to(&mut f.app, "Private");
    assert!(t5_texts_include(&mut f.app, "Off"), "checkbox starts from the saved false value");
    let _ = t5_scroll_to_field(&mut f.app, "Style");
    let _ = scroll_config_to(&mut f.app, "Compact");
    assert!(has_text(&config_texts(&mut f.app), "Compact"), "dropdown starts from the saved compact value");

    t5_type_below(&mut f.app, "Label", "Board label");
    let off = scroll_config_to(&mut f.app, "Off");
    click_at(&mut f.app, off.center());
    for _ in 0..2 {
        frame(&mut f.app);
    }
    let _ = scroll_config_to(&mut f.app, "Private");
    assert!(t5_texts_include(&mut f.app, "On"), "checkbox toggles to true");

    let compact = scroll_config_to(&mut f.app, "Compact");
    click_at(&mut f.app, compact.center());
    frame(&mut f.app);
    let texts = config_texts(&mut f.app);
    let detailed = texts
        .iter()
        .find(|(t, _)| t == "Detailed")
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("dropdown option Detailed not drawn: {texts:?}"));
    click_at(&mut f.app, detailed.center());
    for _ in 0..2 {
        frame(&mut f.app);
    }
    let _ = scroll_config_to(&mut f.app, "Detailed");
    assert!(t5_texts_include(&mut f.app, "Detailed"), "dropdown selection updates to Detailed");

    click_config_text(&mut f.app, "Save");
    for _ in 0..2 {
        frame(&mut f.app);
    }
    assert_eq!(f.app.toast.as_ref().map(|(t, _)| t.as_str()), Some("Preferences saved"), "localized saved feedback");
    let saved = storage::load_preferences(&f.app.store.root, "ext");
    assert_eq!(saved["cmdpref"], json!("keep-cmd"), "unrelated command pref preserved");
    assert_eq!(saved["unrelated"], json!("keep-me"), "unknown key preserved");
    assert_eq!(saved["widget-other"], json!("keep-widget"), "other widget pref preserved");
    assert_eq!(saved["token"], json!("old-secret"), "masked password value preserved when not edited");
    assert_eq!(saved["repo"], json!("saved-repo"), "unchanged text pref kept");
    assert_eq!(saved["host"], json!("saved-host"), "shared extension-level pref kept");
    assert_eq!(saved["label"], json!("Board label"), "edited text pref saved");
    assert_eq!(saved["private"], json!(true), "edited checkbox saved");
    assert_eq!(saved["style"], json!("detailed"), "edited dropdown saved");

    let log = std::fs::read_to_string(crate::instance::log_path(&f.app.store.root)).unwrap_or_default();
    assert!(log.contains("preferences of ext saved (keys:"), "save logs only key names: {log}");
    assert!(!log.contains("old-secret") && !log.contains("Board label"), "pref values are never logged: {log}");

    assert!(f.hub.launches().len() > launches_before, "Save triggers the T9 widget reload");
    let req = f.hub.launches().last().unwrap().clone();
    match &req.launch {
        HostMsg::Launch { preferences, .. } => {
            assert_eq!(preferences["token"], json!("old-secret"));
            assert_eq!(preferences["label"], json!("Board label"));
            assert_eq!(preferences["private"], json!(true));
            assert_eq!(preferences["style"], json!("detailed"));
        }
        other => panic!("expected Launch, got {other:?}"),
    }

    // Reopening the screen reloads the saved values from disk.
    f.app.pop();
    frame(&mut f.app);
    t5_open(&mut f);
    let _ = t5_scroll_to_field(&mut f.app, "Label");
    assert!(t5_texts_include(&mut f.app, "Board label"), "reopened screen reloads saved text");
    let _ = scroll_config_to(&mut f.app, "Private");
    assert!(t5_texts_include(&mut f.app, "On"), "reopened screen reloads saved checkbox");
    let _ = scroll_config_to(&mut f.app, "Detailed");
    assert!(t5_texts_include(&mut f.app, "Detailed"), "reopened screen reloads saved dropdown");
    let _ = std::fs::remove_dir_all(&f.app.store.root);
}

#[test]
fn t5_extension_config_resets_drafts_on_close_and_widget_switch_and_handles_no_preferences() {
    let pkg = r#"{"name":"ext","title":"Tools","widgets":[
        {"name":"board","title":"Board","description":"Board card","icon":"icon.png","preferences":[{"name":"label","type":"textfield","title":"Label"}]},
        {"name":"side","title":"Side","description":"Side card","icon":"icon.png"}]}"#;
    let mut f = ExtFixture::new("t5reset", pkg, &[("board.js", "//"), ("side.js", "//")], "board");
    f.app.ext_widgets_tick(Instant::now());
    t5_open(&mut f);
    t5_type_below(&mut f.app, "Label", "draft-board");
    let _ = t5_scroll_to_field(&mut f.app, "Label");
    assert!(t5_texts_include(&mut f.app, "draft-board"), "typed draft is shown before leaving");

    let side = WidgetRef::extension("ext", "side").unwrap();
    f.app.open_widget_config(side);
    let texts = config_texts(&mut f.app);
    assert!(!texts.iter().any(|(t, _)| t.contains("draft-board")), "draft never leaks to another widget: {texts:?}");
    assert!(has_text(&texts, "No preferences for this widget."), "no-preferences info card drawn: {texts:?}");
    assert!(!has_text(&texts, "Save"), "no empty form or Save button without preferences: {texts:?}");
    let _ = scroll_config_to(&mut f.app, "Card");
    let texts = config_texts(&mut f.app);
    assert!(has_text(&texts, "Card") && has_text(&texts, "Width"), "generic Card options remain: {texts:?}");

    // Going back to the first widget reloads its empty saved state instead of the old draft.
    f.app.pop();
    let _ = config_texts(&mut f.app);
    let _ = t5_scroll_to_field(&mut f.app, "Label");
    let texts = config_texts(&mut f.app);
    assert!(!texts.iter().any(|(t, _)| t.contains("draft-board")), "draft resets after switching widgets: {texts:?}");
    let _ = std::fs::remove_dir_all(&f.app.store.root);
}

#[test]
fn t5_settings_integrations_edits_extension_and_command_prefs_without_widget_only_duplicates() {
    let pkg = r#"{"name":"e","title":"Tools","preferences":[
        {"name":"extpref","type":"textfield","title":"Ext Pref"},
        {"name":"shared","type":"textfield","title":"Shared"}],
      "commands":[{"name":"c","title":"C","mode":"view","preferences":[{"name":"cmdpref","type":"textfield","title":"Cmd Pref"}]}],
      "widgets":[{"name":"w","title":"W","preferences":[
        {"name":"shared","type":"password","title":"Widget Shared"},
        {"name":"wonly","type":"textfield","title":"Widget Only"}]}]}"#;
    let mut app = settings_app(INTEGRATIONS_TAB, egui::ThemePreference::Dark);
    app.settings.run_raycast_extensions = true;
    app.ext.test_set_manifests(vec![manifest::parse_manifest(pkg).unwrap()]);
    let mut seed = serde_json::Map::new();
    seed.insert("wonly".into(), json!("keep-widget"));
    seed.insert("unknown".into(), json!("keep-unknown"));
    storage::save_preferences(&app.store.root, "e", &seed).unwrap();
    app.ext_open_prefs("e", "");
    let edit = app.ext.prefs_edit().expect("Integrations form");
    assert!(edit.values.contains_key("extpref"), "extension pref listed: {:?}", edit.values);
    assert!(edit.values.contains_key("cmdpref"), "command pref listed: {:?}", edit.values);
    assert!(edit.values.contains_key("shared"), "shared extension/command pref listed: {:?}", edit.values);
    assert!(!edit.values.contains_key("wonly"), "widget-only pref is not duplicated in Integrations: {:?}", edit.values);
    app.ext.prefs_edit_mut().unwrap().values.insert("extpref".into(), json!("changed-ext"));
    app.ext.prefs_edit_mut().unwrap().values.insert("cmdpref".into(), json!("changed-cmd"));
    app.ext.prefs_edit_mut().unwrap().values.insert("shared".into(), json!("changed-shared"));
    app.ext_save_prefs();
    let saved = storage::load_preferences(&app.store.root, "e");
    assert_eq!(saved["extpref"], json!("changed-ext"));
    assert_eq!(saved["cmdpref"], json!("changed-cmd"));
    assert_eq!(saved["shared"], json!("changed-shared"));
    assert_eq!(saved["wonly"], json!("keep-widget"), "saving Integrations keeps widget-only prefs");
    assert_eq!(saved["unknown"], json!("keep-unknown"), "saving Integrations keeps unknown keys");

    app.ext_open_prefs("e", "");
    let _ = render_texts(&mut app, vec![]);
    let _ = render_texts(&mut app, vec![]);
    let texts = render_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Ext Pref") && has_text(&texts, "Cmd Pref"), "extension/command pref titles drawn: {texts:?}");
    assert!(!has_text(&texts, "Widget Only"), "widget-only pref title not drawn in Integrations: {texts:?}");
    let _ = std::fs::remove_dir_all(&app.store.root);
}

#[test]
fn t5_extension_config_renders_in_both_themes_without_clipping_or_overlap() {
    let now = Instant::now();
    let pkg = t5_all_prefs_pkg();
    for dark in [true, false] {
        let mut f = ExtFixture::new("t5theme", &pkg, &[("board.js", "//")], "board");
        t5_seed(
            &f,
            &[
                ("token", json!("s3cr3t")),
                ("repo", json!("saved-repo")),
                ("label", json!("Board label")),
                ("folder", json!("/Users/example/Documents")),
                ("private", json!(true)),
                ("style", json!("detailed")),
            ],
        );
        f.app.ctx.set_theme(if dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
        let _ = f.start(now);
        t5_open(&mut f);
        t3_assert_unclipped(&mut f.app, &format!("t5 extension config dark={dark} top"));
        let _ = scroll_config_to(&mut f.app, "Folder");
        t3_assert_unclipped(&mut f.app, &format!("t5 extension config dark={dark} middle"));
        let _ = scroll_config_to(&mut f.app, "Save");
        t3_assert_unclipped(&mut f.app, &format!("t5 extension config dark={dark} bottom"));
        let _ = scroll_config_to(&mut f.app, "Width");
        t3_assert_unclipped(&mut f.app, &format!("t5 extension config dark={dark} card"));
        let _ = std::fs::remove_dir_all(&f.app.store.root);
    }
}

#[test]
fn t5_extension_config_strings_are_translated_in_every_language() {
    use ferrocast_core::i18n::{take_misses, tr_in, with_language, Lang};
    const KEYS: &[&str] = &[
        "Widget preferences",
        "No preferences for this widget.",
        "Set up preferences",
        "The widget is running and up to date.",
        "Showing the last saved card. It refreshes when the launcher is visible or on its interval.",
        "Starting the widget…",
        "The widget took too long to respond.",
        "The widget process stopped unexpectedly.",
        "Fill in the required preferences below.",
        "Install this extension or remove this widget from the launcher.",
        "This extension no longer provides this widget.",
        "The widget file is missing from the extension folder.",
        "Add this widget to the launcher to run it.",
        "The widget could not be started.",
        "The widget reported an error.",
        "Could not start the widget: {e}",
    ];
    for lang in Lang::ALL {
        for key in KEYS {
            let translated = tr_in(key, lang);
            if lang == Lang::En {
                assert_eq!(translated.as_ref(), *key, "English source key");
            } else {
                assert_ne!(translated.as_ref(), *key, "{lang:?} missing {key:?}");
            }
        }
    }
    let required = t10_pkg("board", "Board", r#","preferences":[{"name":"token","type":"password","title":"API token","required":true}]"#);
    for lang in Lang::ALL.into_iter().filter(|l| *l != Lang::En) {
        with_language(lang, || {
            let _ = take_misses();
            let mut f = ExtFixture::new("t5i18n", &required, &[("board.js", "//")], "board");
            f.app.ext_widgets_tick(Instant::now());
            t5_open(&mut f);
            let save = tr("Save").into_owned();
            let _ = scroll_config_to(&mut f.app, &save);
            let _ = config_texts(&mut f.app);
            let misses: Vec<String> = take_misses()
                .into_iter()
                .filter(|m| !matches!(m.as_str(), "Ferrocast" | "Notion" | "Obsidian") && !m.starts_with("http"))
                .collect();
            assert!(misses.is_empty(), "{lang:?} extension config strings without translation: {misses:?}");
            let _ = std::fs::remove_dir_all(&f.app.store.root);
        });
    }
}
