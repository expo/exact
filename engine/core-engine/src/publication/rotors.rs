//! A virtualized list offers matches even when its window contains none of them.
use super::*;
use core::fmt::Write;
use exact_core::scene_delta::TextNode;
use exact_core_plan::paint::Reader;

pub(super) fn project(core: &Reader<'_>, id: SlotId, value: String) -> String {
    let Some((index, children)) = core.indexed_rows(id) else {
        return value;
    };
    let mut lines = value.lines();
    let Some(name) = lines.next() else {
        return String::new();
    };
    let mut matches: Vec<_> = lines
        .filter_map(|key| {
            let raw = exact_location::decode_url(key, false);
            let pos = index.position(&format!("s:{raw}"))?;
            let top = index.prefix(pos)? + index.leading();
            Some((pos, top, key))
        })
        .collect();
    matches.sort_unstable_by_key(|m| m.0);
    matches.dedup_by_key(|m| m.0);

    // The first line distinguishes a window from a mounted row. The name and
    // keys are URI components so spaces, newlines and empty keys survive.
    let mut out = format!("\n{name}\n{}", index.len());
    for row in children {
        write!(out, " {}", row.map_or(0, |i| i + 1)).unwrap();
    }
    for (pos, top, key) in matches {
        // Keep a collapsed row's identity while measurement removes its scroll target.
        if index.height(pos) == Some(0.) {
            write!(out, "\n{pos} - {key}").unwrap();
        } else {
            write!(out, "\n{pos} {top} {key}").unwrap();
        }
    }
    out
}

pub(crate) fn windows<'a>(
    numbers: &'a NodeNumbers,
    last: &'a Projection,
) -> impl Iterator<Item = SlotId> + 'a {
    last.tables
        .sides
        .sparse
        .list_rotors
        .values()
        .filter(|(_, value)| value.starts_with('\n') && !value.starts_with("\n\n"))
        .filter_map(|(rotor, _)| numbers.id(rotor.node))
}

// An edit outside the window can move a match without changing the list box.
pub(crate) fn refresh(
    core: &Reader<'_>,
    numbers: &NodeNumbers,
    last: &Projection,
    changed: &mut Vec<TextNode>,
) {
    for id in windows(numbers, last).filter(|&id| core.rotor_changed(id)) {
        if let Err(at) = changed.binary_search_by_key(&id, |row| row.id) {
            if let Some(row) = core.reader().get(id) {
                changed.insert(at, row);
            }
        }
    }
}
