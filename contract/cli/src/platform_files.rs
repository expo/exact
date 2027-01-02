//! Which file beside the one that a `by platform` line names each target reads (LLP 1091).

use crate::{CompileError, MODULE_TARGETS};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The groups of targets that can share a file, the narrower first. `apple` serves the targets of
/// `modules/<name>/apple/`.
const GROUPS: [(&str, &[&str]); 2] = [
    ("apple", &["ios", "macos"]),
    (
        "native",
        &["ios", "macos", "tvos", "android", "linux", "windows"],
    ),
];

/// What can stand before `.contract` in the name of a file for some targets.
pub(crate) fn platform_words() -> impl Iterator<Item = &'static str> {
    let groups = GROUPS.iter().map(|(group, _)| *group);
    MODULE_TARGETS.iter().copied().chain(groups)
}

/// Whether `target` looks for a file whose name has `word` before `.contract`.
fn reads(target: &str, word: &str) -> bool {
    target == word
        || GROUPS
            .iter()
            .any(|(group, targets)| *group == word && targets.contains(&target))
}

/// The files that `target` looks for in place of `named`, the first that exists winning:
/// `card.ios.contract`, `card.apple.contract`, then `card.native.contract` for `card.contract` on
/// iOS. If none exists, the target reads `named`.
pub fn platform_siblings<'a>(named: &'a str, target: &'a str) -> impl Iterator<Item = String> + 'a {
    let words = platform_words().filter(move |word| reads(target, word));
    words.filter_map(move |word| {
        let stem = named.strip_suffix(".contract")?;
        Some(format!("{stem}.{word}.contract"))
    })
}

/// The targets that look for the file `path` when a `by platform` line names the file beside it.
pub fn platform_readers(path: &Path) -> impl Iterator<Item = &'static str> {
    let word = path
        .file_name()
        .and_then(|name| name.to_str()?.strip_suffix(".contract")?.rsplit_once('.'))
        .map_or("", |(_, word)| word);
    let targets = MODULE_TARGETS.iter().copied();
    targets
        .filter(move |target| reads(target, word))
        .collect::<Vec<_>>()
        .into_iter()
}

/// A file that a `members … by platform` line can read, and the names it gives the component.
#[derive(Clone)]
pub(crate) struct Version {
    pub(crate) shown: String,
    pub(crate) members: HashSet<String>,
    pub(crate) provides: HashSet<String>,
}

/// A `members … by platform` line, for the errors about a member that only other targets have.
#[derive(Clone)]
pub(crate) struct PlatformMembers {
    /// The unit and the component of the line.
    pub(crate) host: (usize, usize),
    /// The file that the line names.
    pub(crate) named: PathBuf,
    pub(crate) target: Option<String>,
    /// The file that this target reads.
    pub(crate) read: String,
    pub(crate) others: Vec<Version>,
    /// What the component has on this target.
    pub(crate) declared: HashSet<String>,
    /// The source, the first line and the line after the last of each part of the component.
    pub(crate) places: Vec<(u32, u32, u32)>,
}

impl PlatformMembers {
    /// If `error` is about a name that another target's file declares, say which file lacks it.
    pub(crate) fn add_to(&self, error: &mut CompileError) {
        let Some(name) = error.message.split('`').nth(1).map(str::to_owned) else {
            return;
        };
        let at = error.span;
        let inside = self.places.iter().any(|(source, first, end)| {
            *source == at.source_id && (*first..*end).contains(&at.line)
        });
        let provided = error.id == "syntax-missing-provide";
        let missing = provided || inside && !self.declared.contains(&name);
        if !missing {
            return;
        }
        let has = |version: &&Version| match provided {
            true => version
                .provides
                .iter()
                .any(|name| error.message.contains(&format!("`{name}`"))),
            false => version.members.contains(&name),
        };
        let others: Vec<_> = self.others.iter().filter(has).collect();
        if others.is_empty() || error.message.contains(&self.read) {
            return;
        }
        let others: Vec<_> = others.iter().map(|v| format!("`{}`", v.shown)).collect();
        let (what, verb) = match provided {
            true => ("does not provide it", "Provide"),
            false => ("does not declare it", "Declare"),
        };
        let reader = match &self.target {
            Some(target) => format!("{target} reads"),
            None => "a check without a host reads".to_owned(),
        };
        let does = if others.len() == 1 { "does" } else { "do" };
        let said = error.message.trim_end_matches('.').len();
        error.message.truncate(said);
        error.message.push_str(&format!(
            ". `{}`, which {reader}, {what}, and {} {does}. {verb} it in `{}` too",
            self.read,
            others.join(" and "),
            self.read,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_looks_for_its_own_file_then_its_groups() {
        for (target, words) in [
            ("ios", &["ios", "apple", "native"][..]),
            ("macos", &["macos", "apple", "native"]),
            ("tvos", &["tvos", "native"]),
            ("android", &["android", "native"]),
            ("linux", &["linux", "native"]),
            ("windows", &["windows", "native"]),
            ("web", &["web"]),
            ("watchos", &[]),
        ] {
            let files: Vec<_> = platform_siblings("./a.b.contract", target).collect();
            let wanted: Vec<_> = (words.iter().map(|w| format!("./a.b.{w}.contract"))).collect();
            assert_eq!(files, wanted, "{target}");
        }
        let readers = |path: &str| platform_readers(Path::new(path)).collect::<Vec<_>>();
        assert_eq!(readers("x/a.apple.contract"), ["ios", "macos"]);
        assert_eq!(readers("a.web.contract"), ["web"]);
        assert_eq!(readers("a.native.contract").len(), MODULE_TARGETS.len() - 1);
        assert!(readers("apple.contract").is_empty() && readers("a.b.contract").is_empty());
    }
}
