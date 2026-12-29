//! The only column that is not fixed, and what the others leave it.
use super::support::{own_minimum, signed_h_margin};
use crate::tracks::{unit, Breadth, Track};
use exact_layout::*;

/// The room for the only column that is not fixed, in a grid of a given width. The column gets
/// that room, or its content's width if that is less, whatever its minimums are within the room
/// (CSS Grid 2 §12.5, §12.6).
pub(super) fn room_for_only_column(
    cols: &[Track],
    gap: LayoutUnit,
    width: LayoutUnit,
) -> Option<LayoutUnit> {
    let mut room = i64::from(width.raw()) + i64::from(gap.raw());
    let mut automatic = 0;
    for col in cols {
        room -= i64::from(gap.raw());
        match (col.min, col.max) {
            (_, Breadth::Auto) => automatic += 1,
            (_, Breadth::Fixed(_)) if col.limit() == col.base => {
                room -= i64::from(col.base.raw());
            }
            _ => return None,
        }
    }
    (automatic == 1).then(|| unit(room.max(0)))
}

/// Whether an automatic column that stretches is as wide as `room`, the room for it, whatever the
/// item contains. The column takes the room beside narrow content and beside wide (CSS Grid 2
/// §12.6, §12.8). Only an item's minimum contribution can widen it further (§12.5), and this one's
/// follows from its own sizes (§6.6).
pub(super) fn leaves_room(item: &BoxStyle, room: LayoutUnit, calc: &CalcTable) -> bool {
    if item.size[0].is_auto() && item.automatic_content_minimum(0) {
        return false;
    }
    let minimum = own_minimum(item, calc).flatten();
    let minimum = minimum.zip(signed_h_margin(item, calc));
    minimum.is_some_and(|(width, margin)| width + margin <= room)
}
