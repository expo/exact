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
pub fn has_backdrops(plan: &Plan) -> bool {
    let named = |s: &str| s.contains(COLOR) || s.contains(FILTER);
    plan.strings.iter().any(|s| named(s))
}

/// The colour as a host reads it: an sRGB colour, a `light-dark()` pair of them, or a token for one.
pub fn backdrop_color(plan: &Plan, text: &str) -> Option<[u32; 2]> {
    let token = crate::theme_colour_with(plan, text, |css| crate::colour_text(css).is_some());
    crate::colour_text(token.unwrap_or(text))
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
