//! The runs of a text that have a background or a border of their own.
use crate::Roles;
use exact_scene::{Paint, Snapshot};

/// What lies under the letters of a run, in each line that it is in.
#[derive(Clone, Debug, PartialEq)]
pub struct RunBox {
    pub node: u32,
    pub paint: Paint,
    /// As those of a drawing.
    pub patterns: u32,
    pub roles: Roles,
    /// Where its words are from the corner of the text's box, in points, and whether the left and the
    /// right end are those of the run.
    pub pieces: Vec<([f32; 4], [bool; 2])>,
}

/// Those of a text. One is over those that it is in.
#[cfg(exact_tier2_text)]
pub(crate) fn runs(s: &Snapshot, node: u32) -> Vec<RunBox> {
    use crate::{patterns, roles};
    use exact_scene::{flag, run_boxes, GlyphLines};
    let Some((_, wire)) = s.row::<GlyphLines>(node) else {
        return vec![];
    };
    let run = |(node, pieces): run_boxes::Run| {
        let (paint, _) = s.row::<Paint>(node)?;
        let flags = s.item(node).map_or(0, |item| item.node.flags);
        let ends = match flags & flag::LAYOUTRTL {
            0 => [run_boxes::START, run_boxes::END],
            _ => [run_boxes::END, run_boxes::START],
        };
        let piece = |[left, top, width, height, has]: run_boxes::Piece| {
            let place = [left, top, width, height].map(|side| side as f32 / 64.);
            (place, ends.map(|end| has & end != 0))
        };
        Some(RunBox {
            node,
            paint: *paint,
            patterns: patterns(s, node),
            roles: roles(s, node),
            pieces: pieces.into_iter().map(piece).collect(),
        })
    };
    let runs = run_boxes::read(wire).unwrap_or_default();
    runs.into_iter().filter_map(run).collect()
}

#[cfg(not(exact_tier2_text))]
pub(crate) fn runs(_: &Snapshot, _: u32) -> Vec<RunBox> {
    vec![]
}
