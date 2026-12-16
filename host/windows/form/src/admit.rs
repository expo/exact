//! The editor owns each live value until support for authored replacements
//! and conditional field lifetimes is available.
use exact_core_plan::{
    direct,
    vocab::{NodeType, PropId},
    Links, StyleColumn,
};
use exact_plan::{asm::Asm, BindingKind, EventKind, NodesRow, Opcode, Plan, SlotsId, TypeKind};
use std::collections::BTreeSet;

pub(super) const LINKS: Links = Links {
    data: None,
    fetches: None,
    regions: None,
    routes: None,
    ..exact_core_link::dynamic(StyleColumn::Neutral)
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keyboard {
    Text,
    Digits,
    Decimal,
    Email,
    Tel,
    Url,
    Search,
}

impl Keyboard {
    pub(super) fn parse(mode: &str) -> Result<Self, String> {
        match mode.to_ascii_lowercase().as_str() {
            "text" => Ok(Self::Text),
            "numeric" | "number" => Ok(Self::Digits),
            "decimal" => Ok(Self::Decimal),
            "email" => Ok(Self::Email),
            "tel" => Ok(Self::Tel),
            "url" => Ok(Self::Url),
            "search" => Ok(Self::Search),
            _ => Err("use text, numeric, decimal, email, tel, url or search for inputmode".into()),
        }
    }
}

pub struct FormPlan {
    pub(super) plan: Plan,
    pub(super) fields: usize,
}

impl FormPlan {
    pub fn profile() -> Result<Self, String> {
        Self::admit(
            include_bytes!(concat!(env!("OUT_DIR"), "/profile.plan")),
            true,
        )
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        Self::admit(bytes, false)
    }

    fn admit(bytes: &[u8], embedded: bool) -> Result<Self, String> {
        let plan = Plan::decode_admitted::<{ LINKS.admitted_tables_mask() }>(bytes)
            .map_err(|e| format!("rebuild the form with contract build --target windows: {e:?}"))?;
        if !plan.regions.is_empty()
            || !plan.routes.is_empty()
            || !plan.component_uses.is_empty()
            || !plan.surfaces.is_empty()
            || plan.router.is_some()
        {
            return Err("use a fixed form without regions, routes or embedded components".into());
        }
        if !plan.sources.is_empty()
            || !plan.resources.is_empty()
            || !plan.fetches.is_empty()
            || !plan.modules.is_empty()
            || !plan.timers.is_empty()
            || !plan.sequences.is_empty()
            || plan.slots.iter().any(|s| s.persist)
            || exact_core_plan::any_command(&plan, |_, _| true)
        {
            return Err("use local state without services, commands, timers or persistence".into());
        }
        let mut slots = BTreeSet::new();
        let mut submits = BTreeSet::new();
        for node in plan.nodes.iter() {
            if let Some(slot) = field_slot(&plan, node, embedded, &mut submits)? {
                if !slots.insert(slot) {
                    return Err("use a distinct state slot for each field".into());
                }
            }
        }
        if slots.is_empty() {
            return Err("include an input or textarea in the form".into());
        }
        // A later field can own a slot written by an earlier submit handler.
        for id in submits {
            let action = plan.action(id);
            for op in exact_plan::bytecode::instructions(plan.code(action.body)) {
                let op = op.map_err(|_| "invalid submit action")?;
                if op.op == Opcode::StoreSlot && slots.contains(&SlotsId(op.args[0] as u32)) {
                    return Err("submit cannot change the value of a live field".into());
                }
            }
        }
        LINKS.admit_selected::<false>(&plan)?.require_supported()?;
        Ok(Self {
            plan,
            fields: slots.len(),
        })
    }
}

fn field_slot(
    plan: &Plan,
    node: NodesRow,
    embedded: bool,
    submits: &mut BTreeSet<exact_plan::ActionsId>,
) -> Result<Option<SlotsId>, String> {
    let field = match NodeType::from_wire(node.node_type) {
        Some(NodeType::View | NodeType::Text) if node.handlers.is_empty() => false,
        Some(NodeType::TextInput) => true,
        _ => return Err("use only views, text labels and editable fields".into()),
    };
    let mut value = None;
    for id in node.bindings.iter() {
        let b = plan.binding(id);
        let code = plan.code(b.expr);
        if b.kind == BindingKind::Style {
            if !exact_plan::is_literal(plan, code) {
                return Err("keep the form layout independent of live edits".into());
            }
            continue;
        }
        use PropId::*;
        match PropId::from_wire(b.id) {
            Some(Text) if !field => (),
            Some(Value) if field && value.is_none() => {
                value = Some(SlotsId(
                    direct(code, Opcode::LoadSlot)
                        .ok_or("bind the field value directly to a state slot")?,
                ));
            }
            Some(Placeholder) if field => {
                direct(code, Opcode::Str).ok_or("use a constant placeholder")?;
            }
            Some(InputMode) if field => {
                let id = direct(code, Opcode::Str).ok_or("use a constant inputmode")?;
                Keyboard::parse(plan.str(exact_plan::StrId(id)))?;
            }
            Some(Type) if field => {
                match direct(code, Opcode::Str).map(|i| plan.str(exact_plan::StrId(i))) {
                    Some("text") => (),
                    Some("password") if embedded => (),
                    _ => return Err("use plain text fields in a supplied plan".into()),
                }
            }
            Some(AccessibilityLabel | TestId | Id | SemanticTag | Maxlength)
                if exact_plan::is_literal(plan, code) => {}
            Some(prop) => {
                return Err(format!(
                    "remove unsupported or dynamic form property {prop:?}"
                ))
            }
            None => return Err("unknown form property".into()),
        }
    }

    if !field {
        return Ok(None);
    }
    let slot = value.ok_or("bind each field to a state slot")?;
    if plan.type_(plan.slot(slot).ty).kind != TypeKind::String {
        return Err("bind the field to a string".into());
    }
    let mut assign = Asm::new();
    assign.load_param(0).store_slot(slot);
    let assign = assign.finish();
    let mut input = false;
    let mut submit = false;
    for id in node.handlers.iter() {
        let handler = plan.handler(id);
        let action = plan.action(handler.action);
        if handler.event == EventKind::Submit {
            if submit || embedded || !handler.args.is_empty() || action.params.len != 0 {
                return Err("use one submit action without arguments on an ordinary input".into());
            }
            submits.insert(handler.action);
            submit = true;
        } else if !input
            && handler.event == EventKind::Input
            && handler.args.is_empty()
            && action.params.len == 1
            && plan.code(action.body) == assign
        {
            input = true;
        } else {
            return Err(
                "use one input action that assigns its argument to the field's own state".into(),
            );
        }
    }
    if !input {
        return Err("supply an input action for each field".into());
    }
    Ok(Some(slot))
}
