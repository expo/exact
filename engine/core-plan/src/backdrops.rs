//! What a dialog's `::backdrop` block asks for. The compiler keeps its literals under reserved keys
//! of the dialog's dataset.
use alloc::string::String;
use exact_core_eval::native_props::string_property;
use exact_plan::Plan;
#[cfg(not(exact_core_no_std))]
use {
    crate::{node_bindings, vocab::PropId, BindingKey},
    exact_plan::{NodesRow, Opcode, StrId},
};

pub(crate) const COLOR: &str = "exact-backdrop-color";
pub(crate) const FILTER: &str = "exact-backdrop-filter";

/// A dialog's backdrop without any other dataset entries.
#[cfg(not(exact_core_no_std))]
pub fn only_block(plan: &Plan, node: &NodesRow) -> bool {
    crate::sites::dialog_block(plan, node)
        && crate::page_motion::only_keys(plan, node, [COLOR, FILTER])
}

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
    plan.nodes.iter().any(|node| has_backdrop(plan, &node))
}

#[cfg(not(exact_core_no_std))]
fn has_backdrop(plan: &Plan, node: &NodesRow) -> bool {
    crate::sites::dialog_block(plan, node)
        && [COLOR, FILTER]
            .iter()
            .any(|key| crate::presentation::may_have_dataset_key(plan, node, key))
}

/// The colour in a dialog's `::backdrop` block as written, inside `None` for a dialog without one.
#[cfg(not(exact_core_no_std))]
pub fn declared(plan: &Plan, node: &NodesRow) -> Option<Option<String>> {
    has_backdrop(plan, node).then(|| value(plan, node, COLOR))
}

/// A positive radius needs a painter that can filter the page.
#[cfg(not(exact_core_no_std))]
pub fn has_blur(plan: &Plan) -> bool {
    plan.nodes.iter().any(|node| {
        crate::sites::dialog_block(plan, &node)
            && radius(value(plan, &node, FILTER).as_deref()) > 0.
    })
}

#[cfg(not(exact_core_no_std))]
fn value(plan: &Plan, node: &NodesRow, key: &str) -> Option<String> {
    use exact_plan::bytecode::instructions_of;
    let dataset = node_bindings(plan, node).find(|b| b.is_prop(PropId::Dataset))?;
    if let Some(json) = crate::native_tables::literal_string(plan, dataset.expr) {
        return string_property(json, key);
    }
    // The value is a literal of this code, and other keys can hold the same text.
    let mut texts = instructions_of(plan.code_at(dataset.expr))
        .flatten()
        .filter(|op| op.op == Opcode::Str)
        .map(|op| plan.str(StrId(op.args[0] as u32)));
    texts
        .find(|text| crate::presentation::is_dataset_value(plan, node, key, text))
        .map(str::to_owned)
}

pub(crate) fn colour<'a>(plan: &'a Plan, text: &'a str) -> Option<&'a str> {
    if crate::theme::entry(plan, text).is_some() {
        crate::theme_colour_with(plan, text, |_| true)
    } else {
        Some(text.trim())
    }
}

/// A fixed host needs the lookup only for a backdrop naming one of its colours.
#[cfg(not(exact_core_no_std))]
pub fn names_colour(plan: &Plan, host: &str) -> bool {
    plan.nodes.iter().any(|node| {
        declared(plan, &node).flatten().is_some_and(|text| {
            colour(plan, &text)
                .and_then(|css| crate::platform_name(css, host))
                .is_some()
        })
    })
}

fn pair(css: &str) -> Option<[u32; 2]> {
    crate::colour_text(crate::platform_fallback(css).unwrap_or(css))
}

/// Every host needs the fallback, even one that can look up a class colour or an asset.
pub fn backdrop_color(plan: &Plan, text: &str) -> Option<[u32; 2]> {
    pair(colour(plan, text)?)
}

/// The backdrop in a dialog's dataset.
pub fn backdrop(plan: &Plan, dataset: &str) -> Option<Backdrop> {
    read(plan, dataset, |backdrop, _| backdrop)
}

/// Keep the name with the panel so its view can resolve the colour again when its appearance changes.
pub fn named_backdrop(
    plan: &Plan,
    dataset: &str,
    host: &str,
) -> Option<(Backdrop, Option<String>)> {
    read(plan, dataset, |backdrop, css| {
        let name = css
            .and_then(|value| crate::platform_name(value, host))
            .map(String::from);
        (backdrop, name)
    })
}

fn read<T>(
    plan: &Plan,
    dataset: &str,
    finish: impl FnOnce(Backdrop, Option<&str>) -> T,
) -> Option<T> {
    let color = string_property(dataset, COLOR);
    let filter = string_property(dataset, FILTER);
    if color.is_none() && filter.is_none() {
        return None;
    }
    let css = color.as_deref().and_then(|text| colour(plan, text));
    let backdrop = Backdrop {
        color: css.and_then(pair),
        blur: radius(filter.as_deref()),
    };
    Some(finish(backdrop, css))
}

fn radius(filter: Option<&str>) -> f32 {
    filter
        .and_then(|filter| {
            let radius = filter.strip_prefix("blur(")?.strip_suffix("px)")?;
            exact_num::parse_f64(radius).ok()
        })
        .unwrap_or(0.) as f32
}
