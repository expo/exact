//! The calculations a job stores for its boxes. Equal calculations share one id, so a box
//! restyled with the length it has is unchanged. A calculation made in a turn is held until
//! the turn commits, and after that by the box fields that use it.
use super::TxnUndo;
use crate::no_std_collections::{DefaultHasher, HashMap};
#[cfg(exact_core_no_std)]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
use crate::*;
use core::hash::{Hash, Hasher};
use hashbrown::HashTable;

#[derive(Debug, Default)]
pub(crate) struct Owners {
    ids: HashTable<CalcId>,
    records: HashMap<CalcId, Record>,
    /// The places of released calculations, by the entries each has room for.
    spare: HashMap<usize, Vec<CalcId>>,
}

#[derive(Debug)]
struct Record {
    hash: u64,
    len: usize,
    users: usize,
}

/// What a turn did to a calculation's users.
#[derive(Clone, Copy)]
pub(crate) enum Use {
    Stored { appended: bool },
    Attached,
    Detached,
}

/// Bits, since the sign of a zero divisor decides a quotient.
fn bits(e: &CalcExpression) -> (u64, u64, AuthoredPercentage) {
    (e.px.to_bits(), e.fraction.to_bits(), e.percent)
}

impl Owners {
    /// The id of the entries from `added` on, and how they were stored if no equal
    /// calculation was.
    fn intern(
        &mut self,
        entries: &mut Vec<CalcExpression>,
        added: CalcId,
    ) -> (CalcId, Option<Use>) {
        let start = added.0 as usize;
        let (stored, value) = entries.split_at(start);
        let len = value.len();
        let mut hasher = DefaultHasher::new();
        value.iter().for_each(|e| bits(e).hash(&mut hasher));
        let hash = hasher.finish();
        let equal = |id: &CalcId| {
            let at = id.0 as usize;
            self.records[id].len == len
                && stored[at..at + len]
                    .iter()
                    .map(bits)
                    .eq(value.iter().map(bits))
        };
        if let Some(&id) = self.ids.find(hash, equal) {
            entries.truncate(start);
            return (id, None);
        }
        let reused = self.spare.get_mut(&len).and_then(Vec::pop);
        let id = reused.unwrap_or(added);
        if reused.is_some() {
            entries.copy_within(start.., id.0 as usize);
            entries.truncate(start);
        }
        let users = 0;
        self.records.insert(id, Record { hash, len, users });
        let records = &self.records;
        self.ids.insert_unique(hash, id, |id| records[id].hash);
        let appended = reused.is_none();
        (id, Some(Use::Stored { appended }))
    }

    /// The id of the last user's calculation, once it has none.
    fn detach(&mut self, id: CalcId) -> Option<Record> {
        let record = self.records.get_mut(&id)?;
        record.users -= 1;
        if record.users != 0 {
            return None;
        }
        let record = self.records.remove(&id)?;
        if let Ok(entry) = self.ids.find_entry(record.hash, |&other| other == id) {
            entry.remove();
        }
        Some(record)
    }

    pub(super) fn state_text(&self, out: &mut impl core::fmt::Write) {
        let mut records: Vec<_> = self.records.iter().collect();
        records.sort_unstable_by_key(|(id, _)| id.0);
        let mut spare: Vec<_> = self
            .spare
            .iter()
            .filter(|(_, ids)| !ids.is_empty())
            .collect();
        spare.sort_unstable_by_key(|(len, _)| **len);
        if !records.is_empty() || !spare.is_empty() {
            let _ = writeln!(out, "calculation users {records:?} spare {spare:?}");
        }
    }
}

impl CalcTable {
    /// Ends one use, as the commit or the rollback of its turn reads it.
    pub(super) fn end_use(&mut self, id: CalcId, change: Use, commit: bool) {
        let ends = match change {
            Use::Stored { .. } => true,
            Use::Attached => !commit,
            Use::Detached => commit,
        };
        let Some(owners) = self.owners.as_mut().filter(|_| ends) else {
            return;
        };
        let Some(record) = owners.detach(id) else {
            return;
        };
        let root = self.adjustment(id).0;
        let start = id.0 as usize;
        if !commit && matches!(change, Use::Stored { appended: true }) {
            self.expressions.truncate(start);
        } else {
            self.expressions[start..start + record.len].fill(CalcExpression::default());
            let owners = self.owners.as_mut().unwrap();
            owners.spare.entry(record.len).or_default().push(id);
        }
        // An adjusted comparison is a user of the comparison it adjusts.
        if root != id {
            self.end_use(root, Use::Detached, true);
        }
    }
}

impl LayoutJob {
    /// The id to use for `added`, the calculation last put into the table. One made outside
    /// a turn is kept as long as the job.
    pub(super) fn interned(&mut self, added: CalcId) -> CalcId {
        let calc = &mut self.tree.calc;
        let owners = calc.owners.get_or_insert_with(Default::default);
        let (id, stored) = owners.intern(&mut calc.expressions, added);
        let in_turn = self.state.txn.active;
        if stored.is_some() || !in_turn {
            owners.records.get_mut(&id).unwrap().users += 1;
        }
        let Some(stored) = stored else {
            return id;
        };
        let root = calc.adjustment(id).0;
        if root != id {
            if let Some(record) = calc.owners.as_mut().unwrap().records.get_mut(&root) {
                record.users += 1;
            }
        }
        if in_turn {
            // The turn is no longer one of leaf posts alone, each with its one record.
            self.state.txn.other_dirty = true;
            self.state.txn.undo.push(TxnUndo::Calculation(id, stored));
        }
        id
    }

    /// Records that the lengths `visit` reads begin or stop using their calculations. The
    /// turn's end releases those left without a user.
    #[inline]
    pub(super) fn use_calculations(
        &mut self,
        change: Use,
        visit: impl FnOnce(&SimpleTree, &mut dyn FnMut(LengthValue)),
    ) {
        if !self.state.txn.active {
            return;
        }
        let Some(mut owners) = self.tree.calc.owners.take() else {
            return;
        };
        let undo = &mut self.state.txn.undo;
        visit(&self.tree, &mut |value| {
            let LengthValue::Calc(id) = value else {
                return;
            };
            if let Some(record) = owners.records.get_mut(&id) {
                record.users += usize::from(matches!(change, Use::Attached));
                undo.push(TxnUndo::Calculation(id, change));
            }
        });
        self.tree.calc.owners = Some(owners);
    }
}

#[cfg(test)]
#[path = "calculations_tests.rs"]
mod tests;
