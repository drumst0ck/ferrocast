//! Font fallbacks and the typography used in launcher searches.

use egui::{Context, FontData, FontDefinitions, FontFamily, FontId, Id};
use ferrocast_core::models::Settings;
use ferrocast_macos::fonts as system;
use skrifa::{
    raw::{types::NameId, FileRef},
    MetadataProvider,
};
use std::sync::Arc;

const LAUNCHER: &str = "launcher";
pub(crate) const SYSTEM_FONT: &str = "System";
pub(crate) const TEXT_PERCENTAGES: [u16; 8] = [80, 90, 100, 110, 120, 130, 140, 150];

/// The early picker saved display names for these two faces.
pub(crate) fn face_id(preference: &str) -> &str {
    match preference {
        "Arial" => "ArialMT",
        "Courier New" => "CourierNewPSMT",
        _ => preference,
    }
}

pub(crate) fn display_name(ctx: &Context, preference: &str) -> Option<String> {
    let id = face_id(preference);
    let key = Id::new("launcher-font-label");
    if let Some((saved, label)) = ctx.data(|d| d.get_temp::<(String, Option<String>)>(key)) {
        if saved == id {
            return label;
        }
    }
    let label = (id != SYSTEM_FONT).then(|| system::display_name(id)).flatten();
    ctx.data_mut(|d| d.insert_temp(key, (id.to_owned(), label.clone())));
    label
}

fn read_face(id: &str) -> Option<FontData> {
    let source = system::source(id)?;
    let bytes = std::fs::read(source.path).ok()?;
    let mut font = FileRef::new(&bytes).ok()?.fonts().enumerate().find_map(|(index, face)| {
        let face = face.ok()?;
        let has_name = |key| face.localized_strings(key).any(|name| name.chars().eq(id.chars()));
        if has_name(NameId::POSTSCRIPT_NAME) {
            return Some((index as u32, Vec::new()));
        }
        let instance = face.named_instances().iter().find(|instance| instance.postscript_name_id().is_some_and(has_name))?;
        let axes = face.axes().iter().map(|axis| axis.tag());
        Some((index as u32, axes.zip(instance.user_coords()).collect()))
    });
    if font.is_none() && matches!(FileRef::new(&bytes), Ok(FileRef::Font(_))) {
        // Core Text may provide a synthesized PostScript name for a single-face variable file.
        font = Some((0, Vec::new()));
    }
    let (index, variations) = font?;
    let mut data = FontData::from_owned(bytes);
    data.index = index;
    for (tag, value) in variations {
        data.tweak.coords.push(tag, value);
    }
    if data.tweak.coords.as_ref().is_empty() {
        for (tag, value) in source.variations {
            data.tweak.coords.push(tag, value);
        }
    }
    Some(data)
}

/// Cache only the chosen face, including when the Unicode fallback is loaded later.
pub(crate) fn installed_font(ctx: &Context, preference: &str) -> Option<Arc<FontData>> {
    let id = face_id(preference);
    let cache = Id::new("launcher-font-data");
    if id == SYSTEM_FONT {
        ctx.data_mut(|d| d.remove::<(String, Arc<FontData>)>(cache));
        return None;
    }
    if let Some((saved, data)) = ctx.data(|d| d.get_temp::<(String, Arc<FontData>)>(cache)) {
        if saved == id {
            return Some(data);
        }
    }
    let data = Arc::new(read_face(id)?);
    ctx.data_mut(|d| d.insert_temp(cache, (id.to_owned(), data.clone())));
    Some(data)
}

pub(crate) fn text_percent(settings: &Settings) -> u16 {
    settings.launcher_text_percent.clamp(TEXT_PERCENTAGES[0], TEXT_PERCENTAGES[TEXT_PERCENTAGES.len() - 1])
}

pub(crate) fn search_font(settings: &Settings, size: f32) -> FontId {
    let size = size * f32::from(text_percent(settings)) / 100.0;
    if settings.launcher_font != SYSTEM_FONT {
        FontId::new(size, FontFamily::Name(LAUNCHER.into()))
    } else {
        FontId::proportional(size)
    }
}

/// Keep the system fonts as fallbacks for symbols and scripts the selected face lacks.
pub(crate) fn load(ctx: &Context, wide: bool, face: &str) {
    let mut fonts = FontDefinitions::default();
    for (family, name, path) in [
        (FontFamily::Proportional, "sf-pro", "/System/Library/Fonts/SFNS.ttf"),
        (FontFamily::Monospace, "sf-mono", "/System/Library/Fonts/SFNSMono.ttf"),
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(bytes)));
            fonts.families.entry(family).or_default().insert(0, name.into());
        }
    }
    let mut extra = vec![("apple-symbols", "/System/Library/Fonts/Apple Symbols.ttf")];
    if wide {
        extra.push(("arial-unicode", "/System/Library/Fonts/Supplemental/Arial Unicode.ttf"));
    }
    for (name, path) in extra {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(bytes)));
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                fonts.families.entry(family).or_default().push(name.into());
            }
        }
    }
    let mut launcher = fonts.families[&FontFamily::Proportional].clone();
    if let Some(data) = installed_font(ctx, face) {
        fonts.font_data.insert(LAUNCHER.into(), data);
        launcher.insert(0, LAUNCHER.into());
    }
    fonts.families.insert(FontFamily::Name(LAUNCHER.into()), launcher);
    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_fonts_resolve_regular_and_bold_faces_inside_a_collection() {
        let faces = system::available_faces();
        assert!(faces.iter().any(|face| face.id == "Menlo-Regular"));
        assert!(faces.iter().any(|face| face.id == "Menlo-Bold"));
        let regular = read_face("Menlo-Regular").expect("installed Menlo Regular");
        let bold = read_face("Menlo-Bold").expect("installed Menlo Bold");
        assert_eq!(regular.font, bold.font, "the same font collection");
        assert_ne!(regular.index, bold.index);
    }

    #[test]
    fn installed_fonts_keep_legacy_choices_and_reject_core_text_substitutions() {
        let ctx = Context::default();
        for preference in ["Arial", "Georgia", "Verdana", "Courier New"] {
            assert!(installed_font(&ctx, preference).is_some(), "{preference}");
        }
        assert!(installed_font(&ctx, "Ferrocast-Test-Nonexistent-Font").is_none());
    }
}
