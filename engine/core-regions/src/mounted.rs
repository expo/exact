//! Mounted static sites and their event targets.
#[cfg(exact_core_no_std)]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
use alloc::{boxed::Box, collections::BTreeMap, rc::Rc};
use core::cell::RefCell;
use exact_core::{slot::PagedColumn, SlotId};
use exact_core_eval::{Scope, Step, Trap};
use exact_plan::{ActionsId, EventKind, NodesId, Plan, StrId, Value};

type Lower = fn(&[u8]) -> Result<Vec<Step>, String>;

/// Code rows checked at boot and kept only once run: an untrusted plan is refused at
/// open as before, but a body costs no retained memory until its first evaluation (P9).
/// Identical bytecode shares its lowered steps when run.
#[derive(Default)]
pub struct Bodies(Option<Lower>, RefCell<BTreeMap<Box<[u8]>, Rc<[Step]>>>);

impl Bodies {
    pub fn new<'p>(lower: Lower, all: impl Iterator<Item = &'p [u8]>) -> Result<Self, String> {
        let mut seen = alloc::collections::BTreeSet::new(); // Identical bytecode is checked once.
        let mut fresh = all.filter(|bytes| seen.insert(*bytes));
        fresh.try_for_each(|bytes| lower(bytes).map(drop))?;
        Ok(Self(Some(lower), RefCell::default()))
    }
    /// The steps of row `i`, whose code is `bytes`, lowered on first use.
    pub fn get(&self, _i: u32, bytes: &[u8]) -> Result<Rc<[Step]>, Trap> {
        let mut kept = self.1.borrow_mut();
        if let Some(steps) = kept.get(bytes) {
            return Ok(steps.clone());
        }
        let steps: Rc<[Step]> = self
            .0
            .and_then(|lower| lower(bytes).ok())
            .ok_or(Trap::Malformed { pc: 0 })?
            .into();
        kept.insert(Box::from(bytes), steps.clone());
        Ok(steps)
    }
}

#[derive(Default)]
pub struct Sites {
    pub names: exact_core::scene_names::Names,
    nodes: PagedColumn<(NodesId, Option<StrId>)>,
    arguments: Bodies,
}

#[derive(Debug, PartialEq)]
pub enum EventError {
    UnknownTarget(SlotId),
    MissingHandler(EventKind),
    ControlPayload(String),
    Argument(Trap),
}

impl Sites {
    pub fn new(p: &Plan, lower: fn(&[u8]) -> Result<Vec<Step>, String>) -> Result<Self, String> {
        Ok(Self {
            arguments: Bodies::new(lower, p.args.iter().map(|a| p.code(a.expr)))?,
            ..Self::default()
        })
    }
    pub fn mount(
        &mut self,
        plan: &Plan,
        id: SlotId,
        row: NodesId,
        control: Option<StrId>,
    ) -> Result<(), exact_core::CoreFault> {
        self.names.show(id, false)?;
        let control = control.filter(|id| {
            "checkbox radio file date time datetime-local"
                .split_ascii_whitespace()
                .any(|t| plan.str(*id).eq_ignore_ascii_case(t))
        });
        self.nodes.insert(id, (row, control))
    }

    pub fn node(&self, id: SlotId) -> Option<NodesId> {
        self.nodes.get(id).map(|(row, _)| *row)
    }
    pub fn handler(
        &self,
        p: &Plan,
        target: SlotId,
        occurrence: Option<NodesId>,
        kind: EventKind,
    ) -> Result<exact_plan::HandlersRow, EventError> {
        let row = occurrence
            .or_else(|| self.node(target))
            .ok_or(EventError::UnknownTarget(target))?;
        // A virtual list inserts layout wrappers between a link and its
        // navigation handler. These slots have no declaration in the plan.
        p.nodes
            .get(row.0 as usize)
            .ok_or(EventError::UnknownTarget(target))?
            .handlers
            .iter()
            .map(|id| p.handler(id))
            .find(|h| h.event == kind)
            .cloned()
            .ok_or(EventError::MissingHandler(kind))
    }
    pub fn invocation(
        &self,
        p: &Plan,
        target: SlotId,
        occurrence: Option<NodesId>,
        kind: EventKind,
        payload: Option<Value>,
        scope: &mut dyn Scope,
        run: Option<fn(&[Step], &Plan, &mut dyn Scope) -> Result<Value, Trap>>,
    ) -> Result<(ActionsId, Vec<Value>), EventError> {
        let handler = self.handler(p, target, occurrence, kind)?;
        if let Some(control) = self
            .nodes
            .get(target)
            .and_then(|n| n.1)
            .filter(|_| payload.is_some())
        {
            return Err(EventError::ControlPayload(p.str(control).into()));
        }
        #[cfg(all(feature = "app-modules", not(exact_core_no_std)))]
        if p.view_event_name(&handler).is_some() {
            let row = occurrence
                .or_else(|| self.node(target))
                .ok_or(EventError::UnknownTarget(target))?;
            let text = payload
                .as_ref()
                .and_then(Value::as_str)
                .ok_or(EventError::MissingHandler(kind))?;
            return named_event(p, row, text);
        }
        let run = run.ok_or(EventError::Argument(Trap::Malformed { pc: 0 }))?;
        let mut params = handler
            .args
            .iter()
            .map(|id| (id.0, p.code(p.args[id.0 as usize].expr)))
            .map(|(i, code)| run(&self.arguments.get(i, code)?, p, scope))
            .collect::<Result<Vec<_>, _>>()
            .map_err(EventError::Argument)?;
        // Only append optional host records when the action takes another argument.
        let takes = p
            .actions
            .get(handler.action.0 as usize)
            .map_or(0, |a| a.params.len);
        if !matches!(
            kind,
            EventKind::Navigate
                | EventKind::Keyboardgeometrychange
                | EventKind::Dragenter
                | EventKind::Dragover
                | EventKind::Dragleave
                | EventKind::Drop
        ) || params.len() < takes as usize
        {
            params.extend(payload);
        }
        Ok((handler.action, params))
    }
}

/// Decode only the handler declared on this mount. The marker occupies an
/// argument row in the plan but is never a parameter of the authored action.
#[cfg(all(feature = "app-modules", not(exact_core_no_std)))]
fn named_event(p: &Plan, site: NodesId, text: &str) -> Result<(ActionsId, Vec<Value>), EventError> {
    use exact_js_value::{from_json, PlanShapes};
    let invalid = || EventError::ControlPayload("invalid typed view event".into());
    let event: serde_json::Value = serde_json::from_str(text).map_err(|_| invalid())?;
    let name = event["exact:event"].as_str().ok_or_else(invalid)?;
    let args = event["args"].as_array().ok_or_else(invalid)?;
    let h = p
        .node(site)
        .handlers
        .iter()
        .map(|id| p.handler(id))
        .find(|h| p.view_event_name(h) == Some(name))
        .ok_or(EventError::MissingHandler(EventKind::Message))?;
    let params = p.action(h.action).params;
    if args.len() != params.len as usize {
        return Err(invalid());
    }
    let mut shapes = PlanShapes::new(p);
    let values = params
        .iter()
        .zip(args)
        .map(|(id, json)| {
            let ty = shapes.shape(p.param(id).ty).map_err(|_| invalid())?;
            from_json(json, &ty).map_err(|_| invalid())
        })
        .collect::<Result<_, _>>()?;
    Ok((h.action, values))
}

#[test]
fn repeated_bodies_share_steps_without_merging_distinct_programs() {
    use exact_plan::Opcode::{Bool, Return};
    let yes = [Bool as u8, 1, Return as u8];
    let no = [Bool as u8, 0, Return as u8];
    let bodies = Bodies::new(
        exact_core_eval::lower,
        [&yes[..], &no[..], &yes[..]].into_iter(),
    )
    .unwrap();
    let a = bodies.get(0, &yes).unwrap();
    let b = bodies.get(1, &no).unwrap();
    let c = bodies.get(2, &yes).unwrap();
    assert!(!Rc::ptr_eq(&a, &b));
    assert!(Rc::ptr_eq(&a, &c));
}
