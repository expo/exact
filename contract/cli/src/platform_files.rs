//! Which file beside the one that a `by platform` line names each target reads (LLP 1091).

use crate::resolve::{resolve_reading_in, Origin, ResolveInputs};
use crate::sources::{caused, shown_path};
use crate::workspace_policy::ActivePolicy;
use crate::{CompileError, MODULE_TARGETS};
use contract_syntax::members::declared;
use contract_syntax::{Component, File, Hidden, Node, Span, TypeExpr};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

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
struct Version {
    shown: String,
    members: Vec<Hidden>,
    provides: HashSet<String>,
}

/// The files that a `members … by platform` line can read, as the program of one target finds
/// them. They only word an error of that target, so they are read when there is one, and are no
/// inputs of its program.
#[derive(Clone)]
pub(crate) struct Versions {
    /// The file as the line names it, and the directory and the origin of the line.
    pub(crate) path: String,
    pub(crate) dir: PathBuf,
    pub(crate) from: Origin,
    pub(crate) app_root: PathBuf,
    pub(crate) bounded: bool,
    pub(crate) policy: Option<ActivePolicy>,
    pub(crate) overlays: BTreeMap<PathBuf, Arc<str>>,
    /// The file that this target reads, which is left out.
    pub(crate) read: PathBuf,
}

impl Versions {
    /// What each file that can be read gives the component.
    fn read(&self) -> Vec<Version> {
        let mut policy = self.policy.clone();
        let stem = self.path.strip_suffix(".contract").unwrap_or(&self.path);
        let siblings = platform_words().map(|word| format!("{stem}.{word}.contract"));
        let mut versions = Vec::new();
        for spec in std::iter::once(self.path.clone()).chain(siblings) {
            let found = resolve_reading_in(
                ResolveInputs {
                    policy: policy.as_mut(),
                    contract_overlays: Some(&self.overlays),
                },
                &spec,
                &self.dir,
                &self.from,
                &self.app_root,
                &mut Vec::new(),
                self.bounded,
                &mut None,
            );
            let Some(found) = found.ok().filter(|f| f.key != self.read) else {
                continue;
            };
            let text = match self.overlays.get(&found.key) {
                Some(text) => Ok(text.to_string()),
                None => found.read_in(policy.as_mut(), &self.app_root),
            };
            let file = text.ok().and_then(|text| {
                match contract_syntax::parse_source_partial_raw(&text, 0) {
                    Ok(file) => Some(file),
                    Err(partial) => partial.file.map(|file| *file),
                }
            });
            if let Some(block) = file.and_then(|file| file.members) {
                versions.push(Version {
                    shown: shown_path(&self.app_root, &found.key),
                    members: members(&block),
                    provides: block.provides.iter().map(|b| b.name.clone()).collect(),
                });
            }
        }
        versions
    }
}

/// The members of `block`, each as a name that a program does not declare.
fn members(block: &Component) -> Vec<Hidden> {
    let member = |kind: &str, name: &str| Hidden {
        name: name.to_owned(),
        kind: kind.to_owned(),
        component: Some(block.name.clone()),
        lines: None,
    };
    let actions = block.actions.iter().map(|a| member("action", &a.name));
    let resources = (block.resources.iter()).map(|r| member("resource", &r.name));
    let mutations = (block.mutations.iter()).map(|m| member("mutation", &m.name));
    let mut all: Vec<_> = actions.chain(resources).chain(mutations).collect();
    for (name, ..) in declared(block) {
        if all.iter().all(|m| m.name != name) {
            all.push(member("state", name));
        }
    }
    all
}

/// A source, a first line and the line after the last.
type Place = (u32, u32, u32);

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
    pub(crate) versions: Versions,
    /// What the component has on this target.
    pub(crate) declared: HashSet<String>,
    /// Where each part of the component is, its own file first.
    pub(crate) places: Vec<Place>,
    /// For a store, each component that reads through it: the alias and its places.
    pub(crate) readers: Vec<(String, Vec<Place>)>,
    /// Where what the component provides can be missing, unless that is anywhere.
    pub(crate) below: Option<Vec<Place>>,
}

impl PlatformMembers {
    /// Find the component in the program `file`, whose members files `owners` names.
    pub(crate) fn find_uses(&mut self, file: &File, owners: &[(Span, String)]) {
        let all = &file.components;
        let places = |c: &Component| -> Vec<Place> {
            let (source, first) = (c.span.source_id, c.span.line);
            let same = all.iter().filter(|o| o.span.source_id == source);
            let end = same.map(|o| o.span.line).filter(|line| *line > first).min();
            let parts = owners.iter().filter(|(_, owner)| *owner == c.name);
            let parts = parts.map(|(span, _)| (span.source_id, 0, u32::MAX));
            std::iter::once((source, first, end.unwrap_or(u32::MAX)))
                .chain(parts)
                .collect()
        };
        let starts = |c: &&Component| {
            let own = self.places.first();
            own.is_some_and(|(source, line, _)| (*source, *line) == (c.span.source_id, c.span.line))
        };
        let Some(host) = all.iter().find(starts) else {
            return;
        };
        if host.stores.declared {
            for c in all {
                let owned = c.stores.lines().filter(|used| used.store == host.name);
                let injected = c.injects.iter().filter(
                    |p| matches!(&p.ty, Some(TypeExpr::Named(store, _)) if *store == host.name),
                );
                let aliases = (owned.map(|used| &used.alias)).chain(injected.map(|p| &p.name));
                let readers = aliases.map(|alias| (alias.clone(), places(c)));
                self.readers.extend(readers);
            }
        }
        self.below = below(all, host).map(|below| below.into_iter().flat_map(places).collect());
    }

    /// If `error` is about a name that another target's file declares, say which file lacks it.
    pub(crate) fn add_to(&self, error: &mut CompileError) {
        let within = |places: &[Place]| {
            let (source, line) = (error.span.source_id, error.span.line);
            let mut places = places.iter();
            places.any(|&(s, first, end)| s == source && (first..end).contains(&line))
        };
        let provided = error.id == "syntax-missing-provide";
        let concerned = match error.id.as_str() {
            "syntax-missing-provide" => self.below.as_deref().is_none_or(within),
            "syntax-store-access" => self.readers.iter().any(|(alias, places)| {
                let named = format!("the store `{alias}` ");
                error.message.starts_with(&named) && within(places)
            }),
            _ => within(&self.places),
        };
        if !concerned || error.is_warning() || error.message.contains(&self.read) {
            return;
        }
        let has = |version: &Version| match provided {
            true => {
                let mut names = version.provides.iter();
                names.any(|name| error.message.contains(&format!("`{name}`")))
            }
            false => {
                let lacks = |m: &&Hidden| !self.declared.contains(&m.name);
                let mut members = version.members.iter().filter(lacks);
                members.any(|member| caused(error, error.span.source_id, member))
            }
        };
        let others = self.versions.read().into_iter().filter(has);
        let others: Vec<_> = others.map(|v| format!("`{}`", v.shown)).collect();
        if others.is_empty() {
            return;
        }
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

/// `host` and the components that it shows, or `None` if it shows what it does not name: the page
/// of a route, or what a use of a component fills its slot with.
fn below<'f>(all: &'f [Component], host: &'f Component) -> Option<Vec<&'f Component>> {
    let mut found = vec![host];
    let mut at = 0;
    while let Some(c) = found.get(at).copied() {
        at += 1;
        for node in Node::walk(&c.view) {
            match node {
                Node::Element { tag, .. } if tag == "outlet" => return None,
                Node::Use { name, .. } if found.iter().all(|c| c.name != *name) => {
                    found.extend(all.iter().find(|c| c.name == *name));
                }
                _ => {}
            }
        }
    }
    let fills = |node: &Node| {
        matches!(node, Node::Use { name, children, .. }
            if !children.is_empty() && found.iter().any(|c| c.name == *name))
    };
    let filled = all.iter().any(|c| Node::walk(&c.view).any(fills));
    (!filled).then_some(found)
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
