use super::*;

fn attr(name: &str, value: Expr) -> Attr {
    Attr {
        name: name.into(),
        value,
        span: Span::default(),
        written: true,
    }
}

fn lit(value: &str) -> Expr {
    Expr::Str(value.into(), Span::default())
}

#[test]
fn a_class_choice_agrees_on_a_list_style_with_its_words() {
    let arm = |style: &str| [attr("listStyle", lit(style))];
    let agree = |a: &str, b: &str| crate::grouped::grouped_choice(&[], &arm(a), &arm(b)).unwrap();
    assert!(agree("grouped compact", "grouped compact"));
    assert!(!agree("grouped compact", "grouped"));
    assert!(!agree("plain", "plain readable"));
}

#[test]
fn default_axes_follows_computed_vertical_overflow() {
    let cond = Expr::Ident("wide".into(), Span::default());
    let both_clipped = Expr::Ternary(
        Box::new(cond.clone()),
        Box::new(lit("hidden")),
        Box::new(lit("clip")),
        Span::default(),
    );
    let mixed = Expr::Ternary(
        Box::new(cond),
        Box::new(lit("hidden")),
        Box::new(lit("auto")),
        Span::default(),
    );
    assert!(default_axes(&[], &[]));
    assert!(default_axes(&[attr("overflow-x", lit("hidden"))], &[]));
    assert!(default_axes(&[attr("overflow-y", lit("auto"))], &[]));
    assert!(default_axes(&[attr("overflow-x", both_clipped)], &[]));
    assert!(default_axes(
        &[
            attr("overflow-x", lit("scroll")),
            attr("overflow", lit("hidden auto")),
        ],
        &[]
    ));
    assert!(default_axes(
        &[attr("overflow-x", lit("hidden"))],
        &[attr("overflow", lit("auto"))],
    ));
    assert!(!default_axes(&[attr("overflow-y", lit("hidden"))], &[]));
    assert!(!default_axes(&[attr("overflow", lit("hidden"))], &[]));
    assert!(!default_axes(&[attr("overflow-x", mixed)], &[]));
    assert!(!default_axes(
        &[attr("overflow-x", lit("auto"))],
        &[attr("overflow", lit("hidden auto"))],
    ));
}

#[test]
fn a_shorthand_splits_only_beside_a_longhand_of_its_state() {
    let padding = attr("padding", lit("7px"));
    for (name, rows) in [
        ("padding-top", 4),
        (":hover padding-top", 1),
        ("margin-top", 1),
    ] {
        let other = attr(name, lit("4px"));
        let all = [&padding, &other].map(|a| {
            let state = state_of(&a.name).map(|(state, _)| state);
            (a.name.as_str(), state, crate::anatomy::rows_of(a))
        });
        let split = by_row(std::slice::from_ref(&padding), &all, &[], false);
        assert_eq!(split.len(), rows, "{name}");
    }
}
