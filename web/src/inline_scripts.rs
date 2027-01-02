//! The scripts that release documents hold inline, apart from the documents until they are
//! written. Many documents have the same script, and in a large app it is most of each.
use crate::css_sheet::{offset, Offsets};
use crate::route_documents::Modules;
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

pub(crate) type Files = BTreeMap<String, Vec<u8>>;

/// The different scripts of one publication. Its workers share them.
#[derive(Default)]
pub(crate) struct Pool(Mutex<Vec<Arc<String>>>);

impl Pool {
    /// The first script with this text.
    pub(crate) fn share(&self, script: Arc<String>) -> Arc<String> {
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let same = (known.iter()).find(|known| Arc::ptr_eq(known, &script) || **known == script);
        if let Some(same) = same {
            return same.clone();
        }
        known.push(script.clone());
        script
    }

    /// Lets go of the scripts that no document has.
    pub(crate) fn clear(&self) {
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        known.clear();
    }
}

/// A script with its tags that stands outside its document.
pub(crate) struct Place {
    /// Where the script belongs in the document.
    pub(crate) at: usize,
    /// The script without the lines that are the document's own.
    pub(crate) script: Arc<String>,
    /// Each line of the document's own, such as its address, and its place in `script`.
    pub(crate) own: Vec<(usize, String)>,
}

impl Place {
    /// Leaves the texts of `own` out of what the document shares.
    pub(crate) fn new(at: usize, mut script: Arc<String>, own: &[String], pool: &Pool) -> Self {
        let found = own
            .iter()
            .filter_map(|text| Some((script.find(text)?, text.clone())));
        let mut own: Vec<_> = found.filter(|(_, text)| !text.is_empty()).collect();
        own.sort();
        let mut end = 0;
        own.retain(|(at, text)| {
            let apart = *at >= end;
            if apart {
                end = at + text.len();
            }
            apart
        });
        if !own.is_empty() {
            let mut rest = String::with_capacity(script.len());
            let mut from = 0;
            for (at, text) in &mut own {
                rest.push_str(&script[from..*at]);
                from = *at + text.len();
                *at = rest.len();
            }
            rest.push_str(&script[from..]);
            script = Arc::new(rest);
        }
        let script = pool.share(script);
        Self { at, script, own }
    }

    /// The script as its document has it, in parts.
    fn parts(&self) -> Vec<&str> {
        let mut parts = Vec::with_capacity(1 + 2 * self.own.len());
        let mut from = 0;
        for (at, text) in &self.own {
            parts.extend([&self.script[from..*at], text.as_str()]);
            from = *at;
        }
        parts.push(&self.script[from..]);
        parts
    }

    pub(crate) fn text(&self) -> Cow<'_, str> {
        match self.own.is_empty() {
            true => Cow::Borrowed(&self.script),
            false => Cow::Owned(self.parts().concat()),
        }
    }

    /// Puts `text` at `at` of the whole script, for this document alone.
    fn insert(&mut self, at: usize, text: &str) {
        let mut before = 0;
        let mut index = 0;
        for (place, own) in &mut self.own {
            let start = *place + before;
            if at < start {
                break;
            }
            if at <= start + own.len() {
                return own.insert_str(at - start, text);
            }
            before += own.len();
            index += 1;
        }
        self.own.insert(index, (at - before, text.to_owned()));
    }

    /// The styles of the shared script were resolved to `script`. `moved` holds the end of each
    /// before and after. Returns the same for the whole script.
    pub(crate) fn resolved(&mut self, script: Arc<String>, moved: &Offsets) -> Offsets {
        let shift = |at| {
            let own = self.own.iter().filter(|(place, _)| *place < at);
            own.map(|(_, text)| text.len()).sum::<usize>()
        };
        let whole = moved
            .iter()
            .map(|&(old, new)| (old + shift(old), new + shift(old)));
        let whole = whole.collect();
        for (at, _) in &mut self.own {
            *at = offset(moved, *at);
        }
        self.script = script;
        whole
    }

    pub(crate) fn len(&self) -> usize {
        let own: usize = self.own.iter().map(|(_, text)| text.len()).sum();
        self.script.len() + own
    }
}

/// The place of each script that stands outside its document, by file.
pub(crate) type Inline = BTreeMap<String, Place>;

/// The files of a publication as they are written.
#[derive(Clone, Copy)]
pub(crate) struct Site<'a> {
    files: &'a Files,
    inline: Option<&'a Inline>,
}

impl<'a> From<&'a Files> for Site<'a> {
    fn from(files: &'a Files) -> Self {
        let inline = None;
        Self { files, inline }
    }
}

impl<'a> Site<'a> {
    pub(crate) fn new(files: &'a Files, inline: &'a Inline) -> Self {
        let inline = Some(inline);
        Self { files, inline }
    }

    /// The files with their scripts left out, for a step that reads names or other files.
    pub(crate) fn files(self) -> &'a Files {
        self.files
    }

    fn place(self, file: &str) -> Option<&'a Place> {
        self.inline?.get(file)
    }

    /// The text before a script that stands outside, the script, and the text after it. Each
    /// holds whole elements. Without such a script the whole file comes first.
    pub(crate) fn around(self, file: &str) -> Option<(&'a [u8], Option<&'a Place>, &'a [u8])> {
        let bytes = self.files.get(file)?.as_slice();
        let place = self.place(file);
        let (before, after) = bytes.split_at(place.map_or(bytes.len(), |place| place.at));
        Some((before, place, after))
    }

    /// The bytes of the file, in parts.
    pub(crate) fn pieces(self, file: &str) -> Option<Vec<&'a [u8]>> {
        let (before, place, after) = self.around(file)?;
        let Some(place) = place else {
            return Some(vec![before]);
        };
        let mut pieces = vec![before];
        pieces.extend(place.parts().into_iter().map(str::as_bytes));
        pieces.push(after);
        Some(pieces)
    }

    /// The texts of a file to search, with a shared script first read for another file whole.
    pub(crate) fn reading(self, file: &str) -> Option<Vec<&'a [u8]>> {
        let (before, place, after) = self.around(file)?;
        let mut texts = vec![before, after];
        if let Some(place) = place {
            texts.push(place.script.as_bytes());
            texts.extend(place.own.iter().map(|(_, text)| text.as_bytes()));
        }
        Some(texts)
    }

    /// The whole file. Only a file whose script stands outside is copied for it.
    pub(crate) fn whole(self, file: &str) -> Option<Cow<'a, [u8]>> {
        if self.place(file).is_none() {
            return Some(Cow::Borrowed(self.files.get(file)?));
        }
        Some(Cow::Owned(self.pieces(file)?.concat()))
    }

    pub(crate) fn text(self, file: &str) -> Option<Cow<'a, str>> {
        Some(match self.whole(file)? {
            Cow::Borrowed(bytes) => Cow::Borrowed(std::str::from_utf8(bytes).ok()?),
            Cow::Owned(bytes) => Cow::Owned(String::from_utf8(bytes).ok()?),
        })
    }

    /// The SHA-256 of a listed file, in hexadecimal.
    pub(crate) fn digest(self, file: &str) -> String {
        let mut digest = Sha256::new();
        for piece in self.pieces(file).expect("a listed file") {
            digest.update(piece);
        }
        format!("{:x}", digest.finalize())
    }
}

/// Whether the scripts of a publication can stand outside its documents. The splits of regions and
/// of route templates, and server-driven views, read them in place.
pub(crate) fn part(census: &crate::census::Census) -> bool {
    #[cfg(test)]
    if census.publication_work.whole_scripts {
        return false;
    }
    !(census.split_regions || census.tx_split || census.sdui_document)
}

/// The bytes of the files in memory, with a script that documents share once.
pub(crate) fn held(files: &Files, inline: &Inline, modules: &Modules) -> usize {
    let own = inline.values().flat_map(|place| &place.own);
    let own: usize = own.map(|(_, text)| text.len()).sum();
    let scripts = inline.values().map(|place| &place.script);
    let scripts = scripts.chain(modules.values());
    let scripts: BTreeMap<_, _> = scripts.map(|s| (Arc::as_ptr(s), s.len())).collect();
    files.values().map(Vec::len).sum::<usize>() + own + scripts.values().sum::<usize>()
}

/// Puts `text` into the finished document at `at`, which counts the script.
pub(crate) fn insert(files: &mut Files, inline: &mut Inline, file: &str, at: usize, text: &str) {
    let bytes = files.get_mut(file).expect("a published document exists");
    let mut at = at;
    if let Some(place) = inline.get_mut(file) {
        let end = place.at + place.len();
        if at <= place.at {
            place.at += text.len();
        } else if at < end {
            return place.insert(at - place.at, text);
        } else {
            at -= place.len();
        }
    }
    bytes.splice(at..at, text.bytes());
}

/// Puts every script back into its document.
#[cfg(test)]
pub(crate) fn join(files: &mut Files, inline: &mut Inline) {
    for (file, place) in std::mem::take(inline) {
        let bytes = files.get_mut(&file).expect("a published document exists");
        bytes.splice(place.at..place.at, place.text().bytes());
    }
}

/// What a step found in each shared script, so that it reads a script once for all documents.
pub(crate) struct Read<T>(BTreeMap<(*const u8, usize), T>);

impl<T> Default for Read<T> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<T: Clone> Read<T> {
    /// `script` must stay in memory as long as `self`.
    pub(crate) fn once(&mut self, script: &[u8], read: impl FnOnce() -> T) -> T {
        let place = (script.as_ptr(), script.len());
        self.0.entry(place).or_insert_with(read).clone()
    }
}

#[cfg(test)]
#[path = "inline_scripts_tests.rs"]
mod tests;
