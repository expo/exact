//! What a dialog's `::backdrop` block asks for. The compiler keeps its literals under reserved keys
//! of the dialog's dataset.
use exact_core_eval::native_props::string_property;
use exact_plan::Plan;

const COLOR: &str = "exact-backdrop-color";
const FILTER: &str = "exact-backdrop-filter";

/// The layer between an open dialog and the page behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Backdrop {
    /// The light and the dark RGBA value, or `None` for the dimming of the host.
    pub color: Option<[u32; 2]>,
    /// The radius of the blur under the colour, in CSS pixels.
    pub blur: f32,
}

/// Whether a dialog of this plan has a `::backdrop` block.
#[cfg(not(exact_core_no_std))]
pub fn has_backdrops(plan: &Plan) -> bool {
    plan.nodes.iter().any(|node| {
        crate::sites::dialog_block(plan, &node)
            && [COLOR, FILTER]
                .iter()
                .any(|key| crate::presentation::may_have_dataset_key(plan, &node, key))
    })
}

/// The colour as a host reads it: an sRGB colour, a `light-dark()` pair of them, or a token for one.
pub fn backdrop_color(plan: &Plan, text: &str) -> Option<[u32; 2]> {
    let css = if crate::theme::entry(plan, text).is_some() {
        crate::theme_colour_with(plan, text, |_| true)?
    } else {
        text
    };
    crate::colour_text(css)
}

/// The backdrop in a dialog's dataset.
pub fn backdrop(plan: &Plan, dataset: &str) -> Option<Backdrop> {
    let color = string_property(dataset, COLOR);
    let filter = string_property(dataset, FILTER);
    if color.is_none() && filter.is_none() {
        return None;
    }
    let radius = filter.as_deref().and_then(|filter| {
        let radius = filter.strip_prefix("blur(")?.strip_suffix("px)")?;
        exact_num::parse_f64(radius).ok()
    });
    Some(Backdrop {
        color: color.and_then(|text| backdrop_color(plan, &text)),
        blur: radius.unwrap_or(0.) as f32,
    })
}
