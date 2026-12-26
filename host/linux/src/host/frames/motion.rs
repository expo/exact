//! Transitions and keyframes, sampled at the session's own time.
use super::{Calls, Host, Http};
use crate::paint::Effect;
use exact_core_plan::{node_bindings, presentation::transition_text, BindingKey};
use exact_motion::{Animations, Change, Engine, Property, TransitionProperty, Transitions, Value};
use exact_plan::Plan;
use exact_schema::StyleId;
use std::collections::HashMap;

pub(super) struct Motion {
    engine: Engine,
    /// Each declaration's transitions. The engine admits no `transition` that follows state.
    declared: HashMap<u32, Transitions>,
    /// The nodes that declare motion, by their engine key.
    nodes: HashMap<u32, u64>,
    effects: HashMap<u32, Effect>,
}

/// Keep the two numbers of a mounted node in one key, so that a reused number starts afresh.
fn key(node: &exact_scene::Node) -> u64 {
    u64::from(node.generation) << 32 | u64::from(node.node)
}

/// Whether a frame shows this property between its two values.
pub(super) fn plays(property: Property) -> bool {
    use Property::{BackgroundColor, Opacity, Translate};
    matches!(property, Opacity | Translate | BackgroundColor)
}

impl Motion {
    /// Nothing for a plan in which nothing can move.
    pub fn of(plan: &Plan) -> Result<Option<Self>, String> {
        use StyleId::{Animation, Transition, Translate, TranslatePercent};
        let moves = |style| matches!(style, Transition | Animation | Translate | TranslatePercent);
        if !plan
            .bindings
            .iter()
            .any(|b| b.style_id().is_some_and(moves))
        {
            return Ok(None);
        }
        let mut transitions = HashMap::new();
        for (declaration, node) in (0..).zip(plan.nodes.iter()) {
            for binding in node_bindings(plan, &node).filter(|b| b.is_style(Transition)) {
                let value = exact_core_plan::literal_value(plan, &binding);
                let text = (value.as_ref().and_then(transition_text))
                    .ok_or("frames need a fixed transition, not one that follows state")?;
                let list =
                    Transitions::parse(text).map_err(|why| format!("transition: {why:?}"))?;
                let other = list.0.iter().map(|one| one.property).find(
                    |property| !matches!(property, TransitionProperty::Property(p) if plays(*p)),
                );
                if let Some(other) = other {
                    return Err(format!(
                        "remove transition: {}. Frames animate opacity, translate and background-color, each by its name",
                        other.css_name()
                    ));
                }
                transitions.insert(declaration, list);
            }
        }
        Ok(Some(Self {
            engine: Engine::new(),
            declared: transitions,
            nodes: HashMap::new(),
            effects: HashMap::new(),
        }))
    }

    pub fn advance(&mut self, now_ms: f64) -> Result<(), String> {
        (self.engine.advance(now_ms / 1000.)).map_err(|why| format!("motion: {why:?}"))
    }

    pub fn effect(&self, node: u32) -> Effect {
        self.effects.get(&node).copied().unwrap_or_default()
    }

    /// Read the targets of the applied revision, and say whether anything is drawn elsewhere
    /// or otherwise than before.
    pub fn follow<C: Calls, H: Http>(&mut self, host: &Host<C, H>) -> Result<bool, String> {
        let refused = |why| format!("motion: {why:?}");
        let mut effects = HashMap::with_capacity(self.effects.len());
        let mut nodes = HashMap::with_capacity(self.nodes.len());
        let mut rest = host.snapshot.roots().to_vec();
        while let Some(item) = rest.pop().and_then(|id| host.snapshot.item(id)) {
            // As in CSS, motion starts afresh when a hidden box is shown.
            if host.snapshot.display_none(item.node.node) {
                continue;
            }
            rest.extend(&item.children);
            let node = &item.node;
            let (id, key) = (node.node, key(node));
            let size = [node.width, node.height];
            let Some((declaration, paint)) = host.engine.painted_motion(id, size) else {
                continue;
            };
            let [px, percent] =
                [paint.translate, paint.translate_percent].map(Option::unwrap_or_default);
            let [entering, _] = paint.animations;
            let transitions = self.declared.get(&declaration);
            let still = transitions.is_none() && entering.is_empty();
            if still && px == [0.; 2] && percent == [0.; 2] && self.nodes.get(&id) != Some(&key) {
                continue;
            }
            nodes.insert(id, key);
            let transitions = transitions.cloned().unwrap_or_default();
            self.engine
                .set_transitions(key, transitions)
                .map_err(refused)?;
            let palette = host.palette_at(id);
            // A playing animation keeps the colours that it started with.
            self.engine.set_node_dark(key, Some(palette.dark), false);
            let animations = entering.iter().map(|entry| entry.animation()).collect();
            (self.engine.set_animations(key, &Animations(animations))).map_err(refused)?;
            let [width, height] = size.map(f64::from);
            self.engine.set_translate_box(key, Some((width, height)));
            let opacity = host.companion.node(id).map_or(1., |meta| meta.opacity);
            let fill = palette.box_paint(&host.snapshot, id);
            let fill = fill.map_or(0, |paint| paint.background_light);
            let [r, g, b, a] = fill.to_be_bytes();
            let [x, y, z, w] = [px[0], px[1], percent[0], percent[1]].map(f64::from);
            for (property, value) in [
                (Property::Opacity, Value::scalar(opacity.into())),
                (Property::Translate, Value::four(x, y, z, w)),
                (Property::BackgroundColor, Value::rgba8(r, g, b, a)),
            ] {
                let change = Change {
                    node: key,
                    property,
                    value,
                    velocity: None,
                };
                self.engine.observe(change).map_err(refused)?;
            }
            let sample = |property| self.engine.sampled_value(key, property).unwrap_or_default();
            let at = sample(Property::Translate);
            let shown = u32::from_be_bytes(sample(Property::BackgroundColor).to_rgba8());
            let effect = Effect {
                dx: (at.x + at.z * width / 100.).round() as i16,
                dy: (at.y + at.w * height / 100.).round() as i16,
                background: (shown != fill).then_some(shown),
                opacity: Some(sample(Property::Opacity).x as f32),
            };
            effects.insert(id, effect);
        }
        for (id, key) in &self.nodes {
            if nodes.get(id) != Some(key) {
                self.engine.remove(*key);
            }
        }
        self.nodes = nodes;
        let moved = effects != self.effects;
        self.effects = effects;
        Ok(moved)
    }
}
