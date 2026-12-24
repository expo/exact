//! The viewport policy a document states before it has layout.
use crate::expr::{lower, Scope};
use crate::plan::Plan;
use exact_kernel_style::PropId;

/// The viewport tag's values after the width and scale. `document_fit` is the app's own
/// choice for standalone documents. It stands in for a fit that the root computes at
/// runtime, and every fit known at build time must agree with it.
pub(crate) fn viewport_meta(
    plan: &Plan,
    fragment: bool,
    document_fit: Option<&str>,
) -> Result<String, (usize, String)> {
    let root = plan.nodes.iter().position(|node| node.parent.is_none());
    let mut content = String::new();
    for (prop, name, choices) in [
        (
            PropId::ViewportFit,
            "viewport-fit",
            ["auto", "contain", "cover"],
        ),
        (
            PropId::InteractiveWidget,
            "interactive-widget",
            ["resizes-content", "resizes-visual", "overlays-content"],
        ),
    ] {
        if fragment && prop == PropId::ViewportFit {
            continue;
        }
        let fit = document_fit.filter(|_| prop == PropId::ViewportFit);
        let mut selected = fit.map(str::to_owned);
        for (site, node) in plan.nodes.iter().enumerate() {
            for binding in crate::plan::bindings(plan, &node).filter(|binding| {
                binding.kind == exact_plan::BindingKind::Prop && binding.id == prop as u16
            }) {
                if prop == PropId::InteractiveWidget && (fragment || root != Some(site)) {
                    return Err((
                        site,
                        format!("{name} belongs on the first root of a standalone document"),
                    ));
                }
                let value = match fit {
                    // Evaluate, since a development build prints a derive as a read.
                    Some(fit) => match crate::bindings::constant_value(plan, binding.expr) {
                        Some(value) => value.as_str().map(str::to_owned),
                        None => (root == Some(site)).then(|| fit.to_owned()),
                    },
                    None => lower(plan, binding.expr, &Scope::default())
                        .ok()
                        .and_then(|value| serde_json::from_str(&value).ok()),
                }
                .ok_or_else(|| (site, format!("{name} needs constant document metadata")))?;
                if !choices.contains(&value.as_str())
                    || selected.as_ref().is_some_and(|old| old != &value)
                {
                    return Err((
                        site,
                        format!(
                            "{name} conflicts or has an invalid value {value:?}; choose one of {}",
                            choices.join(", ")
                        ),
                    ));
                }
                selected = Some(value);
            }
        }
        if let Some(value) = selected {
            content.push_str(&format!(",{name}={value}"));
        }
    }
    Ok(content)
}
