//! `backgroundMaterial` names the browser leaves out: the box keeps its own paint and layout.
use exact_core_plan::BindingKey as _;
use exact_kernel_style::PropId;

pub(crate) fn omitted_name(name: &str) -> bool {
    matches!(name, "glass" | "sidebar" | "none" | "progressive-blur")
}

/// Whether `binding` can only choose names the browser leaves out, or sets their blur radius.
pub(crate) fn omitted_binding(plan: &exact_plan::Plan, binding: &exact_plan::BindingsRow) -> bool {
    if binding.is_prop(PropId::ProgressiveBlurRadius) {
        return true;
    }
    let mut omitted = true;
    binding.is_prop(PropId::BackgroundMaterial)
        && exact_core_plan::closed_words(plan, binding, |name| omitted &= omitted_name(name))
        && omitted
}
