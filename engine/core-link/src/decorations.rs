//! Compile the scoped declarations once. The editor never parses CSS.
use super::style;
use exact_core_plan::{handles, node_bindings, BindingKey};
use exact_kernel_style::{ColorValue, PropId, StyleId, StyleTable};
use exact_plan::{EventKind, Plan};
use std::{collections::BTreeSet, fmt::Write};

pub(super) fn columns(plan: &Plan, panels: bool) -> Result<String, String> {
    let mut tables = BTreeSet::new();
    for node in plan.nodes.iter() {
        let prop = |id| node_bindings(plan, &node).find(|b| b.is_prop(id));
        if prop(PropId::Decorations).is_none() {
            continue;
        }
        if prop(PropId::Value).is_none() || !handles(plan, &node, EventKind::Input) {
            return Err(
                "Use `decorations` on a plain textarea with `value` and an `input` handler.".into(),
            );
        }
        tables.insert(
            prop(PropId::DecorationStyles)
                .and_then(|b| b.direct_text(plan))
                .ok_or("Recompile the field to include its decorations table.")?,
        );
    }
    let pair = |colour: ColorValue| {
        match colour {
            ColorValue::Role(id) => style::resolve_role_pair(plan, id),
            ColorValue::Wide(_) | ColorValue::Platform(_) => style::literal_pair(colour.fallback()),
            other => style::literal_pair(other),
        }
        .ok_or("Use a literal colour or light-dark pair for decorations.")
    };
    let _theme = style::theme_batch::bind(plan);
    let mut rows = String::new();
    for table in tables {
        let styles = StyleTable::decode(table).map_err(|e| format!("decorations: {e}"))?;
        for name in styles.names() {
            let style = styles.get(name).unwrap();
            if style.mask.has(StyleId::TextShadow) {
                return Err(format!("iOS decorations cannot draw `text-shadow`. Remove it from `decoration {name}`."));
            }
            let mut paint = [0u32; 5];
            if style.mask.has(StyleId::TextColor) {
                paint[0] |= 1;
                paint[1..3].copy_from_slice(&pair(style.text_color)?);
            }
            if style.mask.has(StyleId::BackgroundColor) {
                paint[0] |= 2;
                paint[3..].copy_from_slice(&pair(style.background_color.unwrap_or_default())?);
            }
            if style.mask.has(StyleId::TextDecorationLine) {
                paint[0] |= 4 | (style.text_decoration_line as u32) << 3;
            }
            writeln!(rows, "({table:?}, {name:?}) => Some({paint:?}),").unwrap();
        }
    }
    let base = if panels { "TAB_COLUMNS" } else { "COLUMNS" };
    Ok(format!("Some(&exact_core_plan::ColumnLink {{ decoration: |table, name| match (table, name) {{ {rows} _ => None }}, ..exact_core_plan::{base} }})"))
}
