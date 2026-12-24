//! The iOS checker and catalog compiler select the same app-local PNGs.
use crate::fs_confined::{join_confined, read_no_follow};
use resvg::tiny_skia::Pixmap;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

pub fn has_alternates(manifest: &Value) -> bool {
    manifest["alternate_icons"]
        .as_array()
        .is_some_and(|sets| !sets.is_empty())
}

pub fn catalog<'a>(app: &Path, manifest: &'a Value) -> Result<Vec<(&'a str, Vec<u8>)>, String> {
    let alternate = has_alternates(manifest);
    let sets = manifest["alternate_icons"].as_array().into_iter().flatten();
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for (name, set) in std::iter::once(("AppIcon", manifest))
        .chain(sets.map(|set| (set["name"].as_str().unwrap_or_default(), set)))
    {
        if !seen.insert(name.to_ascii_lowercase()) {
            return Err(format!("Choose a unique alternate_icons name instead of {name:?}. AppIcon is reserved and case is ignored."));
        }
        let png = set["icons"]
            .as_array()
            .into_iter()
            .flatten()
            .find_map(|icon| {
                let src = icon["src"].as_str()?;
                let full = icon["sizes"] == "1024x1024" || alternate && icon.get("sizes").is_none();
                (full
                    && src.to_ascii_lowercase().ends_with(".png")
                    && (!alternate
                        || (icon.get("type").is_none() || icon["type"] == "image/png")
                            && icon["purpose"] != "monochrome"))
                    .then_some(src)
            });
        let fix = || {
            format!(
                "For alternate_icons, supply an opaque 1024x1024 PNG in the icons list for {name}."
            )
        };
        let Some(src) = png else {
            if alternate {
                return Err(fix());
            }
            break;
        };
        let bytes = join_confined(app, src)
            .and_then(|path| read_no_follow(&path))
            .map_err(|e| format!("Cannot read {name} icon {src:?}. {e}"))?;
        // Bound the decoded surface using the PNG header before allocating it.
        let size = [1024u32.to_be_bytes(); 2];
        if alternate
            && (bytes.get(16..24) != Some(size.as_flattened())
                || !Pixmap::decode_png(&bytes)
                    .is_ok_and(|p| p.pixels().iter().all(|pixel| pixel.alpha() == 255)))
        {
            return Err(fix());
        }
        result.push((name, bytes));
    }
    Ok(result)
}
