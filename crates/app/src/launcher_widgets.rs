//! Compact launcher home: branded search header geometry and the three functional widget tiles.
//!
//! The persisted selection and order and every piece of data come from
//! `ferrocast_core::widgets`; media playback goes through the existing notch player command
//! effect. Nothing here polls, spawns threads or runs a command on its own.

use crate::ui::Palette;
use egui::{Align2, Color32, Context, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use ferrocast_core::i18n::{tr, trf};
use ferrocast_core::nowplaying::{Media, PlayState};
use ferrocast_core::widgets::{Activity, Widget};
use std::sync::Arc;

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

#[derive(Clone, Debug)]
pub struct HomeState {
    pub widgets: Vec<Widget>,
    pub recent_id: Option<String>,
    pub recent_title: Option<String>,
    pub activity: Activity,
    pub media_enabled: bool,
    pub media: Option<Media>,
    pub dark: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HomeAction {
    RunRecent(String),
    PlayPause,
    OpenMediaSettings,
    OpenWidgetsSettings,
    MoveWidget(Widget, isize),
    RemoveWidget(Widget),
}

/// Height of the compact shell: the branded header, plus the tile row, gap and bottom inset when
/// at least one widget is selected.
pub fn shell_height(widget_count: usize) -> f32 {
    if widget_count == 0 {
        HEADER_H
    } else {
        HEADER_H + GAP + TILE_H + INSET
    }
}

/// Header and tile rectangles inside `shell`, in the selected order. Tiles are equal width with
/// `GAP` between them and `INSET` on both sides and below.
pub fn layout(shell: Rect, widgets: &[Widget]) -> HomeLayout {
    let count = widgets.len();
    let header = Rect::from_min_size(shell.min, Vec2::new(shell.width(), HEADER_H));
    if count == 0 {
        return HomeLayout { header, tiles: vec![] };
    }
    let row_w = (shell.width() - 2.0 * INSET).max(0.0);
    let w = (row_w - GAP * (count.saturating_sub(1)) as f32) / count as f32;
    let top = shell.min.y + HEADER_H + GAP;
    let tiles = widgets
        .iter()
        .enumerate()
        .map(|(i, widget)| {
            let rect = Rect::from_min_size(Pos2::new(shell.min.x + INSET + i as f32 * (w + GAP), top), Vec2::new(w, TILE_H));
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
    for (index, slot) in layout.tiles.iter().enumerate() {
        if let Some(next) = draw_tile(
            ui,
            pal,
            index,
            slot,
            state,
            &mut ring,
            &mut artwork,
            &mut play,
            &mut playing,
        ) {
            if action.is_none() {
                action = Some(next);
            }
        }
        tiles.push((slot.widget, slot.rect));
        dots.push((slot.widget, slot.dots));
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
        });
        hook.shell = shell;
        hook.header = layout.header;
        hook.tiles = tiles;
        hook.dots = dots;
        hook.ring = ring;
        hook.artwork = artwork;
        hook.play = play;
        hook.playing = playing;
        ui.ctx().data_mut(|d| d.insert_temp(Id::new("widget-home-hook"), hook));
    }
    #[cfg(not(test))]
    let _ = (layout.header, tiles, dots, ring, artwork, play, playing);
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
            // Ring on the left, two text lines beside it, management dots at the top right.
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
        Widget::Music => {
            let media = state.media.as_ref();
            let actionable_disabled = !state.media_enabled;
            let disabled_resp = actionable_disabled.then(|| {
                ui.interact(rect, Id::new(("widget-tile", index, slot.widget)), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(tr("Open Settings"))
            });
            if disabled_resp.as_ref().is_some_and(|r| r.clicked()) {
                action = Some(HomeAction::OpenMediaSettings);
            }
            let hot = disabled_resp.as_ref().is_some_and(|r| r.hovered() || r.is_pointer_button_down_on());
            draw_surface(ui, rect, pal, state.dark, hot);
            // Dots stay at the top right; the cover sits right of the text but left of the dots.
            let art_rect = Rect::from_min_size(
                Pos2::new(slot.dots.min.x - 8.0 - ART_SIZE, rect.center().y - ART_SIZE / 2.0),
                Vec2::splat(ART_SIZE),
            );
            let play_rect = Rect::from_min_size(Pos2::new(rect.min.x + 14.0, rect.center().y - PLAY_SIZE / 2.0), Vec2::splat(PLAY_SIZE));
            let (text_x, text_max) = if media.is_some() {
                (play_rect.max.x + 10.0, art_rect.min.x - 8.0)
            } else {
                (rect.min.x + 14.0, art_rect.min.x - 8.0)
            };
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
                    p.text(Pos2::new(text_x, rect.center().y - 10.0), Align2::LEFT_CENTER, shown_title, FontId::proportional(13.5), pal.text);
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
                        tr("Music"),
                        FontId::proportional(11.0),
                        pal.sub_strong,
                    );
                    let shown = elide_text(p, &tr("Nothing playing"), FontId::proportional(13.0), max_w);
                    p.text(Pos2::new(text_x, rect.center().y + 10.0), Align2::LEFT_CENTER, shown, FontId::proportional(13.0), pal.text);
                } else {
                    p.text(
                        Pos2::new(text_x, rect.center().y - 10.0),
                        Align2::LEFT_CENTER,
                        tr("Music"),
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
        // slightly lighter translucent card on the dark shell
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
}

#[cfg(test)]
pub fn hook(ctx: &Context) -> Option<HomeHook> {
    ctx.data(|d| d.get_temp(Id::new("widget-home-hook")))
}
