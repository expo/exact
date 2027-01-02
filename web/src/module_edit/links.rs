//! Which files of a site name the module or each other (LLP 1243.001 D5).
//!
//! A file is named by its contents, so a new address changes the files that hold it, then the
//! files that name those. One scan finds every place, and an edit rewrites only these.

use super::{Edit, Files};
use crate::Prepared;
use aho_corasick::{AhoCorasick, MatchKind};
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine as _;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The rows in [`Links::names`] of the module's entry and of the digest of the inputs.
const ENTRY: usize = 0;
const INPUTS: usize = 1;

/// A place in a text and the row in [`Links::names`] of the name there.
type Mark = (usize, usize);

/// The places where a site holds a name that follows from the contents of a file.
pub(super) struct Links {
    /// The module's entry, the digest of the inputs, then the names of files.
    names: Vec<String>,
    /// The files that an edit can change. Each follows those that it names.
    files: Vec<Link>,
    /// The places in the region table.
    regions: Vec<Mark>,
    /// The module's other files that a file of the site names.
    pub(super) chunks: BTreeSet<String>,
}

struct Link {
    path: String,
    digest: [u8; 32],
    marks: Vec<Mark>,
    path_marks: Vec<Mark>,
    /// The rows of the names that this file has itself, in the order of [`names`]. Empty if the
    /// site holds none of them, as for most documents, so an edit computes no digest.
    own: Vec<usize>,
}

/// How a site names a file: its `integrity`, the digest in its address or an import map, and a path
/// with the start of its digest.
fn names(path: &str, old: &[u8; 32], new: &[u8; 32]) -> Vec<String> {
    let hex = |digest: &[u8; 32]| digest[..6].iter().map(|b| format!("{b:02x}")).collect();
    let (old, short): (String, String) = (hex(old), hex(new));
    let mut names = vec![STANDARD.encode(new), URL_SAFE_NO_PAD.encode(new)];
    if path.contains(&old) {
        names.push(path.replace(&old, &short));
    }
    names
}

/// `text` with the new names, or `None` if it holds no name that changed.
fn replaced(
    text: &[u8],
    marks: &[Mark],
    old: &[String],
    new: &[Option<String>],
) -> Option<Vec<u8>> {
    let mut out = None;
    let mut from = 0;
    for &(at, name) in marks {
        if let Some(new) = &new[name] {
            let out = out.get_or_insert_with(|| Vec::with_capacity(text.len()));
            out.extend_from_slice(&text[from..at]);
            out.extend_from_slice(new.as_bytes());
            from = at + old[name].len();
        }
    }
    let mut out = out?;
    out.extend_from_slice(&text[from..]);
    Some(out)
}

impl Links {
    /// Read a `site` whose files of the module in `last` are gone.
    pub(super) fn read(site: &Prepared, last: &Edit) -> Self {
        let files = &site.files;
        let mut rows = Rows::default();
        let first = [&last.entry, &site.inputs_sha256].map(|name| rows.add(name.clone()));
        assert_eq!(first, [ENTRY, INPUTS]);
        let mut owners = BTreeMap::new();
        let digests: Vec<[u8; 32]> = each(files, |_, bytes| Sha256::digest(bytes).into());
        let mut own: Vec<Vec<usize>> = (files.keys().zip(&digests).enumerate())
            .map(|(file, (path, digest))| {
                let names = names(path, digest, digest).into_iter();
                let own: Vec<_> = names.map(|name| rows.add(name)).collect();
                for &name in &own {
                    // Files with the same contents have the same new digest.
                    owners.entry(name).or_insert(file);
                }
                own
            })
            .collect();
        let chunks: BTreeMap<_, _> = (last.module.keys().filter(|path| **path != last.entry))
            .map(|path| {
                let name = path.rsplit('/').next().unwrap_or(path);
                (rows.add(name.into()), path)
            })
            .collect();
        let names = rows.names;
        // A digest without `+` and `/` has the same letters in an address as in an `integrity`,
        // which adds padding. The longer name is the right one.
        let finder = AhoCorasick::builder()
            .match_kind(MatchKind::LeftmostLongest)
            .build(&names)
            .expect("the names of a site");
        let marks = |text: &[u8]| -> Vec<Mark> {
            let found = finder.find_iter(text);
            found
                .map(|at| (at.start(), at.pattern().as_usize()))
                .collect()
        };
        let regions = (site.regions.as_ref())
            .map_or_else(Vec::new, |regions| marks(regions.to_string().as_bytes()));
        let found = each(files, |path, bytes| (marks(path.as_bytes()), marks(bytes)));
        let held: BTreeSet<usize> = (found.iter())
            .flat_map(|(path, text)| path.iter().chain(text))
            .chain(&regions)
            .map(|(_, name)| *name)
            .collect();
        for own in &mut own {
            if !own.iter().any(|name| held.contains(name)) {
                own.clear();
            }
        }
        let chunks = (chunks.into_iter())
            .filter(|(name, _)| held.contains(name))
            .map(|(_, path)| path.clone())
            .collect();

        let needs: Vec<BTreeSet<usize>> = (found.iter().enumerate())
            .map(|(file, (path, text))| {
                let owners = path
                    .iter()
                    .chain(text)
                    .filter_map(|(_, name)| owners.get(name));
                owners.copied().filter(|owner| *owner != file).collect()
            })
            .collect();
        let mut order = Vec::new();
        let mut seen = vec![false; files.len()];
        for file in 0..files.len() {
            follow(file, &needs, &mut seen, &mut order);
        }
        let mut changes = vec![false; files.len()];
        for &file in &order {
            let (path, text) = &found[file];
            changes[file] = path.iter().chain(text).any(|(_, name)| *name <= INPUTS)
                || needs[file].iter().any(|need| changes[*need]);
        }
        let rows = (files.keys().zip(digests)).zip(found.into_iter().zip(own));
        let mut links: Vec<_> = rows
            .map(|((path, digest), ((path_marks, marks), own))| {
                let path = path.clone();
                Some(Link {
                    path,
                    digest,
                    marks,
                    path_marks,
                    own,
                })
            })
            .collect();
        let files = (order.into_iter())
            .filter(|file| changes[*file])
            .filter_map(|file| links[file].take())
            .collect();
        Self {
            names,
            files,
            regions,
            chunks,
        }
    }

    /// Give the site the module's new `entry` and the new digest of the `inputs`. Returns how many
    /// files changed.
    pub(super) fn readdress(&self, site: &mut Prepared, entry: &str, inputs: &str) -> usize {
        let files = &mut site.files;
        let mut new = vec![None; self.names.len()];
        for (row, name) in [(ENTRY, entry), (INPUTS, inputs)] {
            new[row] = (self.names[row] != name).then(|| name.to_owned());
        }
        let mut changed = 0;
        for link in &self.files {
            let text = files
                .get(&link.path)
                .expect("a file of the site that was read");
            let Some(bytes) = replaced(text, &link.marks, &self.names, &new) else {
                continue;
            };
            if !link.own.is_empty() {
                let own = names(&link.path, &link.digest, &Sha256::digest(&bytes).into());
                for (row, name) in link.own.iter().zip(own) {
                    new[*row] = Some(name);
                }
            }
            files.remove(&link.path);
            let path = replaced(link.path.as_bytes(), &link.path_marks, &self.names, &new)
                .unwrap_or_else(|| link.path.clone().into());
            files.insert(String::from_utf8(path).expect("an ASCII digest"), bytes);
            changed += 1;
        }
        if let Some(regions) = &mut site.regions {
            let text = regions.to_string();
            if let Some(text) = replaced(text.as_bytes(), &self.regions, &self.names, &new) {
                *regions = serde_json::from_slice(&text).expect("new digests in a JSON string");
            }
        }
        changed
    }
}

/// The result of `work` for each file, in order, with the files spread over the processors.
fn each<T: Send>(files: &Files, work: impl Fn(&str, &[u8]) -> T + Sync) -> Vec<T> {
    let files: Vec<_> = files.iter().collect();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    std::thread::scope(|scope| {
        let parts: Vec<_> = (files.chunks(files.len().div_ceil(threads).max(1)))
            .map(|part| {
                let work = &work;
                scope.spawn(move || {
                    let results = part.iter().map(|(path, bytes)| work(path, bytes));
                    results.collect::<Vec<_>>()
                })
            })
            .collect();
        let parts = parts.into_iter();
        parts
            .flat_map(|part| part.join().expect("a scan of the site"))
            .collect()
    })
}

/// The names of a site, each once.
#[derive(Default)]
struct Rows {
    names: Vec<String>,
    places: HashMap<String, usize>,
}

impl Rows {
    fn add(&mut self, name: String) -> usize {
        *self.places.entry(name).or_insert_with_key(|name| {
            self.names.push(name.clone());
            self.names.len() - 1
        })
    }
}

/// Put `file` into `order` after the files that it needs. No file can hold its own digest, so the
/// needs have no cycle.
fn follow(file: usize, needs: &[BTreeSet<usize>], seen: &mut [bool], order: &mut Vec<usize>) {
    if !std::mem::replace(&mut seen[file], true) {
        for &need in &needs[file] {
            follow(need, needs, seen, order);
        }
        order.push(file);
    }
}
