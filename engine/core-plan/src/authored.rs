//! What an authored test admits when no host is there to show or perform it.
//! The plan starts, the construct has no effect, and a step that would observe it says so.
use crate::support::{Lower, VISIBILITY_ID};
use crate::{Admission, ColumnLink, Links};
use exact_core::scene_delta::columns::Kind;

/// The column that carries `visibility` in an authored test. Style ordinals share their
/// numbers with properties, so the high bit keeps the two apart.
pub const VISIBILITY_COLUMN: u16 = 0x8000 | VISIBILITY_ID;

pub(crate) const VISIBILITY: Lower = Lower::Column(VISIBILITY_COLUMN, Kind::Str);

/// Styles of a list or its rows that the core mounts and may place wrongly.
const LIST_BOXES: [&str; 14] = [
    "list.collapsing-margin",
    "list.content-alignment",
    "list.eager-cross-size",
    "list.percentage-box",
    "list.root-direction",
    "list.root-inset",
    "list.row-flex-basis",
    "list.row-image",
    "list.row-margin",
    "list.row-percentage-height",
    "list.row-percentage-inset",
    "list.row-position",
    "list.scroll-overflow",
    "list.window-flex-percentage-height",
];

/// A construct that asks a host to paint, measure, play or show something. A malformed
/// plan, a provider that these links lack and a list the core cannot mount are refused.
fn inert(key: &str) -> bool {
    const FAMILIES: [&str; 11] = [
        "style.",
        "value.style.",
        "value.prop.",
        "style-binding.",
        "command.",
        "handlers.",
        "node.",
        "prop.",
        "layout.",
        "animation.",
        "background-image.",
    ];
    const KEYS: [&str; 6] = [
        "stdlib.rangeFrame",
        "resources.transient",
        "nodes.boot-budget",
        "table.sounds",
        "regions.style-binding.computed",
        "navigation.tab-panel-role",
    ];
    !key.ends_with("-unlinked")
        && (KEYS.contains(&key)
            || LIST_BOXES.contains(&key)
            || FAMILIES.iter().any(|family| key.starts_with(family)))
}

/// Whether the core can place a box wrongly once a test ignores this construct.
pub fn places_boxes(key: &str) -> bool {
    let style = key
        .strip_prefix("value.")
        .unwrap_or(key)
        .strip_prefix("style.")
        .and_then(crate::vocab::StyleId::from_name);
    style.is_some_and(|style| style.affects_layout())
        || key.starts_with("layout.")
        || LIST_BOXES.contains(&key)
        || key.ends_with("style-binding.computed")
        || key == "style-binding.duplicate-computed"
}

impl Links {
    /// Whether these links run an authored test that ignores what only a host does.
    pub fn authored(&self) -> bool {
        self.columns.is_some_and(ColumnLink::authored)
    }

    pub(crate) fn drop_inert(&self, admission: &mut Admission) {
        if self.authored() {
            admission.missing.retain(|key, _| !inert(key));
        }
    }
}
