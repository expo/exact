//! What the verifier asks of a failure: which one is active, and whether the screen reads it.
use super::*;

impl<const DATA: bool, const SELECT: u32> Session<DATA, SELECT> {
    pub(super) fn failed_resource(&self, index: usize) -> Option<(FailureTarget, &str)> {
        use exact_core_eval::ResourcePart::{Failed, FailedMore, FailureMore};
        if !DATA || index >= self.plan.resources.len() {
            return None;
        }
        let state = self.state.as_ref()?;
        let data = state.data.as_ref()?;
        let message = |cell: usize| {
            let Value::Option(Some(inner)) = &state.graph.slots.get(cell)?.value else {
                return None;
            };
            let Value::Record(fields) = inner.as_ref() else {
                return None;
            };
            fields.get(1)?.as_str()
        };
        if state.resource_flag(index, Failed) {
            let detail = state
                .failure_cell(index)
                .and_then(message)
                .or_else(|| data.failure_message(index))
                .unwrap_or("failed");
            return Some((FailureTarget::Head(index), detail));
        }
        if SELECT & crate::PAGINATED != 0
            && self
                .plan
                .pagination(exact_plan::ResourcesId(index as u32))
                .is_some()
            && state.resource_flag(index, FailedMore)
        {
            let detail = message(data.cell(index, FailureMore)).unwrap_or("failed");
            return Some((FailureTarget::Tail(index), detail));
        }
        None
    }

    /// Return the declared name and active failure message, including a failed page tail.
    pub fn failed_resources(&self) -> Vec<(String, String)> {
        self.plan
            .resources
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                let (_, message) = self.failed_resource(index)?;
                Some((self.plan.str(row.name).to_owned(), message.to_owned()))
            })
            .collect()
    }

    /// A visible node must read the failure that is active for this target.
    pub fn failure_read_target(
        &self,
        slots: &[SlotId],
        resource: Option<usize>,
        mutation: Option<usize>,
    ) -> Result<bool, String> {
        let Some(state) = self.state.as_ref() else {
            return Ok(false);
        };
        let p = &*self.plan;
        let target = if let Some(index) = resource {
            self.failed_resource(index).map(|(target, _)| target)
        } else {
            mutation
                .filter(|&index| self.mutation_failed(index))
                .map(FailureTarget::Mutation)
        };
        let Some(target) = target else {
            return Ok(false);
        };
        let changes = BTreeMap::new();
        self.any_shown(slots, |ctx, uses, code| {
            eval_reads_failure::<DATA>(p, state, &changes, ctx, uses, code, target)
        })
    }

    /// Whether a visible node would show something else with `before` in those root states.
    pub fn shows_change_from(
        &self,
        slots: &[SlotId],
        before: &[(SlotsId, Value)],
    ) -> Result<bool, String> {
        let Some(state) = self.state.as_ref() else {
            return Ok(false);
        };
        let changes = BTreeMap::new();
        self.any_shown(slots, |ctx, uses, code| {
            let value = |replaced| {
                eval_replaced::<DATA>(&self.plan, state, &changes, ctx, uses, code, replaced)
            };
            Ok(match (value(&[])?, value(before)?) {
                (Some(now), Some(then)) => now != then,
                _ => false,
            })
        })
    }

    /// Whether the last send of `mutation` failed.
    pub fn mutation_failed(&self, mutation: usize) -> bool {
        self.state.as_ref().is_some_and(|state| {
            let cell = data::mutation_cell(state.mutation_start, mutation, true);
            DATA && mutation < self.plan.mutations.len()
                && (state.graph.slots.get(cell))
                    .is_some_and(|s| matches!(s.value, Value::Option(Some(_))))
        })
    }

    /// Whether `accepts` holds for a binding of these nodes or for the subject of a region
    /// around one. It gets the row's context and the component uses around the code.
    fn any_shown(
        &self,
        slots: &[SlotId],
        accepts: impl Fn(Option<&Context<Value>>, &[u32], exact_plan::Code) -> Result<bool, String>,
    ) -> Result<bool, String> {
        let p = &*self.plan;
        for &slot in slots {
            let Some((node_id, ctx)) = self.mounted_context(slot) else {
                continue;
            };
            let reads = |uses: &[u32], code| accepts(ctx, uses, code);
            let use_chain = self.component_use_chain(slot);
            let node = p.node(node_id);
            for b in node_bindings(p, &node) {
                if !b.is_prop(crate::vocab::PropId::TestId) && reads(&use_chain, b.expr)? {
                    return Ok(true);
                }
            }
            let (mut cur_node, mut cur_arm) = (node.parent, node.arm);
            let mut active_uses = use_chain.as_slice();
            while cur_node.is_some() || cur_arm.is_some() {
                if let Some(arm_id) = cur_arm {
                    let region_id = p.arm(arm_id).region;
                    if p.is_component_region(region_id) {
                        if let Some((&use_id, rest)) = active_uses.split_last() {
                            let u = p.component_use(exact_plan::ComponentUsesId(use_id));
                            active_uses = rest;
                            cur_node = u.parent;
                            cur_arm = u.arm;
                            continue;
                        }
                        break;
                    }
                    let region = p.region(region_id);
                    if reads(active_uses, region.subject)? {
                        return Ok(true);
                    }
                    cur_node = region.parent;
                    cur_arm = region.arm;
                } else if let Some(parent_id) = cur_node {
                    let parent = p.node(parent_id);
                    cur_node = parent.parent;
                    cur_arm = parent.arm;
                }
            }
        }
        Ok(false)
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum FailureTarget {
    Head(usize),
    Tail(usize),
    Mutation(usize),
}

struct FailureObserver<'a, S: Scope> {
    plan: &'a Plan,
    inner: &'a mut S,
    use_chain: &'a [u32],
    target: Option<FailureTarget>,
    /// Root states read as these values instead of their own.
    replaced: &'a [(SlotsId, Value)],
    hit: bool,
    depth: u8,
    remaining: u32,
}

impl<S: Scope> Scope for FailureObserver<'_, S> {
    fn component_prop(
        &mut self,
        plan: &Plan,
        derive: u32,
        pc: usize,
        _depth: usize,
    ) -> Result<Option<Value>, Trap> {
        for idx in (0..self.use_chain.len()).rev() {
            let u = plan.component_use(exact_plan::ComponentUsesId(self.use_chain[idx]));
            let def = plan.component_def(u.def);
            if let Some(offset) = derive.checked_sub(def.props.start) {
                if offset < def.props.len {
                    if let Some(arg_id) = u.args.iter().nth(offset as usize) {
                        let Ok(steps) =
                            exact_core_eval::lower(&plan.code_at(plan.arg(arg_id).expr))
                        else {
                            break;
                        };
                        if self.depth == 64 {
                            return Err(Trap::CallDepth { pc });
                        }
                        let Some(next) = self.remaining.checked_sub(1) else {
                            return Err(Trap::IterationLimit { pc });
                        };
                        self.remaining = next;
                        let saved = self.use_chain;
                        self.use_chain = &saved[..idx];
                        self.depth += 1;
                        let res = exact_core_eval::run(&steps, plan, self);
                        self.depth -= 1;
                        self.use_chain = saved;
                        return res.map(Some);
                    }
                }
            }
        }
        self.inner.component_prop(plan, derive, pc, _depth)
    }
    exact_core_eval::forward_scope!(inner;
        routes, clock, executable, cut, param, index, bound, item,
    );
    fn slot(&mut self, id: SlotsId, pc: usize) -> Result<Value, Trap> {
        match self.replaced.iter().find(|(slot, _)| *slot == id) {
            Some((_, value)) => Ok(value.clone()),
            None => self.inner.slot(id, pc),
        }
    }
    fn derive(&mut self, index: u32, pc: usize) -> Result<Value, Trap> {
        if self.depth == 64 {
            return Err(Trap::CallDepth { pc });
        }
        let Some(row) = self.plan.derives.get(index as usize) else {
            return Err(Trap::Malformed { pc });
        };
        let Some(next) = self.remaining.checked_sub(1) else {
            return Err(Trap::IterationLimit { pc });
        };
        self.remaining = next;
        let Ok(steps) = exact_core_eval::lower(&self.plan.code_at(row.body)) else {
            return self.inner.derive(index, pc);
        };
        self.depth += 1;
        let evaluated = exact_core_eval::run(&steps, self.plan, self);
        self.depth -= 1;
        let val = evaluated?;
        if !row.unsettled && self.replaced.is_empty() {
            return self.inner.derive(index, pc).or(Ok(val));
        }
        Ok(val)
    }
    fn resource(
        &mut self,
        index: u32,
        part: exact_core_eval::ResourcePart,
        pc: usize,
    ) -> Result<Value, Trap> {
        use exact_core_eval::ResourcePart::{Failed, FailedMore, FailureMore};
        self.hit |= match part {
            Failed => self.target == Some(FailureTarget::Head(index as usize)),
            FailedMore | FailureMore => self.target == Some(FailureTarget::Tail(index as usize)),
            _ => false,
        };
        self.inner.resource(index, part, pc)
    }
    fn resource_failure(&mut self, index: usize, pc: usize) -> Result<Value, Trap> {
        self.hit |= self.target == Some(FailureTarget::Head(index));
        self.inner.resource_failure(index, pc)
    }
    fn mutation(&mut self, index: usize, failed: bool, pc: usize) -> Result<Value, Trap> {
        self.hit |= failed && self.target == Some(FailureTarget::Mutation(index));
        self.inner.mutation(index, failed, pc)
    }
    fn mutation_failure(&mut self, index: usize, pc: usize) -> Result<Value, Trap> {
        self.hit |= self.target == Some(FailureTarget::Mutation(index));
        self.inner.mutation_failure(index, pc)
    }
}

fn eval_reads_failure<const DATA: bool>(
    plan: &Plan,
    state: &State,
    changes: &BTreeMap<usize, Value>,
    ctx: Option<&Context<Value>>,
    use_chain: &[u32],
    code: exact_plan::Code,
    target: FailureTarget,
) -> Result<bool, String> {
    let read = observe::<DATA>(
        plan,
        state,
        changes,
        ctx,
        use_chain,
        code,
        Some(target),
        &[],
    )?;
    Ok(read.is_some_and(|(_, hit)| hit))
}

/// The value of `code` with `replaced` in those root states.
fn eval_replaced<const DATA: bool>(
    plan: &Plan,
    state: &State,
    changes: &BTreeMap<usize, Value>,
    ctx: Option<&Context<Value>>,
    use_chain: &[u32],
    code: exact_plan::Code,
    replaced: &[(SlotsId, Value)],
) -> Result<Option<Value>, String> {
    let read = observe::<DATA>(plan, state, changes, ctx, use_chain, code, None, replaced)?;
    Ok(read.map(|(value, _)| value))
}

/// The value of `code` and whether it read `target`. `None` when it cannot run.
#[allow(clippy::too_many_arguments)]
fn observe<const DATA: bool>(
    plan: &Plan,
    state: &State,
    changes: &BTreeMap<usize, Value>,
    ctx: Option<&Context<Value>>,
    use_chain: &[u32],
    code: exact_plan::Code,
    target: Option<FailureTarget>,
    replaced: &[(SlotsId, Value)],
) -> Result<Option<(Value, bool)>, String> {
    let Ok(steps) = exact_core_eval::lower(&plan.code_at(code)) else {
        return Ok(None);
    };
    let mut image = Image::<DATA>::new(state, changes);
    if let Some(ctx) = ctx {
        image.context = ctx.clone();
    }
    let mut obs = FailureObserver {
        plan,
        inner: &mut image,
        use_chain,
        target,
        replaced,
        hit: false,
        depth: 0,
        remaining: 65_536,
    };
    match exact_core_eval::run(&steps, plan, &mut obs) {
        Ok(value) => Ok(Some((value, obs.hit))),
        Err(Trap::CallDepth { .. } | Trap::IterationLimit { .. }) => {
            Err("a failure view exceeds the verifier's derive-read bound".into())
        }
        Err(_) => Ok(None),
    }
}
