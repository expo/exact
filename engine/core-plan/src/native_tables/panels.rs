//! The panels and anchored popovers of a plan, for the hosts that place them.
use super::is_popover_hide_action;
use crate::sites::{node_bindings, BindingKey};
use exact_plan::{BindingsRow, NodesRow, Opcode, Plan, StrId};
use exact_schema::{NodeType, PropId};

/// Whether a popover stands beside a box that `position-anchor` names.
pub fn popover_anchor(plan: &Plan) -> bool {
    plan.bindings
        .unique_iter()
        .any(|b| b.is_prop(PropId::PositionAnchor))
}

/// Only a panel can request a side. UIKit chooses the side of a menu.
fn uikit_panel_has(plan: &Plan, placed: impl Fn(&BindingsRow) -> bool) -> bool {
    plan.nodes.iter().any(|node| {
        let bindings = || node_bindings(plan, &node);
        bindings().any(|b| placed(&b))
            && bindings().any(|b| b.is_prop(PropId::Popover))
            && bindings().all(|b| {
                !b.is_prop(PropId::AccessibilityRole)
                    || crate::code::word_domain::<true>(plan, &b, uikit_panel_role)
            })
    })
}

pub fn popover_range(plan: &Plan) -> bool {
    crate::code::any_instruction(plan, |ins| {
        ins.op == Opcode::Command
            && ins.args[1] == 4
            && plan.str(StrId(ins.args[0] as u32)) == "showPopover"
    })
}

pub fn popover_rect(plan: &Plan) -> bool {
    crate::code::any_instruction(plan, |ins| {
        ins.op == Opcode::Command
            && matches!(ins.args[1], 3 | 4)
            && matches!(
                plan.str(StrId(ins.args[0] as u32)),
                "showPopover" | "togglePopover"
            )
    })
}

pub fn uikit_popover_anchor(plan: &Plan) -> bool {
    uikit_panel_has(plan, |b| b.is_prop(PropId::PositionAnchor))
}

/// The presenter of a named anchor is built on the one of a side.
pub fn uikit_popover_side(plan: &Plan) -> bool {
    let side = |b: &BindingsRow| b.is_style(exact_schema::StyleId::PositionArea);
    popover_rect(plan)
        || uikit_popover_anchor(plan)
        || uikit_panel_has(plan, side)
        || plan.bindings.unique_iter().any(|b| side(&b)) && button_opens_anchored(plan)
}

/// Whether a button can open a menu at a named box. Such an app links the code for sides, and the
/// engine refuses a plan that writes a side which its links lack.
fn button_opens_anchored(plan: &Plan) -> bool {
    let word = |node: &NodesRow, prop| crate::literal_text(plan, node, prop);
    let has = |node: &NodesRow, prop| node_bindings(plan, node).any(|b| b.is_prop(prop));
    plan.nodes.iter().any(|menu| {
        has(&menu, PropId::PositionAnchor)
            && plan.nodes.iter().any(|button| {
                has(&button, PropId::Popovertarget)
                    && !word(&button, PropId::Popovertargetaction)
                        .is_some_and(is_popover_hide_action)
                    && word(&button, PropId::Popovertarget)
                        .is_none_or(|target| word(&menu, PropId::Id) == Some(target))
            })
    })
}

/// The boxes a panel can be. One that scrolls is a `ScrollView` or a `List`.
pub fn uikit_panel_box(node: &NodesRow) -> bool {
    [NodeType::View, NodeType::ScrollView, NodeType::List]
        .iter()
        .any(|&kind| node.node_type == kind as u8)
}

pub fn uikit_panel_role(role: &str) -> bool {
    matches!(role, "dialog" | "group" | "generic" | "alert" | "status")
}

pub fn uikit_panel_mode(mode: &str) -> bool {
    matches!(mode, "auto" | "manual")
}

pub struct PanelCommand<'a> {
    pub target: &'a str,
    pub source: Option<&'a str>,
    pub opens: bool,
    pub range: bool,
}

/// Collect literal modal targets for source checks or panel calls for UIKit admission.
/// A jump into an argument list means the last arm alone cannot prove its value.
pub fn panel_commands(
    plan: &Plan,
    #[cfg(not(exact_core_product))] modals: bool,
) -> Option<alloc::vec::Vec<PanelCommand<'_>>> {
    collect_commands(
        plan,
        #[cfg(not(exact_core_product))]
        modals,
        false,
        |opens, count, args| {
            let (target, source) = match (opens, count) {
                (true, 2) => (args[0]?, args[1]),
                (true, 3 | 4) => (args[0]?, Some(args[1]?)),
                (false, 1) => (args[1]?, None),
                _ => return None,
            };
            Some(PanelCommand {
                target,
                source,
                opens,
                range: count == 4,
            })
        },
    )
}

/// Whether an action opens a popover at an element that it names. A call without a source ends
/// with `none`, whatever its target is.
pub fn names_popover_source(plan: &Plan) -> bool {
    plan.actions.iter().any(|row| {
        let mut none = false;
        let mut code = exact_plan::bytecode::instructions_of(plan.code_at(row.body));
        code.any(|ins| {
            let Ok(ins) = ins else { return true };
            let before = core::mem::replace(&mut none, ins.op == Opcode::None);
            !before
                && ins.op == Opcode::Command
                && matches!(
                    plan.str(StrId(ins.args[0] as u32)),
                    "showPopover" | "togglePopover"
                )
        })
    })
}

/// AppKit only needs to prove the identities of range anchors.
#[cfg(not(exact_core_product))]
pub fn range_sources(plan: &Plan) -> Option<alloc::vec::Vec<&str>> {
    collect_commands(plan, false, true, |opens, _, [target, source]| {
        source.filter(|_| opens && target != source)
    })
}

#[derive(Clone, Copy)]
enum Id<'a> {
    Literal(Option<&'a str>),
    Derive(u32),
}

/// Read both ids at the same call. A state read, a computed argument or an
/// argument from a different frame proves nothing about the panel.
fn each_pair<'a>(
    plan: &'a Plan,
    ids: [Id<'a>; 2],
    mut visit: impl FnMut([Option<&'a str>; 2]) -> Option<()>,
) -> Option<()> {
    let mut def = None;
    let mut words = [None; 2];
    let mut props = [None; 2];
    for (i, id) in ids.into_iter().enumerate() {
        match id {
            Id::Literal(word) => words[i] = word,
            Id::Derive(derive) => {
                let (owner, index) = plan.component_prop(derive)?;
                if *def.get_or_insert(owner) != owner {
                    return None;
                }
                props[i] = Some(index);
            }
        }
    }
    let Some(def) = def else { return visit(words) };
    let mut calls = plan
        .component_uses
        .iter()
        .filter(|u| u.def == def)
        .peekable();
    calls.peek()?;
    for call in calls {
        for (i, prop) in props.iter().enumerate() {
            if let Some(index) = prop {
                let arg = call.args.iter().nth(*index as usize)?;
                words[i] = Some(super::literal_string(plan, plan.arg(arg).expr)?);
            }
        }
        visit(words)?;
    }
    Some(())
}

fn collect_commands<'a, T>(
    plan: &'a Plan,
    #[cfg(not(exact_core_product))] modals: bool,
    ranges_only: bool,
    command: impl Fn(bool, u64, [Option<&'a str>; 2]) -> Option<T>,
) -> Option<alloc::vec::Vec<T>> {
    let mut commands = alloc::vec::Vec::new();
    let candidate = |name: &str| matches!(name, "showPopover" | "togglePopover" | "hidePopover");
    #[cfg(not(exact_core_product))]
    let candidate = |s: &str| (modals && s == "showModal") || (!modals && candidate(s));
    if !plan.strings.iter().any(candidate) {
        return Some(commands);
    }
    for row in plan.actions.iter() {
        let mut joins = alloc::collections::BTreeSet::new();
        let mut args = [Id::Literal(None); 2];
        for ins in exact_plan::bytecode::instructions_of(plan.code_at(row.body)) {
            let ins = ins.ok()?;
            if joins.remove(&ins.pc) {
                args = [Id::Literal(None); 2];
            }
            let word = || plan.str(StrId(ins.args[0] as u32));
            match ins.op {
                Opcode::Str | Opcode::None => {
                    args = [args[1], Id::Literal((ins.op == Opcode::Str).then(word))];
                    continue;
                }
                Opcode::LoadDerive => {
                    args = [args[1], Id::Derive(ins.args[0] as u32)];
                    continue;
                }
                Opcode::Jump | Opcode::JumpIfFalse | Opcode::JumpIfNone => {
                    joins.insert(ins.args[0] as usize);
                }
                Opcode::Command if (!ranges_only || ins.args[1] == 4) && candidate(word()) => {
                    #[cfg(not(exact_core_product))]
                    if modals && !matches!(args[1], Id::Literal(Some(_))) {
                        continue;
                    }
                    let opens = matches!(word(), "showPopover" | "togglePopover");
                    if ins.args[1] == 1 {
                        args[0] = Id::Literal(None);
                    }
                    each_pair(plan, args, |words| {
                        commands.push(command(opens, ins.args[1], words)?);
                        Some(())
                    })?;
                }
                _ => {}
            }
            args = [Id::Literal(None); 2];
        }
    }
    Some(commands)
}

#[cfg(not(exact_core_product))]
#[test]
fn panel_ids_must_be_literal_at_every_call() {
    let page = r#"component App:
  state other = "two"
  view:
    column:
      Menu(panel="one", anchor="left")
      Menu(panel="two", anchor="right")
component Menu(panel: string, anchor: string):
  action open:
    showPopover(panel, source=anchor)
  action dismiss:
    hidePopover(panel)
  view:
    row:
      button "Open" press=open appearance="none"
      button "Hide" press=dismiss appearance="none"
"#;
    let plan = contract::compile(page).unwrap();
    assert_eq!(plan.component_uses.len(), 2);
    let ids = panel_commands(&plan, false).unwrap();
    let mut pairs: Vec<_> = ids.iter().map(|c| (c.target, c.source, c.opens)).collect();
    pairs.sort();
    assert_eq!(
        pairs,
        [
            ("one", None, false),
            ("one", Some("left"), true),
            ("two", None, false),
            ("two", Some("right"), true)
        ]
    );
    for invalid in [r#"panel="two""#, r#"anchor="right""#] {
        let dynamic = page.replace(
            invalid,
            &format!("{}=other", invalid.split('=').next().unwrap()),
        );
        let plan = contract::compile(&dynamic).unwrap();
        assert!(panel_commands(&plan, false).is_none(), "{dynamic}");
    }
}
