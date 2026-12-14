//! Installed font faces as reported by Core Text.

use objc2_core_foundation::{CFNumber, CFRetained, CFString, CFURL};
use objc2_core_text::{kCTFontDisplayNameAttribute, kCTFontNameAttribute, kCTFontURLAttribute, CTFont, CTFontCollection, CTFontDescriptor};
use std::{collections::HashSet, path::PathBuf};

#[derive(Clone)]
pub struct FontFace {
    pub id: String,
    pub label: String,
}

pub fn available_faces() -> Vec<FontFace> {
    // Core Text documents the array elements as CTFontDescriptor objects.
    let Some(descriptors) = (unsafe { CTFontCollection::from_available_fonts(None).matching_font_descriptors() }) else {
        return Vec::new();
    };
    let descriptors = unsafe { descriptors.cast_unchecked::<CTFontDescriptor>() };
    let mut seen = HashSet::new();
    let mut faces: Vec<_> = descriptors
        .iter()
        .filter_map(|desc| unsafe {
            let id = desc.attribute(kCTFontNameAttribute)?.downcast_ref::<CFString>()?.to_string();
            if id.starts_with('.') || !seen.insert(id.clone()) {
                return None;
            }
            let label = desc
                .attribute(kCTFontDisplayNameAttribute)
                .and_then(|label| label.downcast_ref::<CFString>().map(ToString::to_string))
                .unwrap_or_else(|| id.clone());
            Some(FontFace { id, label })
        })
        .collect();
    faces.sort_by_cached_key(|face| face.label.to_lowercase());
    faces
}

fn font(id: &str) -> Option<CFRetained<CTFont>> {
    // Reject Core Text's fallback face if the saved PostScript name is unavailable.
    let font = unsafe { CTFont::with_name(&CFString::from_str(id), 0.0, std::ptr::null()) };
    (unsafe { font.post_script_name() }.to_string() == id).then_some(font)
}

pub fn display_name(id: &str) -> Option<String> {
    Some(unsafe { font(id)?.display_name() }.to_string())
}

pub struct FontSource {
    pub path: PathBuf,
    pub variations: Vec<([u8; 4], f32)>,
}

pub fn source(id: &str) -> Option<FontSource> {
    let font = font(id)?;
    let url = unsafe { font.attribute(kCTFontURLAttribute) }?;
    let path = url.downcast_ref::<CFURL>()?.to_file_path()?;
    let mut variations = Vec::new();
    if let Some(coords) = unsafe { font.variation() } {
        // CTFontCopyVariation documents a dictionary of CFNumber axis tags and CFNumber values.
        let (tags, values) = unsafe { coords.cast_unchecked::<CFNumber, CFNumber>() }.to_vecs();
        variations.extend(tags.iter().zip(&values).filter_map(|(tag, value)| {
            let tag = u32::try_from(tag.as_i64()?).ok()?.to_be_bytes();
            Some((tag, value.as_f32()?))
        }));
    }
    Some(FontSource { path, variations })
}
