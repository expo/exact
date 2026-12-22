//! The build ships media from `assets/` and `deck/`. A `host.*.resources`
//! tree ships separately for native code and `fs.read bundle:/`.
//! Check literal paths at their source and leave computed paths to the host.

use crate::LowerError;
use contract_syntax::{Expr, File, Node, Span, TemplatePart};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The folders the build bundles into the app.
const BUNDLED: &[&str] = &["assets", "deck"];

/// Literal bundled paths, and SVG image files checked by the native parser
/// (LLP 1011.001 D5), once per place written.
pub(crate) fn check(
    view: &[Node],
    root: &Path,
    native: bool,
    mut reads: Option<&mut crate::LowerReads>,
) -> (Vec<LowerError>, Vec<LowerError>) {
    let (mut out, mut warnings) = (Vec::new(), Vec::new());
    let mut images = HashMap::new();
    let mut seen = HashSet::new();
    sources(view, |what, expr| {
        let Some(source) = literal(expr) else { return };
        let span = expr.span();
        // Inlined components can repeat a literal at the same source location.
        if !seen.insert((what, source.clone(), span)) {
            return;
        }
        out.extend(refusal(what, &source, span));
        if what != "image source" {
            return;
        }
        let Some(path) = svg_path(&source) else {
            return;
        };
        let result = images
            .entry(path.to_owned())
            .or_insert_with(|| image_svg(root, path, reads.as_deref_mut()));
        let diagnostic = |reason: &str, fix: &str| LowerError {
            id: "lower-image-svg",
            message: format!("image source `{source}` on native hosts: {reason}. To fix it, {fix}"),
            span,
        };
        match result {
            Ok(reasons) => warnings.extend(reasons.iter().map(|reason| diagnostic(
                reason, "rewrite the named construct as static SVG shapes or use a raster image; use inline SVG for animation",
            ))),
            Err(reason) => {
                let target = if native { &mut out } else { &mut warnings };
                target.push(diagnostic(
                    &format!("the SVG parser refuses this file: {reason}"),
                    "correct the SVG or use a raster image",
                ));
            }
        }
    });
    (out, warnings)
}

/// Literal bundled SVG images the build may read, including files not yet
/// present. Watchers use the same path and expression rules as lowering.
pub fn image_svg_paths(file: &File) -> Vec<String> {
    image_sources(file).paths
}

/// Bundled SVG candidates for a native image loader.
#[derive(Default)]
pub struct SvgImages {
    /// Literal paths relative to the app root, in source order.
    pub paths: Vec<String>,
    // A list entry or other unconstrained value has two empty bounds.
    patterns: BTreeSet<(String, String)>,
}

impl SvgImages {
    /// Ask the host for staged paths relative to the folder only when a
    /// computed source can select files beyond the literal choices.
    pub fn in_folder<E, I: IntoIterator<Item = String>>(
        &self,
        folder: &str,
        staged: impl FnOnce(&str) -> Result<I, E>,
    ) -> Result<BTreeSet<PathBuf>, E> {
        let mut paths: BTreeSet<_> = self
            .paths
            .iter()
            .map(PathBuf::from)
            .filter(|p| p.starts_with(folder))
            .collect();
        let root = format!("{folder}/");
        if self
            .patterns
            .iter()
            .any(|(prefix, _)| root.starts_with(prefix) || prefix.starts_with(&root))
        {
            for file in staged(folder)? {
                let path = format!("{root}{file}");
                if svg_path(&path).is_some()
                    && self
                        .patterns
                        .iter()
                        .any(|(prefix, suffix)| path.starts_with(prefix) && path.ends_with(suffix))
                {
                    paths.insert(path.into());
                }
            }
        }
        Ok(paths)
    }
}

/// Collect literal paths even when another arm can select a file at runtime.
pub fn image_sources(file: &File) -> SvgImages {
    let mut images = SvgImages::default();
    let mut seen = HashSet::new();
    let view = contract_syntax::inline(file).unwrap_or_default();
    sources(&view, |what, expr| {
        if what != "image source" {
            return;
        }
        let Some(source) = literal(expr) else {
            images.patterns.insert(bounds(expr));
            return;
        };
        if let Some(path) = svg_path(&source) {
            if seen.insert(path.to_owned()) {
                images.paths.push(path.to_owned());
            }
        }
    });
    images
}

fn literal(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Str(s, _) => Some(s.clone()),
        Expr::Template(parts, _) => crate::symbols::constant(parts),
        _ => None,
    }
}

fn sources(view: &[Node], mut visit: impl FnMut(&'static str, &Expr)) {
    let mut source = |what, value: &Expr| results(value, &mut |expr| visit(what, expr));
    for node in Node::walk(view) {
        let Node::Element {
            tag,
            positional,
            attrs,
            ..
        } = node
        else {
            continue;
        };
        let what = match tag.as_str() {
            "image" => "image source",
            "video" => "video source",
            "audio" => "audio source",
            _ => continue,
        };
        if let Some(value) = positional.first() {
            source(what, value);
        }
        if matches!(tag.as_str(), "video" | "audio") {
            for a in attrs {
                match a.name.as_str() {
                    "src" => source(what, &a.value),
                    "poster" => source("video poster", &a.value),
                    _ => {}
                }
            }
        }
    }
}

fn svg_path(source: &str) -> Option<&str> {
    let path = source.trim_start_matches("./");
    (exact_plan::is_portable_asset_path(path)
        && path.to_ascii_lowercase().ends_with(".svg")
        && path
            .split_once('/')
            .is_some_and(|(dir, _)| BUNDLED.contains(&dir)))
    .then_some(path)
}

/// A literal SVG under a bundled folder; remote, mutable and computed
/// sources and files unavailable at build are the host's to check at run time.
fn image_svg(
    root: &Path,
    path: &str,
    reads: Option<&mut crate::LowerReads>,
) -> Result<Vec<String>, String> {
    let path = root.join(path);
    let read = std::fs::read(&path);
    if let Some(reads) = reads {
        let digest = read.as_deref().ok().map(crate::cx::digest);
        reads.assets.push(crate::cx::AssetRead::Svg(path, digest));
    }
    let Ok(bytes) = read else {
        return Ok(Vec::new());
    };
    // Native loaders identify raster formats by bytes, regardless of the suffix.
    if raster(&bytes) {
        return Ok(Vec::new());
    }
    let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
    exact_svg_file::parse(&text)
        .map(|document| document.warnings)
        .map_err(|e| e.to_string())
}

fn raster(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(b"\xff\xd8\xff")
        || bytes.starts_with(b"GIF87a")
        || bytes.starts_with(b"GIF89a")
        || (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"))
        || bytes.starts_with(b"BM")
        || bytes.starts_with(b"II*\0")
        || bytes.starts_with(b"MM\0*")
        || bytes.starts_with(b"\0\0\x01\0")
        || (bytes.get(4..8) == Some(b"ftyp")
            && matches!(
                bytes.get(8..12),
                Some(b"avif" | b"avis" | b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1" | b"msf1")
            ))
}

/// A condition or match subject can mention a file without displaying it.
fn results(e: &Expr, visit: &mut impl FnMut(&Expr)) {
    match e {
        Expr::Ternary(_, a, b, _)
        | Expr::Match {
            some: a, none: b, ..
        } => {
            results(a, visit);
            results(b, visit);
        }
        Expr::EnumMatch { arms, .. } => {
            for arm in arms {
                results(&arm.body, visit);
            }
        }
        Expr::Let { body, .. } => results(body, visit),
        _ => visit(e),
    }
}

/// A template fixes the text before its first hole and after its last.
fn bounds(expr: &Expr) -> (String, String) {
    let Expr::Template(parts, _) = expr else {
        return Default::default();
    };
    let prefix = match parts.first() {
        Some(TemplatePart::Text(t)) => t.trim_start_matches("./"),
        _ => "",
    };
    // The first hole can complete a leading `./`.
    let prefix = if prefix == "." { "" } else { prefix };
    let suffix = match parts.last() {
        Some(TemplatePart::Text(t)) => t.as_str(),
        _ => "",
    };
    (prefix.to_owned(), suffix.to_owned())
}

/// The refusal for one literal source, when it is a relative file path
/// whose first folder is not one the build bundles.
fn refusal(what: &str, source: &str, span: Span) -> Option<LowerError> {
    if !is_outside(source) {
        return None;
    }
    let name = source.rsplit(['/', '\\']).next().unwrap_or(source);
    // `Assets/` resolves on a Mac's case-insensitive volume and nowhere
    // case-sensitive (Linux, a web server): the folder's own spelling.
    let first = source.split('/').find(|s| !s.is_empty() && *s != ".");
    let message = match first.and_then(|f| BUNDLED.iter().find(|b| b.eq_ignore_ascii_case(f) && **b != f)) {
        Some(folder) => format!(
            "{what} `{source}` spells the {folder}/ folder in another case, which a case-sensitive file system (Linux, a web server) does not find; write it \"{folder}/…\" in lowercase"
        ),
        None => format!(
            "{what} `{source}` is outside assets/, the folder every host ships the app's pictures and media from; move the file under assets/ and write \"assets/{name}\""
        ),
    };
    Some(LowerError {
        id: "lower-asset-path",
        message,
        span,
    })
}

/// A relative file path (it has a folder or an extension) that leaves the
/// app or starts outside [`BUNDLED`]. A scheme (`https:`, `symbol:`,
/// `data:`, a package's), a host path (`/…`) and a bare word are not. Folders
/// are `/`-separated on every host, as for fonts and sounds
/// (`exact_plan::is_portable_asset_path`), so a backslash is outside.
fn is_outside(source: &str) -> bool {
    let scheme = source.split_once(':').is_some_and(|(s, _)| {
        s.starts_with(|c: char| c.is_ascii_alphabetic())
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    });
    if source.is_empty() || scheme || source.starts_with('/') || !source.contains(['/', '.', '\\'])
    {
        return false;
    }
    if source.contains('\\') || source.split('/').any(|s| s == "..") {
        return true;
    }
    let mut folders = source.split('/').filter(|s| !s.is_empty() && *s != ".");
    let first = folders.next();
    // `assets/` itself, with no file under it, names nothing either.
    !(first.is_some_and(|f| BUNDLED.contains(&f)) && folders.next().is_some())
}

#[cfg(test)]
mod tests {
    use super::is_outside;

    #[test]
    fn a_literal_file_outside_assets_is_refused_and_urls_and_bundled_paths_are_not() {
        for outside in [
            "public/logo.png",
            "logo.png",
            "./public/logo.png",
            "images/a/b.jpg",
            "assets/../public/logo.png",
            "../logo.png",
            "src/assets/logo.png",
            "public/clip.mp4",
            "assets\\logo.png",
            "assets/..",
        ] {
            assert!(is_outside(outside), "{outside} ships");
        }
        for fine in [
            "assets/logo.png",
            "./assets/logo.png",
            "assets/icons/star.svg",
            "deck/slide.png",
            "https://example.com/logo.png",
            "http://example.com/a.png",
            "symbol:heart",
            "symbol:sf/heart.text.square",
            "data:image/png;base64,iVBORw0",
            "app:/tmp/frame.jpg",
            "blob:abc",
            "/assets/photo.jpg",
            "gear",
            "",
        ] {
            assert!(!is_outside(fine), "{fine} is refused");
        }
    }
}
