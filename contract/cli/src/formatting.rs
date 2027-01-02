//! Formatting with the compiler's import scope.

use crate::cx::{contract_key, CompileCx};
use crate::{app_root, sources, CompileError};
use contract_syntax::fmt::{format_canonical, format_checked, format_scoped};
use contract_syntax::{parse_source_partial_raw, File};
use std::path::{Path, PathBuf};

/// Format an authored file. What the standalone formatter refuses in a file
/// that takes names from others is checked against the program before and after
/// formatting.
pub fn format_source_at(
    path: &Path,
    src: &str,
    canonical: bool,
    check: impl Fn(&File) -> Result<(), CompileError>,
) -> Result<String, CompileError> {
    format_in(&mut CompileCx::empty(), path, src, canonical, check)
}

impl crate::CompileSession {
    /// Resolve the names of other files against the same buffers as the editor check.
    pub fn format_source(&mut self, path: &Path, src: &str) -> Result<String, CompileError> {
        self.with_cx(|cx| format_in(cx, path, src, false, |_| Ok(())))
    }
}

fn format_in(
    cx: &mut CompileCx<'_>,
    path: &Path,
    src: &str,
    canonical: bool,
    check: impl Fn(&File) -> Result<(), CompileError>,
) -> Result<String, CompileError> {
    let standalone = if canonical {
        format_canonical(src).map_err(CompileError::from)
    } else {
        format_checked(src, &check)
    };
    if standalone.is_ok() {
        return standalone;
    }
    let shared = match parse_source_partial_raw(src, 0) {
        Ok(raw) => {
            !raw.uses.is_empty()
                || raw.members.is_some()
                || raw.components.iter().any(|c| !c.members.lines.is_empty())
                || raw.vnext().is_some_and(|v| v.store_calls)
        }
        Err(partial) => partial.stores,
    };
    if !shared {
        return standalone;
    }
    format_scoped(src, canonical, |text| {
        check_scoped(cx, path, text, |file| match canonical {
            true => Ok(()),
            false => check(file),
        })
    })
}

/// Check `text` as the root of its own program. A members file is no root, so
/// then check it in its app. The refusal names this file where it can.
fn check_scoped(
    cx: &mut CompileCx<'_>,
    path: &Path,
    text: &str,
    check: impl Fn(&File) -> Result<(), CompileError>,
) -> Result<(), CompileError> {
    let root = app_root(path).map_err(|mut errors| errors.swap_remove(0))?;
    let own = match sources::load_in(cx, path, text, &root) {
        Ok((file, _)) => return check(&file),
        Err(errors) => errors,
    };
    let key = contract_key(path);
    let mut errors = match load_in_app(cx, &key, text) {
        Some(Ok(_)) => {
            let raw = parse_source_partial_raw(text, 0);
            return check(&raw.map_err(|mut partial| partial.errors.swap_remove(0))?);
        }
        Some(Err(errors)) => errors,
        None => own,
    };
    let here = |e: &CompileError| {
        e.file
            .as_deref()
            .is_none_or(|file| contract_key(file) == key)
    };
    let at = errors.iter().position(here);
    let mut error = errors.swap_remove(at.unwrap_or(0));
    if at.is_some() {
        error.file = Some(path.into());
    }
    Err(error)
}

/// Load the program around the members file `key` with `text` in its place, for a target that reads
/// it where a `by platform` line chooses it. `None` if no program uses the file. The number is the
/// source id of the file in the program.
pub(crate) fn load_in_app(
    cx: &mut CompileCx<'_>,
    key: &Path,
    text: &str,
) -> Option<Result<(File, u32), Vec<CompileError>>> {
    let app = (key.ancestors().skip(1))
        .map(|dir| dir.join("app.contract"))
        .find(|app| cx.held_contract_text(app).is_some() || app.is_file())
        .filter(|app| app != key);
    let loaded = app.as_ref().and_then(|app| load_from(cx, app, key, text));
    loaded.or_else(|| {
        let owners = owners(cx, key)?;
        (owners.iter().filter(|owner| Some(*owner) != app.as_ref()))
            .find_map(|owner| load_from(cx, owner, key, text))
    })
}

/// The files that can list `key` in a `members` line: those of its app, or without an
/// `app.contract` those of the folders above it, as nothing else reaches it.
fn owners(cx: &CompileCx<'_>, key: &Path) -> Option<Vec<PathBuf>> {
    let parent = key.parent()?;
    let app = crate::properties::enclosing_app(parent);
    let mut files = Vec::new();
    match &app {
        Some(app) => contract_files(app, MAX_DEPTH, &mut files),
        None => (parent.ancestors()).for_each(|dir| contract_files(dir, 0, &mut files)),
    }
    let held = cx.contract_overlays.keys().filter(|file| match &app {
        Some(app) => file.starts_with(app),
        None => file.parent().is_some_and(|dir| key.starts_with(dir)),
    });
    files.extend(held.cloned());
    files.sort();
    files.dedup();
    // A `by platform` line names the file beside the one for a platform.
    let name = key.file_name()?.to_str()?;
    let stem = name.split('.').next()?;
    files.retain(|file| {
        let text = cx.held_contract_text(file);
        let text = text.or_else(|| std::fs::read_to_string(file).ok());
        file != key && text.is_some_and(|text| text.contains("members") && text.contains(stem))
    });
    Some(files)
}

/// How far below an app its Contract files are looked for.
const MAX_DEPTH: usize = 6;

/// The Contract files of `dir` and of the folders below it, without build output and dependencies.
fn contract_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        // A link to a folder can lead back to one above it.
        let folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if folder && depth > 0 && !name.starts_with('.') && !crate::grants::SKIP.contains(&&*name) {
            contract_files(&entry.path(), depth - 1, out);
        } else if !folder && name.ends_with(".contract") {
            out.push(entry.path());
        }
    }
}

/// Load the program whose entry is `app`, if it uses the file `key`, with `text` in its place.
fn load_from(
    cx: &mut CompileCx<'_>,
    app: &Path,
    key: &Path,
    text: &str,
) -> Option<Result<(File, u32), Vec<CompileError>>> {
    let root = match app.ends_with("app.contract") {
        true => app.parent()?.to_owned(),
        false => app_root(app).ok()?,
    };
    let entry = sources::read_entry_source(cx, &root, app).ok()?;
    cx.contract_overlays.insert(key.into(), text.into());
    let given = cx.page_target.clone();
    let readers = crate::platform_readers(key).map(|target| Some(target.to_owned()));
    let found = std::iter::once(given.clone())
        .chain(readers)
        .find_map(|target| {
            cx.page_target = target;
            let mut refused = sources::Refused::default();
            let (loaded, sources) =
                sources::load_partial_with_sources(cx, app, &entry.text, &root, &mut refused, None);
            let id = sources.paths().iter().position(|path| path == key)?;
            Some(refused.join(loaded).map(|file| (file, id as u32)))
        });
    cx.page_target = given;
    found
}
