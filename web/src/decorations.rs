//! Paint the ranges that an app computes for the text of a field (LLP 1114.007).
//!
//! CSS declares each paint as a custom highlight, and the page's script moves the ranges.

use crate::events::Template;
use crate::plan::Plan;
use crate::projection::{props, styles};
use exact_kernel_style::{style, PropId, StyleId, StyleTable, TextDecorationLine};
use exact_plan_kernel_helpers::bridge;
use sha2::{Digest, Sha256};

pub(crate) fn used(plan: &Plan) -> bool {
    crate::plan::has_prop(plan.view_bindings(), PropId::Decorations)
}

/// The highlight of each layer that a name of `table` paints, as a script reads them. The page
/// gets the rule of each highlight.
pub(crate) fn paints(
    plan: &Plan,
    census: &mut crate::census::Census,
    site: usize,
    table: &str,
) -> Result<String, String> {
    let node = plan.node(exact_plan::NodesId(site as u32));
    if !props::has_prop(plan, site, PropId::Value)
        || !crate::events::handles(plan, &node, exact_plan::EventKind::Input)
    {
        return Err("Use `decorations` on a field with `value` and an `input` handler.".into());
    }
    let _profiles = style::profiled::declarations(
        (plan.profiles.iter()).map(|r| (plan.str(r.name), plan.str(r.src), plan.str(r.intent))),
    );
    let _theme = style::theme::bind(&bridge::theme_table(plan));
    let table = StyleTable::decode(table).map_err(|e| format!("decorations: {e}"))?;
    let mut rules = plan.facts.part_rules.borrow_mut();
    let mut out = String::from("{");
    for name in table.names() {
        let style = table.get(name).expect("a listed name");
        if style.text_shadow.shadow().is_some() {
            return Err(format!("A field cannot draw the `text-shadow` of its `decorations`. Remove it from `decoration {name}`."));
        }
        let mut colour = |id| {
            census.paired_paint |= styles::paired_value(style.get(id));
            styles::value(style, id, styles::Printer::Color, plan)
        };
        let mut layers = String::new();
        let mut layer = |key: char, declaration: String| {
            let digest = format!("{:x}", Sha256::digest(&declaration));
            let highlight = &digest[..8];
            rules.insert(format!("::highlight(exact-{highlight}){{{declaration}}}"));
            layers.push_str(&format!("{key}:'{highlight}',"));
        };
        let ink = style.mask.has(StyleId::TextColor);
        if ink {
            layer('c', format!("color:{}", colour(StyleId::TextColor)?));
        }
        if style.mask.has(StyleId::BackgroundColor) {
            let id = match style.background_color {
                Some(_) => StyleId::BackgroundColor,
                None if ink => StyleId::TextColor,
                None => return Err(format!("`background-color=\"currentcolor\"` needs an explicit `color` on `decoration {name}`. Use a literal colour or a `light-dark` pair.")),
            };
            layer('b', format!("background-color:{}", colour(id)?));
        }
        let line = style.text_decoration_line;
        let has = |one| line == one || line == TextDecorationLine::UnderlineLineThrough;
        for (key, one, value) in [
            ('u', TextDecorationLine::Underline, "underline"),
            ('s', TextDecorationLine::LineThrough, "line-through"),
        ] {
            if has(one) {
                layer(key, format!("text-decoration-line:{value}"));
            }
        }
        out.push_str(&format!("{}:{{{layers}}},", crate::resource::quote(name)));
    }
    Ok(out + "}")
}

pub(crate) fn emit(plan: &Plan, js: &mut String) {
    js.push_if(used(plan), include_str!("decorations.js"));
}
