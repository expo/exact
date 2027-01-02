//! Which boxes are elsewhere than the layout puts them, and how their corners curve.
use exact_scene::{motion::anim_flag, KeyframeAnim, Paint, Snapshot, Transform};

/// Whether the row of a box that stays in its place says only how its corners curve.
pub fn stays(row: &Transform) -> bool {
    row.continuous != 0 && row.touch_action == 0 && row.transitions == 0 && !moved(row)
}

/// The boxes that are elsewhere than the layout puts them, and those with an animation. One with only a
/// `transition` is in its place until it changes, and one with only an `-exact-exit-animation` until it leaves.
pub fn movers(s: &Snapshot) -> impl Iterator<Item = u32> + '_ {
    moving(s).map(|row| row.node).chain(animated(s))
}

fn animated(scene: &Snapshot) -> impl Iterator<Item = u32> + '_ {
    scene
        .rows::<KeyframeAnim>()
        .values()
        .filter_map(|(row, _)| plays(row).then_some(row.node))
}

fn moving(scene: &Snapshot) -> impl Iterator<Item = &Transform> {
    scene
        .rows::<Transform>()
        .values()
        .map(|(row, _)| row)
        .filter(|row| moved(row))
}

/// A leaf of the group the page can draw together. A playing animation always needs a surface.
pub fn page_group(scene: &Snapshot) -> Option<u32> {
    if animated(scene).next().is_some() {
        return None;
    }
    let translated = moving(scene).map(|row| scene.plain_offset(row).map(|_| row.node));
    siblings(scene, translated)
}

/// Let the surrounding part paint many translated siblings in the scene's order.
/// Keep the platform's layers for mixed content and interactive or named boxes.
pub fn together(
    scene: &Snapshot,
    host: exact_scene::Host,
    nodes: impl ExactSizeIterator<Item = u32>,
) -> bool {
    let translated = nodes.map(|node| {
        let (row, _) = scene.row::<Transform>(node)?;
        let plain = match host {
            exact_scene::Host::Painted => scene.plain_offset(row).is_some(),
            _ => scene.plain_leaf(node, host, [row.tx, row.ty]),
        };
        plain.then_some(node)
    });
    siblings(scene, translated).is_some()
}

fn siblings(scene: &Snapshot, mut nodes: impl Iterator<Item = Option<u32>>) -> Option<u32> {
    use exact_scene::{flag, Authored, Effect, Gesture, Kind, Label, Material};
    const MINIMUM: usize = 100;
    if nodes.size_hint().1.is_some_and(|n| n < MINIMUM) || !scene.rows::<Gesture>().is_empty() {
        return None;
    }
    let first = nodes.next().flatten()?;
    let parent = scene.parent(first)?;
    let mut count = 1;
    for node in nodes {
        if scene.parent(node?) != Some(parent) {
            return None;
        }
        count += 1;
    }
    let plain = |&node: &u32| {
        scene.item(node).is_some_and(|i| {
            i.children.is_empty()
                && i.node.kind == Kind::Box as u32
                && i.node.flags & (flag::FOCUSABLE | flag::PRESSABLE | flag::EDITABLE) == 0
        }) && scene.row::<Paint>(node).is_some()
            && scene.row::<Label>(node).is_none()
            && scene.row::<Authored>(node).is_none()
            && scene.row::<Material>(node).is_none()
            && scene.row::<Effect>(node).is_none()
    };
    (count >= MINIMUM && scene.item(parent)?.children.iter().all(plain)).then_some(first)
}

/// Whether an animation moves a box while it is on the page.
pub(crate) fn plays(row: &KeyframeAnim) -> bool {
    row.flags & anim_flag::HAS_ENTER != 0
}

/// Whether a box is elsewhere than the layout puts it. The row of one that is not says how it goes there.
pub(crate) fn moved(row: &Transform) -> bool {
    let by = [row.tx, row.ty, row.tx_pct, row.ty_pct, row.tz, row.angle];
    let moved = by != [0.; 6] || [row.scale, row.scale_y] != [1.; 2];
    #[cfg(exact_box_transforms)]
    let moved = moved || row.has_list != 0;
    moved
}

/// The paint with negative radii if the corners are continuous.
pub(crate) fn curved(s: &Snapshot, mut paint: Paint) -> Paint {
    let radii = [
        &mut paint.top_left_x,
        &mut paint.top_left_y,
        &mut paint.top_right_x,
        &mut paint.top_right_y,
        &mut paint.bottom_right_x,
        &mut paint.bottom_right_y,
        &mut paint.bottom_left_x,
        &mut paint.bottom_left_y,
    ];
    if radii.iter().any(|radius| **radius > 0.) {
        let row = s.row::<Transform>(paint.node);
        if row.is_some_and(|(row, _)| row.continuous != 0) {
            radii.into_iter().for_each(|radius| *radius = -*radius);
        }
    }
    paint
}
