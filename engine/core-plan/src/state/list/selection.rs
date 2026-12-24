//! Selection is a projection of the logical key order, including unmounted rows.
use super::*;
use exact_core_regions::key_identity;

struct Binding {
    action: ActionsId,
    keys: SlotsId,
    anchor: SlotsId,
}

impl List {
    fn ordered(&self, previous: &Value, values: &[Value]) -> Value {
        let index = self.index.borrow();
        let positions: BTreeSet<_> = values
            .iter()
            .filter_map(|v| index.position(&key_identity(v)?))
            .collect();
        selection(
            previous,
            positions.into_iter().map(|i| self.row(i).key.clone()),
        )
    }

    // The committed keys are sorted by position. A recycled row can find its
    // selection without scanning all the keys or evaluating the row key again.
    pub(super) fn project_selection(
        &self,
        p: &Plan,
        scope: &mut dyn Scope,
        i: usize,
        nodes: &mut [Node<Value>],
        reads: &mut BTreeSet<usize>,
    ) -> Result<(), Trap> {
        let Some(binding) = self.binding(p) else {
            return Ok(());
        };
        let value = scope.slot(binding.keys, 0)?;
        reads.insert(binding.keys.0 as usize);
        let index = self.index.borrow();
        let selected = keys(&value).is_some_and(|values| {
            values
                .binary_search_by_key(&Some(i), |v| index.position(&key_identity(v)?))
                .is_ok()
        });
        let id = crate::vocab::PropId::AccessibilitySelected as u16;
        let row = nodes.first_mut().ok_or(Trap::Malformed { pc: 0 })?;
        let (_, value) = row
            .fields
            .iter_mut()
            .find(|(field, _)| matches!(field, Field::Column(key, _) if *key == id))
            .ok_or(Trap::Malformed { pc: 0 })?;
        *value = Some(Value::Bool(selected));
        Ok(())
    }

    fn binding(&self, p: &Plan) -> Option<Binding> {
        let parent = p.regions[self.site.region as usize].parent?;
        let action = crate::lists::selection(p, &p.node(parent))?;
        let mut writes = p.action(action).writes.iter().map(|i| p.write(i).slot);
        Some(Binding {
            action,
            keys: writes.next()?,
            anchor: writes.next()?,
        })
    }
}

fn keys(value: &Value) -> Option<&[Value]> {
    match value {
        Value::Option(Some(inner)) => keys(inner),
        Value::List(items) => Some(items),
        _ => None,
    }
}

fn selection(previous: &Value, values: impl Iterator<Item = Value>) -> Value {
    let next = Value::list(values.collect());
    if matches!(previous, Value::Option(_)) {
        Value::some(next)
    } else {
        next
    }
}

pub(in crate::state) struct RowSelection<'a> {
    list: &'a List,
    action: ActionsId,
    value: &'a Value,
    anchor: &'a str,
    row: usize,
}

impl<const DATA: bool, const SELECT: u32> Session<DATA, SELECT> {
    pub(in crate::state) fn initialize_selection(&mut self) -> Result<(), ActionError> {
        let mut intents = ActionIntents::default();
        for (_, list) in self.mounted_lists() {
            let Some(binding) = list.binding(&self.plan) else {
                continue;
            };
            let Some(value) = self.slot(binding.keys) else {
                continue;
            };
            if let Some(values) = keys(value).filter(|v| !v.is_empty()) {
                let next = list.ordered(value, values);
                if &next != value {
                    intents.writes.push((binding.keys, next));
                }
            }
        }
        if !intents.writes.is_empty() {
            self.settle_intents(intents)?;
        }
        Ok(())
    }

    pub(in crate::state) fn row_selection(&self, target: SlotId) -> Option<RowSelection<'_>> {
        let wrapper = self.core.layout_output(target)?.parent?;
        let list = self.list(self.core.layout_output(wrapper)?.parent?)?;
        let binding = list.binding(&self.plan)?;
        let value = self.slot(binding.keys)?;
        keys(value)?;
        let Child::Row(row) = list.mounted.iter().find(|m| m.slot == Some(wrapper))?.child else {
            return None;
        };
        let anchor = self.slot(binding.anchor)?.as_str()?;
        Some(RowSelection {
            list,
            action: binding.action,
            value,
            anchor,
            row,
        })
    }
}

impl RowSelection<'_> {
    pub(in crate::state) fn press(&self, mouse: Option<Value>) -> (ActionsId, Vec<Value>) {
        let flag = |i: usize| match &mouse {
            Some(Value::Record(fields)) => fields.get(i) == Some(&Value::Bool(true)),
            _ => false,
        };
        let index = self.list.index.borrow();
        let shift = flag(0);
        let command = flag(3);
        let mut selected = BTreeSet::new();
        if command {
            selected.extend(
                keys(self.value)
                    .unwrap()
                    .iter()
                    .filter_map(|v| index.position(&key_identity(v)?)),
            );
        }
        let anchor = if shift {
            index.position(self.anchor).unwrap_or(self.row)
        } else {
            self.row
        };
        if shift {
            selected.extend(anchor.min(self.row)..=anchor.max(self.row));
        } else if !selected.remove(&self.row) {
            selected.insert(self.row);
        }
        let next = selection(
            self.value,
            selected.into_iter().map(|i| self.list.row(i).key.clone()),
        );
        (
            self.action,
            vec![next, Value::str(&self.list.row(anchor).identity)],
        )
    }
}

impl data::Staging<'_> {
    pub(in crate::state) fn reconcile_selection<const DATA: bool, const SELECT: u32>(
        &mut self,
        turn: &mut Turn<'_>,
    ) -> Result<(), rows::Failure> {
        let Some(region) = &self.state.region else {
            return Ok(());
        };
        for (_, list) in WindowReader::lists(WindowReader::new(Some(self.state))) {
            let Some(binding) = list.binding(self.plan) else {
                continue;
            };
            let slot = binding.keys.0 as usize;
            let changes = &self.candidate.changes;
            let edited = list.subject.iter().any(|i| changes.contains_key(i));
            if !edited && !changes.contains_key(&slot) {
                continue;
            }
            let previous = changes
                .get(&slot)
                .unwrap_or(&self.state.graph.slots[slot].value);
            let Some(values) = keys(previous).filter(|v| !v.is_empty()) else {
                self.stage(turn, binding.anchor.0 as usize, Value::str(""))?;
                continue;
            };
            let next = if edited {
                let index = list.index.borrow();
                let standing = Standing(list, &index, Cell::default());
                let mut scope = Image::<DATA>::new(self.state, changes);
                scope.questions = Some(&self.questions);
                let links = region.kept_links.ok_or(CoreFault::InvalidPlan)?;
                let found = window_inputs(&list.site.context, &mut scope, &|_| {}, |scope| {
                    (links.occurrences)(
                        region.program::<SELECT>(),
                        self.plan,
                        list.site.region,
                        scope,
                        &standing,
                    )
                })?;
                let mut wanted: BTreeMap<_, _> = values
                    .iter()
                    .filter_map(|v| Some((key_identity(v)?, v)))
                    .collect();
                let mut selected = BTreeMap::new();
                for (pos, row) in &found.keyed {
                    if wanted.remove(&row.identity).is_some() {
                        selected.insert(*pos, row.key.clone());
                    }
                }
                for (id, key) in wanted {
                    if let Some(i) = index.retained_position(&id, &found) {
                        selected.insert(i, key.clone());
                    }
                }
                selection(previous, selected.into_values())
            } else {
                list.ordered(previous, values)
            };
            self.stage(turn, slot, next)?;
        }
        Ok(())
    }
}
