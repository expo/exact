//! The lines of a scene's texts, each decoded once.
use crate::{QuickMap, quick::Quick};
use exact_painted::{Part, Read, read_part};
use exact_scene::{
    Snapshot,
    exgl::{ExglDocument, decode_base64},
};
use std::{cell::RefCell, sync::Arc};

/// After how many reads the lines that none of them had are forgotten.
const KEPT: u32 = 256;

/// Reads scene after scene, and keeps the lines of the texts, most of which stay as they are.
#[derive(Default)]
pub struct Texts {
    known: RefCell<QuickMap<u32, Known>>,
    reads: u32,
}

struct Known {
    /// The name of the lines as the scene has them.
    name: u64,
    lines: Arc<ExglDocument>,
    /// The last read that had them.
    read: u32,
}

impl Texts {
    /// As [`read_part`].
    pub fn read(&mut self, scene: &Snapshot, part: Part) -> Result<Read, String> {
        self.reads = self.reads.wrapping_add(1);
        let lines = |node: u32, wire: &str| self.lines(node, wire);
        let lines = Some(&lines as _);
        let read = read_part(scene, Part { lines, ..part });
        self.forget();
        read
    }

    fn lines(&self, node: u32, wire: &str) -> Result<Arc<ExglDocument>, &'static str> {
        let (name, mut known) = (Quick::of(wire), self.known.borrow_mut());
        if let Some(kept) = known.get_mut(&node).filter(|kept| kept.name == name) {
            kept.read = self.reads;
            return Ok(kept.lines.clone());
        }
        let lines = Arc::new(decode_base64(wire)?);
        let kept = Known {
            name,
            lines: lines.clone(),
            read: self.reads,
        };
        known.insert(node, kept);
        Ok(lines)
    }

    fn forget(&mut self) {
        if self.reads.is_multiple_of(KEPT) {
            let known = self.known.get_mut();
            known.retain(|_, kept| self.reads.wrapping_sub(kept.read) < KEPT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exact_scene::exgl::{encode_base64, encode_v3};

    #[test]
    fn a_text_is_decoded_again_only_when_it_has_changed() {
        let wire = |text: &str| {
            let document = ExglDocument {
                source_text: text.into(),
                ..ExglDocument::default()
            };
            encode_base64(&encode_v3(&document))
        };
        let (one, two) = (wire("one"), wire("two"));
        let mut texts = Texts::default();
        let first = texts.lines(1, &one).unwrap();
        assert_eq!(first.source_text, "one");
        assert!(Arc::ptr_eq(&first, &texts.lines(1, &one).unwrap()));
        assert_eq!(texts.lines(1, &two).unwrap().source_text, "two");
        assert_eq!(texts.lines(2, &one).unwrap().source_text, "one");
        assert!(texts.lines(2, "?").is_err());

        // Only the second is read from now on.
        for read in 1..=KEPT {
            texts.reads = read;
            texts.lines(2, &one).unwrap();
            texts.forget();
        }
        assert!(texts.known.get_mut().keys().eq([&2]));
    }
}
