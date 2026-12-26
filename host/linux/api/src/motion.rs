//! What a window plays of `transition` and `keyframes`. It refuses the rest by name.
use super::*;
use exact_core_plan::{presentation::transition_text, BindingKey};
use exact_motion::{Property, TransitionProperty, Transitions};

pub(super) const REFUSAL: &str = "This Linux window plays no transition, animation or transform. An app has none with a collection, an account, Rust packages or queries, live activities, build facts, signed updates, server regions or a game. Remove transition, animation, scale, translate and rotate from its Linux entry.";

const PLAYED: [Property; 5] = [
    Property::Opacity,
    Property::Scale,
    Property::Translate,
    Property::Rotate,
    Property::BackgroundColor,
];

/// Styles that `transition: all` would animate elsewhere, and this host changes at once.
const AT_ONCE: [(StyleId, &str); 7] = [
    (StyleId::TextColor, "color"),
    (StyleId::Height, "height"),
    (StyleId::BorderColorTop, "border-color"),
    (StyleId::BorderColorRight, "border-color"),
    (StyleId::BorderColorBottom, "border-color"),
    (StyleId::BorderColorLeft, "border-color"),
    (StyleId::TintColor, "-exact-tint-color"),
];

/// The player reads a list that the shared parser does not, such as one with `steps()`.
/// `check` has read every list by then.
pub(super) const STYLES: exact_core_plan::StyleUnit = {
    const BASE: exact_core_plan::Links =
        exact_core_link::dynamic_window(exact_core_plan::StyleColumn::Neutral, true);
    exact_core_plan::StyleUnit {
        parse: |p, b, value| {
            let read = const { BASE.styles.unwrap().parse };
            let played = b.is_style(StyleId::Transition) || b.is_style(StyleId::Animation);
            read(p, b, value).or_else(|| {
                (played && transition_text(value).is_some())
                    .then_some(exact_core_plan::Declaration::Clear)
            })
        },
        ..*BASE.styles.unwrap()
    }
};

pub(super) fn moves(style: StyleId) -> bool {
    use StyleId::*;
    // A distance along z shows only under a perspective, which this host refuses.
    matches!(
        style,
        Scale
            | Translate
            | TranslatePercent
            | TranslateZ
            | Rotate
            | RotateAxis
            | Transition
            | Animation
    )
}

/// The bindings that move a box outside a gesture and outside a sheet's own height.
fn motions(p: &Plan) -> impl Iterator<Item = (exact_plan::NodesRow, exact_plan::BindingsRow)> + '_ {
    let sheets = sheet_transitions(p).unwrap_or_default();
    let boxes = p.nodes.iter().filter(|n| !gestured(p, n));
    boxes.flat_map(move |n| {
        let own = |id: &exact_plan::BindingsId| {
            !sheets.contains(&id.0) && p.binding(*id).style_id().is_some_and(moves)
        };
        let ids: Vec<_> = n.bindings.iter().filter(own).collect();
        ids.into_iter().map(move |id| (n, p.binding(id)))
    })
}

fn gestured(p: &Plan, n: &exact_plan::NodesRow) -> bool {
    n.bindings.iter().any(|id| {
        let b = p.binding(id);
        b.is_prop(PropId::Dataset) && exact_core_link::literal_gesture(p, &b).is_some()
    })
}

pub(super) fn used(p: &Plan) -> bool {
    motions(p).next().is_some()
}

/// An element that the host itself moves, opens or draws as part of another.
fn never_moves(p: &Plan, n: &exact_plan::NodesRow) -> Option<&'static str> {
    let kind = |n: &exact_plan::NodesRow| NodeType::from_wire(n.node_type);
    if kind(n).is_some_and(|k| matches!(k, NodeType::Svg | NodeType::SvgGroup) || k.is_svg_shape())
    {
        return Some("An svg or a shape inside one");
    }
    let around = exact_core_plan::enclosing_row(p, n).map(|id| p.node(id));
    if kind(n) == Some(NodeType::Text) && around.as_ref().and_then(kind) == Some(NodeType::Text) {
        return Some("Text inside a paragraph");
    }
    let own = |n: &exact_plan::NodesRow, prop: PropId| {
        n.bindings
            .iter()
            .map(|id| p.binding(id))
            .find(|b| b.is_prop(prop))
    };
    let sticky = n.bindings.iter().map(|id| p.binding(id)).any(|b| {
        b.is_style(StyleId::PositionType)
            && exact_core_plan::binding_closed_values(p, &b, |v| {
                (v.as_str() != Some("sticky")).then_some(())
            })
            .is_none()
    });
    let row = around.is_some_and(|list| own(&list, PropId::ReorderGroup).is_some());
    if sticky {
        Some("A sticky box")
    } else if own(n, PropId::SemanticTag).is_some_and(|b| b.direct_text(p) == Some("dialog")) {
        Some("A dialog")
    } else if own(n, PropId::Popover).is_some() {
        Some("A popover")
    } else {
        row.then_some("A row that a drag reorders")
    }
}

/// Read each list that a declaration can give.
fn lists(
    p: &Plan,
    b: &exact_plan::BindingsRow,
    name: &str,
    mut check: impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    let mut refusal = None;
    exact_core_plan::binding_closed_values(p, b, |value| {
        refusal = check(transition_text(&value)?).err();
        refusal.is_none().then_some(())
    })
    .ok_or_else(|| {
        refusal.unwrap_or_else(|| {
            format!("Linux needs a fixed {name}, or a choice between fixed ones. Write each {name} in full")
        })
    })
}

pub(super) fn check(p: &Plan) -> Result<(), String> {
    for n in p.nodes.iter().filter(|n| gestured(p, n)) {
        let played = |b: exact_plan::BindingsRow| {
            b.is_style(StyleId::Transition) || b.is_style(StyleId::Animation)
        };
        if n.bindings.iter().any(|id| played(p.binding(id))) {
            return Err("A Linux box with a gesture plays no transition or animation. Put them on a box around it or inside it".into());
        }
    }
    for (n, b) in motions(p) {
        let changes = |style: StyleId| {
            let mut own = n.bindings.iter().map(|id| p.binding(id));
            own.any(|b| b.is_style(style) && exact_core_plan::literal_value(p, &b).is_none())
        };
        if let Some(kind) = never_moves(p, &n) {
            return Err(format!("{kind} takes no transition, animation or transform on Linux. Put them on a box inside or around it"));
        }
        if b.is_style(StyleId::Transition) {
            lists(p, &b, "transition", |text| {
                transitions(
                    &Transitions::parse(text).map_err(|e| e.to_string())?,
                    changes,
                )
            })?;
        } else if b.is_style(StyleId::Animation) {
            lists(p, &b, "animation", |text| animations(p, text))?;
        } else if b.is_style(StyleId::Rotate) && !exact_core_plan::presentation::turns_flat(p, &b) {
            return Err(
                "Linux turns a box about the z axis only. Remove the other axis from rotate".into(),
            );
        }
    }
    Ok(())
}

fn transitions(list: &Transitions, changes: impl Fn(StyleId) -> bool) -> Result<(), String> {
    let refuse = |name: &str| {
        Err(format!("Linux plays no transition of {name}. Name the properties to animate: opacity, scale, translate, rotate or background-color"))
    };
    for entry in &list.0 {
        if let TransitionProperty::Property(property) = entry.property {
            let governs = list.matching(property).is_some_and(|t| t.starts());
            if governs && !PLAYED.contains(&property) {
                return refuse(property.css_name());
            }
        }
    }
    let all = list.0.iter().rev();
    let all = all.clone().find(|t| t.property == TransitionProperty::All);
    if all.is_some_and(|t| t.starts()) {
        if let Some((_, name)) = AT_ONCE.iter().find(|(style, _)| changes(*style)) {
            return refuse(name);
        }
    }
    Ok(())
}

fn animations(p: &Plan, text: &str) -> Result<(), String> {
    let list = exact_core_plan::named_animations(p, text)
        .ok_or_else(|| format!("Linux cannot read the animation {text:?}"))?;
    for animation in &list.0 {
        let unplayed = animation.keyframes.properties();
        if let Some(property) = unplayed.iter().find(|p| !PLAYED.contains(p)) {
            return Err(format!(
                "Linux plays no keyframes of {}. Remove it from the keyframes {:?}",
                property.css_name(),
                animation.name
            ));
        }
    }
    Ok(())
}
