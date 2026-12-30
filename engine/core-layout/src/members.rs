use super::*;

pub(super) fn set_member(set: &mut BTreeSet<SlotId>, slot: SlotId, present: bool) -> bool {
    if present {
        set.insert(slot)
    } else {
        set.remove(&slot)
    }
}

pub(super) fn slot_key(slot: SlotId) -> NodeKey {
    NodeKey {
        index: slot.slot,
        generation: slot.generation,
    }
}
