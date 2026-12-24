//! Collect the rules a document's animation shorthands can name (LLP 1055 D5).
use crate::{lowering, plan::Plan};
use exact_kernel_style::StyleId;
use exact_motion::animation::Animations;
use exact_plan::BindingKind;
use std::collections::BTreeSet;

fn names(value: &lowering::Expr, used: &mut BTreeSet<String>) -> Option<()> {
    match value {
        lowering::Expr::Text(text) => {
            used.extend(Animations::parse(text).ok()?.0.into_iter().map(|a| a.name));
            Some(())
        }
        lowering::Expr::Choose(_, yes, no) => {
            names(yes, used)?;
            names(no, used)
        }
        _ => None,
    }
}

pub(crate) fn stylesheet(plan: &Plan) -> String {
    if plan.keyframes.is_empty() {
        return String::new();
    }
    let looks = plan
        .looks
        .iter()
        .filter(|look| plan.baked_site(&plan.node(look.node)))
        .flat_map(|look| look.bindings.iter().map(|id| plan.binding(id)));
    let mut used = BTreeSet::new();
    let dynamic = plan
        .view_bindings()
        .chain(looks)
        .filter(|b| b.kind == BindingKind::Style && b.id == StyleId::Animation as u16)
        .any(|b| {
            lowering::lower(plan, b.expr)
                .ok()
                .and_then(|body| names(&body.value, &mut used))
                .is_none()
        });
    let mut css = String::new();
    for rule in &plan.keyframes {
        let name = plan.str(rule.name);
        if dynamic || used.contains(name) {
            css.push_str("@keyframes ");
            cssparser::serialize_identifier(name, &mut css).expect("write to string");
            css.push('{');
            css.push_str(plan.str(rule.css));
            css.push('}');
        }
    }
    css
}

// Web Animations takes milliseconds and camel-case property names. CSS timing
// applies to each interval, including the implicit interval before a lone "to".
pub(crate) fn effect(list: &Animations) -> String {
    use exact_motion::{animation::value_css, Property};
    use serde_json::json;
    let mut effects = Vec::new();
    for a in &list.0 {
        let stops = &a.keyframes.0;
        let mut frames = Vec::new();
        for stop in stops.iter() {
            let mut frame = json!({"offset":stop.offset});
            if stops.len() > 1 {
                frame["easing"] = json!(stop.easing.as_ref().unwrap_or(&a.easing).css());
            }
            for &(property, value) in &stop.values {
                let name = match property {
                    Property::BackgroundColor => "backgroundColor",
                    _ => property.css_name(),
                };
                let mut css = value_css(property, value);
                if property == Property::Scale && value.x != value.y {
                    css.push_str(&format!(" {}", value.y as f32));
                }
                if let Some((_, dark)) = stop.dark.iter().find(|(p, _)| *p == property) {
                    css = format!("light-dark({css}, {})", value_css(property, *dark));
                }
                frame[name] = json!(css);
            }
            frames.push(frame);
        }
        let mut timing = json!({"duration":a.duration*1000., "delay":a.delay*1000.,
            "iterations":a.iterations, "direction":a.direction.name(), "fill":a.fill.name()});
        if stops.len() == 1 {
            timing["easing"] = json!(a.easing.css());
        }
        effects.push(json!([frames, timing]));
    }
    json!(effects).to_string()
}

// A detached copy cannot reproduce a live surface or its parent's compositing.
pub(crate) fn check_exit(plan: &Plan, site: usize) -> Result<(bool, bool), String> {
    use exact_kernel_style::NodeType;
    use exact_plan::NodesId;
    let root = NodesId(site as u32);
    let mut scroll = false;
    for id in crate::mode::ancestry(plan, Some(root)) {
        let n = plan.node(id);
        scroll |= id != root
            && NodeType::from_wire(n.node_type).is_some_and(NodeType::scrolls_by_default);
        if crate::plan::bindings(plan, &n).any(|b| {
            use StyleId::*;
            if crate::grouped::is_prop(&b, exact_kernel_style::PropId::BackgroundMaterial) {
                return id != root && crate::plan::literal_string(plan, b.expr) != Some("none");
            }
            b.kind == BindingKind::Style
                && match StyleId::from_bit(b.id.into()) {
                    Some(Scale | Rotate | Translate | Transform) => true,
                    Some(
                        OverflowX | OverflowY | ClipPath | Opacity | MaskImage | Filter
                        | BackdropFilter,
                    ) => id != root,
                    _ => false,
                }
        }) {
            return Err("needs a box without a transform and parents without transforms, clips, opacity, masks, filters or background materials.".into());
        }
    }
    let mut fields = false;
    let mut pending = vec![(Some(root), plan.node(root).arm)];
    let mut bodies = BTreeSet::new();
    while let Some((parent, arm)) = pending.pop() {
        if let Some(id) = parent {
            let node = plan.node(id);
            let surface = match NodeType::from_wire(node.node_type) {
                Some(NodeType::Video) => Some("media"),
                Some(NodeType::Canvas) => Some("a canvas"),
                Some(NodeType::WebView) => Some("an iframe"),
                Some(NodeType::NativeView) => Some("a custom view"),
                _ => None,
            };
            if let Some(tag) = surface {
                return Err(format!(
                    "cannot copy {tag}. Move it outside the departing element."
                ));
            }
            fields |= node.node_type == NodeType::TextInput as u8;
        }
        pending.extend(
            plan.nodes_at(parent, arm)
                .map(|(i, _)| (Some(NodesId(i as u32)), arm)),
        );
        for (_, region) in plan.regions_at(parent, arm) {
            pending.extend(region.arms.iter().map(|a| (None, Some(a))));
        }
        for (_, call) in plan.uses_at(parent, arm) {
            let body = plan.component_def(call.def).arm;
            if bodies.insert(body) {
                pending.push((None, Some(body)));
            }
        }
    }
    Ok((fields, scroll))
}
