//! Per-document managed control needs and provenance reporting (`control_needs`).
use super::{admission, readonly, row_kind};
use crate::plan::Plan;
use crate::projection::{
    nodes::{bound_value, reads_control},
    props,
};
use exact_kernel_style::{NodeType, PropId};
use exact_plan::EventKind::{Change, Compositionend};
use exact_plan::Opcode;
use std::{collections::BTreeSet, path::Path};

#[derive(Clone, Default, serde::Serialize)]
pub(crate) struct ControlSource {
    pub site: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<&'static str>,
}

#[derive(Clone, Default, serde::Serialize)]
pub(crate) struct Needs {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) early_input: Option<admission::Decision>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) early_input_source: Option<exact_diag::Range>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) early_presses: Option<super::large_presses::Report>,
    controls: Vec<(usize, Vec<&'static str>)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) control_sources: Vec<ControlSource>,
    pub(crate) union: BTreeSet<&'static str>,
}

impl Needs {
    pub(crate) fn readonly_sites(&self) -> impl Iterator<Item = usize> + '_ {
        self.controls
            .iter()
            .filter_map(|(site, parts)| parts.contains(&"readonly").then_some(*site))
    }
}

pub(crate) fn readonly_diagnostic(range: Option<exact_diag::Range>) -> exact_diag::Diagnostic {
    let id = exact_diag::Id {
        name: "web.control-readonly",
        class: exact_diag::Class::Finding,
        severity: exact_diag::Severity::Warning,
        title: "An unread text field is readonly",
    };
    let mut finding = exact_diag::Diagnostic::new(
        id,
        "This bound text field defaults to readonly. To allow edits, add a reader or set readonly=false.",
    );
    finding.range = range;
    finding
}

/// Buttons whose `buttonStyle` follows a condition, which a browser cannot show.
pub(crate) fn style_notes(
    plan: &Plan,
    map: &contract::SourceMap,
    app: &Path,
) -> Vec<exact_diag::Diagnostic> {
    let chosen = |code| {
        let steps = crate::active::walk(plan, vec![code]);
        steps.iter().any(|step| step.op == Opcode::JumpIfFalse)
    };
    let mut notes = Vec::<exact_diag::Diagnostic>::new();
    for (site, _) in plan.view_nodes() {
        let style = props::binding(plan, site, PropId::ButtonStyle);
        let Some(style) = style.filter(|style| chosen(style.expr)) else {
            continue;
        };
        let range = crate::provenance::binding(map, site, &style, app).map(|(_, range)| range);
        // A component's button has one declaration for all its uses.
        if notes.iter().all(|note| note.range != range) {
            let message = "A browser draws every `buttonStyle` as the same plain button, so nothing shows which one this condition chose. For the web, write the button without `buttonStyle` and set its `background-color` and `color` for each state.";
            let mut note = exact_diag::Diagnostic::new(crate::diagnostic::BUTTON_STYLE, message);
            note.doc = "docs/site/pages/controls.md#buttons".into();
            note.range = range;
            notes.push(note);
        }
    }
    notes
}

pub(super) fn editable(plan: &Plan, site: usize, completion: bool) -> bool {
    props::binding(plan, site, PropId::Editable).map_or(completion, |binding| {
        crate::bindings::constant_value(plan, binding.expr).and_then(|v| v.as_bool()) != Some(false)
    })
}

/// Look for string operations or calls in an `input` action. A plain store needs no caret helper.
pub(super) fn rewrites(plan: &Plan, node: &exact_plan::NodesRow) -> bool {
    let inputs = node.handlers.iter().map(|id| plan.handler(id));
    let codes = inputs
        .filter(|h| h.event == exact_plan::EventKind::Input)
        .map(|h| plan.action(h.action).body)
        .collect();
    crate::active::walk(plan, codes)
        .iter()
        .any(|step| match step.op {
            Opcode::Call => exact_plan::Stdlib::from_wire(step.args[0] as u8).is_some_and(|call| {
                call == exact_plan::Stdlib::Slice || call.returns() == "string"
            }),
            op => matches!(op, Opcode::CallFn | Opcode::Concat | Opcode::CallActionProp),
        })
}

pub(crate) fn tracks_composition(plan: &Plan, site: usize, node: &exact_plan::NodesRow) -> bool {
    node.node_type == NodeType::TextInput as u8
        && (reads_control(plan, node)
            || bound_value(plan, node)
                && editable(
                    plan,
                    site,
                    plan.events(node).any(|event| event == Compositionend),
                ))
}

/// Model parts selected by each managed control and their per-document union.
pub(crate) fn needs(plan: &Plan, map: &contract::SourceMap, app: &Path) -> Needs {
    let turns = crate::projection::nodes::turns(plan);
    let verdict = admission::for_plan(plan);
    let mut needs = Needs {
        early_input: (plan.router.is_some() || verdict.interactive).then_some(verdict.decision),
        early_input_source: verdict.location(plan, map, app),
        ..Needs::default()
    };
    let mut ranges = crate::provenance::NodeRanges::new(map);
    for (site, node) in plan.nodes.iter().enumerate() {
        let text = node.node_type == NodeType::TextInput as u8;
        if !text && node.node_type != NodeType::Control as u8 {
            continue;
        }
        if !crate::regions::included(plan, node.parent, node.arm) {
            continue;
        }
        let managed = row_kind(plan, site, &node) != 0;
        // A window can still mark an unmanaged text field readonly.
        if !managed && !text {
            continue;
        }
        let bound = bound_value(plan, &node);
        let reader = reads_control(plan, &node);
        let change = plan.events(&node).any(|event| event == Change);
        let changed_choice = (change && !text)
            .then(|| props::literal(plan, site, PropId::Type))
            .flatten();
        #[rustfmt::skip]
        let parts: Vec<_> = [
            ("cancel", matches!(changed_choice.as_deref(), Some("range" | "select"))),
            ("composition", turns && tracks_composition(plan, site, &node)),
            ("early", reader),
            ("hold", text && reader && turns),
            ("offer", change),
            ("readonly", readonly(plan, site, &node)),
            ("settle", managed && !node.handlers.is_empty()),
            ("unread", bound && !text && !reader),
            ("writer", bound && turns),
        ].into_iter().filter_map(|(name, selected)| selected.then_some(name)).collect();
        if !parts.is_empty() {
            needs.union.extend(parts.iter().copied());
            needs.control_sources.push(ControlSource {
                site,
                tag: crate::projection::nodes::plan_element(plan, &node)
                    .ok()
                    .map(|(tag, _)| tag),
                test_id: props::literal(plan, site, PropId::TestId),
                source: ranges
                    .range(site, app)
                    .ok()
                    .map(|r| format!("{}:{}", r.file, r.line)),
                parts: parts.clone(),
            });
            needs.controls.push((site, parts));
        }
    }
    needs
}
