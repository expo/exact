//! Formatting with the compiler's import scope.

use crate::{app_root, cx::CompileCx, sources, CompileError};
use contract_syntax::fmt::{format_canonical, format_checked, format_scoped};
use contract_syntax::{parse_source_partial_raw, File};
use std::path::Path;

/// Format an authored file. Styles unresolved by the standalone formatter
/// are checked against the file's imports before and after formatting.
pub fn format_source_at(
    path: &Path,
    src: &str,
    canonical: bool,
    check: impl Fn(&File) -> Result<(), CompileError>,
) -> Result<String, CompileError> {
    format_in(&mut CompileCx::empty(), path, src, canonical, check)
}

impl crate::CompileSession {
    /// Resolve imported styles against the same buffers as the editor check.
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
    let Err(error) = &standalone else {
        return standalone;
    };
    let Ok(raw) = parse_source_partial_raw(src, 0) else {
        return standalone;
    };
    let members = raw.members.is_some();
    if !members
        && (error.id != "syntax-unknown-style"
            || raw.uses.is_empty() && raw.components.iter().all(|c| c.members.lines.is_empty()))
    {
        return standalone;
    }
    let root = app_root(path).map_err(first)?;
    format_scoped(src, canonical, |text| {
        let (file, _) = load_edit(cx, path, text, &root, members).map_err(first)?;
        if !canonical {
            check(&file)?;
        }
        Ok(())
    })
}

fn first(mut errors: Vec<CompileError>) -> CompileError {
    errors.remove(0)
}

/// Load a members file in its owner's scope. The file's source id identifies
/// the edits that belong to it when a migration also checks other files.
pub(crate) fn load_edit(
    cx: &mut CompileCx<'_>,
    path: &Path,
    text: &str,
    root: &Path,
    members: bool,
) -> Result<(File, u32), Vec<CompileError>> {
    if !members {
        return sources::load_in(cx, path, text, root).map(|(file, _)| (file, 0));
    }
    let key = crate::cx::contract_key(path);
    let app = root.join("app.contract");
    let Ok(entry) = sources::read_entry_source(cx, root, &app) else {
        // An entry with another name is not known here. The file's own error is the one to show.
        return sources::load_in(cx, path, text, root).map(|(file, _)| (file, 0));
    };
    cx.contract_overlays.insert(key.clone(), text.into());
    match sources::load_in(cx, &app, &entry.text, root) {
        Ok((file, sources)) => {
            if let Some(id) = sources.paths().iter().position(|p| p == &key) {
                return Ok((file, id as u32));
            }
        }
        Err(errors) => {
            // The parser drops a component that it cannot read, with its `members` lines.
            let listed = entry.text.lines().any(|line| {
                let path = line.trim_start().strip_prefix("members \"");
                path.and_then(|rest| rest.split('"').next())
                    .is_some_and(|path| crate::cx::contract_key(&root.join(path)) == key)
            });
            let read = sources::read_all_in(cx, &app, &entry.text, root);
            if listed || read.paths().contains(&key) {
                return Err(errors);
            }
        }
    }
    // A different entry in the directory cannot validate this file.
    sources::load_in(cx, path, text, root).map(|(file, _)| (file, 0))
}
