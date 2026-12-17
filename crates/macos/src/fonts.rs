//! Installed font faces as reported by Core Text.

use objc2_core_foundation::{CFNumber, CFRetained, CFString, CFType, ConcreteType, CFURL};
use objc2_core_text::{kCTFontDisplayNameAttribute, kCTFontNameAttribute, kCTFontURLAttribute, CTFont, CTFontCollection, CTFontDescriptor};
use std::{collections::HashSet, ffi::c_void, path::PathBuf};

#[derive(Clone)]
pub struct FontFace {
    pub id: String,
    pub label: String,
}

/// Type-check a raw Core Foundation collection element before treating it as `T`.
///
/// Core Text collection arrays and variation dictionaries store untyped CF objects; every element
/// is first viewed as the CF object root type and then downcast with `CFGetTypeID` by
/// `CFType::downcast_ref`, so a wrong element type is skipped instead of reinterpreted.
unsafe fn cf_type_ref<'a, T: ConcreteType>(ptr: *const c_void) -> Option<&'a T> {
    if ptr.is_null() {
        return None;
    }
    let root: &'a CFType = unsafe { &*ptr.cast::<CFType>() };
    root.downcast_ref::<T>()
}

/// Enumerate every face Core Text reports, with the reason when it cannot.
pub fn try_available_faces() -> Result<Vec<FontFace>, String> {
    let collection = unsafe { CTFontCollection::from_available_fonts(None) };
    let Some(descriptors) = (unsafe { collection.matching_font_descriptors() }) else {
        return Err("core text returned no matching font descriptors".into());
    };
    let mut seen = HashSet::new();
    let mut skipped = 0usize;
    let mut faces = Vec::with_capacity(descriptors.len());
    for index in 0..descriptors.len() {
        let Ok(index) = isize::try_from(index) else { continue };
        let ptr = unsafe { descriptors.as_opaque().value_at_index(index) };
        let Some(desc) = (unsafe { cf_type_ref::<CTFontDescriptor>(ptr) }) else {
            skipped += 1;
            continue;
        };
        let Some(id) =
            (unsafe { desc.attribute(kCTFontNameAttribute) }).and_then(|attr| attr.downcast::<CFString>().ok()).map(|id| id.to_string())
        else {
            continue;
        };
        if id.starts_with('.') || !seen.insert(id.clone()) {
            continue;
        }
        let label = (unsafe { desc.attribute(kCTFontDisplayNameAttribute) })
            .and_then(|attr| attr.downcast::<CFString>().ok())
            .map(|label| label.to_string())
            .unwrap_or_else(|| id.clone());
        faces.push(FontFace { id, label });
    }
    if skipped > 0 {
        eprintln!("Core Text returned {skipped} font collection element(s) that were not CTFontDescriptor objects");
    }
    faces.sort_by_cached_key(|face| face.label.to_lowercase());
    Ok(faces)
}

/// Available font faces; a failed enumeration is logged and reported as an empty list.
pub fn available_faces() -> Vec<FontFace> {
    try_available_faces().unwrap_or_else(|e| {
        eprintln!("could not list installed fonts: {e}");
        Vec::new()
    })
}

fn font(id: &str) -> Result<CFRetained<CTFont>, String> {
    // Reject Core Text's fallback face if the saved PostScript name is unavailable.
    let font = unsafe { CTFont::with_name(&CFString::from_str(id), 0.0, std::ptr::null()) };
    let name = unsafe { font.post_script_name() }.to_string();
    if name == id {
        Ok(font)
    } else {
        Err(format!("font {id:?} is not installed (Core Text substituted {name:?})"))
    }
}

pub fn display_name(id: &str) -> Option<String> {
    Some(unsafe { font(id).ok()?.display_name() }.to_string())
}

pub struct FontSource {
    pub path: PathBuf,
    pub variations: Vec<([u8; 4], f32)>,
}

/// Resolve the file and variation coordinates of a face, with the reason when it cannot.
pub fn try_source(id: &str) -> Result<FontSource, String> {
    let font = font(id)?;
    let url = (unsafe { font.attribute(kCTFontURLAttribute) }).ok_or_else(|| format!("font {id:?} has no file URL"))?;
    let url = url.downcast_ref::<CFURL>().ok_or_else(|| format!("font {id:?} URL is not a CFURL"))?;
    let path = url.to_file_path().ok_or_else(|| format!("font {id:?} URL is not a local file"))?;
    let mut variations = Vec::new();
    if let Some(coords) = unsafe { font.variation() } {
        // CTFontCopyVariation documents a dictionary of CFNumber axis tags and CFNumber values.
        let len = coords.len();
        let mut keys = vec![std::ptr::null::<c_void>(); len];
        let mut values = vec![std::ptr::null::<c_void>(); len];
        unsafe { coords.as_opaque().keys_and_values(keys.as_mut_ptr(), values.as_mut_ptr()) };
        let mut wrong_types = 0usize;
        for (key_ptr, value_ptr) in keys.iter().zip(values.iter()) {
            let (Some(tag), Some(value)) =
                ((unsafe { cf_type_ref::<CFNumber>(*key_ptr) }), (unsafe { cf_type_ref::<CFNumber>(*value_ptr) }))
            else {
                wrong_types += 1;
                continue;
            };
            let Some(tag) = tag.as_i64().and_then(|tag| u32::try_from(tag).ok()).map(u32::to_be_bytes) else {
                continue;
            };
            let Some(value) = value.as_f32() else { continue };
            variations.push((tag, value));
        }
        if wrong_types > 0 {
            eprintln!("font {id:?} variation dictionary had {wrong_types} non-CFNumber entry(ies)");
        }
    }
    Ok(FontSource { path, variations })
}

/// Resolve the file and variations of a face; a failure is logged and returns `None`.
pub fn source(id: &str) -> Option<FontSource> {
    match try_source(id) {
        Ok(source) => Some(source),
        Err(e) => {
            eprintln!("font source {id:?}: {e}");
            None
        }
    }
}
