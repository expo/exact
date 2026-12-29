//! What a host that moves or fades boxes itself reads from one mounted node.
use exact_core_plan::{
    lists, node_bindings, paint::Calculation, paint::PaintInputs, presentation, vocab::NodeType,
    vocab::StyleId, BindingKey, Session,
};
use exact_plan::{NodesId, NodesRow, Plan};

/// The transform a box is styled with, and the text of its `transition`, `animation` and
/// `-exact-exit-animation`.
#[derive(Clone, Debug, PartialEq)]
pub struct MotionStyle {
    pub scale: [f32; 2],
    /// Pixels across and down, then percentages of the box.
    pub translate: [f32; 4],
    /// What gives the pixels. While it stays, new pixels follow the viewport or the box and play
    /// no transition.
    pub calculation: Calculation,
    pub degrees: f32,
    /// Its own `visibility`, `None` when it takes that of the element around it.
    pub visible: Option<bool>,
    /// The text of its `transform` list, `"none"` while the declaration has no value, and
    /// `None` when the node declares none.
    pub list: Option<String>,
    /// From the center to the `transform-origin`: pixels across and down, then percentages.
    pub origin: [f32; 4],
    /// `None` when the node declares none.
    pub transition: Option<String>,
    pub animation: Option<String>,
    pub exit: Option<String>,
    pub timeline: Option<Box<TimelineStyle>>,
}

/// The drag timelines that a node names, each by the number that the plan gives its name.
#[derive(Clone, Debug, PartialEq)]
pub struct TimelineStyle {
    /// The one that the node's own drag moves, or 0.
    pub source: u32,
    pub horizontal: bool,
    /// The names of its `timeline-scope`. A 0 stands for `all`.
    pub scope: Box<[u32]>,
    /// The one that its animation follows, or 0.
    pub consumer: u32,
    /// The distances in pixels at which that animation starts and ends.
    pub range: [f32; 2],
}

impl TimelineStyle {
    pub fn scopes(&self, name: u32) -> bool {
        self.scope
            .iter()
            .any(|&listed| listed == 0 || listed == name)
    }
}

impl MotionStyle {
    /// Whether the node itself has a transform or a visibility, or can move, fade or change color.
    pub fn plays(&self) -> bool {
        self.scale != [1.; 2]
            || self.translate != [0.; 4]
            || self.degrees != 0.
            || self.visible.is_some()
            || [&self.list, &self.transition, &self.animation, &self.exit]
                .iter()
                .any(|text| text.is_some())
    }
}

/// Whether an app declares any of them on a box. Its nodes are read only then.
pub(super) fn declared(plan: &Plan, uses: &exact_core_plan::Counts) -> bool {
    let named = |key: &String| {
        let style = key.strip_prefix("style.").unwrap_or_default();
        let known = [
            "transition",
            "animation",
            "exit_animation",
            "rotate",
            "rotate_axis",
            "drag_timeline",
            "timeline_scope",
            "visibility",
        ];
        known.contains(&style) || style.starts_with("scale") || style.starts_with("translate")
    };
    uses.keys().any(named) || uses.contains_key("style.transform") && lists_a_box(plan)
}

/// A shape in an `svg` draws its own `transform`.
fn lists_a_box(plan: &Plan) -> bool {
    let shape = |node: &NodesRow| {
        let kind = NodeType::from_wire(node.node_type);
        kind.is_some_and(|k| k == NodeType::SvgGroup || k.is_svg_shape())
    };
    let mut boxes = plan.nodes.iter().filter(|node| !shape(node));
    boxes.any(|node| node_bindings(plan, &node).any(|b| b.is_style(StyleId::Transform)))
}

/// Whether a declaration can give its nodes another opacity later.
pub(super) fn opacity_varies(plan: &Plan, declaration: u32) -> bool {
    declaration != lists::VIEW
        && node_bindings(plan, &plan.node(NodesId(declaration))).any(|b| {
            b.is_style(StyleId::Opacity) && exact_core_plan::literal_value(plan, &b).is_none()
        })
}

/// What the declaration gives `style` now.
fn mounted<const DATA: bool, const SELECT: u32>(
    session: &Session<DATA, SELECT>,
    slot: exact_core::SlotId,
    (plan, declaration): (&Plan, u32),
    style: StyleId,
) -> Option<exact_plan::Value> {
    let binding = node_bindings(plan, &plan.node(NodesId(declaration)))
        .filter(|b| b.is_style(style))
        .last()?;
    exact_core_plan::literal_value(plan, &binding).or_else(|| session.mounted_style(slot, style))
}

/// Whether the declaration sets `color` now, and not to the color around the node.
pub(super) fn own_ink<const DATA: bool, const SELECT: u32>(
    session: &Session<DATA, SELECT>,
    slot: exact_core::SlotId,
    (plan, declaration): (&Plan, u32),
) -> bool {
    if declaration == lists::VIEW {
        return false;
    }
    let value = mounted(session, slot, (plan, declaration), StyleId::TextColor);
    value.is_some_and(|value| {
        let text = presentation::transition_text(&value).unwrap_or_default();
        !["", "none", "unset", "inherit", "currentcolor"]
            .iter()
            .any(|keyword| text.eq_ignore_ascii_case(keyword))
    })
}

/// `None` for a node that has no transform, declares no motion or visibility and names no timeline.
pub(super) fn read<const DATA: bool, const SELECT: u32>(
    session: &Session<DATA, SELECT>,
    slot: exact_core::SlotId,
    (plan, declaration): (&Plan, u32),
    paint: Option<&PaintInputs<'_>>,
) -> Option<Box<MotionStyle>> {
    if declaration == lists::VIEW {
        return None;
    }
    let node = plan.node(NodesId(declaration));
    let text = |style| {
        let value = mounted(session, slot, (plan, declaration), style)?;
        let text = presentation::transition_text(&value).unwrap_or("none");
        Some(text.to_owned())
    };
    let [x, y] = paint.and_then(|p| p.translate).unwrap_or_default();
    let [across, down] = paint.and_then(|p| p.translate_percent).unwrap_or_default();
    let turn = paint.and_then(|p| p.rotation).map(|r| r.transform());
    let names = paint.map(|p| &p.timeline);
    let names = names.filter(|t| t.source != 0 || t.consumer != 0 || !t.scope.is_empty());
    let timeline = names.map(|t| {
        Box::new(TimelineStyle {
            source: t.source,
            horizontal: t.horizontal,
            scope: t.scope.into(),
            consumer: t.consumer,
            range: t.range.unwrap_or_default().0,
        })
    });
    let origin = paint.and_then(|p| p.scale_origin).unwrap_or_default();
    let ([ox, oy], [ow, oh]) = (origin.length, origin.percent);
    // No product draws the list.
    #[cfg(exact_core_product)]
    let list = None;
    #[cfg(not(exact_core_product))]
    let list = paint
        .and_then(|p| p.transform_list)
        .or_else(|| {
            let mut own = node_bindings(plan, &node);
            own.any(|b| b.is_style(StyleId::Transform))
                .then_some("none")
        })
        .map(Into::into);
    let style = MotionStyle {
        scale: paint.and_then(|p| p.scale).unwrap_or([1.; 2]),
        translate: [x, y, across, down],
        calculation: paint.map_or_else(Default::default, PaintInputs::calculation),
        visible: text(StyleId::Visibility)
            .as_deref()
            .and_then(exact_core_plan::visibility::word),
        degrees: turn.and_then(presentation::planar_degrees).unwrap_or(0.),
        list,
        origin: [ox, oy, ow, oh],
        transition: text(StyleId::Transition),
        animation: text(StyleId::Animation),
        exit: text(StyleId::ExitAnimation),
        timeline,
    };
    (style.plays() || style.timeline.is_some()).then(|| Box::new(style))
}

/// The transform that the styles of a box give it, as an affine in the axes of its parent.
#[cfg(not(any(exact_native, exact_core_product)))]
pub(super) fn pose<const DATA: bool, const SELECT: u32>(
    session: &Session<DATA, SELECT>,
    view: &crate::state::PublicationState<SELECT>,
    node: &exact_scene::Node,
    row: &exact_core::scene_delta::TextNode,
) -> Option<[f64; 6]> {
    if !view.moves {
        return None;
    }
    let (_, site) = view.sites.site(session.core(), row.id)?;
    let size = [node.width, node.height];
    let reader = session.style_reader();
    let paint = reader.paint(site.declaration, row, size)?;
    let part = |pixels: f32, percent: f32, side: f32| f64::from(pixels + percent / 100. * side);
    let [x, y] = paint.translate.unwrap_or_default();
    let [across, down] = paint.translate_percent.unwrap_or_default();
    let turn = paint.rotation.map(|r| r.transform());
    let turn = turn.and_then(presentation::planar_degrees).unwrap_or(0.);
    let [wide, high] = paint.scale.unwrap_or([1.; 2]).map(f64::from);
    let origin = paint.scale_origin.unwrap_or_default();
    let [ox, oy] = [0, 1].map(|i| part(origin.length[i], 50. + origin.percent[i], size[i]));
    let list = paint.transform_list.and_then(presentation::list_matrix);
    let [a, b, c, d, e, f] = list.unwrap_or([1., 0., 0., 1., 0., 0.]).map(f64::from);
    let (sin, cos) = f64::from(turn).to_radians().sin_cos();
    // `translate`, `rotate`, `scale` and then the list, about the origin.
    let along = |x: f64, y: f64| {
        let (x, y) = (wide * x, high * y);
        [cos * x - sin * y, sin * x + cos * y]
    };
    let ([a, b], [c, d]) = (along(a, b), along(c, d));
    let [e, f] = along(e, f);
    let corner = [
        part(x, across, size[0]) + ox + e - a * ox - c * oy,
        part(y, down, size[1]) + oy + f - b * ox - d * oy,
    ];
    let pose = [a, b, c, d, corner[0], corner[1]];
    (pose != [1., 0., 0., 1., 0., 0.] && pose.iter().all(|n| n.is_finite())).then_some(pose)
}
