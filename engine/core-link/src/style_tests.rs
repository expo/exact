use super::*;

#[test]
fn grouped_symbol_metrics_follow_the_apple_host_and_fixed_theme() {
    use exact_kernel_style::{style::roles, StyleId};
    use exact_plan::{builder::PlanBuilder, BindingKind, Code};
    let binding = BindingsRow {
        kind: BindingKind::Style,
        id: StyleId::TextColor as u16,
        expr: Code { offset: 0, len: 0 },
        written: false,
    };
    let plan = PlanBuilder::new(0, 0).finish().unwrap();
    let mut override_plan = PlanBuilder::new(0, 0);
    override_plan.theme_token("brand.ink", "AccentColor", "#123456", 0, &[]);
    let themed = override_plan.finish().unwrap();
    let ink = |decl| match decl {
        Some(Declaration::Set(v)) => v,
        _ => panic!("expected a symbol colour"),
    };
    let label = ink(ios_literal(&plan, &binding, &Value::str("-exact-label")));
    for name in [
        "-exact-grouped-symbol-tint",
        "-exact-grouped-checkmark-tint",
    ] {
        let value = Value::str(name);
        let ios = |p| ink(metric_literal_colours(p, &binding, &value, Column::Web));
        assert_eq!(
            ios(&plan),
            StyleValue::ColorRole(roles::role("AccentColor").unwrap() + 1)
        );
        assert_eq!(ios(&themed), StyleValue::ColorPair([0x123456ff; 2]));
        assert_eq!(
            ink(appkit_metric(&plan, &binding, &value, Column::Web)),
            label
        );
    }
}

#[test]
fn lower_rem_and_em_match_property_sign_and_acceptance_rules() {
    use exact_core::style_ir::{StylePropId as P, StyleValue as V};
    use exact_kernel_style::{style::relative::Unit, StyleId, StyleProps};

    let lower_relative = |p: P, k: StyleId, unit: Unit, n: f32| {
        let mut patch = StyleProps::default();
        patch.mask.set(k);
        patch.relative.put(k, Some((unit, n)));
        box_values::lower(p, k, &patch, &Value::str(""))
    };

    for (p, k) in [
        (P::WIDTH, StyleId::Width),
        (P::HEIGHT, StyleId::Height),
        (P::MIN_WIDTH, StyleId::MinWidth),
        (P::MAX_HEIGHT, StyleId::MaxHeight),
        (P::FLEX_BASIS, StyleId::FlexBasis),
        (P::PAD_LEFT, StyleId::PaddingLeft),
        (P::ROW_GAP, StyleId::RowGap),
        (P::COLUMN_GAP, StyleId::ColumnGap),
        (P::SCROLL_PADDING[0], StyleId::ScrollPaddingTop),
    ] {
        assert_eq!(
            lower_relative(p, k, Unit::Rem, 2.5),
            Some(V::Rem(2.5f32.to_bits())),
            "{p:?}"
        );
        assert_eq!(
            lower_relative(p, k, Unit::Rem, 0.0),
            Some(V::Rem(0.0f32.to_bits())),
            "{p:?}"
        );
        assert_eq!(
            lower_relative(p, k, Unit::Em, 1.25),
            Some(V::Em(1.25f32.to_bits())),
            "{p:?}"
        );
        for bad in [-0.25f32, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(lower_relative(p, k, Unit::Rem, bad), None, "{p:?} {bad}");
            assert_eq!(lower_relative(p, k, Unit::Em, bad), None, "{p:?} {bad}");
        }
    }

    for (p, k) in [
        (P::MARGIN_TOP, StyleId::MarginTop),
        (P::TOP, StyleId::Top),
        (P::LEFT, StyleId::Left),
        (P::SCROLL_MARGIN[0], StyleId::ScrollMarginTop),
    ] {
        for n in [-0.25f32, 0.0, 1.5] {
            assert_eq!(
                lower_relative(p, k, Unit::Rem, n),
                Some(V::Rem(n.to_bits())),
                "{p:?} {n}"
            );
            assert_eq!(
                lower_relative(p, k, Unit::Em, n),
                Some(V::Em(n.to_bits())),
                "{p:?} {n}"
            );
        }
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(lower_relative(p, k, Unit::Rem, bad), None, "{p:?} {bad}");
            assert_eq!(lower_relative(p, k, Unit::Em, bad), None, "{p:?} {bad}");
        }
    }

    assert_eq!(
        lower_relative(
            P::BORDER_WIDTH_TOP,
            StyleId::BorderWidthTop,
            Unit::Rem,
            0.25
        ),
        None
    );
    assert_eq!(
        lower_relative(P::BORDER_WIDTH_TOP, StyleId::BorderWidthTop, Unit::Em, 0.25),
        None
    );
    assert_eq!(
        lower_relative(
            P::BORDER_WIDTH_TOP,
            StyleId::BorderWidthTop,
            Unit::Hairline,
            1.0
        ),
        Some(V::Hairline)
    );
}

#[test]
fn oklch_forma_tokens_resolve_across_paint_text_placeholder_fill_and_shadow() {
    use exact_kernel_style::StyleId;
    use exact_plan::{builder::PlanBuilder, BindingKind, Code};

    let mut builder = PlanBuilder::new(0, 0);
    builder.theme_token(
        "divider",
        "",
        "light-dark(oklch(0.8 0.015 295), oklch(0.45 0.01 295))",
        0,
        &[],
    );
    let plan = builder.finish().unwrap();
    let bind = |id: StyleId| BindingsRow {
        kind: BindingKind::Style,
        id: id as u16,
        expr: Code { offset: 0, len: 0 },
        written: true,
    };
    let token = Value::str("divider");

    assert!(
        matches!(
            ios_literal(&plan, &bind(StyleId::BackgroundColor), &token),
            Some(Declaration::Paint(_))
        ),
        "oklch Forma token must resolve for background-color"
    );
    assert!(
        matches!(
            ios_literal(&plan, &bind(StyleId::TextColor), &token),
            Some(Declaration::Set(StyleValue::ColorPair(_)))
        ),
        "oklch Forma token must resolve for color"
    );
    assert!(
        matches!(
            ios_literal(&plan, &bind(StyleId::PlaceholderColor), &token),
            Some(Declaration::PlaceholderColour(_))
        ),
        "oklch Forma token must resolve for placeholder-color"
    );
    assert!(
        matches!(
            ios_literal(&plan, &bind(StyleId::Fill), &token),
            Some(Declaration::Paint(_))
        ),
        "oklch Forma token must resolve for SVG fill"
    );
    assert!(
        matches!(
            ios_literal(&plan, &bind(StyleId::TintColor), &token),
            Some(Declaration::Paint(_))
        ),
        "oklch Forma token must resolve for tint-color"
    );
    assert!(
        matches!(
            ios_literal(&plan, &bind(StyleId::BoxShadow), &Value::str("0 0 0 1px divider")),
            Some(Declaration::Shadows(_))
        ),
        "oklch Forma token must resolve in box-shadow"
    );
    assert!(
        matches!(
            ios_literal(
                &plan,
                &bind(StyleId::BackgroundImage),
                &Value::str("linear-gradient(transparent, divider)")
            ),
            Some(Declaration::Gradient(Some(_)))
        ),
        "oklch Forma token must resolve in linear-gradient"
    );
    let hard_stop = ios_literal(
        &plan,
        &bind(StyleId::BackgroundImage),
        &Value::str("linear-gradient(oklch(0.9 0.05 295) 0% 50%, oklch(0.3 0.05 295) 50% 100%)"),
    );
    match hard_stop {
        Some(Declaration::Gradient(Some(grad))) => {
            let ramp = &grad.ramps[0];
            assert!(
                ramp.windows(2).any(|w| w[0][0] == w[1][0] && w[0][1] != w[1][1]),
                "downsampled oklch gradient must preserve same-position hard-stop transitions"
            );
        }
        other => panic!("expected downsampled hard-stop gradient, got {other:?}"),
    }
}
