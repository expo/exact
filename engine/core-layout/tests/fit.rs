//! A container whose parent sizes it to its content fits its children instead of
//! taking the full available width.
use exact_core::{
    layout_seam::{Constraints, LayoutKind},
    style_ir::{
        Align, Display, FlexDirection, Selector, StyleIr, StyleOperand, StylePropId, StyleRule,
        StyleSite, StyleValue,
    },
    CoreSession,
};

fn rule(property: StylePropId, value: StyleValue) -> StyleRule {
    StyleRule {
        selector: Selector::default(),
        specificity: 0,
        order: 0,
        property,
        operand: StyleOperand::Value(value),
    }
}

fn site(rules: &[StyleRule]) -> StyleSite {
    StyleSite::new(StyleIr::compile(rules).unwrap())
}

/// Two 40x10 blocks inside a block container in a 200px flex column:
/// stretched (`align-items: stretch`) is 200px wide; fitted (`align-items: start`) is 40px wide.
fn check(fit_align: Align) -> Result<(), String> {
    for (align, expected_width) in [(Align::Stretch, 200 * 64), (fit_align, 40 * 64)] {
        let mut s = CoreSession::new(1);
        s.set_layout_factory(Some(exact_core_layout::driver_flex_without_inline));
        let outer = site(&[
            rule(StylePropId::DISPLAY, StyleValue::Display(Display::Flex)),
            rule(
                StylePropId::FLEX_DIRECTION,
                StyleValue::FlexDirection(FlexDirection::Column),
            ),
            rule(StylePropId::ALIGN, StyleValue::Align(align)),
            rule(StylePropId::WIDTH, StyleValue::Length(200 * 64)),
        ]);
        let item = site(&[
            rule(StylePropId::WIDTH, StyleValue::Length(40 * 64)),
            rule(StylePropId::HEIGHT, StyleValue::Length(10 * 64)),
        ]);
        let (box_id, c1, c2) = s
            .turn(|t| {
                let root = t.layout_node(
                    "",
                    None,
                    LayoutKind::Container,
                    Constraints::new(200 * 64, 120 * 64),
                    outer,
                )?;
                let box_id = t.layout_node(
                    "",
                    Some(root),
                    LayoutKind::Container,
                    Constraints::default(),
                    StyleSite::default(),
                )?;
                let c1 = t.layout_node(
                    "",
                    Some(box_id),
                    LayoutKind::Container,
                    Constraints::default(),
                    item.clone(),
                )?;
                let c2 = t.layout_node(
                    "",
                    Some(box_id),
                    LayoutKind::Container,
                    Constraints::default(),
                    item,
                )?;
                Ok((box_id, c1, c2))
            })
            .map_err(|e| format!("{e:?}"))?;
        let reader = s.reader();
        let w = reader.get(box_id).unwrap().layout.unwrap().rect.width;
        let ys = [
            reader.get(c1).unwrap().layout.unwrap().rect.y,
            reader.get(c2).unwrap().layout.unwrap().rect.y,
        ];
        if w != expected_width || ys != [0, 10 * 64] {
            return Err(format!(
                "align {align:?}: width {w} (expected {expected_width}), item tops {ys:?}"
            ));
        }
    }
    Ok(())
}

#[test]
fn a_box_without_a_definite_width_takes_its_contents_fit() {
    use Align::{Center, End, FlexEnd, FlexStart, Start};
    for align in [Center, Start, End, FlexStart, FlexEnd] {
        check(align).unwrap();
    }
}

/// Seed: stretching the fitted box to the full available width is refused.
#[test]
fn stretching_a_fitted_box_to_available_width_is_refused() {
    let err = check(Align::Stretch).unwrap_err();
    assert!(err.contains("expected 2560"), "{err}");
}

/// `appearance: auto` is the initial look of a control, so writing it changes no box.
#[test]
fn a_control_with_automatic_appearance_keeps_its_box() {
    use LayoutKind::{
        Checkbox, Color, Date, DateTimeLocal, Dates, File, Progress, ProgressBar, Range, Select,
        Stepper, Switch, Time,
    };
    const AUTO: StyleValue = StyleValue::Keyword(1);
    let padded = [
        rule(StylePropId::WIDTH, StyleValue::Length(90 * 64)),
        rule(StylePropId::PAD_LEFT, StyleValue::Length(12 * 64)),
        rule(StylePropId::PAD_TOP, StyleValue::Length(8 * 64)),
    ];
    for kind in [
        Checkbox,
        Switch,
        Select,
        Date,
        Dates,
        Time,
        DateTimeLocal,
        Color,
        File,
        Range,
        Stepper,
        Progress,
        ProgressBar,
    ] {
        for rows in [&padded[..0], &padded] {
            let automatic = [rows, &[rule(StylePropId::APPEARANCE, AUTO)]].concat();
            let sizes = [rows, &automatic].map(|rows| {
                let mut s = CoreSession::new(1);
                s.set_layout_factory(Some(exact_core_layout::driver_flex_without_inline));
                let space = Constraints::new(200 * 64, 120 * 64);
                let control = s
                    .turn(|t| {
                        let row = StyleSite::default();
                        let root = t.layout_node("", None, LayoutKind::Container, space, row)?;
                        let none = Constraints::default();
                        t.layout_node("", Some(root), kind, none, site(rows))
                    })
                    .unwrap();
                s.reader().get(control).unwrap().layout.unwrap().rect
            });
            assert_eq!(sizes[0], sizes[1], "{kind:?}");
        }
    }
}
