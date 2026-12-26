//! Selection is a projection of the logical key order, including unmounted rows.
use super::*;
use exact_core_regions::key_identity;

struct Binding {
    action: ActionsId,
    keys: SlotsId,
    anchor: SlotsId,
    /// The state holds one optional key, and `none` is no choice yet.
    single: bool,
}

impl List {
    #[cfg(all(target_os = "ios", exact_list_selection))]
    pub(super) fn read_editing(&mut self, p: &Plan, scope: &mut dyn Scope) -> Result<(), Trap> {
        if let Some(binding) = Binding::at(p, self.site.region) {
            // UIKit chooses a single row without its editing mode.
            self.editing = !binding.single && binding.held(&scope.slot(binding.keys, 0)?).is_some();
        }
        Ok(())
    }

    fn selected_positions(&self, values: &[Value]) -> BTreeSet<usize> {
        let index = self.index.borrow();
        values
            .iter()
            .filter_map(|v| index.position(&key_identity(v)?))
            .collect()
    }

    fn ordered(&self, binding: &Binding, previous: &Value, values: &[Value]) -> Value {
        binding.selection(
            previous,
            self.selected_positions(values)
                .into_iter()
                .map(|i| self.row(i).key.clone()),
        )
    }

    // The committed keys are sorted by position. A recycled row can find its
    // selection without scanning all the keys or evaluating the row key again.
    pub(super) fn project_selection(
        &self,
        p: &Plan,
        scope: &mut dyn Scope,
        i: usize,
        initial: Option<&core::cell::OnceCell<BTreeSet<usize>>>,
        nodes: &mut [Node<Value>],
        reads: &mut BTreeSet<usize>,
    ) -> Result<(), Trap> {
        let Some(binding) = Binding::at(p, self.site.region) else {
            return Ok(());
        };
        let value = scope.slot(binding.keys, 0)?;
        reads.insert(binding.keys.0 as usize);
        let bound = binding.held(&value);
        let selected = bound.is_some_and(|values| {
            // Restored keys can arrive out of order. Index them once for the first window.
            if let Some(initial) = initial {
                return initial
                    .get_or_init(|| self.selected_positions(values))
                    .contains(&i);
            }
            let index = self.index.borrow();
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
        *value = (!cfg!(target_os = "ios") || bound.is_some()).then_some(Value::Bool(selected));
        Ok(())
    }
}

impl Binding {
    fn at(p: &Plan, region: u32) -> Option<Self> {
        let parent = p.regions[region as usize].parent?;
        let action = crate::lists::selection(p, &p.node(parent))?;
        let mut writes = p.action(action).writes.iter().map(|i| p.write(i).slot);
        Some(Binding {
            action,
            keys: writes.next()?,
            anchor: writes.next()?,
            single: crate::lists::selects_one(p, action),
        })
    }

    /// The keys in `value`, or `None` while the list is out of its selection mode.
    fn held<'v>(&self, value: &'v Value) -> Option<&'v [Value]> {
        match value {
            Value::Option(Some(key)) if self.single => Some(core::slice::from_ref(&**key)),
            Value::Option(None) if self.single => Some(&[]),
            Value::Option(Some(keys)) => self.held(keys),
            Value::List(keys) => Some(keys),
            _ => None,
        }
    }

    fn selection(&self, previous: &Value, mut keys: impl Iterator<Item = Value>) -> Value {
        if self.single {
            return keys.next().map_or(Value::Option(None), Value::some);
        }
        let next = Value::list(keys.collect());
        if matches!(previous, Value::Option(_)) {
            Value::some(next)
        } else {
            next
        }
    }
}

/// A slot of the root, or of the visit or other component instance around a list.
fn bound(
    state: &State,
    changes: &BTreeMap<usize, Value>,
    context: &Context<Value>,
    slot: SlotsId,
) -> Option<Value> {
    if let Some((_, value)) = context.owner_slot(slot.0) {
        return Some(value.clone());
    }
    let index = slot.0 as usize;
    let root = || Some(&state.graph.slots.get(index)?.value);
    changes.get(&index).or_else(root).cloned()
}

/// Map an old position through the retained runs of a pending membership edit.
/// With no runs, gaps between fresh rows retain their previous positions.
fn retained_position(i: usize, edit: &exact_core_regions::template::Occurrences) -> Option<usize> {
    if let Some(runs) = &edit.runs {
        return runs
            .iter()
            .find_map(|&(old, new, len)| (old..old + len).contains(&i).then(|| new + (i - old)));
    }
    (i < edit.len
        && edit
            .keyed
            .binary_search_by_key(&i, |(pos, _)| *pos)
            .is_err())
    .then_some(i)
}

pub(in crate::state) struct RowSelection<'a> {
    list: &'a List,
    binding: Binding,
    value: Value,
    anchor: Value,
    row: usize,
    maximum: usize,
}

impl State {
    pub(in crate::state) fn initial_selection(&self, plan: &Plan) -> Option<ActionIntents> {
        let mut intents = ActionIntents::default();
        for (_, list) in WindowReader::lists(WindowReader::new(Some(self))) {
            let Some(binding) = Binding::at(plan, list.site.region) else {
                continue;
            };
            let context = &list.site.context;
            let value = bound(self, &BTreeMap::new(), context, binding.keys)?;
            if let Some(values) = binding.held(&value).filter(|v| !v.is_empty()) {
                let next = list.ordered(&binding, &value, values);
                if next == value {
                    continue;
                }
                if plan.slot(binding.keys).owner.is_none() {
                    intents.writes.push((binding.keys, next));
                } else {
                    let writes = &mut intents.locals;
                    context
                        .stage(writes, binding.keys.0, next, |_, _| false)
                        .ok()?;
                    intents.opened.push(context.clone());
                }
            }
        }
        (!intents.writes.is_empty() || !intents.locals.is_empty()).then_some(intents)
    }
}

impl<const DATA: bool, const SELECT: u32> Session<DATA, SELECT> {
    /// A native multi-select gesture sets membership even when it crosses a row twice.
    /// The first selected row can open an optional binding.
    pub fn set_row_selected(
        &mut self,
        target: SlotId,
        selected: bool,
        now: Option<f64>,
    ) -> Option<Result<Vec<SlotsId>, ActionError>> {
        let row = self.row_selection(target)?;
        let (action, args) = row.change(false, true, Some(selected), &|_| false);
        let context = row.list.site.context.clone();
        let missing = ActionError::Event(EventError::UnknownTarget(target));
        Some(self.sampled(now, missing, |s| {
            s.invoke(action, &args, context, |_, _| Ok(()))
        }))
    }

    pub(in crate::state) fn press_row(
        &self,
        row: &RowSelection<'_>,
        mouse: Option<Value>,
    ) -> (ActionsId, Vec<Value>, Context<Value>) {
        let flag = |i: usize| match &mouse {
            Some(Value::Record(fields)) => fields.get(i) == Some(&Value::Bool(true)),
            _ => false,
        };
        // A second tap on iOS takes a row out of several, and keeps the only one.
        let extend = flag(3) || cfg!(target_os = "ios") && !row.binding.single;
        let list = row.list;
        let (action, args) = if flag(0) && crate::lists::refuses_rows(&self.plan, list.site.region)
        {
            row.change(true, extend, None, &|i| self.refuses_selection(list, i))
        } else {
            row.change(flag(0), extend, None, &|_| false)
        };
        (action, args, list.site.context.clone())
    }

    /// A range leaves out a disabled row, also one that is not built. AppKit's table does the
    /// same with each row that its delegate refuses.
    fn refuses_selection(&self, list: &List, row: usize) -> bool {
        let render = || {
            let state = self.state.as_ref()?;
            let region = state.region.as_ref()?;
            let refused_style = crate::field::RefusedStyle::default();
            let publish = crate::field::repeated::<SELECT>(
                &self.plan,
                state.columns::<SELECT>(),
                self.styles.as_deref(),
                state.theme.as_ref(),
                region.descriptions,
                &refused_style,
            );
            let program = rows::Program::new::<SELECT>(
                state,
                region.kept_links?,
                region.program::<SELECT>(),
                region.positions,
                &publish,
            );
            let changes = BTreeMap::new();
            let mut image = Image::<DATA>::new(state, &changes);
            let child = Child::Row(row);
            let (writes, mut live) = (LocalWrites::new(), Instances::default());
            within(&list.site.frames, &mut image, |scope| {
                list.render(
                    child,
                    &program,
                    &self.plan,
                    scope,
                    &region.live,
                    &writes,
                    &mut live,
                    MAX_STRING,
                    None,
                )
            })
            .ok()
        };
        // A row that cannot be read stays out of a batch.
        let Some(rendered) = render() else {
            return true;
        };
        let refusal = [crate::vocab::PropId::Disabled, crate::vocab::PropId::Inert];
        rendered.node.children.first().is_some_and(|row| {
            row.fields.iter().any(|(field, value)| {
                matches!(field, Field::Column(id, _) if refusal.iter().any(|&p| *id == p as u16))
                    && *value == Some(Value::Bool(true))
            })
        })
    }

    pub(in crate::state) fn row_selection(&self, target: SlotId) -> Option<RowSelection<'_>> {
        let wrapper = self.core.layout_output(target)?.parent?;
        let list = self.list(self.core.layout_output(wrapper)?.parent?)?;
        let binding = Binding::at(&self.plan, list.site.region)?;
        let read = |slot| {
            bound(
                self.state.as_ref()?,
                &BTreeMap::new(),
                &list.site.context,
                slot,
            )
        };
        let value = read(binding.keys)?;
        let Child::Row(row) = list.mounted.iter().find(|m| m.slot == Some(wrapper))?.child else {
            return None;
        };
        let anchor = read(binding.anchor)?;
        let mut ty = self.plan.slot(binding.keys).ty;
        if matches!(value, Value::Option(_)) {
            ty = self.plan.type_(ty).elem?;
        }
        Some(RowSelection {
            maximum: self
                .plan
                .list_maximum(ty)
                .map_or(usize::MAX, |n| n.get() as usize),
            list,
            binding,
            value,
            anchor,
            row,
        })
    }
}

impl RowSelection<'_> {
    pub(in crate::state) fn editing(&self) -> bool {
        self.binding.held(&self.value).is_some()
    }

    fn change(
        &self,
        shift: bool,
        extend: bool,
        set: Option<bool>,
        refuses: &dyn Fn(usize) -> bool,
    ) -> (ActionsId, Vec<Value>) {
        let index = self.list.index.borrow();
        let held = self.binding.held(&self.value).unwrap_or_default();
        let before = self.list.selected_positions(held);
        // One key can only be replaced, or taken away again from its own row.
        let single = self.binding.single;
        let (shift, extend) = (
            shift && !single,
            extend && !(single && !before.contains(&self.row)),
        );
        let anchor = if shift {
            let anchor = self.anchor.as_str().and_then(|id| index.position(id));
            anchor.unwrap_or(self.row)
        } else {
            self.row
        };
        // The anchor stays selected when the app disables it later.
        let kept = before.contains(&anchor);
        let mut selected = if extend { before } else { BTreeSet::new() };
        let action = self.binding.action;
        let unchanged = || (action, vec![self.value.clone(), self.anchor.clone()]);
        if set == Some(selected.contains(&self.row)) {
            return unchanged();
        }
        if shift || !selected.remove(&self.row) {
            for i in anchor.min(self.row)..=anchor.max(self.row) {
                if (i != anchor || !kept) && refuses(i) {
                    continue;
                }
                selected.insert(i);
                if selected.len() > self.maximum {
                    // A partial range could send the wrong keys to a batch action.
                    return unchanged();
                }
            }
        }
        let selected = selected.into_iter().map(|i| self.list.row(i).key.clone());
        let next = self.binding.selection(&self.value, selected);
        (
            action,
            vec![next, Value::str(&self.list.row(anchor).identity)],
        )
    }
}

impl data::Staging<'_> {
    pub(in crate::state) fn reconcile_selection<const DATA: bool, const SELECT: u32>(
        &mut self,
        turn: &mut Turn<'_>,
        locals: &mut LocalWrites<Value>,
        styles: Option<&dyn crate::baked::Operands>,
        refused_style: &crate::field::RefusedStyle,
    ) -> Result<bool, rows::Failure> {
        let Some(region) = &self.state.region else {
            return Ok(false);
        };
        let mut reordered = false;
        if let Some(windows) = region.windows() {
            if !windows
                .regions
                .iter()
                .any(|&r| Binding::at(self.plan, r).is_some())
            {
                return Ok(false);
            }
            let mut changed: BTreeSet<_> = self.candidate.changes.keys().copied().collect();
            if self.state.now_ms != self.state.settled_ms {
                changed.insert(self.state.graph.clock_source());
            }
            if !locals.is_empty() || region.reads_any(&changed) {
                // Replay the enclosing arms only. A new list has no installed
                // site, and a retained one can have a new match payload.
                let source = region.program::<SELECT>();
                let links = region.kept_links.ok_or(CoreFault::InvalidPlan)?;
                let publish = crate::field::repeated::<SELECT>(
                    self.plan,
                    self.state.columns::<SELECT>(),
                    styles,
                    self.state.theme.as_ref(),
                    region.descriptions,
                    refused_style,
                );
                let program = rows::Program::new::<SELECT>(
                    self.state,
                    links,
                    source,
                    region.positions,
                    &publish,
                );
                let mut scope = Image::<DATA>::new(self.state, &self.candidate.changes);
                scope.questions = Some(&self.questions);
                let mut sites = windows.sites(program, &changed, locals, None);
                sites.selection_sites = Some(Vec::new());
                (region.render)(
                    source,
                    self.plan,
                    &mut scope,
                    &region.live,
                    locals,
                    &mut Some(&mut sites),
                )?;
                for site in sites.selection_sites.unwrap() {
                    reordered |= self.reconcile_list::<DATA, SELECT>(
                        turn,
                        region,
                        &site,
                        windows.at_site(&site),
                        locals,
                    )?;
                }
                return Ok(reordered);
            }
        }
        for (_, list) in WindowReader::lists(WindowReader::new(Some(self.state))) {
            reordered |=
                self.reconcile_list::<DATA, SELECT>(turn, region, &list.site, Some(list), locals)?;
        }
        Ok(reordered)
    }

    fn reconcile_list<const DATA: bool, const SELECT: u32>(
        &mut self,
        turn: &mut Turn<'_>,
        region: &MountedRegion,
        site: &SoleSite,
        list: Option<&List>,
        locals: &mut LocalWrites<Value>,
    ) -> Result<bool, rows::Failure> {
        let Some(binding) = Binding::at(self.plan, site.region) else {
            return Ok(false);
        };
        let slot = binding.keys.0 as usize;
        let changes = &self.candidate.changes;
        let unchanged = list.filter(|list| {
            !(self.state.now_ms != self.state.settled_ms
                && list.subject.contains(&self.state.graph.clock_source()))
                && !list.subject.iter().any(|i| changes.contains_key(i))
                && list.enclosing_change(self.plan, site) != EnclosingChange::Membership
                && !list.enclosing_reads(list.subject.iter().copied(), locals)
        });
        if unchanged.is_some_and(|list| {
            !changes.contains_key(&slot) && !list.enclosing_reads([slot].into_iter(), locals)
        }) {
            return Ok(false);
        }
        let read =
            |slot| bound(self.state, changes, &site.context, slot).ok_or(CoreFault::StaleScope);
        let previous = &read(binding.keys)?;
        let Some(values) = binding.held(previous).filter(|v| !v.is_empty()) else {
            self.stage_bound(turn, locals, site, binding.anchor, Value::str(""))?;
            return Ok(false);
        };
        let mut clear_anchor = false;
        let next = if let Some(list) = unchanged {
            list.ordered(&binding, previous, values)
        } else {
            let index = list.map(|l| l.index.borrow());
            let standing = list
                .zip(index.as_deref())
                .map(|(l, i)| Standing(l, i, Cell::default()));
            let kept: &dyn exact_core_regions::template::Kept = match &standing {
                Some(s) => s,
                None => &exact_core_regions::template::Fresh,
            };
            let mut scope = Image::<DATA>::new(self.state, changes);
            scope.questions = Some(&self.questions);
            let links = region.kept_links.ok_or(CoreFault::InvalidPlan)?;
            let found = within(&site.frames, &mut scope, |scope| {
                window_inputs(&site.context, scope, &|_| {}, |scope| {
                    (links.occurrences)(
                        region.program::<SELECT>(),
                        self.plan,
                        site.region,
                        scope,
                        kept,
                    )
                })
            })?;
            let retained = |id: &str| retained_position(index.as_ref()?.position(id)?, &found);
            let origin = read(binding.anchor)?;
            let origin = origin.as_str().unwrap_or_default();
            let mut anchored = origin.is_empty() || retained(origin).is_some();
            let mut wanted: BTreeMap<_, _> = values
                .iter()
                .filter_map(|v| Some((key_identity(v)?, v)))
                .collect();
            let mut selected = BTreeMap::new();
            for (pos, row) in &found.keyed {
                anchored |= row.identity == origin;
                if wanted.remove(&row.identity).is_some() {
                    selected.insert(*pos, row.key.clone());
                }
            }
            for (id, key) in wanted {
                if let Some(i) = retained(&id) {
                    selected.insert(i, key.clone());
                }
            }
            clear_anchor = !anchored;
            binding.selection(previous, selected.into_values())
        };
        let reordered = previous != &next;
        if clear_anchor {
            self.stage_bound(turn, locals, site, binding.anchor, Value::str(""))?;
        }
        if reordered {
            self.stage_bound(turn, locals, site, binding.keys, next)?;
        }
        Ok(reordered)
    }

    fn stage_bound(
        &mut self,
        turn: &mut Turn<'_>,
        locals: &mut LocalWrites<Value>,
        site: &SoleSite,
        slot: SlotsId,
        value: Value,
    ) -> Result<(), CoreFault> {
        if self.plan.slot(slot).owner.is_none() {
            return self.stage(turn, slot.0 as usize, value);
        }
        let same = exact_core_eval::equivalent;
        site.context.stage(locals, slot.0, value, same)?;
        if self
            .plan
            .visit_inputs
            .iter()
            .any(|input| input.slot == slot)
        {
            self.opened.push(site.context.clone());
        }
        self.ask_visits(|id| id == slot.0)
    }
}
