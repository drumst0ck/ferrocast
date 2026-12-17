//! Installed font picker in General settings.

use super::{combo_field, field, fonts, tr, trf, Palette};
use egui::{Button, ComboBox, Id, PopupCloseBehavior, RichText, ScrollArea, Ui, Vec2};

#[derive(Clone, Default)]
struct Picker {
    query: String,
}

pub(super) fn draw(ui: &mut Ui, pal: &Palette, preference: &mut String) {
    let ctx = ui.ctx().clone();
    let id = fonts::face_id(preference);
    let display = fonts::display_name(&ctx, preference);
    let failed = fonts::load_error(&ctx, preference).is_some();
    let unavailable = id != fonts::SYSTEM_FONT && (display.is_none() || failed);
    let shown = if id == fonts::SYSTEM_FONT {
        tr("System").into_owned()
    } else if unavailable {
        trf("Unavailable: {font}", &[("font", id)])
    } else {
        display.unwrap_or_else(|| tr("System").into_owned())
    };
    let picker_id = Id::new("launcher-font-picker");
    let combo = ComboBox::from_id_salt(picker_id)
        .selected_text(RichText::new(shown).size(12.5))
        .truncate()
        .width(150.0)
        .height(306.0)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    let menu = combo_field(ui, pal, combo, |ui| {
        let saved = ui.data_mut(|d| d.remove_temp::<Picker>(picker_id));
        let just_opened = saved.is_none();
        let mut picker = saved.unwrap_or_default();
        ui.set_width(260.0);
        let search = field(ui, pal, &mut picker.query, 260.0, "Search fonts…", false);
        if just_opened {
            search.request_focus();
        }
        if ui.selectable_label(*preference == fonts::SYSTEM_FONT, tr("System")).clicked() {
            *preference = fonts::SYSTEM_FONT.into();
            ui.close();
        }
        if unavailable {
            let label = trf("Unavailable: {font}", &[("font", fonts::face_id(preference))]);
            ui.add_enabled(false, Button::selectable(true, label).truncate().min_size(Vec2::new(ui.available_width(), 28.0)));
            ui.label(tr("This font could not be loaded."));
        }
        match fonts::faces(&ctx) {
            fonts::FacesState::Loading => {
                ui.label(tr("Loading fonts…"));
            }
            fonts::FacesState::Failed => {
                ui.label(tr("Could not load the font list."));
            }
            fonts::FacesState::Ready(faces) => {
                let query = picker.query.trim().to_lowercase();
                let matching: Vec<_> = faces
                    .iter()
                    .filter(|face| face.label.to_lowercase().contains(&query) || face.id.to_lowercase().contains(&query))
                    .collect();
                if matching.is_empty() {
                    ui.label(tr("No matching fonts"));
                }
                let mut results = ScrollArea::vertical().id_salt("launcher-font-results").max_height(200.0);
                if search.changed() {
                    results = results.vertical_scroll_offset(0.0);
                }
                results.show_rows(ui, 28.0, matching.len(), |ui, range| {
                    for face in &matching[range] {
                        let button = Button::selectable(fonts::face_id(preference) == face.id, &face.label)
                            .truncate()
                            .min_size(Vec2::new(ui.available_width(), 28.0));
                        if ui.add(button).on_hover_text(&face.label).clicked() {
                            *preference = face.id.clone();
                            ui.close();
                        }
                    }
                });
            }
        }
        ui.data_mut(|d| d.insert_temp(picker_id, picker));
    });
    if menu.inner.is_none() {
        ui.data_mut(|d| d.remove::<Picker>(picker_id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, FullOutput, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape};
    use ferrocast_macos::fonts::{available_faces, FontFace};

    fn frame(ctx: &Context, width: f32, preference: &mut String, events: Vec<Event>) -> FullOutput {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 475.0))), events, ..Default::default() };
        ctx.data_mut(|d| d.remove::<Vec<(String, Rect)>>(Id::new("field-count")));
        let mut output = ctx.run_ui(input, |ui| {
            let pal = crate::ui::palette(true);
            super::super::row(ui, &pal, "Launcher font", "Font for search fields and result text.", |ui| draw(ui, &pal, preference));
        });
        output.textures_delta.clear();
        output
    }

    fn texts(output: &FullOutput) -> Vec<(String, Rect)> {
        fn walk(shape: &Shape, out: &mut Vec<(String, Rect)>) {
            match shape {
                Shape::Text(t) => out.push((t.galley.text().to_string(), t.galley.rect.translate(t.pos.to_vec2()))),
                Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut out = vec![];
        for s in &output.shapes {
            walk(&s.shape, &mut out);
        }
        out
    }

    fn combo_rect(ctx: &Context) -> Rect {
        ctx.data(|d| d.get_temp::<Vec<(String, Rect)>>(Id::new("field-count")))
            .unwrap()
            .into_iter()
            .find(|(kind, _)| kind == "combo")
            .unwrap()
            .1
    }

    fn pointer(ctx: &Context, width: f32, preference: &mut String, pos: Pos2, pressed: bool) -> FullOutput {
        let click = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        frame(ctx, width, preference, vec![Event::PointerMoved(pos), click])
    }

    fn click(ctx: &Context, width: f32, preference: &mut String, pos: Pos2) {
        pointer(ctx, width, preference, pos, true);
        pointer(ctx, width, preference, pos, false);
    }

    fn open_picker(ctx: &Context, width: f32, preference: &mut String) -> Vec<FullOutput> {
        frame(ctx, width, preference, vec![]);
        frame(ctx, width, preference, vec![]);
        let closed = combo_rect(ctx);
        let mut outputs = vec![];
        outputs.push(pointer(ctx, width, preference, closed.center(), true));
        outputs.push(pointer(ctx, width, preference, closed.center(), false));
        for _ in 0..100 {
            let output = frame(ctx, width, preference, vec![]);
            let has_search = texts(&output).iter().any(|(t, _)| t == "Search fonts…");
            outputs.push(output);
            if has_search {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(outputs.last().is_some_and(|o| texts(o).iter().any(|(t, _)| t == "Search fonts…")), "the font picker opens");
        outputs
    }

    fn wait_for_text(ctx: &Context, width: f32, preference: &mut String, needle: &str) -> (FullOutput, Pos2) {
        for _ in 0..300 {
            let output = frame(ctx, width, preference, vec![]);
            if let Some((_, rect)) = texts(&output).into_iter().find(|(t, _)| t == needle) {
                return (output, rect.center());
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("font picker never showed {needle:?}");
    }

    fn test_face() -> Option<FontFace> {
        let faces = available_faces();
        faces
            .iter()
            .find(|f| f.label == "Menlo Bold")
            .or_else(|| faces.iter().find(|f| f.id == "Menlo-Bold"))
            .or_else(|| faces.first())
            .cloned()
    }

    #[test]
    fn installed_fonts_are_loaded_in_the_background_then_filtered_and_selected() {
        let Some(face) = test_face() else {
            eprintln!("no installed fonts reported: skipped");
            return;
        };
        for width in [750.0, 600.0] {
            let ctx = Context::default();
            let mut preference = fonts::SYSTEM_FONT.to_string();
            let outputs = open_picker(&ctx, width, &mut preference);
            let opened = outputs.iter().find(|o| texts(o).iter().any(|(t, _)| t == "Search fonts…")).expect("opened frame");
            assert!(
                texts(opened).iter().any(|(t, _)| t == "Loading fonts…"),
                "the font list is loaded off the UI thread and shows a loading state: {:?}",
                texts(opened)
            );
            frame(&ctx, width, &mut preference, vec![Event::Text(face.label.to_lowercase())]);
            let (output, center) = wait_for_text(&ctx, width, &mut preference, &face.label);
            assert!(texts(&output).iter().any(|(t, _)| t.contains(&face.label)), "matching face is visible");
            let text = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(text) if text.galley.text() == face.label => Some(text.galley.rect.translate(text.pos.to_vec2())),
                    _ => None,
                })
                .expect("face text shape");
            assert!(text.left() >= 0.0 && text.right() <= width);
            click(&ctx, width, &mut preference, center);
            assert_eq!(preference, face.id);
        }
    }

    #[test]
    fn saved_unavailable_face_is_shown_explicitly_marked_and_system_clears_it() {
        let ctx = Context::default();
        let width = 750.0;
        let missing = "Ferrocast-Test-Nonexistent-Font";
        let mut preference = missing.to_string();
        let first = frame(&ctx, width, &mut preference, vec![]);
        let closed_texts = texts(&first);
        assert!(
            closed_texts.iter().any(|(t, _)| t.contains("Unavailable") && t.contains(missing)),
            "the closed picker names the unavailable stored face: {:?}",
            closed_texts
        );
        assert!(!closed_texts.iter().any(|(t, _)| t == "System"), "it never claims System while the stored face is unmarked");
        open_picker(&ctx, width, &mut preference);
        let (opened, _) = wait_for_text(&ctx, width, &mut preference, "System");
        let labels: Vec<String> = texts(&opened).into_iter().map(|(t, _)| t).collect();
        let unavailable_rows = labels.iter().filter(|t| t.contains("Unavailable") && t.contains(missing)).count();
        assert!(unavailable_rows >= 2, "combo and marked stored row both show unavailable: {labels:?}");
        assert!(labels.iter().any(|t| t == "This font could not be loaded."), "failure is surfaced: {labels:?}");
        let (_, system_center) = wait_for_text(&ctx, width, &mut preference, "System");
        click(&ctx, width, &mut preference, system_center);
        assert_eq!(preference, fonts::SYSTEM_FONT, "choosing System clears the unavailable stored id");
    }
}
