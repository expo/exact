use super::{family::draws_family, Report, OVERFLOW};
use exact_core_plan::{result_literals, AdmissionSite};
use exact_plan::{BindingsRow, Value};
use exact_schema::{NodeType, StyleId};

/// Layout, which the shared engine computes, and boxes, on any element.
pub(super) const ANY: &[StyleId] = {
    use StyleId::*;
    &[
        Mode,
        TouchCallout,
        Width,
        Height,
        MinWidth,
        MinHeight,
        MaxWidth,
        MaxHeight,
        AspectRatio,
        BoxSizing,
        PaddingTop,
        PaddingRight,
        PaddingBottom,
        PaddingLeft,
        PaddingInlineStart,
        PaddingInlineEnd,
        MarginTop,
        MarginRight,
        MarginBottom,
        MarginLeft,
        MarginInlineStart,
        MarginInlineEnd,
        Display,
        Direction,
        FlexDirection,
        FlexWrap,
        FlexGrow,
        FlexShrink,
        FlexBasis,
        JustifyContent,
        AlignItems,
        AlignSelf,
        Order,
        RowGap,
        ColumnGap,
        GridTemplateColumns,
        GridTemplateRows,
        PositionType,
        Top,
        Right,
        Bottom,
        Left,
        InsetInlineStart,
        InsetInlineEnd,
        ZIndex,
        OverflowX,
        OverflowY,
        ScrollMarginTop,
        ScrollMarginRight,
        ScrollMarginBottom,
        ScrollMarginLeft,
        ScrollSnapAlign,
        BackgroundColor,
        Opacity,
        Scale,
        Translate,
        TranslatePercent,
        TranslateZ,
        Rotate,
        RotateAxis,
        Transform,
        TransformOrigin,
        // Each change shows at once, which `none` asks for.
        Transition,
        BorderWidthTop,
        BorderWidthRight,
        BorderWidthBottom,
        BorderWidthLeft,
        BorderStyleTop,
        BorderStyleRight,
        BorderStyleBottom,
        BorderStyleLeft,
        BorderColorTop,
        BorderColorRight,
        BorderColorBottom,
        BorderColorLeft,
        BorderRadiusTopLeft,
        BorderRadiusTopRight,
        BorderRadiusBottomLeft,
        BorderRadiusBottomRight,
        CornerShape,
        // Inherited, so any box can set them for the text inside it.
        FontFamily,
        FontSize,
        FontWeight,
        FontStyle,
        FontVariantNumeric,
        LetterSpacing,
        LineHeight,
        TextAlign,
        TextColor,
        WhiteSpace,
        TextWrapStyle,
        OverflowWrap,
        // CSS leaves hyphenation to the platform's dictionaries. There are none here.
        Hyphens,
        ColorScheme,
        AccentColor,
        PointerEvents,
        // A window has no insets to keep clear of.
        SafeArea,
    ]
};

/// What only some elements draw.
pub(super) const ONLY: &[(&[NodeType], &[StyleId])] = {
    use NodeType::*;
    &[
        (
            &[Text],
            &[
                StyleId::TextDecorationLine,
                StyleId::TextOverflow,
                StyleId::LineClamp,
            ],
        ),
        (
            &[ScrollView, List, View],
            &[
                StyleId::ScrollSnapType,
                StyleId::ScrollPaddingTop,
                StyleId::ScrollPaddingRight,
                StyleId::ScrollPaddingBottom,
                StyleId::ScrollPaddingLeft,
                StyleId::ScrollbarWidth,
            ],
        ),
        (&[Pressable, Control, TextInput], &[StyleId::Appearance]),
        (&[TextInput], &[StyleId::PlaceholderColor]),
        (&[Image], &[StyleId::ObjectFit, StyleId::TintColor]),
        (
            &[Svg],
            &[
                StyleId::Fill,
                StyleId::FillOpacity,
                StyleId::FillRule,
                StyleId::Stroke,
                StyleId::StrokeOpacity,
                StyleId::StrokeWidth,
                StyleId::StrokeLinecap,
                StyleId::StrokeLinejoin,
                StyleId::StrokeMiterlimit,
                StyleId::StrokeDasharray,
                StyleId::StrokeDashoffset,
            ],
        ),
    ]
};

/// Styles of which only these values are drawn.
pub(super) const VALUES: &[(StyleId, &[&str])] = {
    use StyleId::*;
    const LINE: &[&str] = &["solid", "none"];
    &[
        (BorderStyleTop, LINE),
        (BorderStyleRight, LINE),
        (BorderStyleBottom, LINE),
        (BorderStyleLeft, LINE),
        // DirectWrite breaks a word only when it is wider than its line.
        (OverflowWrap, &["break-word", "anywhere"]),
        // A grouped list asks for the platform's corners, which are round here.
        (CornerShape, &["round", "squircle"]),
        (Transition, &["none"]),
    ]
};

/// What an `iframe` does not draw. Its web view is a square window over the page.
pub(super) const UNFRAMED: &[StyleId] = {
    use StyleId::*;
    &[
        Opacity,
        BorderRadiusTopLeft,
        BorderRadiusTopRight,
        BorderRadiusBottomLeft,
        BorderRadiusBottomRight,
        PaddingTop,
        PaddingRight,
        PaddingBottom,
        PaddingLeft,
        PaddingInlineStart,
        PaddingInlineEnd,
    ]
};

impl Report<'_> {
    pub(super) fn style(
        &mut self,
        on: NodeType,
        style: StyleId,
        b: &BindingsRow,
        site: AdmissionSite,
    ) {
        let name = css(style);
        let drawn = |(nodes, styles): &(&[NodeType], &[StyleId])| {
            styles.contains(&style).then(|| nodes.contains(&on))
        };
        let unframed = on == NodeType::WebView && UNFRAMED.contains(&style);
        match ONLY.iter().find_map(drawn) {
            found if found == Some(false) || unframed => {
                let message = format!("Windows does not draw `{name}` on this element.");
                return self.refuse(message, Some(site));
            }
            // Each button of a uniform app has one (LLP 1172.023.007 D7). It is not drawn yet.
            None if self.uniform && style == StyleId::PressBackgroundColor => (),
            None if !ANY.contains(&style) => {
                if style == StyleId::SymbolScale {
                    return self.refuse(
                        "Remove `-exact-symbol-scale` from the Windows entry. Only iOS and macOS draw a symbol at another scale of its font.".into(),
                        Some(site),
                    );
                }
                if style == StyleId::MaxTextSize {
                    return self.refuse(
                        "Omit `-exact-max-text-size` from the Windows entry. Let the row wrap with `flex-wrap=\"wrap\"`.".into(),
                        Some(site),
                    );
                }
                let mut message = format!("Windows does not draw the style `{name}` yet.");
                if style == StyleId::TextDecorationColor {
                    message.push_str(" Remove it from the Windows entry. `text-decoration` draws the line in the text's own colour.");
                } else if style == StyleId::TextUnderlineOffset {
                    message.push_str(" Remove it from the Windows entry. The underline is where the font puts it.");
                } else if style == StyleId::AnimationStartTime {
                    message
                        .push_str(" Remove `-exact-animation-start-time` from the Windows entry.");
                } else if style == StyleId::SymbolEffect {
                    message.push_str(" Remove `-exact-symbol-effect` from the Windows entry.");
                }
                return self.refuse(message, Some(site));
            }
            _ => (),
        }
        if on == NodeType::Text
            && matches!(
                style,
                StyleId::Rotate | StyleId::Translate | StyleId::Scale | StyleId::Transform
            )
        {
            if let AdmissionSite::NodeBinding(id, _) = site {
                let node = self.plan.node(id);
                let around = exact_core_plan::ancestor_nodes(self.plan, node.parent, node.arm);
                if self.run(on, &around) {
                    return self.refuse(format!("Windows cannot draw `{name}` on inline text. Put it on the box around the paragraph."), Some(site));
                }
            }
        }
        if style == StyleId::TransformOrigin
            && result_literals(self.plan, b.expr).is_none_or(|values| {
                values.iter().any(|v| {
                    v.as_str()
                        .and_then(exact_kernel_style::svg::TransformOrigin::parse)
                        .is_none()
                })
            })
        {
            return self.refuse("Windows needs a fixed `transform-origin` or a choice of fixed points. Use a value such as `50% 0`.".into(), Some(site));
        }
        if style == StyleId::Rotate {
            use exact_core_plan::presentation::{rotation_on_node, turns_flat};
            let readable = match site {
                AdmissionSite::NodeBinding(id, _) => {
                    rotation_on_node::<true>(self.plan, &self.plan.node(id))
                }
                _ => true,
            };
            if !readable || !turns_flat(self.plan, b) {
                return self.refuse("Windows turns a box only about the z axis. Remove `rotate` or give it a number of degrees or a planar angle such as `5deg`.".into(), Some(site));
            }
        }
        if style == StyleId::TranslateZ {
            let depth = |text: &str| {
                exact_kernel_style::style::space::translate_z(text).is_some_and(|z| z != 0.)
            };
            if result_literals(self.plan, b.expr)
                .is_none_or(|values| values.iter().any(|v| v.as_str().is_some_and(depth)))
            {
                return self.refuse(
                    "Windows draws only 2D transforms. Remove the third length from `translate`. Use a literal or a choice of literals."
                        .into(),
                    Some(site),
                );
            }
        }
        if style == StyleId::FontFamily {
            // A name the page computes can be any installed font.
            let values = result_literals(self.plan, b.expr);
            // A uniform app has a font of its own for its headings and buttons.
            let title = |v: &Value| self.uniform && v.as_str() == Some("-exact-title");
            let drawn = |v: &Value| title(v) || draws_family(self.plan, v);
            if !values.is_some_and(|all| all.iter().all(drawn)) {
                self.refuse(FONT.into(), Some(site));
            }
        }
        // Only a scroll view or a list moves its content.
        let scrolls = matches!(on, NodeType::ScrollView | NodeType::List);
        if matches!(style, StyleId::OverflowX | StyleId::OverflowY) && !scrolls {
            let still = |v: &Value| matches!(v.as_str(), Some("visible" | "hidden" | "clip"));
            let values = exact_core_plan::literal_values(self.plan, b);
            if !values.is_some_and(|all| all.iter().all(still)) {
                self.refuse(OVERFLOW.into(), Some(site));
            }
            return;
        }
        let Some((_, allowed)) = VALUES.iter().find(|(id, _)| *id == style) else {
            return;
        };
        let values = exact_core_plan::literal_values(self.plan, b);
        // The compiler names a grouped list's look, and the theme draws it.
        let grouped = ["-exact-grouped-card-", "-exact-grouped-edge-"];
        let drawn = |v: &str| allowed.contains(&v) || grouped.iter().any(|g| v.starts_with(g));
        if !values.is_some_and(|all| all.iter().all(|v| v.as_str().is_some_and(drawn))) {
            let allowed = allowed.join("`, `");
            self.refuse(
                format!("Windows draws `{name}` only as a literal `{allowed}`."),
                Some(site),
            );
        }
    }
}

fn css(style: StyleId) -> String {
    let mut out = String::new();
    for ch in format!("{style:?}").chars() {
        if ch.is_ascii_uppercase() && !out.is_empty() {
            out.push('-');
        }
        out.push(ch.to_ascii_lowercase());
    }
    out
}

const FONT: &str =
    "Windows draws the families that the app declares with `font`, and the generic font families, such as `sans-serif`, `serif` and `monospace`. Write one of them, or a list in `font-family` itself that starts with a declared family, `system-ui` or `sans-serif`.";
