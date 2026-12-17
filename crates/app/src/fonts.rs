//! Font fallbacks and the typography used in launcher searches.

use egui::{Context, FontData, FontDefinitions, FontFamily, FontId, Id};
use ferrocast_core::models::Settings;
use ferrocast_macos::fonts::{self as system, FontFace};
use skrifa::{
    raw::{types::NameId, FileRef},
    MetadataProvider,
};
use std::sync::Arc;

const LAUNCHER: &str = "launcher";
pub(crate) const SYSTEM_FONT: &str = "System";
pub(crate) const TEXT_PERCENTAGES: [u16; 8] = [80, 90, 100, 110, 120, 130, 140, 150];

const FACES_KEY: &str = "launcher-font-faces";
const LOAD_REQUEST_KEY: &str = "launcher-font-load-request";
const LOAD_APPLIED_KEY: &str = "launcher-font-load-applied";
const LOAD_RESULT_KEY: &str = "launcher-font-load-result";
const LOAD_ERROR_KEY: &str = "launcher-font-load-error";

/// Delivered font definitions, waiting to be installed on the UI thread.
#[derive(Clone)]
struct LoadedFonts {
    request: u64,
    id: String,
    definitions: FontDefinitions,
    error: Option<String>,
}

/// Background enumeration state of the installed font faces.
#[derive(Clone)]
pub(crate) enum FacesState {
    Loading,
    Ready(Arc<Vec<FontFace>>),
    Failed,
}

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

/// Installed faces, enumerated on a worker thread and delivered into context state.
pub(crate) fn faces(ctx: &Context) -> FacesState {
    if let Some(state) = ctx.data(|d| d.get_temp::<FacesState>(Id::new(FACES_KEY))) {
        return state;
    }
    ctx.data_mut(|d| d.insert_temp(Id::new(FACES_KEY), FacesState::Loading));
    let worker = ctx.clone();
    std::thread::spawn(move || {
        let state = match system::try_available_faces() {
            Ok(faces) => FacesState::Ready(Arc::new(faces)),
            Err(e) => {
                eprintln!("launcher fonts: could not list installed fonts: {e}");
                FacesState::Failed
            }
        };
        worker.data_mut(|d| d.insert_temp(Id::new(FACES_KEY), state));
        worker.request_repaint();
    });
    FacesState::Loading
}

/// The last failure loading this saved face, if any.
pub(crate) fn load_error(ctx: &Context, preference: &str) -> Option<String> {
    let id = face_id(preference);
    ctx.data_mut(|d| {
        d.get_persisted::<(String, String)>(Id::new(LOAD_ERROR_KEY)).filter(|(failed, _)| failed == id).map(|(_, message)| message)
    })
}

fn read_face(id: &str) -> Result<FontData, String> {
    let source = system::try_source(id)?;
    let bytes = std::fs::read(&source.path).map_err(|e| format!("could not read {}: {e}", source.path.display()))?;
    let file = FileRef::new(&bytes).map_err(|e| format!("could not parse {}: {e}", source.path.display()))?;
    let mut font = file.fonts().enumerate().find_map(|(index, face)| {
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
    let (index, variations) = font.ok_or_else(|| format!("face {id:?} was not found in {}", source.path.display()))?;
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
    Ok(data)
}

fn read_system_font(path: &str, fonts: &mut FontDefinitions, family: Option<FontFamily>, extra: bool) {
    match std::fs::read(path) {
        Ok(bytes) => {
            let name = if path.contains("SFNSMono") {
                "sf-mono"
            } else if path.contains("SFNS") {
                "sf-pro"
            } else if path.contains("Arial") {
                "arial-unicode"
            } else {
                "apple-symbols"
            };
            fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(bytes)));
            if let Some(family) = family {
                fonts.families.entry(family).or_default().insert(0, name.into());
            }
            if extra {
                for family in [FontFamily::Proportional, FontFamily::Monospace] {
                    fonts.families.entry(family).or_default().push(name.into());
                }
            }
        }
        Err(e) => eprintln!("launcher fonts: could not read {path}: {e}"),
    }
}

/// Build the complete font definitions on a worker thread: system fallbacks plus the chosen face.
fn build_definitions(wide: bool, id: &str) -> (FontDefinitions, Option<String>) {
    let mut fonts = FontDefinitions::default();
    read_system_font("/System/Library/Fonts/SFNS.ttf", &mut fonts, Some(FontFamily::Proportional), false);
    read_system_font("/System/Library/Fonts/SFNSMono.ttf", &mut fonts, Some(FontFamily::Monospace), false);
    read_system_font("/System/Library/Fonts/Apple Symbols.ttf", &mut fonts, None, true);
    if wide {
        read_system_font("/System/Library/Fonts/Supplemental/Arial Unicode.ttf", &mut fonts, None, true);
    }
    let mut launcher = fonts.families[&FontFamily::Proportional].clone();
    let mut error = None;
    if id != SYSTEM_FONT {
        match read_face(id) {
            Ok(data) => {
                fonts.font_data.insert(LAUNCHER.into(), Arc::new(data));
                launcher.insert(0, LAUNCHER.into());
            }
            Err(e) => error = Some(e),
        }
    }
    fonts.families.insert(FontFamily::Name(LAUNCHER.into()), launcher);
    (fonts, error)
}

/// Request the font definitions for `face`; Core Text lookups and file reads happen off the UI
/// thread and the result is installed by [`apply_pending`] on the next frame.
pub(crate) fn load(ctx: &Context, wide: bool, face: &str) {
    ensure_initialized(ctx);
    let id = face_id(face).to_string();
    let request = ctx.data_mut(|d| {
        let next = d.get_persisted::<u64>(Id::new(LOAD_REQUEST_KEY)).unwrap_or(0) + 1;
        d.insert_persisted(Id::new(LOAD_REQUEST_KEY), next);
        d.remove_temp::<Vec<LoadedFonts>>(Id::new(LOAD_RESULT_KEY));
        next
    });
    let worker = ctx.clone();
    std::thread::spawn(move || {
        let (definitions, error) = build_definitions(wide, &id);
        if let Some(e) = &error {
            eprintln!("launcher font {id:?}: {e}");
        }
        worker.data_mut(|d| {
            let pending = d.get_temp_mut_or_default::<Vec<LoadedFonts>>(Id::new(LOAD_RESULT_KEY));
            pending.push(LoadedFonts { request, id, definitions, error });
        });
        worker.request_repaint();
    });
}

/// Bind the launcher font family to the built-in egui fonts before any worker result arrives, so a
/// saved custom face can draw its first frames without a missing-family panic.
pub(crate) fn ensure_initialized(ctx: &Context) {
    let key = Id::new("launcher-font-initialized");
    if ctx.data(|d| d.get_temp::<bool>(key)).unwrap_or(false) {
        return;
    }
    let mut fonts = FontDefinitions::default();
    let proportional = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    fonts.families.insert(FontFamily::Name(LAUNCHER.into()), proportional);
    ctx.set_fonts(fonts);
    ctx.data_mut(|d| d.insert_temp(key, true));
}

/// Install the newest completed font request on the UI thread (and record any failure for picker).
pub(crate) fn apply_pending(ctx: &Context) {
    let results = ctx.data_mut(|d| d.remove_temp::<Vec<LoadedFonts>>(Id::new(LOAD_RESULT_KEY)));
    let Some(results) = results else { return };
    let latest = ctx.data_mut(|d| d.get_persisted::<u64>(Id::new(LOAD_REQUEST_KEY))).unwrap_or(0);
    let Some(pending) = results.into_iter().filter(|r| r.request == latest).max_by_key(|r| r.request) else { return };
    let applied = ctx.data_mut(|d| d.get_persisted::<u64>(Id::new(LOAD_APPLIED_KEY))).unwrap_or(0);
    if pending.request <= applied {
        return;
    }
    ctx.data_mut(|d| {
        d.insert_persisted(Id::new(LOAD_APPLIED_KEY), pending.request);
        if let Some(error) = pending.error {
            d.insert_persisted(Id::new(LOAD_ERROR_KEY), (pending.id, error));
        } else {
            d.remove::<(String, String)>(Id::new(LOAD_ERROR_KEY));
        }
    });
    ctx.set_fonts(pending.definitions);
}

#[cfg(test)]
pub(crate) fn settled(ctx: &Context) -> bool {
    let Some(latest) = ctx.data_mut(|d| d.get_persisted::<u64>(Id::new(LOAD_REQUEST_KEY))) else {
        return true;
    };
    let applied = ctx.data_mut(|d| d.get_persisted::<u64>(Id::new(LOAD_APPLIED_KEY))).unwrap_or(0);
    let pending = ctx.data(|d| d.get_temp::<Vec<LoadedFonts>>(Id::new(LOAD_RESULT_KEY)).is_some());
    applied >= latest && !pending
}

#[cfg(test)]
pub(crate) fn load_blocking(ctx: &Context, wide: bool, face: &str) {
    let id = face_id(face);
    let (definitions, error) = build_definitions(wide, id);
    if let Some(e) = error {
        eprintln!("launcher font {id:?}: {e}");
    }
    ctx.set_fonts(definitions);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_fonts_resolve_regular_and_bold_faces_inside_a_collection() {
        let faces = system::try_available_faces().expect("Core Text lists faces");
        if !faces.iter().any(|face| face.id == "Menlo-Regular") || !faces.iter().any(|face| face.id == "Menlo-Bold") {
            eprintln!("Menlo Regular/Bold not installed: skipped");
            return;
        }
        let regular = read_face("Menlo-Regular").expect("installed Menlo Regular");
        let bold = read_face("Menlo-Bold").expect("installed Menlo Bold");
        assert_eq!(regular.font, bold.font, "the same font collection");
        assert_ne!(regular.index, bold.index);
    }

    #[test]
    fn legacy_face_aliases_and_unavailable_faces_are_handled() {
        assert_eq!(face_id("Arial"), "ArialMT");
        assert_eq!(face_id("Courier New"), "CourierNewPSMT");
        let faces = system::try_available_faces().expect("Core Text lists faces");
        if let Some(face) = faces.first() {
            assert!(read_face(&face.id).is_ok(), "an installed face loads: {}", face.id);
        }
        let err = read_face("Ferrocast-Test-Nonexistent-Font").expect_err("unknown face is rejected");
        assert!(!err.is_empty(), "the failure has a reason: {err}");
    }

    #[test]
    fn font_loading_is_delivered_off_thread_and_failures_are_surfaced() {
        let ctx = Context::default();
        load(&ctx, false, "Ferrocast-Test-Nonexistent-Font");
        for _ in 0..400 {
            apply_pending(&ctx);
            if settled(&ctx) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(settled(&ctx), "the worker delivered the fallback definitions");
        assert!(load_error(&ctx, "Ferrocast-Test-Nonexistent-Font").is_some(), "the failure is recorded for the picker");
        assert!(load_error(&ctx, SYSTEM_FONT).is_none());
        load(&ctx, false, SYSTEM_FONT);
        for _ in 0..400 {
            apply_pending(&ctx);
            if settled(&ctx) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(settled(&ctx));
        assert!(load_error(&ctx, "Ferrocast-Test-Nonexistent-Font").is_none(), "a successful load clears the stale failure");
    }

    #[test]
    fn font_load_request_survives_egui_frame_garbage_collection() {
        let ctx = Context::default();
        let missing = "Ferrocast-Test-Nonexistent-Font";
        load(&ctx, false, missing);
        for _ in 0..200 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |_ui| {});
            out.textures_delta.clear();
            apply_pending(&ctx);
            if load_error(&ctx, missing).is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(load_error(&ctx, missing).is_some(), "worker failure is delivered despite egui frame GC");
    }

    #[test]
    fn text_size_bounds_and_font_family_follow_launcher_rules() {
        let default = Settings::default();
        assert_eq!(default.launcher_font, SYSTEM_FONT);
        assert_eq!(default.launcher_text_percent, 100);
        assert_eq!(text_percent(&Settings { launcher_text_percent: 0, ..default.clone() }), 80);
        assert_eq!(text_percent(&Settings { launcher_text_percent: 79, ..default.clone() }), 80);
        assert_eq!(text_percent(&Settings { launcher_text_percent: 151, ..default.clone() }), 150);
        for pct in [80u16, 100, 150] {
            let s = Settings { launcher_text_percent: pct, ..default.clone() };
            let id = search_font(&s, 18.0);
            assert!((id.size - 18.0 * f32::from(pct) / 100.0).abs() < 0.001);
            assert_eq!(id.family, FontFamily::Proportional);
        }
        let custom = Settings { launcher_font: "Menlo-Bold".into(), launcher_text_percent: 125, ..default };
        let id = search_font(&custom, 14.0);
        assert_eq!(id.family, FontFamily::Name(LAUNCHER.into()));
        assert!((id.size - 17.5).abs() < 0.001);
    }
}
