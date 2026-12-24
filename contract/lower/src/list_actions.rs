//! The press and its terminal send commit together. Only the runner can
//! settle the mutation. The view projects that outcome at the captured keys
//! in the originating list, even when a button has since been recycled.
use crate::{err, expr, prop_row, LowerError, Lowerer, IMPLIED};
use contract_syntax::{Attr, Expr, MutationMode, Node, Span, Stmt};
use contract_types::{Scope, Ty};
use exact_kernel_style::PropId;
use exact_plan::{
    asm::Asm, ActionsId, ArmsId, BindingsRow, Code, MutationsId, Opcode, SlotsId, Stdlib, TypesId,
    Value,
};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct ListActions {
    pub row: Option<(ArmsId, Expr)>,
    pub actions: BTreeMap<ActionsId, Invocation>,
}

#[derive(Clone, Copy)]
pub(super) struct Invocation {
    target: SlotsId,
    ty: TypesId,
    mutation: Option<MutationsId>,
}

impl Invocation {
    pub fn start(self, asm: &mut Asm) {
        asm.load_param(0)
            .field(0)
            .call(Stdlib::First)
            .simple(Opcode::Unwrap)
            .load_param(1)
            .record(self.ty)
            .store_slot(self.target);
    }
}

impl Lowerer<'_> {
    pub(super) fn declare_list_action(
        &mut self,
        index: usize,
        writes: &mut Vec<SlotsId>,
    ) -> Result<Invocation, LowerError> {
        let action = &self.root.actions[index];
        let effects = action.effects();
        let mut sends = effects.iter().filter(|e| e.send);
        let mutation = if let Some(send) = sends.next() {
            let m = self.mutation_names[send.target];
            if sends.next().is_some()
                || !matches!(action.body.last(), Some(Stmt::Send { .. }))
                || self.root.mutations[m].mode != MutationMode::Newest
                || self.root.actions.iter().enumerate().any(|(i, a)| {
                    i != index
                        && a.effects()
                            .iter()
                            .any(|other| other.send && other.target == send.target)
                })
            {
                return err("lower-handler-type", format!("`{}` takes a `ListActionEvent`. End it with one terminal `send` to its own mutation without `queue` or `parallel`, or use a synchronous confirmation action.", action.name), action.span);
            }
            Some(self.mutations[m])
        } else {
            None
        };
        let key = self.ty_id(&Ty::String)?;
        let list = self.ty_id(&Ty::Number)?;
        let ty = self.b.record("@list", &[("key", key), ("list", list)]);
        let mut init = Asm::new();
        init.str(self.b.str("")).number(-1.).record(ty);
        let empty = self.b.code(init);
        let name = format!("@list/{}", action.name);
        let target = self.b.slot(&name, ty, empty);
        if let Some(sites) = &mut self.sites {
            sites.slots.push(crate::Declared {
                name,
                ..sites.actions[index].clone()
            });
        }
        writes.push(target);
        Ok(Invocation {
            target,
            ty,
            mutation,
        })
    }

    pub(super) fn list_event(
        &mut self,
        tag: &str,
        ai: usize,
        span: Span,
        scope: &Scope,
        mut locals: u16,
    ) -> Result<Vec<Code>, LowerError> {
        let Some((list, key)) = self.list_actions.row.clone().filter(|_| {
            tag == "button" && self.list_actions.actions.contains_key(&self.actions[ai])
        }) else {
            return err("lower-handler-type", "Use a `ListActionEvent` on a button in a keyed list row. Outside the row, pass the key explicitly to an action taking a string.", span);
        };
        let mut asm = Asm::new();
        let ty = expr::compile(self, &mut asm, &key, scope, &mut locals)?;
        if !ty.is_string() {
            return err("lower-handler-type", "A `ListActionEvent` needs string keys. Use a string key or pass the row key to a button action explicitly.", span);
        }
        if let Some(sites) = &mut self.sites {
            sites.list_action.get_or_insert(span);
        }
        asm.list(1).record(self.ty_ids["ListActionEvent"]);
        Ok(vec![
            self.b.code(asm),
            self.b.constant(&Value::Number(list.0.into())),
        ])
    }

    fn invocation(&self, attrs: &[Attr]) -> Option<Invocation> {
        let press = attrs.iter().find(|a| a.name == "press")?;
        let (_, _, i, _) = self.handler_target(press).ok()?;
        self.list_actions.actions.get(&self.actions[i]).copied()
    }

    fn targeted(
        &mut self,
        asm: &mut Asm,
        invocation: Invocation,
        scope: &Scope,
        mut locals: u16,
    ) -> Result<(), LowerError> {
        let (list, key) = self.list_actions.row.clone().unwrap();
        let other = asm.label();
        let end = asm.label();
        asm.load_slot(invocation.target)
            .field(1)
            .number(list.0.into())
            .simple(Opcode::Eq)
            .jump_if_false(other);
        asm.load_slot(invocation.target).field(0);
        expr::compile(self, asm, &key, scope, &mut locals)?;
        asm.simple(Opcode::Eq).jump(end);
        asm.place(other).bool(false).place(end);
        Ok(())
    }

    pub(super) fn list_binding(
        &mut self,
        tag: &str,
        attrs: &[Attr],
        children: &[Node],
        scope: &Scope,
        mut locals: u16,
    ) -> Result<Option<BindingsRow>, LowerError> {
        if self.list_actions.row.is_none() {
            return Ok(None);
        }
        let mut asm = Asm::new();
        let prop = match tag {
            "button" => {
                let Some(invocation) = self.invocation(attrs) else {
                    return Ok(None);
                };
                let Some(m) = invocation.mutation else {
                    return Ok(None);
                };
                let idle = asm.label();
                let end = asm.label();
                // Every input path checks the live disabled binding, including
                // a press posted before the host receives the pending frame.
                asm.pending_mutation(m).jump_if_false(idle);
                self.targeted(&mut asm, invocation, scope, locals)?;
                asm.jump_if_false(idle).bool(true).jump(end).place(idle);
                if let Some(disabled) = attrs.iter().find(|a| a.name == "disabled") {
                    expr::compile(self, &mut asm, &disabled.value, scope, &mut locals)?;
                } else {
                    asm.bool(false);
                }
                asm.place(end);
                PropId::Disabled
            }
            "scroll" if attrs.iter().any(|a| a.name == "swipeContent") => {
                let actions = children
                    .iter()
                    .filter_map(|child| match child {
                        Node::Element { tag, attrs, .. } if tag == "button" => {
                            self.invocation(attrs)
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                if actions.is_empty() {
                    return Ok(None);
                }
                if let Some(a) = attrs.iter().find(|a| a.name == "scrollLeft") {
                    return err("lower-handler-type", "Omit `scrollLeft` on a swipe row with a `ListActionEvent`. Its action closes the row when it finishes.", a.span);
                }
                let generated = attrs
                    .iter()
                    .any(|a| a.name == "swipeTrailing" && !a.written);
                if generated && actions.iter().all(|a| a.mutation.is_none()) {
                    return Ok(None);
                }
                let close = asm.label();
                let end = asm.label();
                let pending = asm.label();
                for action in actions {
                    let next = asm.label();
                    self.targeted(&mut asm, action, scope, locals)?;
                    asm.jump_if_false(next);
                    if let Some(m) = action.mutation {
                        asm.pending_mutation(m).jump_if_false(close).jump(pending);
                    } else {
                        asm.jump(close);
                    }
                    asm.place(next);
                }
                if generated {
                    asm.jump(close);
                }
                // Withdraw the last request during a retry. Both Apple hosts
                // apply a fresh zero offset once, after success or failure.
                asm.place(pending)
                    .simple(Opcode::None)
                    .jump(end)
                    .place(close)
                    .number(0.)
                    .simple(Opcode::Some)
                    .place(end);
                PropId::ScrollLeft
            }
            _ => return Ok(None),
        };
        Ok(Some(prop_row(prop, self.b.code(asm), IMPLIED)))
    }
}
