//! The design's `AccentColor` on the web: the accent of controls, links and fills.
use crate::{mode, plan::Plan, projection::styles};
use exact_kernel_style::StyleId;
use exact_plan::{BindingKind, BindingsRow, Code, StrId, Value};

/// Black or white on `--exact-accent`, whichever has the higher contrast ratio of WCAG 2.2. The two
/// are equal at a relative luminance, the Y of XYZ, of 0.179.
const INK: &str = "--exact-accent-text:color(from var(--exact-accent) xyz calc((.179 - y)*1e6) calc((.179 - y)*1e6) calc((.179 - y)*1e6));";

fn value(plan: &Plan) -> Option<StrId> {
    let mut roles = plan.theme.iter();
    let row = roles.find(|row| plan.str(row.role) == "AccentColor")?;
    Some(row.value)
}

/// The document's rules, empty for a design without an accent. A link keeps the design's accent
/// where an `accent-color` replaces it for the controls.
pub(crate) fn sheet(plan: &Plan, fragment: bool) -> Result<String, String> {
    let Some(accent) = value(plan) else {
        return Ok(String::new());
    };
    let binding = BindingsRow {
        kind: BindingKind::Style,
        id: StyleId::AccentColor as u16,
        expr: Code { offset: 0, len: 0 },
        written: true,
    };
    let (style, _) = mode::read(plan, &binding, &Value::str(plan.str(accent)), 0)?;
    let accent = styles::value(&style, StyleId::AccentColor, styles::Printer::Color, plan)?;
    let (root, page) = if fragment {
        (":scope", ":scope")
    } else {
        (":root", "html,body")
    };
    Ok(format!("{root}{{--exact-accent:{accent};--exact-linktext:var(--exact-accent);{INK}}}{page}{{accent-color:var(--exact-accent)}}"))
}

/// What a style declaration carries under a design with an accent. An `accent-color` hands its
/// colour to the fills below it. A `color-scheme` reads the accent again, because an
/// inherited `accent-color` holds the side of `light-dark()` that the scheme around it chose.
pub(crate) fn beside(plan: &Plan, id: StyleId, declaration: &str) -> String {
    if !matches!(id, StyleId::AccentColor | StyleId::ColorScheme) || value(plan).is_none() {
        return String::new();
    }
    if id == StyleId::ColorScheme {
        return "accent-color:var(--exact-accent,auto);".into();
    }
    match declaration
        .trim_start_matches("accent-color:")
        .trim_end_matches(';')
    {
        "auto" => "--exact-accent:initial;--exact-accent-text:initial;".into(),
        // A role drawn in the accent keeps the one around it, as does `unset`.
        value if value == "unset" || value.contains("--exact-accent") => String::new(),
        value => format!("--exact-accent:{value};{INK}"),
    }
}
