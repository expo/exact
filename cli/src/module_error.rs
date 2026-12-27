//! Locate a native compiler error in the module source the author can edit.
use exact_diag::{ids, Applicability, Diagnostic, Fix, Range};
use std::path::{Path, PathBuf};

/// Swift and Rust report the original source. Android compiles a copy in the
/// package's staging directory, which is gone by the time the builder exits.
fn original(path: &Path) -> Option<PathBuf> {
    if path.extension()? == "kt" {
        let provider = path.parent()?;
        let src = provider.parent()?;
        let stage = src.parent()?.file_name()?.to_str()?;
        if src.ends_with("src") && stage.starts_with(".exact-nv-stage.") {
            let slug = provider.file_name()?.to_str()?.strip_prefix("provider_")?;
            let dir = Path::new("modules").join(slug).join("android");
            return Some(dir.join(path.file_name()?));
        }
    }
    Some(path.to_owned())
}

fn locate(app: &Path, path: &Path, line: usize, column: usize) -> Option<Range> {
    let root = app.canonicalize().ok()?;
    let file = root.join(original(path)?).canonicalize().ok()?;
    let relative = file.strip_prefix(&root).ok()?;
    if !relative.starts_with("modules") || !file.is_file() {
        return None;
    }
    let text = std::fs::read_to_string(&file).ok()?;
    let start = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .nth(line.checked_sub(1)?)?;
    // Swift counts UTF-8 bytes, Kotlin UTF-16 units and rustc characters.
    let extension = path.extension()?.to_str()?;
    let mut offset = start;
    let mut remaining = column.checked_sub(1)?;
    for ch in text[start..].chars().take_while(|c| *c != '\n') {
        if remaining == 0 {
            break;
        }
        let units = match extension {
            "swift" => ch.len_utf8(),
            "kt" => ch.len_utf16(),
            _ => 1,
        };
        remaining = remaining.checked_sub(units)?;
        offset += ch.len_utf8();
    }
    let name = relative.to_str()?.replace(std::path::MAIN_SEPARATOR, "/");
    (remaining == 0).then(|| Range::in_text(name, &text, offset, offset))
}

fn position(line: &str) -> Option<(&Path, usize, usize, &str)> {
    let line = line.strip_prefix("stamp.module-link: ").unwrap_or(line);
    let (place, message) = line.split_once(": error: ")?;
    let mut parts = place.rsplitn(3, ':');
    let column = parts.next()?.parse().ok()?;
    let line = parts.next()?.parse().ok()?;
    let file = Path::new(parts.next()?);
    matches!(file.extension()?.to_str()?, "swift" | "kt" | "rs")
        .then_some((file, line, column, message))
}

/// The first error with a compiler location. Other tool failures keep their own remedies.
pub fn module_error<S: Into<String>>(
    app: &Path,
    log: &str,
    argv: impl IntoIterator<Item = S>,
) -> Option<Diagnostic> {
    let mut errors = log.lines().filter_map(position);
    let (path, line, column, message) = errors.next()?;
    let Some(range) = locate(app, path, line, column) else {
        return Some(
            Diagnostic::new(ids::CLI_INTERNAL, log)
                .lost("The native build did not complete.")
                .fix(Fix::command(
                    "Report the defect with this command and its envelope",
                    Applicability::None,
                    argv,
                )),
        );
    };
    let remedy = format!("Correct the code at {}:{line} and try again", range.file);
    let mut finding = Diagnostic::new(ids::BUILD_MODULE_ERROR, message)
        .range(range)
        .lost("The module did not compile.")
        .fix(Fix::command(remedy, Applicability::None, argv));
    for (path, line, column, message) in errors {
        if let Some(range) = locate(app, path, line, column) {
            finding = finding.related(range, message);
        }
    }
    Some(finding)
}
