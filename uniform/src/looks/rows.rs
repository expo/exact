//! What the scene's rows of `:hover`, which are also those of `:focus-visible` and `:active` on some
//! hosts, change of a page.
use super::{Look, Other, State};
use exact_scene::{HoverFeedback, Snapshot, motion::hover_flag as flag};

/// What `:hover` changes in a scene. `role` gives the colours of a role of the system's.
pub fn hovered(scene: &Snapshot, role: impl Fn(u32) -> Option<[u32; 2]>) -> Vec<Look> {
    let rows = scene.rows::<HoverFeedback>().values();
    rows.flat_map(|(row, _)| Look::of(scene, State::Over, row.node, row, &role))
        .collect()
}

impl Look {
    /// What `row` says of a node for a state. `role` gives the colours of a role of the system's. What has
    /// a role without any stays as it is.
    pub fn of(
        scene: &Snapshot,
        state: State,
        node: u32,
        row: &HoverFeedback,
        role: impl Fn(u32) -> Option<[u32; 2]>,
    ) -> Vec<Self> {
        let above = |up: u32| {
            let around = std::iter::successors(Some(node), |&node| scene.parent(node));
            around.into_iter().nth(up as usize)
        };
        let colour = |colours, of: u32| match of & 255 {
            0 => Some(colours),
            of => role(of),
        };
        let has = |bit| row.flags & bit != 0;
        let ink = colour([row.ink_light, row.ink_dark], row.roles >> 8);
        let sides = [
            [row.top_light, row.top_dark],
            [row.right_light, row.right_dark],
            [row.bottom_light, row.bottom_dark],
            [row.left_light, row.left_dark],
        ];
        let mut looks = vec![];
        let mut add = |up, other: Option<Other>| {
            looks.extend(above(up).zip(other).map(|(element, other)| Self {
                node,
                state,
                element,
                other,
            }));
        };
        if has(flag::HAS_OPACITY) {
            add(row.up, Some(Other::Opacity(row.opacity)));
        }
        if has(flag::HAS_SCALE) {
            add(row.up, Some(Other::Scale([row.scale_x, row.scale_y])));
        }
        if has(flag::HAS_BG) {
            let colour = colour([row.bg_light, row.bg_dark], row.roles);
            add(row.up, colour.map(Other::Background));
        }
        for (shift, up) in [
            (flag::HAS_SIDE_SHIFT, row.up),
            (flag::INK_SIDE_SHIFT, row.ink_up),
        ] {
            let mut left = row.flags >> shift & 15;
            while left != 0 {
                let own = |side: u32| match shift == flag::INK_SIDE_SHIFT {
                    true => ink,
                    false => colour(sides[side as usize], row.border_roles >> (8 * side)),
                };
                let first = own(left.trailing_zeros());
                let alike = (0..4).filter(|side| left >> side & 1 != 0 && own(*side) == first);
                let alike = alike.fold(0, |all, side| all | 1 << side);
                left &= !alike;
                add(up, first.map(|colour| Other::Border(alike as u8, colour)));
            }
        }
        if has(flag::HAS_INK) {
            add(row.ink_up, ink.map(Other::Ink));
        }
        if has(flag::TINT_INK) {
            add(row.ink_up, ink.map(Other::Tint));
        }
        looks
    }
}
