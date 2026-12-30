//! Build-time input sets bound the walk before it enters a retained subtree.
use crate::control_emission::{choose, optional, pick, select, CLAIM};
use crate::events::Template;
use crate::{expr::Scope, plan::Plan};
use exact_plan::{ArmsId, BindingsId, Code, NodesId, Opcode};
use std::collections::{BTreeMap, BTreeSet};
#[path = "binding-constants.rs"]
mod constants;
pub(crate) use constants::{evaluate, initial, keeps, settled, ConstantScope};
#[path = "binding-members.rs"]
mod members;
#[path = "binding-missing.rs"]
pub(crate) mod missing;
#[path = "binding-stops.rs"]
pub(crate) mod stops;
#[path = "binding-styles.rs"]
pub(crate) mod styles;
#[path = "binding-visibility.rs"]
mod visibility;
pub(crate) use visibility::hidden;
use visibility::visit_visibility;

pub(crate) fn direct_prop(
    plan: &Plan,
    node: &exact_plan::NodesRow,
    id: exact_kernel_style::PropId,
) -> bool {
    use crate::projection::{nodes, props};
    use exact_kernel_style::{NodeType, PropId::*};
    let kind = NodeType::from_wire(node.node_type);
    match id {
        Text | ImageSource | AccessibilityInvalid | Refreshing | AccessibilityPressed => true,
        HeadTitle | HeadDescription | HeadRobots => true,
        Src => kind == Some(NodeType::WebView),
        Value if kind == Some(NodeType::TextInput) => true,
        AccessibilityLabel if kind == Some(NodeType::Image) => true,
        AccessibilityLabel | Title if props::dialog(plan, node) => true,
        // Managed fields settle these attributes with the form's control writes.
        Disabled | Placeholder | AccessibilityExpanded | AccessibilityLabel | Title => {
            !nodes::controlled(plan)
        }
        Value => {
            !nodes::controlled(plan)
                && nodes::plan_element(plan, node).is_ok_and(|(tag, _)| tag == "progress")
        }
        _ => false,
    }
}

/// Properties a turn can change, except in a head: each document chooses the
/// writer of its own (head::action_script).
pub(crate) fn changing_props<'a>(
    plan: &'a Plan<'_>,
) -> impl Iterator<Item = (exact_plan::NodesRow, exact_plan::BindingsRow)> + 'a {
    use exact_kernel_style::NodeType;
    plan.view_nodes()
        .filter(|(_, node)| node.node_type != NodeType::Head as u8)
        .flat_map(move |(_, node)| {
            crate::plan::bindings(plan, &node)
                .filter(move |b| {
                    b.kind == exact_plan::BindingKind::Prop
                        && crate::active::depends(plan, b.expr)
                        && !crate::projection::props::fixed_markup(plan, &node, b)
                        && crate::regions::emitted_node(plan, &node)
                })
                .map(move |b| (node, b))
        })
}

/// Whether a changing property has no direct writer, whatever its expression.
pub(crate) fn lacks_direct_writer(plan: &Plan) -> bool {
    changing_props(plan).any(|(node, b)| {
        exact_kernel_style::PropId::from_wire(b.id).is_some_and(|id| !direct_prop(plan, &node, id))
    })
}

pub(crate) fn length(binding: &exact_plan::BindingsRow) -> bool {
    use crate::projection::styles::{disposition, Disposition, Printer};
    binding.kind == exact_plan::BindingKind::Style
        && exact_kernel_style::StyleId::from_bit(binding.id.into())
            .is_some_and(|id| disposition(id) == Disposition::Print(Printer::Length))
}

pub(crate) fn live_length(plan: &Plan, binding: &exact_plan::BindingsRow) -> bool {
    (length(binding)
        || binding.kind == exact_plan::BindingKind::Style && styles::numeric(binding).is_some())
        && crate::active::depends(plan, binding.expr)
}

fn changing_slots<'a>(plan: &'a Plan<'_>) -> &'a BTreeSet<u32> {
    plan.facts.changing_slots.get_or_init(|| {
        // Resource values have their own table. Mutation replies also write a slot.
        let delivered = plan.mutations.iter().map(|mutation| mutation.slot);
        let host = [plan.router, plan.locale, plan.format, plan.covered_slot()];
        let others = delivered.chain(host.into_iter().flatten());
        crate::active::writable(plan)
            .iter()
            .copied()
            .chain(others.map(|slot| slot.0))
            .collect()
    })
}

/// Whether one value stands for a slot on the whole page. Each use of a component starts its own
/// state, so there the start value has to be a literal.
pub(crate) fn fixed_slot(plan: &Plan, id: u32) -> bool {
    let slot = &plan.slots[id as usize];
    let shared = || crate::plan::scalar_literal(plan, slot.init).is_some();
    (slot.owner.is_none() || shared()) && !slot.persist && !changing_slots(plan).contains(&id)
}

/// The value of a condition that never changes. It may read a derived value, which the plan makes of
/// an enum argument.
pub(crate) fn constant_condition(plan: &Plan, region: &exact_plan::RegionsRow) -> Option<bool> {
    let when = region.kind == exact_plan::RegionKind::When;
    Some(when.then(|| constant_arm(plan, region))?? == 0)
}

/// The arm that an `if` or a `match` always takes, when its subject never changes.
pub(crate) fn constant_arm(plan: &Plan, region: &exact_plan::RegionsRow) -> Option<usize> {
    use exact_plan::{RegionKind, Value};
    // A shared input belongs to the component's arm. The evaluator already
    // rejects owned derives, including those reached through another derive.
    if region.kind == RegionKind::Each {
        return None;
    }
    match (region.kind, constants::evaluate(plan, region.subject)?) {
        (RegionKind::When, Value::Bool(yes)) => Some(usize::from(!yes)),
        (RegionKind::Match, Value::Option(value)) => Some(usize::from(value.is_none())),
        _ => None,
    }
}

/// Give what the arms of a constant condition declare to the arm around the condition, or to the
/// page, as the emitted plan has it. Only a check reads the result, and a state that cannot start
/// does not end that check, so an arm that never shows is treated alike.
pub(crate) fn lift_constant_arms(compiled: &mut exact_plan::Plan) {
    let plan = Plan::new(compiled);
    let mut around = BTreeMap::new();
    for region in plan.regions.iter() {
        if constant_condition(&plan, region).is_some() {
            around.extend(region.arms.iter().map(|arm| (arm, region.arm)));
        }
    }
    let slots = compiled.slots.iter_mut().map(|s| &mut s.owner);
    for owner in slots.chain(compiled.derives.iter_mut().map(|d| &mut d.owner)) {
        while let Some(outer) = owner.and_then(|arm| around.get(&arm)) {
            *owner = *outer;
        }
    }
}

pub(crate) fn fixed_style(plan: &Plan, binding: &exact_plan::BindingsRow) -> bool {
    use crate::projection::styles::{disposition, Disposition};
    binding.kind == exact_plan::BindingKind::Style
        && exact_kernel_style::StyleId::from_bit(binding.id.into())
            .is_some_and(|id| matches!(disposition(id), Disposition::Print(_)))
        && fixed_value(plan, binding.expr).is_some()
}

pub(crate) fn fixed_value(plan: &Plan, code: Code) -> Option<exact_plan::Value> {
    let key = (code.offset, code.len);
    if let Some(value) = plan.facts.fixed_values.borrow().get(&key) {
        return value.clone();
    }
    let slots = crate::active::access(plan, code, Opcode::LoadSlot);
    let value = (!slots.is_empty() && slots.iter().all(|&id| fixed_slot(plan, id)))
        .then(|| constants::evaluate(plan, code))
        .flatten();
    plan.facts
        .fixed_values
        .borrow_mut()
        .insert(key, value.clone());
    value
}

pub(crate) fn dead_length_arms<'a>(plan: &'a Plan<'_>) -> &'a BTreeSet<ArmsId> {
    use exact_plan::{RegionKind, Value};
    plan.facts.dead_length_arms.get_or_init(|| {
        let mut dead = BTreeSet::new();
        if plan
            .bindings
            .iter()
            .any(|b| live_length(plan, &b) || length(&b) && fixed_value(plan, b.expr).is_some())
        {
            let mut constants = Plan::new(plan);
            // Script selection reads these arms. A guard's constant value is independent of both.
            constants.facts.scalar_fallback = false.into();
            constants.facts.dead_length_arms = std::rc::Rc::new(BTreeSet::new().into());
            let scope = Scope::proof_scan();
            for region in &plan.regions {
                let selected = match (
                    region.kind,
                    crate::expr::constant(&constants, region.subject, &scope),
                ) {
                    (RegionKind::When, Some(Value::Bool(test))) => Some(usize::from(!test)),
                    (RegionKind::Each, Some(Value::List(items))) if items.is_empty() => None,
                    (RegionKind::Match, Some(Value::Option(value))) => {
                        Some(usize::from(value.is_none()))
                    }
                    _ => continue,
                };
                dead.extend(
                    region
                        .arms
                        .iter()
                        .enumerate()
                        .filter_map(|(index, arm)| (selected != Some(index)).then_some(arm)),
                );
            }
        }
        dead
    })
}

pub(crate) fn dead_length_site(plan: &Plan, node: &exact_plan::NodesRow) -> bool {
    let dead = dead_length_arms(plan);
    !dead.is_empty() && plan.arm_path(node.arm).any(|(arm, _)| dead.contains(&arm))
}

pub(crate) fn reachable_length(plan: &Plan) -> bool {
    use exact_kernel_style::NodeType;
    plan.nodes.iter().any(|node| {
        crate::plan::bindings(plan, &node).any(|b| live_length(plan, &b))
            && !dead_length_site(plan, &node)
            && std::iter::successors(Some(node), |node| {
                crate::mode::parent(plan, node).map(|id| plan.node(id))
            })
            .all(|node| node.node_type != NodeType::Head as u8)
    })
}

/// Whether the page caches derived values and whether it needs the binding graph.
pub(crate) fn selection(plan: &Plan) -> (bool, bool) {
    selection_by(plan, row_controls_or_local_state)
}

/// Record on the app whether it caches derives and whether it needs a binding graph.
pub(crate) fn select_graph(app: &Plan) {
    let (derives, mut graph) = selection(app);
    graph |= crate::resource::sources::platforms(app) || crate::mode::retained(app);
    app.facts.derive_cache.set(derives);
    app.facts.binding_graph.set(graph);
}

/// Give a selected view its app's decisions. The pages and templates of a split run in one
/// session, so they must agree.
pub(crate) fn share_graph(app: &Plan, view: &Plan) {
    view.facts.derive_cache.set(app.facts.derive_cache.get());
    view.facts.binding_graph.set(app.facts.binding_graph.get());
    let _ = view.facts.own_instances.set(needs_instances(view));
    let _ = view.facts.binding_instances.set(instances(app));
}

/// A small local view visits every live arm on each turn. Its instance table
/// can retire absent slots at commit without caching the rows that read them.
pub(crate) fn row_controls_or_local_state(plan: &Plan) -> bool {
    use crate::{projection::nodes, tx_opt};
    if nodes::discrete_control(plan) {
        return true;
    }
    // Shared definitions already track their instances.
    let bodies = std::cell::LazyCell::new(|| plan.component_bodies());
    let facts = &plan.facts;
    plan.slots
        .iter()
        .any(|slot| slot.owner.is_some_and(|arm| !bodies[arm.0 as usize]))
        && (plan.router.is_some()
            || tx_opt::fast_scopes(plan)
            || nodes::controlled(plan)
            || !tx_opt::no_delivery_routed(plan, facts.development, facts.cold_region.is_some()))
}

pub(crate) fn selection_by(plan: &Plan, controls: fn(&Plan) -> bool) -> (bool, bool) {
    let codes = crate::regions::codes(plan);
    let ops = crate::active::walk(plan, codes);
    let written = ops
        .iter()
        .filter(|i| i.op == Opcode::StoreSlot)
        .map(|i| i.args[0] as u32)
        .collect::<BTreeSet<_>>();
    let derive = plan.facts.test_hooks && !plan.derives.is_empty()
        || ops.iter().any(|i| i.op == Opcode::LoadDerive)
        || plan
            .derives
            .iter()
            .filter(|d| d.owner.is_none() && !d.unsettled)
            .any(|d| {
                (plan.facts.route_arms.is_none()
                    || !crate::active::access(plan, d.body, Opcode::LoadSlot).is_disjoint(&written))
                    && (crate::resource::guarded(plan, Some(d.body))
                        || crate::derive::string_checks(plan, d.body))
            })
        || crate::derive::needs_transaction(plan);
    (derive, derive || retained_each(plan) || controls(plan))
}

pub(crate) fn retained_each(plan: &Plan) -> bool {
    plan.regions.iter().any(|r| {
        r.kind == exact_plan::RegionKind::Each && crate::regions::included(plan, r.parent, r.arm)
    })
}

/// Only retained rows can repeat the comparison of a fresh surface list.
pub(crate) fn compares_surface_lists(plan: &Plan) -> bool {
    plan.regions.iter().any(|row| {
        if row.kind != exact_plan::RegionKind::Each
            || !crate::regions::included(plan, row.parent, row.arm)
        {
            return false;
        }
        let arms = row.arms.iter();
        let reads = arms
            .flat_map(|arm| codes(plan, None, Some(arm)).0)
            .collect();
        let mut found = false;
        crate::active::visit(plan, reads, |ops, _| {
            found |= ops.windows(2).any(|pair| {
                if pair[0].op != Opcode::LoadResource || pair[1].op != Opcode::Field {
                    return false;
                }
                let resource = &plan.resources[pair[0].args[0] as usize];
                plan.str(resource.source) == exact_plan_analysis::surface_record::SOURCE
                    && plan
                        .field_type(resource.ty, pair[1].args[0] as usize)
                        .is_some_and(|ty| plan.type_(ty).kind == exact_plan::TypeKind::List)
            });
        });
        found
    })
}

pub(crate) fn scoped(plan: &Plan) -> bool {
    plan.facts.cold_region.is_none()
        && !crate::binding_elide::passive_lists(plan)
        && plan.facts.binding_graph.get()
        && instances(plan)
}
fn instances(plan: &Plan) -> bool {
    *plan
        .facts
        .binding_instances
        .get_or_init(|| needs_instances(plan))
}
fn needs_instances(plan: &Plan) -> bool {
    app_needs_instances(plan) || retained_each(plan)
}
/// Whether every view keeps binding scopes, whatever it shows.
pub(crate) fn app_needs_instances(plan: &Plan) -> bool {
    plan.slots.iter().any(|s| s.owner.is_some())
        || plan.facts.tx_split && crate::list_window::enabled(plan)
        || crate::leaf_updates::flat_controls(plan) && !crate::leaf_updates::slots(plan).is_empty()
}
pub(crate) const EQUALITY: &str = include_str!("cache-equal.js");
pub(crate) const RUNTIME: &str = include_str!("bindings.js");

// Evaluate a binding proved independent of page inputs. Some plans keep derives
// in settled slots, so their pure bodies are pulled from the same VM on demand.
pub(crate) fn constant_value(plan: &Plan, code: Code) -> Option<exact_plan::Value> {
    let steps = exact_core_eval::lower(plan.code(code)).ok()?;
    let mut scope = ConstantScope {
        plan: Some(plan),
        lazy_derives: Some((0, BTreeMap::new())),
        ..Default::default()
    };
    exact_core_eval::run(&steps, plan, &mut scope).ok()
}

pub(crate) fn attribute_steps(plan: &Plan, attrs: &mut String, guard: &str, sdui: bool) {
    attrs.insert_str(0, data_attr_step(plan));
    attrs.insert_str(0, custom_step(plan));
    attrs.insert_str(0, guard);
    if sdui {
        attrs.push_str(&crate::sdui::publish::style_write(plan));
    }
}

pub(crate) fn custom_step(plan: &Plan) -> &'static str {
    pick(
        crate::expr::Helper::Custom.needed(plan),
        "if(name==='$css'){$customWrite(node,row.attrs);continue;}if(name==='style'&&row.attrs.$css)continue;",
    )
}

pub(crate) fn data_attr_step(plan: &Plan) -> &'static str {
    pick(
        crate::expr::Helper::Data.needed(plan),
        "if(value===null){if(node.hasAttribute(name))node.removeAttribute(name);continue;}",
    )
}

pub(crate) fn data_resource_patch<'a>(
    plan: &Plan,
    template: &'a str,
) -> Result<std::borrow::Cow<'a, str>, String> {
    let step = data_attr_step(plan);
    let css = custom_step(plan);
    // A URL shell without custom properties keeps its plain attribute loop.
    if css.is_empty() && (plan.router.is_some() || step.is_empty()) {
        return Ok(template.into());
    }
    let anchor = "for(const [name,value] of Object.entries(row.attrs))";
    crate::active::events::replace_once(
        template,
        &format!("{anchor}if(node.getAttribute(name)!==String(value))node.setAttribute(name,value);"),
        &format!("{anchor}{{{css}{step}if(node.getAttribute(name)!==String(value))node.setAttribute(name,value);}}"),
    )
    .map(Into::into)
}

#[test]
fn seeded_data_resource_writer_requires_one_hook() {
    let compiled = contract::compile("component App\n  view\n    column\n").unwrap();
    let plan = Plan::new(&compiled);
    crate::expr::Helper::Data.require(&plan);
    let template = crate::resource::RUNTIME;
    let overlaid = data_resource_patch(&plan, template).unwrap();
    assert!(overlaid.contains(data_attr_step(&plan)));
    assert!(data_resource_patch(&plan, "").is_err());
    assert!(data_resource_patch(&plan, &template.repeat(2)).is_err());
}

fn is_dynamic(plan: &Plan, code: Code) -> bool {
    exact_plan::bytecode::instructions(plan.code(code))
        .flatten()
        .any(|i| {
            crate::active::uses_resource(i.op)
                || crate::active::reads_mutation(i.op)
                || matches!(
                    i.op,
                    Opcode::LoadSlot
                        | Opcode::LoadDerive
                        | Opcode::LoadItem
                        | Opcode::LoadIndex
                        | Opcode::LoadBound
                )
        })
}

fn skipped_runtime_binding(plan: &Plan, binding: &exact_plan::BindingsRow) -> bool {
    crate::projection::props::hatch(binding)
        || (binding.kind == exact_plan::BindingKind::Style
            && matches!(
                exact_kernel_style::StyleId::from_bit(u32::from(binding.id)),
                Some(
                    exact_kernel_style::StyleId::ContentVisibility
                        | exact_kernel_style::StyleId::ContainIntrinsicHeight
                        | exact_kernel_style::StyleId::TouchCallout
                )
            )
            && !is_dynamic(plan, binding.expr))
}

pub(crate) fn runtime_id(plan: &Plan, id: BindingsId) -> usize {
    let index = id.0 as usize;
    let skipped = plan.facts.hatch_bindings.get_or_init(|| {
        plan.bindings
            .iter()
            .enumerate()
            .filter_map(|(index, binding)| skipped_runtime_binding(plan, &binding).then_some(index))
            .collect()
    });
    index - skipped.partition_point(|&skip| skip < index)
}

pub(crate) fn value(
    plan: &Plan,
    code: Code,
    scope: &Scope,
    id: BindingsId,
    value: String,
    census: &mut crate::census::Census,
) -> Result<String, String> {
    let value = prepare_value(plan, code, scope, id, value, census)?;
    Ok(value.emit(plan, scope, census))
}

pub(crate) struct ValueBinding {
    js: String,
    cache: Option<(BindingsId, crate::derive::BindingInputs)>,
}

impl ValueBinding {
    fn plain(js: String) -> Self {
        Self { js, cache: None }
    }

    fn emit(self, plan: &Plan, scope: &Scope, census: &mut crate::census::Census) -> String {
        let Some((id, inputs)) = self.cache else {
            return self.js;
        };
        // Numeric ids identify values. Named structural rows own child scopes.
        let id = runtime_id(plan, id).to_string();
        // The inputs already include any forwarded values. Only a miss can
        // need the enclosing rows, and only if the callback refers to them.
        if inputs.separate_frame {
            let deps = inputs.values.join(",");
            let (params, frame) = if self.js.contains("items") {
                ("items,k", ",items")
            } else {
                ("_,k", "")
            };
            let compute = census
                .view_functions
                .declare(params, &format!("return {}", self.js));
            return format!("kept({id},k,[{deps}],{compute}{frame})");
        }
        keep(plan, scope, &id, inputs.values, &self.js, census)
    }
}

fn prepare_value(
    plan: &Plan,
    code: Code,
    scope: &Scope,
    id: BindingsId,
    value: String,
    census: &mut crate::census::Census,
) -> Result<ValueBinding, String> {
    if value.is_empty()
        || scope.direct_rows
        || !is_dynamic(plan, code)
        || scope.component_def.is_some()
    {
        return Ok(ValueBinding::plain(value));
    }
    let value = if census.development {
        format!("($work.bindings++,{value})")
    } else {
        value
    };
    if !plan.facts.binding_graph.get() {
        return Ok(ValueBinding::plain(value));
    }
    if crate::binding_elide::elide_value_binding(plan, code, scope, census.development)? {
        return Ok(ValueBinding::plain(value));
    }
    let inputs = crate::derive::printed_inputs(plan, code, scope, !census.development)?;
    // A cache hit would evaluate the entire value to check its only input.
    if matches!(inputs.values.as_slice(), [input] if input == &value) {
        return Ok(ValueBinding::plain(value));
    }
    Ok(ValueBinding {
        js: value,
        cache: Some((id, inputs)),
    })
}

pub(crate) fn inputs(plan: &Plan, codes: Vec<Code>, scope: &Scope) -> Result<Vec<String>, String> {
    subtree_inputs(plan, codes, scope, false)
}

pub(crate) fn subtree_inputs(
    plan: &Plan,
    codes: Vec<Code>,
    scope: &Scope,
    navigation: bool,
) -> Result<Vec<String>, String> {
    Ok(version_inputs(plan, codes, scope, Version::Full, navigation)?.values)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Version<'a> {
    Full,
    Text,
    Membership(&'a [String]),
    Resource,
}

impl Version<'_> {
    fn is_view(self) -> bool {
        matches!(self, Self::Full | Self::Text)
    }
}

struct VersionInputs {
    values: Vec<String>,
    router: Option<usize>,
}

// A leading == or != changes exactly when the row gains or loses selection. The rest of
// the expression can depend on other inputs, including the selection itself.
fn row_choice(
    plan: &Plan,
    scope: &Scope,
    derive: &exact_plan::DerivesRow,
    kind: Version,
) -> Option<(String, String, Code)> {
    use exact_plan::Opcode::{Eq, Field, LoadDerive, LoadIndex, LoadItem, LoadSlot, Ne};
    if !kind.is_view()
        || plan.facts.development
        || !scope.flat
        || scope.root_text
        || scope.component_def.is_some()
    {
        return None;
    }
    let arm = derive.owner?;
    let mut ops = exact_plan::bytecode::instructions(plan.code(derive.body))
        .map(Result::unwrap)
        .peekable();
    let selection = ops.next_if(|i| {
        i.op == LoadSlot || i.op == LoadDerive && plan.derives[i.args[0] as usize].owner.is_none()
    });
    let mut item = ops.next()?;
    let mut fields = Vec::new();
    // A name for a field of this same row leaves the item's depth unchanged.
    if item.op == LoadDerive {
        let source = &plan.derives[item.args[0] as usize];
        let [row, field] = crate::plan::pair(plan, source.body)?;
        if source.owner != derive.owner || row.op != LoadItem || field.op != Field {
            return None;
        }
        item = row;
        fields.push(field.args[0]);
    }
    match item.op {
        LoadItem => {
            while let Some(field) = ops.next_if(|i| i.op == Field) {
                fields.push(field.args[0]);
            }
            if fields.is_empty() {
                return None;
            }
        }
        LoadIndex => {}
        _ => return None,
    }
    let read = selection.or_else(|| ops.next())?;
    if !matches!(ops.next()?.op, Eq | Ne) {
        return None;
    }
    let owner = scope.owner(plan, Some(arm)).ok()?;
    if plan.region(owner.frame_region(item.args[0])?).kind != exact_plan::RegionKind::Each {
        return None;
    }
    let id = read.args[0] as u32;
    let (ty, value) = match read.op {
        LoadSlot if !crate::leaf_updates::left_to_leaves(plan, id) => {
            let slot = &plan.slots[id as usize];
            if slot.owner.is_some() {
                // A window can check a row before running its initializers.
                // Only read state initialized outside the list.
                if !scope.instances
                    || scope.visit.is_some()
                    || !plan.instance_value(id)
                    || u64::from(plan.frame_cut(derive.owner, slot.owner)?) <= item.args[0]
                {
                    return None;
                }
            }
            let index = crate::resource::slots(plan).binary_search(&id).ok()?;
            (slot.ty, scope.slot(plan, id, index))
        }
        LoadDerive if crate::derive::validates(plan, id) => (
            plan.derives[id as usize].ty,
            crate::derive::call(plan, id, scope).ok()?,
        ),
        _ => return None,
    };
    if !matches!(
        plan.type_(ty).kind,
        exact_plan::TypeKind::String | exact_plan::TypeKind::Number
    ) {
        return None;
    }
    let row = if item.op == LoadIndex {
        owner.index(plan, item.args[0])?
    } else {
        owner.record_outer_item_read(plan, item.args[0], fields.first().copied());
        let mut value = owner.item(plan, item.args[0])?;
        for field in fields {
            value.push_str(&format!("[{field}]"));
        }
        value
    };
    let consumed = ops.next()?.pc as u32;
    Some((
        row,
        value,
        Code {
            offset: derive.body.offset + consumed,
            len: derive.body.len - consumed,
        },
    ))
}

#[derive(PartialEq)]
enum ModeTest {
    Comparison(String),
    Position(Vec<exact_plan::StrId>),
}

// A leading list of literals cannot take its items from another branch.
// For both includes and indexOf keep the first match, so a hit at a
// different position still checks the new amount of list work.
fn mode_test(
    plan: &Plan,
    field: bool,
    before: &[u8],
    ops: &mut std::iter::Peekable<impl Iterator<Item = exact_plan::bytecode::Instruction>>,
) -> Option<ModeTest> {
    use exact_plan::{
        Opcode::{Call, List, Number, Str},
        Stdlib, StrId,
    };
    let next = ops.peek()?;
    // Reading a numeric field can check finiteness, so retain its value.
    if next.op == Str || (!field && next.op == Number) {
        return comparison_key(plan, ops.next()?, ops.peek()?.op).map(ModeTest::Comparison);
    }
    if next.op != Call
        || !matches!(
            Stdlib::from_wire(next.args[0] as u8),
            Some(Stdlib::Includes | Stdlib::IndexOf)
        )
    {
        return None;
    }
    let mut items = exact_plan::bytecode::instructions(before)
        .map(Result::unwrap)
        .peekable();
    let mut words = Vec::new();
    while let Some(word) = items.next_if(|i| i.op == Str) {
        if words.len() == 4 {
            return None;
        }
        words.push(StrId(word.args[0] as u32));
    }
    let list = items.next()?;
    (list.op == List && list.args[0] as usize == words.len() && items.next().is_none())
        .then_some(ModeTest::Position(words))
}

// Equality and inequality change together. Keep the direction and boundary
// of an ordered comparison so distinct tests fall back to the input.
fn comparison_key(
    plan: &Plan,
    literal: exact_plan::bytecode::Instruction,
    op: Opcode,
) -> Option<String> {
    use exact_plan::bytecode::{js_binary_operator, js_number_literal};
    use Opcode::{Eq, Ge, Gt, Le, Lt, Ne, Number, Str};
    match (literal.op, op) {
        (Str, Eq | Ne) => {
            let text = plan.str(exact_plan::StrId(literal.args[0] as u32));
            Some(format!("==={}", crate::resource::quote(text)))
        }
        (Number, Eq | Ne | Lt | Le | Gt | Ge) => {
            let operator = js_binary_operator(op).unwrap_or("===");
            Some(format!("{operator}{}", js_number_literal(literal.number)?))
        }
        _ => None,
    }
}

pub(crate) fn instance_version(index: usize) -> String {
    format!("$bv[{index}]")
}

fn version_inputs(
    plan: &Plan,
    codes: Vec<Code>,
    scope: &Scope,
    kind: Version<'_>,
    navigation: bool,
) -> Result<VersionInputs, String> {
    let mut values = BTreeSet::new();
    if kind.is_view() && plan.facts.replies.reads_live_markdown(&codes) {
        values.insert("!!liveReader".to_owned());
    }
    let mut router = navigation && plan.router.is_some();
    let mut counts = BTreeMap::new();
    // One exact count anywhere in the view needs the full length.
    let mut record_count = |value, presence| *counts.entry(value).or_insert(true) &= presence;
    let mut slots = BTreeMap::new();
    let mut comparisons = BTreeMap::new();
    let mut choices = Vec::new();
    let mut pending = codes;
    let mut derives = BTreeMap::new();
    let mut seen = BTreeSet::new();
    while let Some(code) = pending.pop() {
        if !seen.insert((code.offset, code.len)) {
            continue;
        }
        let bytes = plan.code(code);
        let mut ops = exact_plan::bytecode::instructions(bytes)
            .map(Result::unwrap)
            .peekable();
        // At a callback boundary a length call can count the mapped list.
        let mut callback = false;
        while let Some(i) = ops.next() {
            callback |= matches!(i.op, Opcode::Map | Opcode::Filter);
            let id = i.args[0] as u32;
            let count = if kind != Version::Resource
                && !callback
                && matches!(i.op, Opcode::LoadSlot | Opcode::LoadDerive)
            {
                crate::derive::count_input(&mut ops)
            } else {
                None
            };
            if i.op == Opcode::LoadDerive {
                if let Some(presence) = count.filter(|_| crate::derive::validates(plan, id)) {
                    record_count(crate::derive::call(plan, id, scope)?, presence);
                    continue;
                }
                let field = ops
                    .peek()
                    .filter(|next| next.op == Opcode::Field)
                    .map(|next| next.args[0]);
                if let Some((_, prior)) = derives.get_mut(&id) {
                    if *prior != field {
                        *prior = None;
                    }
                    continue;
                }
                let body = plan.derives[id as usize].body;
                let effects = crate::derive::effects(plan, body);
                let input = if !crate::derive::validates(plan, id) {
                    if let Some((field, selection, rest)) =
                        row_choice(plan, scope, &plan.derives[id as usize], kind)
                    {
                        choices.push((field, selection));
                        pending.push(rest);
                    } else if effects.nonliteral {
                        pending.push(body);
                    }
                    None
                } else if kind != Version::Resource || effects.resource {
                    Some(crate::derive::call(plan, id, scope)?)
                } else {
                    None
                };
                derives.insert(id, (input, field));
                continue;
            }
            // A new request can keep the previous answer. Only the value or
            // status the view reads belongs in its cache key.
            if kind == Version::Resource && !crate::active::uses_resource(i.op) {
                continue;
            }
            let value = match i.op {
                Opcode::LoadSlot if plan.router.is_some_and(|r| r.0 == id) => {
                    router = true;
                    continue;
                }
                Opcode::LoadSlot
                    if kind.is_view() && crate::leaf_updates::left_to_leaves(plan, id) =>
                {
                    continue;
                }
                Opcode::LoadSlot => {
                    let index = crate::resource::slots(plan)
                        .binary_search(&id)
                        .map_err(|_| missing::why(plan, id, code))?;
                    if plan.instance_value(id) {
                        instance_version(index)
                    } else if let Some(presence) =
                        count.filter(|_| plan.slots[id as usize].owner.is_none())
                    {
                        record_count(format!("s{index}"), presence);
                        continue;
                    } else {
                        // Avoid watching unrelated fields. For wide or complete
                        // projections a single record keeps the key compact.
                        let slot = &plan.slots[id as usize];
                        let root = slot.owner.is_none();
                        let field = ops.next_if(|i| root && i.op == Opcode::Field);
                        if root && !callback && count.is_none() {
                            if let Some(test) =
                                mode_test(plan, field.is_some(), &bytes[..i.pc], &mut ops)
                            {
                                let key = (index, field.map(|i| i.args[0]));
                                if comparisons.get(&key).is_none_or(|prior| *prior == test) {
                                    comparisons.insert(key, test);
                                    continue;
                                }
                            }
                        }
                        let entry = slots.entry(index).or_insert_with(|| Some(BTreeSet::new()));
                        if let (Some(fields), Some(read)) = (&mut *entry, field) {
                            fields.insert(read.args[0]);
                            if fields.len() == 1
                                || fields.len() <= 3
                                    && fields.len() < plan.type_(slot.ty).fields.len as usize
                            {
                                continue;
                            }
                        }
                        *entry = None;
                        continue;
                    }
                }
                op => match crate::derive::request_input(plan, op, id) {
                    Some(value) => value,
                    None => continue,
                },
            };
            values.insert(value);
        }
    }
    if kind == Version::Resource {
        for (input, _) in derives.values().filter(|(_, field)| field.is_some()) {
            values.extend(input.iter().cloned());
        }
    }
    let records = slots
        .into_iter()
        .map(|(index, fields)| (format!("s{index}"), fields))
        .chain(derives.into_values().filter_map(|(input, field)| {
            let input = input?;
            // A visit can read another field of the same derived record.
            let fields = field.map(|key| BTreeSet::from([key]));
            Some((input, fields))
        }));
    for (slot, fields) in records {
        if let Some(fields) = fields {
            let narrow = fields.iter().map(|key| format!("{slot}?.[{key}]"));
            // Keep the covered inputs a suffix of the visible ones. A text
            // leaf can share its parent's cache if the projections match.
            let project = match kind {
                Version::Membership(view) => !view.contains(&slot),
                Version::Text => scope
                    .enclosing_kept
                    .as_deref()
                    .is_some_and(|parent| narrow.clone().all(|field| parent.contains(&field))),
                Version::Full | Version::Resource => true,
            };
            if project {
                values.extend(narrow);
                continue;
            }
        }
        values.insert(slot);
    }
    for ((index, field), test) in comparisons {
        let slot = format!("s{index}");
        let input = field.map_or_else(|| slot.clone(), |k| format!("{slot}?.[{k}]"));
        if values.contains(&slot) || values.contains(&input) {
            continue;
        }
        if matches!(kind, Version::Membership(view) if view.contains(&slot)) {
            values.insert(slot);
        } else if matches!(kind, Version::Membership(view) if view.contains(&input)) {
            values.insert(input);
        } else {
            let quoted = |id| crate::resource::quote(plan.str(id));
            values.insert(match test {
                ModeTest::Comparison(test) => format!("{input}{test}"),
                ModeTest::Position(words) => {
                    let list = crate::resource::comma(words.into_iter().map(quoted));
                    format!("[{list}].indexOf({input})")
                }
            });
        }
    }
    // A full text or list read covers its count. Membership reuses that
    // input to stay a suffix of the visible view.
    for (value, presence) in counts {
        if matches!(kind, Version::Membership(view) if view.contains(&value)) {
            values.insert(value);
        } else if !values.contains(&value) {
            values.insert(format!("{value}{}", crate::derive::count_field(presence)));
        }
    }
    // A direct read anywhere in the subtree already invalidates the row on every move.
    for (field, selection) in choices {
        if !values.contains(&selection) {
            values.insert(format!("{field}==={selection}"));
        }
    }
    if !scope.flat && kind != Version::Resource {
        // A row is kept until an input changes, and a shared component reads its caller
        // only through its parameters.
        values.extend(if scope.component_def.is_some() {
            crate::shapes::environment(plan, scope)
        } else {
            scope.values(plan)
        });
    }
    let mut values: Vec<_> = values.into_iter().collect();
    let router = router.then(|| {
        let index = values.partition_point(|value| value.as_str() < "nav");
        values.insert(index, "nav".into());
        index
    });
    Ok(VersionInputs { values, router })
}

fn visit_inputs(
    plan: &Plan,
    node: NodesId,
    scope: &Scope,
    all: Vec<Code>,
) -> Result<VersionInputs, String> {
    let version = if plan.node(node).node_type == exact_kernel_style::NodeType::Text as u8 {
        Version::Text
    } else {
        Version::Full
    };
    if plan.resources.is_empty() {
        return version_inputs(plan, all, scope, version, false);
    }
    // A text leaf with a single platform binding can compare its fields on the row itself.
    if let [code] = all.as_slice() {
        if plan.facts.release_single_session
            && plan.node(node).node_type == exact_kernel_style::NodeType::Text as u8
            && crate::resource::sources::subscription_only(plan)
            && crate::derive::effects(plan, *code).resource
        {
            return Ok(VersionInputs {
                values: crate::derive::inputs(plan, *code, scope)?,
                router: None,
            });
        }
    }
    let Some((visit, depth)) = members::visit(plan, &plan.node(node), scope) else {
        return version_inputs(plan, all, scope, version, false);
    };
    let item = scope.item(plan, depth).ok_or("Missing visit scope")?;
    let resources = version_inputs(plan, all.clone(), scope, Version::Resource, false)?.values;
    let mut deps = version_inputs(plan, all, scope, version, false)?;
    if resources.is_empty() {
        return Ok(deps);
    }
    let mut excluded = BTreeMap::<String, Vec<String>>::new();
    for (name, codes) in members::visit_codes(plan, node, visit) {
        let active = version_inputs(plan, codes, scope, Version::Resource, false)?.values;
        for input in &resources {
            if active.binary_search(input).is_err() {
                excluded
                    .entry(input.clone())
                    .or_default()
                    .push(crate::resource::quote(name));
            }
        }
    }
    for dep in &mut deps.values {
        // A count or an empty test follows the reply of its list.
        let list = [true, false]
            .into_iter()
            .find_map(|presence| dep.strip_suffix(crate::derive::count_field(presence)));
        if let Some(names) = excluded.get(list.unwrap_or(dep)) {
            // Replace can change the name while keeping the visit's key.
            let guard = names
                .iter()
                .map(|name| format!("{item}[1]==={name}"))
                .collect::<Vec<_>>()
                .join("||");
            *dep = format!("{guard}?undefined:{dep}");
            plan.facts.visit_resource_inputs.set(true);
        }
    }
    Ok(deps)
}
fn node_inputs<'a>(plan: &'a Plan<'_>, site: NodesId) -> impl Iterator<Item = Code> + 'a {
    let bindings = plan.node(site).bindings;
    bindings
        .iter()
        .map(|id| plan.binding(id))
        .filter(|b| !crate::mode::pin(b) && !crate::projection::props::inert_binding(b))
        .map(|b| b.expr)
        .chain(crate::mode::inputs(plan, site))
        .chain(crate::projection::props::artwork::role_inputs(plan, site))
        .chain(crate::drawing::codes(plan, &plan.node(site)))
        .chain(crate::resource::pane_inputs(plan, site.0 as usize))
}

pub(crate) fn codes(
    plan: &Plan,
    parent: Option<NodesId>,
    arm: Option<ArmsId>,
) -> (Vec<Code>, bool) {
    Reads::View(&|_| true).collect(plan, parent, arm)
}

/// Whether a component beneath `site` runs tasks of its own.
fn runs_tasks(plan: &Plan, site: NodesId) -> bool {
    let timed = &plan.component_def_timers;
    let mut inputs = Subtree::default();
    if !timed.is_empty() {
        Reads::View(&|_| true).visit(plan, Some(site), plan.node(site).arm, &mut inputs);
    }
    timed.iter().any(|row| inputs.entered.contains(&row.def.0))
}

enum Reads<'a> {
    View(&'a dyn Fn(ArmsId) -> bool),
    Arguments,
}

#[derive(Default)]
struct Subtree {
    codes: Vec<Code>,
    navigation: bool,
    entered: BTreeSet<u32>,
}

impl Reads<'_> {
    fn collect(
        &self,
        plan: &Plan,
        parent: Option<NodesId>,
        arm: Option<ArmsId>,
    ) -> (Vec<Code>, bool) {
        let mut inputs = Subtree::default();
        self.visit(plan, parent, arm, &mut inputs);
        (inputs.codes, inputs.navigation)
    }

    fn visit(
        &self,
        plan: &Plan,
        parent: Option<NodesId>,
        arm: Option<ArmsId>,
        inputs: &mut Subtree,
    ) {
        use exact_kernel_style::PropId;
        let view = matches!(self, Self::View(_));
        // A cold document has no slots for arguments used only on another route.
        if !crate::regions::included(plan, parent, arm)
            || !view && arm.is_some_and(|id| dead_length_arms(plan).contains(&id))
        {
            return;
        }
        for (id, node) in plan.nodes_at(parent, arm) {
            let site = NodesId(id as u32);
            if view {
                inputs.codes.extend(node_inputs(plan, site));
                inputs.navigation |=
                    crate::plan::first_prop(plan, &node, PropId::NavigationKey).is_some();
            }
            self.visit(plan, Some(site), arm, inputs);
        }
        for (_, region) in plan.regions_at(parent, arm) {
            if view {
                inputs.codes.extend([region.subject, region.key]);
            }
            for arm in region.arms.iter() {
                if !matches!(self, Self::View(selected) if !selected(arm)) {
                    self.visit(plan, None, Some(arm), inputs);
                }
            }
        }
        for (id, used) in plan.uses_at(parent, arm) {
            inputs
                .codes
                .extend(used.args.iter().map(|id| plan.arg(id).expr));
            let frame = plan.use_frame(exact_plan::ComponentUsesId(id as u32));
            if view {
                inputs.navigation |= crate::routes::split::visit_depth(plan, used).is_some();
                for action in frame.into_iter().flat_map(|f| f.action_args.iter()) {
                    let args = plan.component_use_action(action).curried;
                    inputs.codes.extend(args.iter().map(|id| plan.arg(id).expr));
                }
            }
            if let Some(slot) = frame.and_then(|frame| frame.slot_arm) {
                self.visit(plan, None, Some(slot), inputs);
            }
            if inputs.entered.insert(used.def.0) {
                let body = plan.component_def(used.def).arm;
                self.visit(plan, None, Some(body), inputs);
            }
        }
    }
}
pub(crate) fn keep(
    plan: &Plan,
    scope: &Scope,
    id: &str,
    deps: Vec<String>,
    body: &str,
    census: &mut crate::census::Census,
) -> String {
    let deps = crate::shapes::inputs(plan, scope, deps);
    keep_with_inputs(plan, scope, id, &deps, body, census)
}

pub(crate) fn keep_with_inputs(
    plan: &Plan,
    scope: &Scope,
    id: &str,
    deps: &str,
    body: &str,
    census: &mut crate::census::Census,
) -> String {
    if scope.flat {
        let compute = census.view_functions.callback(plan, scope, body);
        format!("kept({id},k,{deps},{compute})")
    } else {
        format!("kept({id},k,{deps},()=>{body})")
    }
}

/// The input that changes when a column opens. The route stays the same then, and the column can
/// have kept stale bindings while it was hidden.
pub(crate) fn split_revision(plan: &Plan) -> Option<String> {
    use crate::routes::split;
    (split::watched(plan) && (!plan.reads_split() || split::any_asks(plan)))
        .then(|| "routeSplitRevision".into())
}

/// The inputs that change when the width of the window makes a page a sheet or a pushed page, and
/// when an open page asks to open over the page below.
pub(crate) fn presented(plan: &Plan) -> impl Iterator<Item = String> {
    use crate::routes::split;
    let compact = split::compact_sheets(plan).then(|| "routeCompact()".into());
    let asked = split::watches_asks(plan).then(|| "routeOver".into());
    compact.into_iter().chain(asked)
}

/// A leaf updates without its row, so the row leaves its slot out. Put back the slots that
/// components in the row take as arguments, because they read them when the row is drawn.
fn argument_inputs(plan: &Plan, id: usize, deps: &mut Vec<String>) {
    if !crate::leaf_updates::enabled(plan) {
        return;
    }
    let id = NodesId(id as u32);
    let (arguments, _) = Reads::Arguments.collect(plan, Some(id), plan.node(id).arm);
    for slot in crate::leaf_updates::indices(plan, &arguments) {
        let input = format!("s{slot}");
        if !deps.contains(&input) {
            deps.push(input);
        }
    }
}

pub(crate) struct RowInputs {
    pub(crate) deps: Vec<String>,
    pub(crate) fast: Vec<usize>,
}

pub(crate) fn row_plan(plan: &Plan, id: usize, scope: &Scope) -> Result<RowInputs, String> {
    let node = plan.node(NodesId(id as u32));
    let (mut all, navigation) = codes(plan, Some(NodesId(id as u32)), node.arm);
    all.extend(node_inputs(plan, NodesId(id as u32)));
    // Selection reads option values and implicit labels as well as its own model.
    let own = crate::plan::bindings(plan, &node)
        .map(|b| b.expr)
        .collect::<Vec<_>>();
    let select =
        crate::projection::nodes::plan_element(plan, &node).is_ok_and(|(tag, _)| tag == "select");
    let fast = crate::leaf_updates::indices(plan, if select { &all } else { &own });
    let VersionInputs {
        values: mut deps,
        router,
    } = visit_inputs(plan, NodesId(id as u32), scope, all)?;
    for slot in &fast {
        deps.push(format!("s{slot}"));
    }
    argument_inputs(plan, id, &mut deps);
    if plan.router.is_some()
        && (navigation
            || crate::plan::first_prop(plan, &node, exact_kernel_style::PropId::NavigationKey)
                .is_some())
    {
        let visibility = (!navigation)
            .then(|| visit_visibility(plan, NodesId(id as u32), scope))
            .flatten();
        let visibility = match (visibility, router) {
            (Some(_), Some(index)) => deps.remove(index),
            (Some(selected), None) => selected,
            (None, _) => "nav".into(),
        };
        deps.push(visibility);
        deps.extend(split_revision(plan));
        deps.extend(presented(plan));
    }
    Ok(RowInputs { deps, fast })
}

pub(crate) fn options(
    plan: &Plan,
    id: usize,
    scope: &Scope,
    children: String,
    census: &mut crate::census::Census,
) -> Result<String, String> {
    if !plan.facts.binding_graph.get() {
        return Ok(children);
    }
    let node = plan.node(NodesId(id as u32));
    let (all, navigation) = codes(plan, Some(NodesId(id as u32)), node.arm);
    let fast = crate::leaf_updates::indices(plan, &all);
    let mut deps = subtree_inputs(plan, all, scope, navigation)?;
    for slot in fast {
        deps.push(format!("s{slot}"));
    }
    let body = if scope.flat {
        children
    } else {
        format!("({children})")
    };
    Ok(keep(plan, scope, &format!("'o{id}'"), deps, &body, census))
}
pub(crate) fn rollback(source: &str, cold: bool) -> Result<String, String> {
    let anchor = if cold {
        "restore(saved);turn.error=error;"
    } else {
        "function putBack(saved){"
    };
    crate::active::events::replace_once(source, anchor, &format!("{anchor}cacheRefuse();"))
}

pub(crate) fn cache_turn(
    plan: &Plan,
    source: &str,
    instances: bool,
    data_module: bool,
) -> Result<String, String> {
    let route_blur = plan.facts.route_blur.get();
    let journal = plan.facts.cache_journal.get();
    // A journal defers other input from the start of preparation. Without one,
    // only publication needs the guard for the departing field.
    let mut entry = match (journal, route_blur) {
        (true, _) => "if(cacheUndo){queueMicrotask(()=>turn(body));return;}",
        (false, true) => "if(publishing&&!routeBlur.enter){queueMicrotask(()=>turn(body));return;}routeBlur.enter=false;",
        (false, false) => "",
    }.to_owned();
    if plan.facts.blur_redirects() {
        let turn = crate::routes::split_hooks(include_str!("route-turn-entry.js"), data_module);
        entry.extend(turn.lines().map(str::trim));
    }
    if instances && plan.facts.cold_region.is_none() && (journal || plan.facts.binding_graph.get())
    {
        entry.push_str("routeSeen=scopeNew();");
    }
    // The enclosing history write can still refuse an accepted blur.
    let accept = match (journal, route_blur) {
        (true, true) => "if(!routeBlur.undo)cacheUndo=null;",
        (true, false) => "cacheUndo=null;",
        (false, _) => "",
    };
    let begin = if journal { "cacheUndo=[];" } else { "" };
    hooks(
        source,
        &[
            ("/*cache.entry*/", &entry),
            ("/*cache.begin*/", begin),
            ("/*cache.accept*/", accept),
        ],
    )
}

pub(crate) fn field_runtime(plan: &Plan, scopes: bool) -> String {
    select(
        include_str!("binding-journal.js"),
        &[
            ("leaves", crate::leaf_updates::enabled(plan)),
            ("viewport", crate::viewport_list::enabled(plan)),
            ("scopes", scopes),
            ("journal", plan.facts.cache_journal.get()),
            ("commit-blur", plan.facts.route_blur.get()),
        ],
    )
}

/// The cache of the view. A deferred view can supply the caller of a region, which `shared` says.
pub(crate) fn cache_runtime(
    plan: &Plan,
    scoped: bool,
    root_only: bool,
    shared: bool,
    scopes: bool,
) -> String {
    let facts = &plan.facts;
    let journal = facts.cache_journal.get();
    let viewport = crate::viewport_list::enabled(plan);
    let leaves = crate::leaf_updates::enabled(plan);
    let shaped = crate::shapes::shared(plan);
    // Leaf updates also wire the region store.
    let regions = facts.covered_regions.get() || shared || facts.development || leaves;
    // Retirement and rollback must agree on which caches exist.
    let known_derives = !facts.derive_functions.borrow().is_empty();
    let binding_only = !regions
        && scopes
        && plan.router.is_none()
        && !plan.component_uses.is_empty()
        && !journal
        && !known_derives;
    facts.binding_only.set(binding_only);
    // The only region returned a kept group. No other cache owns it.
    let single =
        root_only && shaped && plan.regions.len() == 1 && facts.fixed_text_range.get() && !viewport;
    let cache = select(
        RUNTIME,
        &[
            ("prior", facts.range_prior.get()),
            ("kept-site", facts.kept_site.get()),
            ("shaped", shaped),
            (
                "frame",
                !single && facts.flat_view.get() && crate::routes::joined(plan),
            ),
            ("flat", facts.flat_view.get()),
            ("scoped", scoped),
            ("root", root_only && facts.flat_view.get() && !viewport),
            ("leaves", leaves),
            ("viewport", viewport),
            // Later callbacks can still register the first derive.
            ("known-derives", known_derives),
            ("derives", !binding_only),
            (
                "region-cache",
                !single && (regions || scopes && !binding_only),
            ),
            ("journal", journal),
            ("region", !single && regions),
        ],
    );
    let cache = cache.replace("/*leaf.runtime*/", &crate::leaf_updates::runtime(plan));
    // Preparation may replace cache records still owned by the accepted view.
    optional(journal, || field_runtime(plan, scopes)) + &cache
}

/// Finds the newest fragment sheet in the mount. `embed_build::fragment_document`
/// marks the sheet of a fragment whose script contains this.
pub(crate) const SHEET: &str = "const sheet=[...r.children].findLast(n=>'exactSheet'in n.dataset);";

/// A host may leave a loading placeholder or append a replacement fragment.
/// Keep only the newest fragment sheet out of both removal and placement.
pub(crate) fn index_rows(source: &mut String, sheet: bool, scans: bool) -> Result<(), String> {
    if sheet {
        source.insert_str(0, SHEET);
        source.before(
            "for(const row of rows){let node=",
            "if(cursor===sheet)cursor=sheet.nextElementSibling;",
        )?;
        source.before(CLAIM, "if(node!==sheet)")?;
    }
    if scans {
        source.after(
            "for(const node of [...parent.children])",
            "{$work.domScans++;",
        )?;
        source.before("let cursor=parent.firstElementChild", "}")?;
    }
    Ok(())
}

pub(crate) fn dom(
    source: &str,
    sheet: bool,
    pins: &str,
    scans: bool,
    placement: &str,
) -> Result<String, String> {
    let mut source = source.to_owned();
    index_rows(&mut source, sheet, scans)?;
    source.patch_all(&[
        (
            "function patch(parent,rows){",
            "function patch(parent,rows){if(parent._rows===rows)return;parent._rows=rows;",
        ),
        (
            "old.delete(row.key);if(!node)",
            &format!(
                "old.delete(row.key);if(node&&node._row===row){{{placement}continue;}}if(!node)"
            ),
        ),
        (
            "node._press=row.press;",
            &format!("{pins}node._row=row;node._press=row.press;"),
        ),
        (
            "if(row.text!==undefined){if(node.textContent!==String(row.text))node.textContent=String(row.text);}",
            "if(row.text!==undefined){const value=String(row.text);node._text??=node.firstChild;if(node._text){if(node._text.data!==value)node._text.data=value;}else if(node.textContent!==value){node.textContent=value;node._text=node.firstChild;}}",
        ),
    ])?;
    Ok(source)
}
#[cfg(test)]
#[path = "binding_tests.rs"]
pub(crate) mod tests;

const RETIRE: &str = "scopeRetire(acceptedScope,routeSeen);acceptedScope=routeSeen;";
const SCOPE_COMMIT_HOOKS: &[(&str, &str)] = &[
    (
        "for(const key of routeLocals.keys())if(!routeSeen.has(key))routeLocals.delete(key);",
        RETIRE,
    ),
    (
        "instances:structuredClone(routeLocals)",
        "instances:structuredClone(routeLocals),bv:$bv.slice()",
    ),
    (
        "routeLocals=saved.instances;",
        "routeLocals=saved.instances;$bv=saved.bv;",
    ),
];
pub(crate) fn hooks(source: &str, rows: &[(&str, &str)]) -> Result<String, String> {
    let mut source = source.to_owned();
    source.patch_all(rows)?;
    Ok(source)
}

/// The scopes that own cache entries, and the state of the instances in `slots`. Cache entries
/// still need owners when no instance can read or write local state.
pub(crate) fn scope_runtime(plan: &Plan, instances: &str, slots: Option<usize>) -> String {
    let facts = &plan.facts;
    let locals = slots.is_some();
    let viewport = crate::viewport_list::enabled(plan);
    let source = [
        include_str!("binding-scopes.js"),
        include_str!("scope-retire.js"),
        pick(plan.router.is_some(), include_str!("binding-members.js")),
    ];
    let scopes = select(
        &source.concat(),
        &[
            ("prior", facts.range_prior.get()),
            ("shaped", crate::shapes::shared(plan)),
            ("narrow", facts.member_version.get()),
            ("flat", facts.flat_view.get()),
            ("locals", locals),
            (
                "fast",
                locals && !facts.development && crate::tx_opt::fast_scopes(plan),
            ),
            ("derives", crate::derive::needed(plan)),
            ("binding-only", facts.binding_only.get()),
            ("viewport", viewport),
            (
                "viewport-members",
                viewport && facts.member_collection.get(),
            ),
            // Visiting each prepared scope includes keys created and dropped in the same turn.
            ("blur", facts.cache_journal.get() && facts.route_blur.get()),
        ],
    );
    match slots {
        Some(slots) => format!("{scopes}let $bv=Array({slots}).fill(0);{instances}"),
        None => format!("{scopes}let routeSeen=scopeNew(),acceptedScope=null;"),
    }
}

pub(crate) fn scope_wire(
    plan: &Plan,
    script: &str,
    commit: &str,
    snapshot: bool,
) -> Result<String, String> {
    let mut source = script.to_owned();
    if snapshot {
        source.patch_all(SCOPE_COMMIT_HOOKS)?;
    } else {
        source.after(commit, RETIRE)?;
    }
    if plan.facts.cache_journal.get() && plan.facts.route_blur.get() {
        // Only the outer commit can retire the previously accepted scope.
        source.patch(RETIRE, &format!("if(!routeBlur.undo){{{RETIRE}}}"))?;
    }
    Ok(source)
}

#[cfg(test)]
#[path = "binding_comparison_tests.rs"]
mod comparison_tests;
#[cfg(test)]
#[path = "binding_length_tests.rs"]
mod length_tests;
#[cfg(test)]
#[path = "binding_members_tests.rs"]
mod membership_tests;
