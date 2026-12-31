//! Leaves an item that does not match out of a marked list (LLP 1016.005).
use super::{Mismatch, ReplyDecodeErr, ReplyWriter, Shape};
use ibex_vm::Vm;

/// How far the realm's roots and the reply were before an item.
#[derive(Clone, Copy)]
pub(super) struct Place {
    roots: usize,
    bytes: usize,
    rows: usize,
}

impl Place {
    pub(super) fn of(vm: &Vm, out: &ReplyWriter) -> Self {
        Self {
            roots: vm.roots.handles.len(),
            bytes: out.out.len(),
            rows: out.rows.as_ref().map_or(0, |rows| rows.kept()),
        }
    }
}

/// Report the length of a marked list before its items are read, because a fault in one of them
/// ends the reading.
pub(super) fn received(item: &Shape, len: usize) -> u32 {
    if let Some(list) = item.skipped() {
        list.received(len);
    }
    len as u32
}

/// Whether the list leaves out the item that failed. Then nothing that it wrote stays.
pub(super) fn leave_out(
    vm: &mut Vm,
    out: &mut ReplyWriter,
    item: &Shape,
    (at, error): (usize, &ReplyDecodeErr),
    before: Place,
) -> bool {
    let (Some(list), ReplyDecodeErr::Shape(why)) = (item.skipped(), error) else {
        return false;
    };
    if why.limit {
        return false;
    }
    list.leave_out(at, || why.to_string());
    vm.pop_roots(before.roots);
    out.out.truncate(before.bytes);
    if let Some(reuse) = out.rows.as_mut() {
        // The remembered rows inside the item have no bytes any more.
        reuse.forget_bytes(before.rows);
    }
    true
}

/// Refuse a list over its maximum before it leaves any item out.
pub(super) fn check_length(shape: Option<&Shape>, len: usize) -> Result<(), ReplyDecodeErr> {
    Ok(shape
        .map_or(Ok(()), |shape| shape.admits_items(len))
        .map_err(Mismatch::limit)?)
}

/// Refuse the string written at `start` when it is outside the enum that `shape` declares.
pub(super) fn check_text(
    shape: Option<&Shape>,
    out: &ReplyWriter,
    start: usize,
) -> Result<(), ReplyDecodeErr> {
    // A tag and a length come before the text.
    let text = std::str::from_utf8(&out.out[start + 5..]).unwrap_or_default();
    Ok(shape
        .map_or(Ok(()), |shape| shape.admits_text(text))
        .map_err(Mismatch::new)?)
}
