//! What a host that moves or fades boxes itself reads from one mounted node.
use exact_core_plan::{
    lists, node_bindings, paint::PaintInputs, presentation, vocab::StyleId, BindingKey, Session,
};
use exact_plan::{NodesId, Plan};

/// The transform a box is styled with, and the text of its `transition`, `animation` and
/// `-exact-exit-animation`.
#[derive(Clone, Debug, PartialEq)]
pub struct MotionStyle {
    pub scale: [f32; 2],
    /// Pixels across and down, then percentages of the box.
    pub translate: [f32; 4],
    pub degrees: f32,
    /// `None` when the node declares none.
    pub transition: Option<String>,
    pub animation: Option<String>,
    pub exit: Option<String>,
}

/// Whether an app declares any of them. Its nodes are read only then.
pub(super) fn declared(uses: &exact_core_plan::Counts) -> bool {
    let named = |key: &String| {
        let style = key.strip_prefix("style.").unwrap_or_default();
        let known = [
            "transition",
            "animation",
            "exit_animation",
            "rotate",
            "rotate_axis",
        ];
        known.contains(&style) || style.starts_with("scale") || style.starts_with("translate")
    };
    uses.keys().any(named)
}

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    crate::CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// Whether the declaration of a mounted node can give it another opacity later.
    pub fn opacity_varies(&self, node: u32) -> bool {
        let site = self.mounted_node(node).and_then(|(session, slot)| {
            let (_, site) = self.view.sites.site(session.core(), slot)?;
            Some(site.declaration).filter(|&d| d != lists::VIEW)
        });
        site.is_some_and(|site| {
            node_bindings(&self.plan, &self.plan.node(NodesId(site))).any(|b| {
                b.is_style(StyleId::Opacity)
                    && exact_core_plan::literal_value(&self.plan, &b).is_none()
            })
        })
    }
}

/// `None` for a node that has no transform and declares no motion.
pub(super) fn read<const DATA: bool, const SELECT: u32>(
    session: &Session<DATA, SELECT>,
    slot: exact_core::SlotId,
    (plan, declaration): (&Plan, u32),
    paint: Option<&PaintInputs<'_>>,
) -> Option<Box<MotionStyle>> {
    if declaration == lists::VIEW {
        return None;
    }
    let declaration = plan.node(NodesId(declaration));
    let text = |style| {
        let binding = node_bindings(plan, &declaration)
            .filter(|b| b.is_style(style))
            .last()?;
        let value = exact_core_plan::literal_value(plan, &binding)
            .or_else(|| session.mounted_style(slot, style))?;
        let text = presentation::transition_text(&value).unwrap_or("none");
        Some(text.to_owned())
    };
    let [x, y] = paint.and_then(|p| p.translate).unwrap_or_default();
    let [across, down] = paint.and_then(|p| p.translate_percent).unwrap_or_default();
    let turn = paint.and_then(|p| p.rotation).map(|r| r.transform());
    let style = MotionStyle {
        scale: paint.and_then(|p| p.scale).unwrap_or([1.; 2]),
        translate: [x, y, across, down],
        degrees: turn.and_then(presentation::planar_degrees).unwrap_or(0.),
        transition: text(StyleId::Transition),
        animation: text(StyleId::Animation),
        exit: text(StyleId::ExitAnimation),
    };
    let moves = style.scale != [1.; 2] || style.translate != [0.; 4] || style.degrees != 0.;
    let played = [&style.transition, &style.animation, &style.exit];
    (moves || played.iter().any(|text| text.is_some())).then(|| Box::new(style))
}
