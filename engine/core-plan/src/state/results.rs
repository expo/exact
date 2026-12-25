//! A result belongs to one pair of adjacent visits in this session.
//! The weak address distinguishes a remount even when both visits survive.
use super::*;
use actions::Call;
use alloc::rc::Weak;

pub(super) struct Receiver {
    address: Weak<str>,
    action: ActionsId,
}

type Opening = ((u64, u64), Receiver);

pub(super) enum Intent {
    Push(ActionsId),
    Back(Value),
}

impl Intent {
    pub(super) fn stage<const DATA: bool, const SELECT: u32>(
        self,
        plan: &Plan,
        state: &State,
        context: &Context<Value>,
        next: &Value,
        locals: &mut LocalWrites<Value>,
        journal: &mut Vec<String>,
    ) -> Result<Option<Opening>, ActionError> {
        let (routes, _) = state.routing().ok_or(ActionError::MissingRouter)?;
        let current = &state.graph.slots[plan.router.unwrap().0 as usize].value;
        let from = routes
            .top_visit(current)
            .ok_or(ActionError::RouterRefused)?;
        let to = routes.top_visit(next).ok_or(ActionError::RouterRefused)?;
        if from == to {
            return Ok(None);
        }
        let top = routes.top_entry(current);
        if !(0..context.cut(None).unwrap_or(0))
            .any(|d| context.item(d).is_some_and(|(entry, _)| Some(entry) == top))
        {
            return Err(ActionError::RouterRefused);
        }
        match self {
            Self::Push(action) => {
                let write = plan
                    .action(action)
                    .writes
                    .iter()
                    .next()
                    .ok_or(ActionError::RouterRefused)?;
                let address = context
                    .owner_address(plan.write(write).slot.0)
                    .ok_or(ActionError::RouterRefused)?;
                Ok(Some(((from, to), Receiver { address, action })))
            }
            Self::Back(value) => {
                let Some(receiver) = state.receivers.get(&(to, from)) else {
                    return Ok(None);
                };
                let Some(owner) = state
                    .region
                    .as_ref()
                    .and_then(|r| r.live.mounted_context(&receiver.address))
                else {
                    return Ok(None);
                };
                let args = [value];
                let snapshot = BTreeMap::new();
                let mut scope = Image::<DATA, SELECT>::new(state, &snapshot);
                scope.context = owner.clone();
                scope.evaluate(plan, Call::new(plan, receiver.action, &args)?)?;
                let mut turn = scope.intents()?;
                for (id, value) in turn.writes {
                    let slot = plan.slot(id);
                    check_value(plan, slot.ty, &value, false)
                        .map_err(|e| ActionError::write(e, plan.str(slot.name)))?;
                    owner
                        .stage(locals, id.0, value, exact_core_eval::equivalent)
                        .map_err(|_| ActionError::RouterRefused)?;
                }
                journal.append(&mut turn.journal);
                Ok(None)
            }
        }
    }
}

impl State {
    pub(super) fn commit_results(&mut self, plan: &Plan, opening: Option<Opening>) {
        if let Some((pair, receiver)) = opening {
            self.receivers.insert(pair, receiver);
        }
        if self.receivers.is_empty() {
            return;
        }
        let current = &self.graph.slots[plan.router.unwrap().0 as usize].value;
        let pairs = self.routing().unwrap().0.visit_pairs(current);
        self.receivers.retain(|pair, r| {
            pairs.contains(pair)
                && self
                    .region
                    .as_ref()
                    .is_some_and(|region| region.live.mounted_context(&r.address).is_some())
        });
    }
}
