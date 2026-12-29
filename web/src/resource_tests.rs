mod sources_tests {
    use crate as exact_static_web;
    include!("../tests/sources.rs");
}

mod requests_tests {
    use crate as exact_static_web;
    include!("../tests/sources-requests.rs");
}

mod status_tests {
    use crate as exact_static_web;
    include!("../tests/sources-status.rs");
}

mod item_tests {
    use crate as exact_static_web;
    include!("../tests/source_state.rs");
}

#[test]
fn empty_dynamic_binding_skips_cache_and_work_counter() {
    let compiled =
        contract::compile("component App:\n  state label = \"a\"\n  view:\n    text label\n")
            .unwrap();
    let plan = super::Plan::new(&compiled);
    plan.facts.binding_graph.set(true);
    let mut census = crate::census::Census::default();
    census.development = true;
    let value = crate::bindings::value(
        &plan,
        plan.bindings.iter().next().unwrap().expr,
        &super::Scope::default(),
        exact_plan::BindingsId(0),
        String::new(),
        &mut census,
    )
    .unwrap();
    assert_eq!(value, "");
}

#[test]
fn empty_conditional_arms_leave_no_rows() {
    use super::*;
    let compiled = contract::compile("component App:\n  view:\n    text \"a\"\n").unwrap();
    let plan = Plan::new(&compiled);
    let scope = Scope::default();
    let mut census = Census::default();
    census.development = true;
    for kind in [exact_plan::RegionKind::When, exact_plan::RegionKind::Match] {
        let row = view_arms::emit(
            &plan,
            &mut census,
            &scope,
            0,
            kind,
            "subject",
            |_| unreachable!(),
            "v",
            None,
            &[(Some("[]".into()), scope.clone()), (None, scope.clone())],
            None,
        )
        .unwrap();
        let view = View {
            plan: &plan,
            parent: None,
            arm: None,
            scope: &scope,
            split: false,
        };
        assert_eq!(
            finish(view, &mut census, vec![(0, row)], false).unwrap(),
            "[]"
        );
    }
}
