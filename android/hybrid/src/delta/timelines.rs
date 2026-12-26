//! The drag that each `animation-timeline` follows (LLP 1057.003 D4).
use exact_scene::motion::{decode_base64_wire, encode_base64_motion, names_timeline, WireTimeline};
use exact_scene::{KeyframeAnim, Snapshot};
use std::collections::BTreeMap;

/// The row of each box that follows a drag, with the source's node in place of the name's id.
/// A name with no single source in its scope leaves the source zero.
pub(super) fn followers(snapshot: &Snapshot) -> BTreeMap<u32, String> {
    let rows: BTreeMap<u32, _> = (snapshot.rows::<KeyframeAnim>().values())
        .filter(|(_, wire)| names_timeline(wire))
        .filter_map(|(row, wire)| {
            let motion = decode_base64_wire(wire).ok()?;
            Some((row.node, (motion.enter, motion.timeline?)))
        })
        .collect();
    let timeline = |node: u32| rows.get(&node).map(|(_, timeline)| timeline);
    let sets = |node, name| timeline(node).is_some_and(|t| t.source == name);
    let scopes = |node, name| {
        timeline(node).is_some_and(|t| t.scope.first() == Some(&0) || t.scope.contains(&name))
    };
    let up = |node| std::iter::successors(Some(node), |&at| snapshot.parent(at));
    // The nearest scope of a name keeps it from those further out.
    let mut exported = BTreeMap::<(u32, u32), Vec<u32>>::new();
    for (&node, (_, t)) in rows.iter().filter(|(_, (_, t))| t.source != 0) {
        if let Some(scope) = up(node).skip(1).find(|&at| scopes(at, t.source)) {
            exported.entry((scope, t.source)).or_default().push(node);
        }
    }
    let source = |node, name| {
        let at = up(node).find(|&at| sets(at, name) || scopes(at, name))?;
        if sets(at, name) {
            return Some(at);
        }
        match exported.get(&(at, name))?.as_slice() {
            &[only] => Some(only),
            _ => None,
        }
    };
    (rows.iter())
        .filter(|(_, (enter, t))| t.consumer != 0 && !enter.is_empty())
        .filter_map(|(&node, (enter, t))| {
            let source = source(node, t.consumer).unwrap_or(0);
            let bound = WireTimeline {
                source,
                horizontal: timeline(source).is_some_and(|t| t.horizontal),
                scope: Vec::new(),
                ..t.clone()
            };
            Some((node, encode_base64_motion(enter, &[], Some(&bound)).ok()?))
        })
        .collect()
}
