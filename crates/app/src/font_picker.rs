//! Installed font picker in General settings.

use super::{combo_field, field, fonts, tr, Palette};
use egui::{Button, ComboBox, Id, PopupCloseBehavior, RichText, ScrollArea, Ui, Vec2};
use ferrocast_macos::fonts::{available_faces, FontFace};

#[derive(Clone, Default)]
struct Picker {
    faces: Vec<FontFace>,
    query: String,
    failed: bool,
}

pub(super) fn draw(ui: &mut Ui, pal: &Palette, preference: &mut String) {
    let shown = fonts::display_name(ui.ctx(), preference).unwrap_or_else(|| tr("System").into_owned());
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
        let mut picker = saved.unwrap_or_else(|| Picker { faces: available_faces(), ..Default::default() });
        ui.set_width(260.0);
        let search = field(ui, pal, &mut picker.query, 260.0, "Search fonts…", false);
        if just_opened {
            search.request_focus();
        }
        if search.changed() {
            picker.failed = false;
        }
        if ui.selectable_label(preference == fonts::SYSTEM_FONT, tr("System")).clicked() {
            *preference = fonts::SYSTEM_FONT.into();
            ui.close();
        }
        let query = picker.query.trim().to_lowercase();
        let matching: Vec<_> = picker
            .faces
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
                    picker.failed = fonts::installed_font(ui.ctx(), &face.id).is_none();
                    if !picker.failed {
                        preference.clone_from(&face.id);
                        ui.close();
                    }
                }
            }
        });
        if picker.failed {
            ui.label(tr("This font could not be loaded."));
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
    use egui::{Context, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape};

    fn frame(ctx: &Context, width: f32, preference: &mut String, events: Vec<Event>) -> egui::FullOutput {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 475.0))), events, ..Default::default() };
        ctx.data_mut(|d| d.remove::<Vec<(String, Rect)>>(Id::new("field-count")));
        let mut output = ctx.run_ui(input, |ui| {
            let pal = crate::ui::palette(true);
            super::super::row(ui, &pal, "Launcher font", "Font for search fields and result text.", |ui| draw(ui, &pal, preference));
        });
        output.textures_delta.clear();
        output
    }

    fn combo_rect(ctx: &Context) -> Rect {
        ctx.data(|d| d.get_temp::<Vec<(String, Rect)>>(Id::new("field-count")))
            .unwrap()
            .into_iter()
            .find(|(kind, _)| kind == "combo")
            .unwrap()
            .1
    }

    fn pointer(ctx: &Context, width: f32, preference: &mut String, pos: Pos2, pressed: bool) {
        let click = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        frame(ctx, width, preference, vec![Event::PointerMoved(pos), click]);
    }

    #[test]
    fn installed_fonts_can_be_filtered_and_selected_at_regular_and_narrow_widths() {
        for width in [750.0, 600.0] {
            let ctx = Context::default();
            let mut preference = fonts::SYSTEM_FONT.to_string();
            frame(&ctx, width, &mut preference, vec![]);
            frame(&ctx, width, &mut preference, vec![]);
            let closed = combo_rect(&ctx);
            pointer(&ctx, width, &mut preference, closed.center(), true);
            pointer(&ctx, width, &mut preference, closed.center(), false);
            frame(&ctx, width, &mut preference, vec![Event::Text("menlo bold".into())]);
            let output = frame(&ctx, width, &mut preference, vec![]);
            let open = combo_rect(&ctx);
            assert!((open.left() - closed.left()).abs() <= 1.0 && (open.bottom() - closed.bottom()).abs() <= 1.0);

            let result = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(text) if text.galley.text() == "Menlo Bold" => Some(text.galley.rect.translate(text.pos.to_vec2())),
                    _ => None,
                })
                .expect("matching face is visible");
            assert!(result.left() >= 0.0 && result.right() <= width);
            pointer(&ctx, width, &mut preference, result.center(), true);
            pointer(&ctx, width, &mut preference, result.center(), false);
            assert_eq!(preference, "Menlo-Bold");
        }
    }
}
