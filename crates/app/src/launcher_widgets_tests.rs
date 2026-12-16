//! Headless UI tests for T2: compact branded search header and functional launcher widgets.

use super::*;
use crate::app::launcher_widgets as lw;
use ferrocast_core::nowplaying::{PlayState, Snapshot};
use ferrocast_core::widgets::{Widget, Widgets};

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
    let mut out = Details { texts: vec![], circles: vec![], rects: vec![] };
    output.shapes.iter().for_each(|c| collect_details(&c.shape, &mut out));
    out
}

fn detail_text_rect(d: &Details, want: &str) -> Rect {
    d.texts
        .iter()
        .find(|(t, _, _)| t == want)
        .map(|(_, r, _)| *r)
        .unwrap_or_else(|| panic!("no `{want}` in {:?}", d.texts.iter().map(|(t, _, _)| t.as_str()).collect::<Vec<_>>()))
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
    assert_eq!(lw::SHELL_RADIUS, 22.0);
    assert_eq!(lw::HEADER_H, 62.0);
    assert_eq!(lw::TILE_H, 65.0);
    assert_eq!(lw::GAP, 8.0);
    assert_eq!(lw::INSET, 8.0);
    assert_eq!(lw::shell_height(3), 143.0);
    assert_eq!(lw::shell_height(0), lw::HEADER_H);

    let shell = Rect::from_min_size(Pos2::ZERO, Vec2::new(ui::WIDTH, lw::shell_height(3)));
    let layout = lw::layout(shell, &Widget::ALL);
    assert_eq!(layout.header, Rect::from_min_max(Pos2::ZERO, Pos2::new(ui::WIDTH, 62.0)));
    assert_eq!(layout.tiles.len(), 3);
    let want_w = (ui::WIDTH - 2.0 * lw::INSET - 2.0 * lw::GAP) / 3.0;
    for (i, slot) in layout.tiles.iter().enumerate() {
        assert_eq!(slot.widget, Widget::ALL[i]);
        assert!((slot.rect.width() - want_w).abs() < 0.01, "{:?}", slot.rect);
        assert!((slot.rect.height() - lw::TILE_H).abs() < 0.01);
        assert!((slot.rect.min.y - (lw::HEADER_H + lw::GAP)).abs() < 0.01);
        assert!((slot.rect.max.y - (shell.max.y - lw::INSET)).abs() < 0.01);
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
    let shell = Rect::from_min_size(Pos2::ZERO, Vec2::new(ui::WIDTH, lw::shell_height(2)));
    let order = [Widget::Music, Widget::RecentCommand];
    let layout = lw::layout(shell, &order);
    assert_eq!(layout.tiles.len(), 2);
    assert_eq!(layout.tiles[0].widget, Widget::Music);
    assert_eq!(layout.tiles[1].widget, Widget::RecentCommand);
    let want_w = (ui::WIDTH - 2.0 * lw::INSET - lw::GAP) / 2.0;
    assert!((layout.tiles[0].rect.width() - want_w).abs() < 0.01);
    assert_eq!(layout.tiles[0].rect.width(), layout.tiles[1].rect.width());
    assert!((layout.tiles[1].rect.min.x - layout.tiles[0].rect.max.x - lw::GAP).abs() < 0.01);

    let one = lw::layout(shell, &[Widget::Activity]);
    assert_eq!(one.tiles.len(), 1);
    assert!((one.tiles[0].rect.min.x - lw::INSET).abs() < 0.01);
    assert!((one.tiles[0].rect.max.x - (ui::WIDTH - lw::INSET)).abs() < 0.01);

    assert!(lw::layout(shell, &[]).tiles.is_empty());
}

#[test]
fn compact_home_condition_and_sizing_are_shared() {
    let mut app = fixture();
    assert!(!app.compact_home());
    assert_eq!(app.window_height(), ui::HEIGHT, "expanded mode keeps its height");
    app.settings.compact_mode = true;
    assert!(app.compact_home(), "empty root in compact mode is the widget home");
    assert_eq!(app.window_height(), lw::shell_height(3));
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
    assert_eq!(app.window_height(), lw::HEADER_H, "no selected widgets leaves only the branded header");
}

#[test]
fn compact_home_renders_branded_header_focus_and_tiles() {
    let mut app = compact_app();
    app.frecency.record("builtin:timers", "", now_secs());
    let texts = compact_texts(&mut app, vec![]);
    let hook = lw::hook(&app.ctx).expect("compact home drew its hook");
    assert_eq!(hook.shell.width(), ui::WIDTH);
    assert_eq!(hook.shell.height(), lw::shell_height(3));
    assert!(app.app_icon.is_some(), "the real Ferrocast logo texture is loaded");
    assert!(hook.logo.width() > 16.0 && hook.logo.max.x < 70.0, "small logo at the left: {:?}", hook.logo);
    assert!(hook.logo.min.y >= 0.0 && hook.logo.max.y <= lw::HEADER_H);
    assert!(hook.quick_ai.max.x > ui::WIDTH - 40.0 && hook.quick_ai.max.y <= lw::HEADER_H, "Quick AI at the right: {:?}", hook.quick_ai);
    assert!(hook.logo.max.x < hook.quick_ai.min.x, "logo and Quick AI do not overlap the search");
    assert_eq!(hook.tiles.len(), 3);
    assert_eq!(hook.dots.len(), 3);
    assert!(has_text(&texts, "Quick AI"), "{texts:?}");
    assert!(has_text(&texts, "⌘↵"), "Quick AI shows its keycap: {texts:?}");
    assert!(has_text(&texts, "Recent command") || has_text(&texts, tr("Recent command").as_ref()), "{texts:?}");
    assert!(has_text(&texts, "Activity"));
    assert!(has_text(&texts, "Music"));
    assert!(has_text(&texts, "Timers"), "recent command title is shown: {texts:?}");
    assert!(!has_text(&texts, "Ferrocast"), "the compact header shows the logo, not the old title");
    assert!(app.ctx.memory(|m| m.has_focus(Id::new("search"))), "the existing search TextEdit keeps focus");
}

#[test]
fn typing_keeps_normal_results_and_expanded_mode_is_unchanged() {
    let mut app = compact_app();
    app.query = "tim".into();
    assert!(!app.compact_home());
    assert_eq!(app.window_height(), ui::HEIGHT);
    let texts = compact_texts(&mut app, vec![]);
    assert!(lw::hook(&app.ctx).is_none(), "no widget tiles while showing results");
    assert!(texts.iter().any(|(t, _)| t.contains("Timers")), "normal results are listed: {texts:?}");

    let mut expanded = fixture();
    assert!(!expanded.compact_home());
    let texts = compact_texts(&mut expanded, vec![]);
    assert_eq!(expanded.window_height(), ui::HEIGHT);
    assert!(lw::hook(&expanded.ctx).is_none(), "expanded mode keeps its own layout");
    assert!(has_text(&texts, "Ferrocast"), "expanded header keeps its title: {texts:?}");
    assert!(!has_text(&texts, "Quick AI"), "the branded compact header is compact-only");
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
    assert!(ring.width() > 20.0 && ring.width() < 40.0 && fraction > 3.0 / 7.0 - 0.001 && fraction < 3.0 / 7.0 + 0.001);
}

#[test]
fn music_tile_respects_disabled_media_with_an_actionable_state() {
    let mut app = compact_app();
    assert!(!app.settings.now_playing);
    let texts = compact_texts(&mut app, vec![]);
    assert!(has_text(&texts, "Music"));
    assert!(has_text(&texts, "Enable in Settings"), "{texts:?}");
    let hook = lw::hook(&app.ctx).unwrap();
    assert!(hook.play.is_none(), "no transport control while media is off");
    assert!(hook.artwork.is_some(), "the music tile still keeps its artwork slot");
    let tile = hook.tiles.iter().find(|(w, _)| *w == Widget::Music).unwrap().1;
    click_compact(&mut app, tile.center());
    assert!(matches!(app.view(), View::Settings));
    assert_eq!(app.ctx.data(|d| d.get_temp::<usize>(Id::new("settings_tab"))), Some(0));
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
    for label in ["Move right", "Remove from launcher", "Manage widgets…"] {
        assert!(has_text(&texts, label), "missing `{label}`: {texts:?}");
    }
    assert!(!has_text(&texts, "Move left"), "first tile cannot move left");

    // remove Activity
    let hook = lw::hook(&app.ctx).unwrap();
    click_compact(&mut app, dots_for(&hook, Widget::Activity).center());
    let texts = compact_texts(&mut app, vec![]);
    let remove = text_rect(&texts, "Remove from launcher");
    click_compact(&mut app, remove.center());
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::RecentCommand, Widget::Music]);
    let hooked = lw::hook(&app.ctx).unwrap();
    assert_eq!(hooked.tiles.iter().map(|(w, _)| *w).collect::<Vec<_>>(), vec![Widget::RecentCommand, Widget::Music]);
    let saved: Settings = app.store.load("settings.json");
    assert_eq!(saved.launcher_widgets.as_slice(), &[Widget::RecentCommand, Widget::Music], "the change is persisted");

    // move Music left
    let hook = lw::hook(&app.ctx).unwrap();
    click_compact(&mut app, dots_for(&hook, Widget::Music).center());
    let texts = compact_texts(&mut app, vec![]);
    let left = text_rect(&texts, "Move left");
    click_compact(&mut app, left.center());
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::Music, Widget::RecentCommand]);

    // Manage widgets opens General (T3 adds the management section there)
    let hook = lw::hook(&app.ctx).unwrap();
    click_compact(&mut app, dots_for(&hook, Widget::Music).center());
    let texts = compact_texts(&mut app, vec![]);
    let manage = text_rect(&texts, "Manage widgets…");
    click_compact(&mut app, manage.center());
    assert!(matches!(app.view(), View::Settings));
    assert_eq!(app.ctx.data(|d| d.get_temp::<usize>(Id::new("settings_tab"))), Some(0));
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
    assert!(ring.max.x <= label.min.x - 6.0, "ring must sit left of the activity label: {ring:?} vs {label:?}");
    assert!(ring.max.x <= days.min.x - 6.0, "ring must sit left of the days text: {ring:?} vs {days:?}");
    assert!(ring.min.x > tile.min.x && ring.max.x < tile.center().x, "ring in the left half of the tile: {ring:?} in {tile:?}");
    assert!(tile.contains_rect(dots), "dots stay inside the tile: {dots:?}");
    assert!(!dots.intersects(ring) && !dots.intersects(label) && !dots.intersects(days), "dots must stay clear: {dots:?}");
}

#[test]
fn music_play_circle_is_left_of_text_with_cover_right_and_dots_clear() {
    let mut app = playing_app(PlayState::Playing);
    app.ctx.set_theme(egui::ThemePreference::Dark);
    let d = compact_details(&mut app, vec![]);
    let hook = lw::hook(&app.ctx).unwrap();
    let tile = hook.tiles.iter().find(|(w, _)| *w == Widget::Music).unwrap().1;
    let dots = hook.dots.iter().find(|(w, _)| *w == Widget::Music).unwrap().1;
    let play = hook.play.expect("play/pause control");
    let art = hook.artwork.expect("cover");
    let title = detail_text_rect(&d, "Song");
    let artist = detail_text_rect(&d, "Band");
    assert!((play.width() - 28.0).abs() < 0.01 && (play.height() - 28.0).abs() < 0.01, "circular play target is square: {play:?}");
    assert!(play.min.x > tile.min.x && play.center().x < tile.center().x, "play button on the left: {play:?} in {tile:?}");
    assert!(
        play.max.x <= title.min.x - 4.0 && play.max.x <= artist.min.x - 4.0,
        "play sits left of title/artist: {play:?} vs {title:?} / {artist:?}"
    );
    assert!(
        d.circles.iter().any(|(c, r)| (c.x - play.center().x).abs() < 0.6 && (c.y - play.center().y).abs() < 0.6 && (r - 14.0).abs() < 0.6),
        "play/pause draws a circle: {:?}",
        d.circles
    );
    assert!(
        art.min.x > title.max.x + 4.0 && art.min.x > artist.max.x + 4.0,
        "cover sits right of title/artist: {art:?} vs {title:?} / {artist:?}"
    );
    assert!(art.max.x > tile.center().x, "cover on the right half: {art:?} in {tile:?}");
    assert!(
        tile.contains_rect(dots) && !dots.intersects(art) && !dots.intersects(play) && !dots.intersects(title) && !dots.intersects(artist),
        "dots accessible and clear: {dots:?} art={art:?}"
    );
    assert!(art.max.x <= dots.min.x, "dots sit right of the cover without overlap: {art:?} vs {dots:?}");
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
            fills.iter().any(|c| if dark { c.a() > pal.field.a() } else { c.a() == pal.field.a() }),
            "dark={dark}: tile fill {:?} vs field {:?}",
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
            (gap - 12.0).abs() <= 1.5,
            "dark={dark}: logo-to-hint gap should be about 12 pt, got {gap} ({:?} vs {:?})",
            hook.logo,
            hint
        );
        let color = d.texts.iter().find(|(t, _, _)| t == "Search apps, commands, files… or calculate").unwrap().2;
        let pal = ui::palette(dark);
        assert_eq!(color, pal.sub_strong, "dark={dark}: the hint uses the stronger muted text colour");
    }
}

#[test]
fn every_new_widget_string_is_translated_in_every_language() {
    use ferrocast_core::i18n::{take_misses, with_language, Lang};
    const KEYS: &[&str] = &[
        "Quick AI",
        "Recent command",
        "Activity",
        "Music",
        "No recent command",
        "{n} of 7 days",
        "Nothing playing",
        "Enable in Settings",
        "Now playing",
        "Widget options",
        "Move left",
        "Move right",
        "Remove from launcher",
        "Manage widgets…",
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

// ---- T3: widget management in Settings → General

fn widget_settings_app(widgets: Widgets) -> App {
    let mut app = settings_app(0, egui::ThemePreference::Dark);
    app.settings.launcher_widgets = widgets;
    app
}

fn settings_row_rect(app: &App, title: &str) -> Option<Rect> {
    settings_cards(app).iter().flat_map(|c| c.rows.iter()).find(|(t, _, _)| t == title).map(|(_, r, _)| *r)
}

fn reach_settings_row(app: &mut App, title: &str) -> Rect {
    scroll_until(app, |app| {
        render(app, vec![]);
        settings_row_rect(app, title).map(|r| r.center())
    })
    .unwrap_or_else(|| panic!("settings row `{title}` is not reachable"));
    for _ in 0..30 {
        render(app, vec![]);
    }
    settings_row_rect(app, title).expect("row after settling")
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
    for title in ["Compact mode", "Recent command", "Activity", "Music"] {
        assert!(rows.contains(&(0, title.to_string())), "General draws `{title}`: {rows:?}");
    }
    assert_eq!(app.settings.launcher_widgets, Widgets::empty(), "drawing alone changes nothing");
    assert!(app.ctx.data(|d| d.get_temp::<Vec<(String, String)>>(Id::new("settings-row-disabled"))).unwrap_or_default().is_empty());

    // add from zero in the order the rows are clicked
    click_row_button(&mut app, "Recent command", "Add");
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::RecentCommand]);
    click_row_button(&mut app, "Activity", "Add");
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::RecentCommand, Widget::Activity]);
    click_row_button(&mut app, "Music", "Add");
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::RecentCommand, Widget::Activity, Widget::Music]);
    // adding an already selected card is impossible: the row offers no Add button
    let row = reach_settings_row(&mut app, "Music");
    let texts = render_texts(&mut app, vec![]);
    assert!(!texts.iter().any(|(t, r)| t == "Add" && row.expand(2.0).contains_rect(*r)), "selected widgets show no Add button");

    // reorder with both directions of Widgets::move_by
    click_row_button(&mut app, "Recent command", "Move right");
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::Activity, Widget::RecentCommand, Widget::Music]);
    click_row_button(&mut app, "Music", "Move left");
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::Activity, Widget::Music, Widget::RecentCommand]);
    // edges hide the impossible direction
    let first = reach_settings_row(&mut app, "Activity");
    let first_texts = render_texts(&mut app, vec![]);
    assert!(!first_texts.iter().any(|(t, r)| t == "Move left" && first.expand(2.0).contains_rect(*r)));
    let last = reach_settings_row(&mut app, "Recent command");
    let last_texts = render_texts(&mut app, vec![]);
    assert!(!last_texts.iter().any(|(t, r)| t == "Move right" && last.expand(2.0).contains_rect(*r)));

    // remove, then add it back at the end
    click_row_button(&mut app, "Music", "Remove");
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::Activity, Widget::RecentCommand]);
    click_row_button(&mut app, "Music", "Add");
    assert_eq!(app.settings.launcher_widgets.as_slice(), &[Widget::Activity, Widget::RecentCommand, Widget::Music]);
    click_row_button(&mut app, "Music", "Remove");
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
    let mut app = widget_settings_app(Widgets::new([Widget::Music, Widget::RecentCommand]));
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
    assert!(app.settings.compact_mode, "the same General row turns compact mode on");
    assert_eq!(app.settings, Settings { compact_mode: true, ..before }, "only compact mode changes");
    app.flush_saves_now();
    let saved: Settings = app.store.load("settings.json");
    assert!(saved.compact_mode, "compact mode is persisted");
    assert_eq!(saved.launcher_widgets.as_slice(), &[Widget::Music, Widget::RecentCommand], "widget order is unchanged");

    app.stack.pop();
    let _ = render_compact(&mut app, vec![]);
    assert!(app.compact_home(), "turning it on from Settings enables the compact widget home");
    let hook = lw::hook(&app.ctx).expect("compact home draws its tiles");
    assert_eq!(hook.tiles.iter().map(|(w, _)| *w).collect::<Vec<_>>(), vec![Widget::Music, Widget::RecentCommand]);
}

#[test]
fn general_reset_restores_widget_selection_and_compact_mode_without_touching_other_settings() {
    let mut app = fixture();
    app.settings = Settings { compact_mode: true, launcher_widgets: Widgets::empty(), clipboard_enabled: false, ..Settings::default() };
    assert!(app.reset_settings_tab(0));
    assert_eq!(app.settings.launcher_widgets, Widgets::all());
    assert!(!app.settings.compact_mode);
    assert!(!app.settings.clipboard_enabled, "another tab's setting stays");
}

#[test]
fn settings_search_finds_the_widget_management_rows_in_english_and_spanish() {
    use ferrocast_core::i18n::{with_language, Lang};
    let titles = result_titles(&searching(0, "widgets"));
    for want in ["Recent command", "Activity", "Music"] {
        assert!(titles.contains(&want.to_string()), "`widgets` finds {want}: {titles:?}");
    }
    let titles = result_titles(&searching(0, "compact mode"));
    assert_eq!(titles.first().map(String::as_str), Some("Compact mode"));
    with_language(Lang::Es, || {
        let es = tr("Recent command").into_owned();
        let titles = result_titles(&searching(0, &es));
        assert!(titles.contains(&"Recent command".to_string()), "`{es}` finds the row in Spanish: {titles:?}");
        let titles = result_titles(&searching(0, "widgets"));
        assert!(titles.contains(&"Music".to_string()), "English keywords still work in Spanish: {titles:?}");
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
        "Shows the current track with play/pause. Needs Now playing in the notch.",
        "Shown under the search bar while Compact mode is on. Add, remove or reorder the cards here.",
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
        reach_settings_row(&mut app, "Music");
        let texts: Vec<String> = render_texts(&mut app, vec![]).into_iter().map(|(t, _)| t).collect();
        for key in ["Music", "Shows the current track with play/pause. Needs Now playing in the notch.", "Remove", "Move left"] {
            let want = tr(key).into_owned();
            assert!(texts.contains(&want), "Spanish Settings draws `{want}`: {texts:?}");
        }
    });
}

#[test]
fn manage_widgets_from_the_launcher_dots_leads_to_general_widget_management() {
    let mut app = compact_app();
    frame(&mut app);
    let hook = lw::hook(&app.ctx).unwrap();
    let dots = hook.dots.iter().find(|(w, _)| *w == Widget::Activity).unwrap().1;
    click_compact(&mut app, dots.center());
    let texts = compact_texts(&mut app, vec![]);
    let manage = text_rect(&texts, "Manage widgets…");
    click_compact(&mut app, manage.center());
    assert!(matches!(app.view(), View::Settings));
    assert_eq!(tab_of(&app), Some(0), "it opens General, where the widget rows live");
    render(&mut app, vec![]);
    render(&mut app, vec![]);
    let rows = drawn_rows(&app);
    for want in ["Compact mode", "Recent command", "Activity", "Music"] {
        assert!(rows.contains(&(0, want.to_string())), "General draws `{want}`: {rows:?}");
    }
    let texts: Vec<String> = render_texts(&mut app, vec![]).into_iter().map(|(t, _)| t).collect();
    assert!(texts.contains(&"Compact mode".to_string()), "{texts:?}");
    assert!(texts.contains(&"Show the search bar and selected widgets until you type.".to_string()), "{texts:?}");
}
