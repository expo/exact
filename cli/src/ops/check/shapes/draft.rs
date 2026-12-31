//! The edits of a fix, compiled before the fix is offered.

use super::*;

/// The edits of one file, in order and apart from each other.
type Draft = Vec<Replacement>;

/// What each file of the app needs.
pub(super) fn drafts(files: &mut [Source]) -> BTreeMap<usize, Draft> {
    let mut drafts = BTreeMap::new();
    for (file, source) in files.iter_mut().enumerate() {
        let mut edits = std::mem::take(&mut source.edits);
        if !source.added.is_empty() {
            let start = declarations(&source.text, &source.file);
            let before = source.text[..start].lines().last();
            let separate = before.is_none_or(|line| line.trim().is_empty());
            let gap = if separate { "" } else { "\n" };
            edits.push(Replacement {
                start,
                end: start,
                text: format!("{gap}{}\n", source.added.join("\n")),
            });
        }
        if !edits.is_empty() {
            edits.sort_by_key(|edit| edit.start);
            drafts.insert(file, edits);
        }
    }
    drafts
}

/// An error of the contract compiler.
pub(super) struct Place {
    pub(super) file: usize,
    at: usize,
    id: String,
    /// Whether it comes before the types, so that the compiler says nothing about those.
    early: bool,
    pub(super) message: String,
    pub(super) range: Option<Range>,
}

/// The errors of the app as it is.
pub(super) fn errors(entry: &Path, host: Option<&str>, files: &[Source]) -> Vec<Place> {
    let texts = BTreeMap::new();
    places(&compile(entry, host, files, &texts), files, &texts)
}

/// Compile the app with `drafts` and return those of its errors that they repair, in any file. It
/// is none if they bring an error that hides the others, such as a `use` that cannot name a type.
/// A file that has to name a type of another file gets the compiler's own edit of its `use` lines,
/// as a part of the fix.
pub(super) fn repaired<'a>(
    entry: &Path,
    host: Option<&str>,
    files: &[Source],
    errors: &'a [Place],
    drafts: &mut BTreeMap<usize, Draft>,
) -> Option<Vec<&'a Place>> {
    let mut texts = edited(files, drafts);
    let mut report = compile(entry, host, files, &texts);
    if name_types(&report, files, &texts, drafts) {
        texts = edited(files, drafts);
        report = compile(entry, host, files, &texts);
    }
    let after = places(&report, files, &texts);
    let known = |new: &Place| {
        errors
            .iter()
            .any(|e| (e.file, &e.id) == (new.file, &new.id))
    };
    if after.iter().any(|error| error.early && !known(error)) {
        return None;
    }
    let left = |error: &&Place| {
        let edits = drafts.get(&error.file).map_or(&[][..], |draft| draft);
        let at = moved(edits, error.at);
        after.iter().any(|a| {
            (a.file, &a.id) == (error.file, &error.id)
                // Nothing in the new text corresponds to a place inside an edit.
                && at.map_or(a.message == error.message, |at| a.at == at)
        })
    };
    Some(errors.iter().filter(|error| !left(error)).collect())
}

/// Whether `d` reports `error`. Each command puts words of its own before the message.
pub(super) fn reports(d: &Diagnostic, error: &Place) -> bool {
    let same = |a: &Range, b: &Range| (&a.file, a.start) == (&b.file, b.start);
    let places = d.range.as_ref().zip(error.range.as_ref());
    places.is_some_and(|(a, b)| same(a, b)) && d.message.ends_with(&error.message)
}

fn compile(
    entry: &Path,
    host: Option<&str>,
    files: &[Source],
    texts: &BTreeMap<usize, String>,
) -> contract::CheckReport {
    let mut session = contract::CompileSession::new();
    let text = |file: usize| texts.get(&file).unwrap_or(&files[file].text);
    for file in 0..files.len() {
        session.set_contract_overlay(&files[file].path, text(file).as_str());
    }
    let source = session
        .contract_overlay(entry)
        .unwrap_or_default()
        .to_owned();
    session.check_path_source_for_target(entry, &source, host)
}

fn place(error: &contract::CompileError, files: &[Source]) -> Option<usize> {
    let path = error.file.as_deref()?;
    let same =
        |file: &Source| file.path == path || path.canonicalize().is_ok_and(|p| file.path == p);
    files.iter().position(same)
}

fn places(
    report: &contract::CheckReport,
    files: &[Source],
    texts: &BTreeMap<usize, String>,
) -> Vec<Place> {
    let errors = report.diagnostics.iter().map(|d| &d.error);
    let found = errors
        .filter(|error| !error.is_warning())
        .filter_map(|error| {
            let file = place(error, files)?;
            let text = texts.get(&file).unwrap_or(&files[file].text);
            let range =
                contract::edits::diagnostic_ranges(files[file].shown.clone(), text)(error.span);
            Some(Place {
                file,
                at: range.as_ref()?.start,
                id: error.id.clone(),
                early: matches!(error.pass, "syntax" | "use"),
                message: error.message.clone(),
                range,
            })
        });
    found.collect()
}

fn edited(files: &[Source], drafts: &BTreeMap<usize, Draft>) -> BTreeMap<usize, String> {
    let edited = drafts.iter().map(|(file, draft)| {
        let mut text = files[*file].text.clone();
        for edit in draft.iter().rev() {
            text.replace_range(edit.start..edit.end, &edit.text);
        }
        (*file, text)
    });
    edited.collect()
}

/// Where the offset `at` is after `edits`, or none if they replace what is there.
fn moved(edits: &[Replacement], at: usize) -> Option<usize> {
    let mut to = at;
    for edit in edits.iter().filter(|edit| edit.start <= at) {
        if at < edit.end {
            return None;
        }
        to = to + edit.text.len() - (edit.end - edit.start);
    }
    Some(to)
}

/// Add the compiler's edits of the `use` lines that `report` asks for.
fn name_types(
    report: &contract::CheckReport,
    files: &[Source],
    texts: &BTreeMap<usize, String>,
    drafts: &mut BTreeMap<usize, Draft>,
) -> bool {
    let mut named = false;
    for d in &report.diagnostics {
        let Some(file) = place(&d.error, files).filter(|file| files[*file].own) else {
            continue;
        };
        let fix = d.fixes.iter().find(|fix| {
            fix.applicability == contract::FixApplicability::MachineApplicable
                && fix.files.len() == 1
        });
        let Some(fix) = fix.filter(|_| d.error.id == "contract-use-missing") else {
            continue;
        };
        // One edit joins both, as the compiler wrote its own for the text with ours in it.
        let mut text = texts.get(&file).unwrap_or(&files[file].text).clone();
        for edit in fix.files[0].replacements.iter().rev() {
            text.replace_range(edit.start..edit.end, &edit.text);
        }
        drafts.insert(file, vec![difference(&files[file].text, &text)]);
        named = true;
    }
    named
}

/// The one edit that makes `new` of `old`, on whole lines.
fn difference(old: &str, new: &str) -> Replacement {
    let lines = |text: &str| {
        text.split_inclusive('\n')
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let (from, to) = (lines(old), lines(new));
    let same = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let tail = from[same..].iter().rev().zip(to[same..].iter().rev());
    let tail = tail.take_while(|(a, b)| a == b).count();
    let size = |lines: &[String]| lines.iter().map(String::len).sum::<usize>();
    Replacement {
        start: size(&from[..same]),
        end: size(&from[..from.len() - tail]),
        text: to[same..to.len() - tail].concat(),
    }
}
