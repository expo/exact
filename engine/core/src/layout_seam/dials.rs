//! The boxes that read a colour which follows a dial of the design, and the step that reaches
//! them (LLP 1172.020 E10). A step moves nothing, so it visits no other box and lays out none.
use super::*;
use crate::{scene_delta::Properties, CoreSession, Turn};

/// The declaration mounted at a slot, with the one its row names, if its paint can read a dial.
pub type DialPaint = Box<dyn Fn(u32, Option<u32>) -> Option<u32>>;

#[derive(Default)]
pub(crate) struct Readers {
    paint: Option<DialPaint>,
    /// A bit a slot and a word a page of slots.
    marks: Vec<u64>,
}

/// What a row keeps: whether its paint can read a dial, whether it is marked, and in the
/// other bits a count of the steps that changed its paint, which its output shows.
const PAINTS: u8 = 1;
const MARKED: u8 = 2;
const STEP: u8 = 4;

impl LayoutRow {
    pub(super) fn dial_steps(&self) -> u8 {
        self.dial / STEP
    }
}

impl LayoutSeam {
    /// Mark the box if its paint can read a dial or its text colour is a token that follows one.
    pub(super) fn sync_dial(&mut self, id: SlotId, j: &mut TxnJournal) -> Result<(), CoreFault> {
        let row = self.row(id)?;
        let reads = row.dial & PAINTS != 0 || self.modes.dialled(row.style.get().ink);
        if reads != (row.dial & MARKED != 0) {
            self.mark_dial(id.slot, j)?;
            self.edit(id, j)?.dial ^= MARKED;
        }
        Ok(())
    }
    fn mark_dial(&mut self, slot: u32, j: &mut TxnJournal) -> Result<(), CoreFault> {
        let page = (slot / u64::BITS) as usize;
        let marks = &mut self.dials.get_or_insert_default().marks;
        if marks.len() <= page {
            marks.try_reserve(page + 1 - marks.len())?;
            marks.resize(page + 1, 0);
        }
        j.before_dial(slot)?;
        self.toggle_dial(slot);
        Ok(())
    }
    /// A mark and its undo are the one step.
    pub(crate) fn toggle_dial(&mut self, slot: u32) {
        let marks = self.dials.as_mut().map(|dials| &mut dials.marks);
        if let Some(word) = marks.and_then(|m| m.get_mut((slot / u64::BITS) as usize)) {
            *word ^= 1 << (slot % u64::BITS);
        }
    }
    pub(super) fn forget_dial(&mut self, id: SlotId, j: &mut TxnJournal) -> Result<(), CoreFault> {
        if self.row(id)?.dial & MARKED != 0 {
            self.mark_dial(id.slot, j)?;
        }
        Ok(())
    }
    fn dial_readers(&self) -> Vec<SlotId> {
        let marks = self.dials.as_deref().map_or(&[][..], |dials| &dials.marks);
        let mut readers = Vec::new();
        for (page, &word) in marks.iter().enumerate() {
            let mut marked = word;
            while marked != 0 {
                let slot = page as u32 * u64::BITS + marked.trailing_zeros();
                marked &= marked - 1;
                if let Some((generation, _)) = self.rows.rows.get(slot).and_then(Option::as_ref) {
                    readers.push(SlotId {
                        slot,
                        generation: *generation,
                    });
                }
            }
        }
        readers
    }
}

impl CoreSession {
    /// Link the declarations whose paint can read a dial, including repeated mounts.
    pub fn link_dial_paint(&mut self, paint: Option<DialPaint>) {
        if paint.is_some() || self.layout.dials.is_some() {
            self.layout.dials.get_or_insert_default().paint = paint;
        }
    }
}

impl Turn<'_> {
    pub(super) fn dial_paint(
        &mut self,
        id: SlotId,
        declaration: Option<u32>,
    ) -> Result<(), CoreFault> {
        let dials = self.session.layout.dials.as_deref();
        let Some(paint) = dials.and_then(|dials| dials.paint.as_ref()) else {
            return Ok(());
        };
        let reads = paint(id.slot, declaration).is_some();
        self.set_dial_paint(id, reads)
    }
    /// Update a live mount's subscription in the same turn as a design change.
    pub fn set_dial_paint(&mut self, id: SlotId, reads: bool) -> Result<(), CoreFault> {
        self.stage(|s| {
            let journal = &mut s.scratch.journal;
            if (s.layout.row(id)?.dial & PAINTS != 0) != reads {
                s.layout.edit(id, journal)?.dial ^= PAINTS;
                s.layout.sync_dial(id, journal)?;
            }
            Ok(())
        })
    }
    /// Show the design where its dials have the values of `modes`. `inks` tells the tokens
    /// whose text colour that changes. `paints` tells whether the paint of a declaration
    /// changes on a box with these properties, in this mode.
    pub fn set_dials(
        &mut self,
        modes: Modes,
        inks: impl Fn(u16) -> bool,
        paints: impl Fn(u32, &Properties, u8) -> bool,
    ) -> Result<(), CoreFault> {
        self.stage(|s| {
            let journal = &mut s.scratch.journal;
            let layout = &mut s.layout;
            journal.before_modes(core::mem::replace(&mut layout.modes, Box::new(modes)))?;
            layout.clear_mount_memo();
            let readers = layout.dial_readers();
            for &id in &readers {
                let ink = layout.row(id)?.style.get().ink;
                if ink != 0 && inks(ink) {
                    layout.restyle(id, journal, &mut s.layout_links.driver)?;
                }
            }
            for id in readers {
                let row = layout.row(id)?;
                if row.dial & PAINTS == 0 {
                    continue;
                }
                let mode = row.style.get().mode;
                let linked = layout
                    .dials
                    .as_deref()
                    .and_then(|dials| dials.paint.as_ref());
                let row = layout.parent(id)?.and_then(|p| s.keyed.get(p)?.row(id));
                let declared = row.and_then(|row| row.declaration());
                let Some(declaration) = linked.and_then(|paint| paint(id.slot, declared)) else {
                    continue;
                };
                // A row that the turn mounts or writes to is published for that.
                let node = s.nodes.get(id);
                if node.is_some_and(|(_, properties)| paints(declaration, properties, mode)) {
                    let row = layout.edit(id, journal)?;
                    row.dial = row.dial.wrapping_add(STEP);
                }
            }
            Ok(())
        })
    }
}
