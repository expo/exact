//! The values of a plan whose bindings are all literals.
use crate::{
    vocab::{PropId, StyleId},
    BindingKey,
};
use exact_plan::{BindingsRow, Plan, Value};

/// Whether a style or a property of the plan computes its value. The content of a text has no
/// set of values that a check could ask for.
pub fn computes_values(p: &Plan) -> bool {
    p.bindings
        .iter()
        .any(|b| !b.is_prop(PropId::Text) && crate::binding_literal_value(p, &b).is_none())
}

/// Whether a choice may have the same value in each of its arms.
pub(super) fn one_result(b: &BindingsRow, allow_identical_arms: bool) -> bool {
    allow_identical_arms
        || crate::paint::rotates(b)
        || b.is_style(StyleId::BackgroundImage)
        || b.is_style(StyleId::PositionArea)
        || b.is_style(StyleId::PressHaptic)
        || b.is_style(StyleId::Filter)
}

/// What [`values`](super::domain::values) answers for a literal. A computed value, which only
/// another plan can bring, has no known values.
pub(super) fn value(p: &Plan, b: &BindingsRow, allow_identical_arms: bool) -> Option<Value> {
    (one_result(b, allow_identical_arms) || b.is_style(StyleId::Transition))
        .then(|| crate::binding_literal_value(p, b))?
        .filter(|value| !matches!(value, Value::Bool(_)))
}

#[cfg(test)]
use exact_plan::BindingKind;

#[test]
fn a_literal_has_the_values_that_the_full_reader_finds() {
    let literals = "component App:\n  view:\n    column margin-left=-2 opacity=0.5 color=\"#112233\" inert=true:\n      text \"A\"\n";
    let p = contract::compile(literals).unwrap();
    assert!(!computes_values(&p));
    let mut answered = 0;
    for literal in p.bindings.iter() {
        // Each literal under every style and property.
        for (kind, id) in [BindingKind::Style, BindingKind::Prop]
            .into_iter()
            .flat_map(|kind| (0..512).map(move |id| (kind, id)))
        {
            let b = BindingsRow {
                kind,
                id,
                ..literal
            };
            for identical in [false, true] {
                let mut full = Vec::new();
                let found = super::domain::values::<{ u32::MAX }, true>(
                    &p,
                    &b,
                    None,
                    identical,
                    true,
                    |v| {
                        full.push(v);
                        Some(())
                    },
                );
                let fixed = value(&p, &b, identical).map(|v| vec![v]);
                assert_eq!(fixed, found.map(|()| full), "{kind:?} {id} {identical}");
                answered += usize::from(fixed.is_some());
            }
        }
    }
    assert!(answered > 0);
    let computed = "component App:\n  state on = true\n  view:\n    view opacity=(on ? 1 : 0)\n";
    let p = contract::compile(computed).unwrap();
    assert!(computes_values(&p));
    assert_eq!(value(&p, &p.bindings.get(0).unwrap(), true), None);
    let text = "component App:\n  state name = \"A\"\n  view:\n    text name\n";
    assert!(!computes_values(&contract::compile(text).unwrap()));
}
