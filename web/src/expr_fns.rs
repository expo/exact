//! One JavaScript function for a `fn` that a page prints more than once.
//!
//! The plan holds every call expanded in place. The lowerer's note beside it says where each body
//! begins and ends, so equal bodies are found again here, printed once and called.
//!
//! A long constant list that several `map`s or `filter`s read is printed once too, and named.
use super::printer::{list_work, ListWork};
use super::{entry, lower_ops, Checked, Entry, Helpers, Scope};
use crate::plan::Plan;
use exact_plan::asm::Expansion;
use exact_plan::bytecode::Instruction;
use exact_plan::{Code, Opcode, Stdlib, TypeKind, TypesId};
use std::cell::LazyCell;
use std::collections::{BTreeMap, HashMap, HashSet};

/// A body in the place where a call left it.
#[derive(Clone)]
pub(crate) struct Call {
    start: usize,
    pub(super) end: usize,
    /// The local or action parameter that holds each argument.
    args: Vec<(Opcode, u64)>,
    body: usize,
    /// No other call is around this one in the code that holds it.
    outer: bool,
    encodes_segment: bool,
}

/// A body whose parameters are its first locals and whose offsets start at zero.
struct Body {
    ops: Vec<Instruction>,
    params: Vec<TypeKind>,
    result: TypeKind,
    push_work: ListWork,
    /// The calls inside it, in order of their starts, an outer one before those inside it.
    calls: Vec<Call>,
}

/// Every different body of the plan, the inner ones first, and the calls of each code.
#[derive(Default)]
pub(crate) struct Bodies {
    all: Vec<Body>,
    calls: HashMap<Box<[u8]>, Vec<Call>>,
}

/// What a page has printed: each function and shared list by its name.
pub(crate) type Printed = BTreeMap<String, Function>;

#[derive(Clone)]
pub(crate) struct Function {
    definition: String,
    helpers: Helpers,
    traps: bool,
    refuses: bool,
}

/// Whether the operand of `op` is a place in the code.
pub(crate) fn target(op: Opcode) -> bool {
    use Opcode::{Filter, Jump, JumpIfFalse, JumpIfNone, Map};
    matches!(op, Jump | JumpIfFalse | JumpIfNone | Map | Filter)
}

/// Whether an operation reads nothing but its operands.
fn closed(i: &Instruction, push: bool) -> bool {
    use Opcode::*;
    match i.op {
        Number | Bool | Str | None | Some | Unit | Field | Record | List | Add | Concat | Sub
        | Mul | Div | Rem | Neg | Eq | Ne | Lt | Le | Gt | Ge | Not | Jump | JumpIfFalse
        | JumpIfNone | Unwrap | Pop | BindLocal | DropLocal | LoadLocal | CallFn | Map | Filter => {
            true
        }
        Call => Stdlib::from_wire(i.args[0] as u8).is_some_and(|f| {
            f == Stdlib::EncodeRouteSegment
                || push && matches!(f, Stdlib::Stack | Stdlib::Top | Stdlib::Push)
                || matches!(super::function(f), super::Disposition::Lowered(_))
        }),
        _ => false,
    }
}

fn same(a: &Instruction, b: &Instruction) -> bool {
    (a.pc, a.op, a.args) == (b.pc, b.op, b.args) && a.number.to_bits() == b.number.to_bits()
}

fn calls_stdlib(ops: &[Instruction], f: Stdlib) -> bool {
    ops.iter()
        .any(|i| i.op == Opcode::Call && i.args[0] == f as u64)
}

impl Body {
    /// `ops` as a body of its own. `None` if it reads anything but its parameters.
    fn new(ops: &[Instruction], note: &Expansion, inner: &[Call], push: bool) -> Option<Self> {
        let arity = note.params.len() as u64;
        let param = |op, id| (note.params.iter()).position(|p| (p.0, u64::from(p.1)) == (op, id));
        let base = u64::from(note.locals);
        let start = note.start as usize;
        let read = |op: Opcode, id: u64| match param(op, id) {
            Some(param) => Some((Opcode::LoadLocal, param as u64)),
            None if op == Opcode::LoadLocal && id >= base => Some((op, arity + id - base)),
            None => None,
        };
        let mut body: Vec<_> = ops
            .iter()
            .map(|i| {
                let mut i = *i;
                if matches!(i.op, Opcode::LoadLocal | Opcode::LoadParam) {
                    (i.op, i.args[0]) = read(i.op, i.args[0])?;
                } else if target(i.op) {
                    i.args[0] -= start as u64;
                }
                i.pc -= start;
                closed(&i, push).then_some(i)
            })
            .collect::<Option<_>>()?;
        body.push(Instruction {
            pc: note.end as usize - start,
            op: Opcode::Return,
            args: [0; 3],
            number: 0.,
        });
        let calls = inner
            .iter()
            .map(|call| {
                let args = call.args.iter().map(|&(op, id)| read(op, id));
                Some(Call {
                    start: call.start - start,
                    end: call.end - start,
                    args: args.collect::<Option<_>>()?,
                    ..*call
                })
            })
            .collect::<Option<_>>()?;
        Some(Self {
            ops: body,
            params: note.params.iter().map(|p| p.2).collect(),
            result: note.result,
            push_work: ListWork::None,
            calls: outer_first(calls),
        })
    }

    fn equals(&self, other: &Self) -> bool {
        (&self.params, self.result) == (&other.params, other.result)
            && self.push_work == other.push_work
            && self.ops.len() == other.ops.len()
            && self.ops.iter().zip(&other.ops).all(|(a, b)| same(a, b))
    }

    /// A declared number or bool can come from an unchecked record field. Conversely,
    /// a string may already be the bounded spelling of a checked number or bool.
    fn needs_caller_for_segment(&self, index: usize, arg: Option<&Entry>) -> bool {
        arg.is_some_and(|a| a.number_text || a.bool_text)
            || matches!(self.params[index], TypeKind::Number | TypeKind::Bool)
                && !arg.is_some_and(|a| a.scalar_text)
                && calls_stdlib(&self.ops, Stdlib::ToString)
    }
}

/// Calls found in the order of their ends, put in the order of their starts.
fn outer_first(mut calls: Vec<Call>) -> Vec<Call> {
    calls.reverse();
    calls.sort_by_key(|call| (call.start, std::cmp::Reverse(call.end)));
    calls
}

impl Bodies {
    fn read(plan: &Plan, notes: &contract_lower::Expansions) -> Self {
        let mut bodies = Self::default();
        let actions = LazyCell::new(|| {
            plan.actions
                .iter()
                .map(|a| plan.code(a.body))
                .collect::<HashSet<_>>()
        });
        for (code, notes) in notes {
            let ops: Result<Vec<_>, _> = exact_plan::bytecode::instructions(code).collect();
            let Ok(ops) = ops else { continue };
            let action = LazyCell::new(|| actions.contains(code.as_slice()));
            let counted = LazyCell::new(|| ops.iter().any(super::printer::joins_lists));
            // A body is noted when it ends, so those inside it are the last ones found.
            let mut calls: Vec<Call> = Vec::new();
            for note in notes {
                let (start, end) = (note.start as usize, note.end as usize);
                let before = calls.iter().rposition(|call| call.start < start);
                let inner = before.map_or(0, |at| at + 1);
                let first = ops.partition_point(|i| i.pc < start);
                let last = ops.partition_point(|i| i.pc < end);
                let slice = &ops[first..last];
                let encodes_segment = calls_stdlib(slice, Stdlib::EncodeRouteSegment);
                // Only count pushes in actions. A view can preview the same
                // move but must print it inline outside the action's checks.
                // Leave a wrapper around another call inline. If its arguments
                // require the caller, it must not hide uses of the inner builder.
                let push = encodes_segment
                    && note.result == TypeKind::Record
                    && inner == calls.len()
                    && calls_stdlib(slice, Stdlib::Push)
                    && *action;
                // A function can compare a path and return an unchecked field.
                // Sharing it would let typed() certify the field from its declared type.
                if encodes_segment && note.result != TypeKind::String && !push {
                    continue;
                }
                let Some(mut body) = Body::new(slice, note, &calls[inner..], push) else {
                    continue;
                };
                // A push that spends list steps takes the action's counter.
                // Count calls with and without that parameter separately.
                if push && *counted {
                    body.push_work = list_work(slice);
                }
                calls[inner..]
                    .iter_mut()
                    .for_each(|call| call.outer = false);
                calls.push(Call {
                    outer: true,
                    encodes_segment,
                    start,
                    end,
                    args: note.params.iter().map(|p| (p.0, u64::from(p.1))).collect(),
                    body: bodies.intern(body),
                });
            }
            bodies
                .calls
                .insert(code.as_slice().into(), outer_first(calls));
        }
        bodies
    }

    fn intern(&mut self, body: Body) -> usize {
        let known = self.all.iter().position(|known| known.equals(&body));
        known.unwrap_or_else(|| {
            self.all.push(body);
            self.all.len() - 1
        })
    }
}

fn bodies<'a>(plan: &'a Plan) -> Option<&'a Bodies> {
    #[cfg(test)]
    if super::shared_fn_tests::IN_PLACE.get() {
        return None;
    }
    let notes = plan.expansions.filter(|notes| !notes.is_empty())?;
    let fns = &plan.facts.view.fns;
    Some(fns.get_or_init(|| Bodies::read(plan, notes)))
}

/// Whether a page prints `code` as script: an expression over constants is only in its markup.
fn live(plan: &Plan, code: Code) -> bool {
    use Opcode::{LoadBound, LoadIndex, LoadItem, LoadParam, LoadSlot};
    plan.any_instruction(vec![code], |i| match i.op {
        LoadSlot => !crate::bindings::fixed_slot(plan, i.args[0] as u32),
        LoadParam | LoadItem | LoadIndex | LoadBound => true,
        op => crate::active::reads_request_state(op),
    })
}

/// An interpolated segment can keep a call inline. Count only the calls that
/// survive in the probe, where each function's number is its body index.
fn count_calls(plan: &Plan, probe: &Plan, code: Code, calls: &[Call], prints: &mut [usize]) {
    let outer = calls.iter().filter(|call| call.outer);
    let mut uses = HashMap::new();
    let mut interpolates = false;
    let mut depth = 0;
    if outer.clone().any(|call| call.encodes_segment) {
        crate::active::visit(plan, vec![code], |ops, _| {
            interpolates |= calls_stdlib(ops, Stdlib::ToString);
            for i in ops {
                if matches!(
                    i.op,
                    Opcode::LoadItem | Opcode::LoadIndex | Opcode::LoadBound
                ) {
                    depth = depth.max(i.args[0] as usize + 1);
                }
            }
        });
    }
    if interpolates {
        // The probe needs names for row and match bindings, but prints none of them.
        let scope = Scope {
            shares_fns: true,
            frames: vec![(Some("v".into()), Some("i".into()), false, None); depth],
            ..Scope::default()
        };
        if let Ok(js) = super::lower(probe, code, &scope) {
            for id in shared_calls(&js).filter_map(|name| name[1..].parse::<usize>().ok()) {
                *uses.entry(id).or_insert(0usize) += 1;
            }
        }
    }
    for call in outer {
        if interpolates && call.encodes_segment {
            let Some(n) = uses.get_mut(&call.body).filter(|n| **n > 0) else {
                continue;
            };
            *n -= 1;
        }
        prints[call.body] += 1;
    }
}

/// The place of each shared body in the page's functions.
///
/// Sharing pays when the copies saved are longer than the function and its calls. An outer body
/// is decided before the ones inside it, because it settles how often those are printed.
fn selected<'a>(plan: &'a Plan) -> &'a [Option<usize>] {
    plan.facts.shared_fns.get_or_init(|| {
        let Some(bodies) = bodies(plan) else {
            return Vec::new();
        };
        let mut prints = vec![0usize; bodies.all.len()];
        // Measure each body with every call inside it printed as a call. The lengths and the
        // helpers that measuring selects stay out of the page.
        let probe = plan.selection();
        let _ = probe
            .facts
            .shared_fns
            .set((0..prints.len()).map(Some).collect());
        let _ = probe.facts.shared_lists.set(Vec::new());
        let ordered = crate::resource::transactional(plan);
        let _ = probe.facts.transactional.set(ordered);
        probe.facts.derive_cache.set(plan.facts.derive_cache.get());
        for &code in &crate::active::reached(plan).codes {
            let Some(calls) = bodies.calls.get(plan.code(code)) else {
                continue;
            };
            if !calls.is_empty() && live(plan, code) {
                count_calls(plan, &probe, code, calls, &mut prints);
            }
        }
        let mut selected = vec![None; prints.len()];
        let mut count = 0;
        for (id, body) in bodies.all.iter().enumerate().rev() {
            let uses = prints[id];
            // A call without arguments is always printed in place.
            if uses > 1 && !body.params.is_empty() {
                let length = function(&probe, bodies, id, ordered, body.push_work)
                    .map_or(0, |(_, f)| f.definition.len());
                let args = 2 * body.params.len() + body.push_work.parameters().len();
                let call = "f00(),".len() + args;
                let wrapper = "const f00=()=>;".len() + args;
                if (uses - 1) * length.saturating_sub(wrapper) > wrapper + uses * call {
                    selected[id] = Some(count);
                    count += 1;
                }
            }
            let copies = if selected[id].is_some() { 1 } else { uses };
            for call in body.calls.iter().filter(|call| call.outer) {
                prints[call.body] += copies;
            }
        }
        selected
    })
}

impl ListWork {
    fn parameters(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Steps => "$step,",
            Self::Callbacks => "$step,$each,",
        }
    }
}

/// The function of a selected body, printed on its first use.
fn function(
    plan: &Plan,
    bodies: &Bodies,
    id: usize,
    ordered: bool,
    work: ListWork,
) -> Option<(String, Function)> {
    let place = selected(plan).get(id).copied().flatten()?;
    let body = &bodies.all[id];
    let counted = work != ListWork::None;
    let refuses = counted
        || ordered
            && body
                .ops
                .iter()
                .any(|i| super::printer::ordered_instruction(plan, i));
    // A counted action supplies its own counter. Reserve a leading zero for that signature.
    let name = match (counted, refuses) {
        (true, _) => format!("f0{place}"),
        (_, true) => format!("f{place}"),
        _ => format!("g{place}"),
    };
    if let Some(known) = plan.facts.printed_fns.borrow().get(&name) {
        return Some((name, known.clone()));
    }
    let params: Vec<_> = (b'a'..=b'z')
        .take(body.params.len())
        .map(char::from)
        .collect();
    if params.len() != body.params.len() {
        return None;
    }
    let locals = params.iter().zip(&body.params);
    let locals = locals
        .map(|(name, kind)| typed(name.to_string(), *kind))
        .collect();
    let scope = Scope {
        turns: ordered,
        ordered,
        shares_fns: true,
        inherits_steps: counted,
        ..Scope::default()
    };
    let helpers = plan.facts.expr_helpers.take();
    let mut traps = false;
    let code = Code { offset: 0, len: 0 };
    let printed = lower_ops(
        plan,
        code,
        &body.ops,
        &body.calls,
        locals,
        &scope,
        None,
        &mut traps,
        None,
    );
    let used = plan.facts.expr_helpers.get();
    plan.facts.expr_helpers.set(helpers.union(used));
    let js = printed.ok()?.js;
    let params: String = params
        .iter()
        .map(char::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let statements = js
        .strip_prefix("(()=>")
        .and_then(|js| js.strip_suffix(")()"));
    let js = statements.filter(|_| refuses).unwrap_or(&js);
    let counters = work.parameters();
    let function = Function {
        definition: format!("const {name}=({counters}{params})=>{js};"),
        helpers: used,
        traps,
        refuses,
    };
    let mut printed = plan.facts.printed_fns.borrow_mut();
    printed.insert(name.clone(), function.clone());
    Some((name, function))
}

fn typed(js: String, kind: TypeKind) -> Entry {
    use TypeKind::{Bool, Number, Option, String};
    Entry {
        option: kind == Option,
        scalar_text: matches!(kind, Bool | Number),
        bool_val: kind == Bool,
        ..entry(js, matches!(kind, Bool | Number | String))
    }
}

/// Whether `scope` prints script that can read the page's shared functions and lists.
fn shares(scope: &Scope) -> bool {
    let analysis = scope.page
        || scope.alternatives
        || scope.string_choices
        || scope.finite_items
        || scope.optional_style
        || scope.root_background
        || scope.proof_kind.is_some()
        || scope.numeric_style.is_some()
        || scope.svg_length.is_some()
        || scope.swatch.is_some()
        || scope.credential_alternatives.is_some()
        || scope.budget.is_some()
        || scope.authored_data.enabled();
    scope.shares_fns && !analysis
}

/// The calls that `code` holds, where `scope` prints them as calls.
pub(super) fn calls<'a>(plan: &'a Plan, code: Code, scope: &Scope) -> &'a [Call] {
    if !shares(scope) {
        return &[];
    }
    let calls = bodies(plan).and_then(|bodies| bodies.calls.get(plan.code(code)));
    calls.map_or(&[], Vec::as_slice)
}

impl Call {
    /// The outermost call that starts at `pc` and that the page prints as a call.
    pub(super) fn at<'a>(plan: &Plan, calls: &mut &'a [Self], pc: usize) -> Option<&'a Self> {
        while let Some((call, rest)) = calls.split_first() {
            if call.start > pc {
                break;
            }
            *calls = rest;
            if call.start == pc && selected(plan)[call.body].is_some() {
                return Some(call);
            }
        }
        None
    }

    /// The call as script, or `None` to print its body here: every argument is known, so the
    /// body folds, or one of them can only be read through its projection.
    pub(super) fn print(
        &self,
        plan: &Plan,
        locals: &[Entry],
        ordered: bool,
        counted: bool,
        each: &mut bool,
        traps: &mut bool,
    ) -> Checked<Option<(Entry, bool)>> {
        use std::fmt::Write;
        let bodies = bodies(plan).expect("a noted call");
        let body = &bodies.all[self.body];
        // A router move must stay in the order of the caller's checks.
        if self.encodes_segment && body.result == TypeKind::Record && !ordered {
            return Ok(None);
        }
        let mut args = String::new();
        let mut known = true;
        let mut projected = false;
        for (index, &(op, id)) in self.args.iter().enumerate() {
            if index != 0 {
                args.push(',');
            }
            let arg = if op == Opcode::LoadLocal {
                let local = locals.get(id as usize).ok_or("function argument")?;
                known &= local.value.is_some();
                projected |= local.failure || local.needs_resource_projection;
                args.push_str(&local.js);
                Some(local)
            } else {
                known = false;
                write!(args, "p{id}").unwrap();
                None
            };
            if self.encodes_segment && body.needs_caller_for_segment(index, arg) {
                return Ok(None);
            }
        }
        if known || projected {
            return Ok(None);
        }
        // The expanded body includes nested calls and all their list operations.
        let work = if counted {
            list_work(&body.ops)
        } else {
            ListWork::None
        };
        let Some((name, function)) = function(plan, bodies, self.body, ordered, work) else {
            return Ok(None);
        };
        *each |= work == ListWork::Callbacks;
        *traps |= function.traps;
        let helpers = &plan.facts.expr_helpers;
        helpers.set(helpers.get().union(function.helpers));
        Ok(Some((
            typed(format!("{name}({}{args})", work.parameters()), body.result),
            function.refuses,
        )))
    }
}

/// The operations of a constant list, without their places in the code.
pub(crate) type ConstantList = Vec<(Opcode, [u64; 3], u64)>;

/// A shorter list stays where it is read, because naming it saves too little.
const SHARED_LIST_BYTES: usize = 128;

/// The list that the operation at `at` completes, if a `map` or `filter` reads it next and
/// nothing in it depends on the page.
fn constant_list(
    plan: &Plan,
    ops: &[Instruction],
    at: usize,
    checks: bool,
) -> Option<ConstantList> {
    use Opcode::{Bool, Filter, List, Map, Number, Record, Some as Present, Str};
    if ops[at].op != List || !matches!(ops.get(at + 1)?.op, Map | Filter) {
        return None;
    }
    let mut start = at + 1;
    let mut missing = 1;
    while missing > 0 {
        start = start.checked_sub(1)?;
        let i = &ops[start];
        missing += match i.op {
            Number | Bool | Str | Opcode::None => 0,
            Present => 1,
            Record => plan.type_(TypesId(i.args[0] as u32)).fields.len as usize,
            // A checked inner list can become a local variable in the reader.
            List if start == at || !checks || !super::printer::can_refuse(plan, i) => {
                i.args[0] as usize
            }
            _ => return None,
        };
        missing -= 1;
    }
    // A branch or a callback that ends inside supplies one of the items.
    let inside = ops[start].pc + 1..=ops[at].pc;
    let joins = |i: &Instruction| target(i.op) && inside.contains(&(i.args[0] as usize));
    if ops[..start].iter().any(joins) {
        return None;
    }
    let list = ops[start..=at].iter();
    Some(list.map(|i| (i.op, i.args, i.number.to_bits())).collect())
}

/// The lists that the page's script reads in more than one place. It is settled before any of
/// them is printed, because a page records places in its script while it prints it.
fn shared_lists<'a>(plan: &'a Plan) -> &'a [ConstantList] {
    plan.facts.shared_lists.get_or_init(|| {
        let mut found: Vec<(ConstantList, usize)> = Vec::new();
        let mut count = |ops: &[Instruction], mut calls: &[Call]| {
            let mut called = 0;
            for (at, i) in ops.iter().enumerate() {
                if i.pc < called {
                    continue;
                }
                if let Some(call) = Call::at(plan, &mut calls, i.pc) {
                    called = call.end;
                } else if let Some(list) = constant_list(plan, ops, at, false) {
                    match found.iter_mut().find(|(known, _)| *known == list) {
                        Some((_, uses)) => *uses += 1,
                        None => found.push((list, 1)),
                    }
                }
            }
        };
        let bodies = bodies(plan);
        for &code in &crate::active::reached(plan).codes {
            if live(plan, code) {
                let ops = exact_plan::bytecode::instructions(plan.code(code));
                let ops: Vec<_> = ops.map(Result::unwrap).collect();
                let calls = bodies.and_then(|bodies| bodies.calls.get(plan.code(code)));
                count(&ops, calls.map_or(&[], Vec::as_slice));
            }
        }
        let selected = selected(plan).iter().enumerate();
        for (id, _) in selected.filter(|(_, place)| place.is_some()) {
            let body = &bodies.expect("a shared body").all[id];
            count(&body.ops, &body.calls);
        }
        let shared = found.into_iter().filter(|(_, uses)| *uses > 1);
        shared.map(|(list, _)| list).collect()
    })
}

/// `js`, the list or record that the operation at `at` builds, or the name of the shared list
/// that it is.
pub(super) fn shared_list(
    plan: &Plan,
    scope: &Scope,
    ops: &[Instruction],
    at: usize,
    js: String,
) -> String {
    if js.len() < SHARED_LIST_BYTES || !shares(scope) {
        return js;
    }
    // Readers of the same table can disagree on whether to check its items.
    // On a page without turns, every reader prints the literal.
    let checks =
        scope.turns || scope.inherits_steps || plan.facts.transactional.get() != Some(&false);
    let place = constant_list(plan, ops, at, checks)
        .and_then(|list| shared_lists(plan).iter().position(|known| *known == list));
    let Some(place) = place else {
        return js;
    };
    let name = format!("$list{place}");
    let mut printed = plan.facts.printed_fns.borrow_mut();
    printed.entry(name.clone()).or_insert_with(|| Function {
        definition: format!("const {name}={js};"),
        helpers: Helpers::default(),
        traps: false,
        refuses: false,
    });
    name
}

/// Each `$listN` in `script`.
fn list_names(script: &str) -> impl Iterator<Item = &str> {
    script.match_indices("$list").filter_map(|(at, prefix)| {
        let name = &script[at..];
        let digits = name[prefix.len()..].bytes().take_while(u8::is_ascii_digit);
        let digits = digits.count();
        (digits > 0).then(|| &name[..prefix.len() + digits])
    })
}

/// A shared call is `fN(` or `gN(` with a decimal index. Skip property names
/// and suffixes of longer identifiers.
fn shared_calls(script: &str) -> impl Iterator<Item = &str> {
    script.match_indices('(').filter_map(|(end, _)| {
        let left = &script[..end];
        let head = left.trim_end_matches(|c: char| c.is_ascii_digit());
        let before = head.strip_suffix(['f', 'g'])?;
        let joined =
            before.ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '$' | '.'));
        (!joined && head.len() < end).then_some(&left[before.len()..])
    })
}

/// Visit every non-string, non-comment JS code span `(start, end)` in `script`, skipping
/// single/double-quoted strings, regex literals, line/block comments, and template literal text
/// while descending into `${...}` interpolations with balanced brace tracking.
pub(crate) fn scan_js_code(script: &str, mut on_span: impl FnMut(usize, usize)) {
    let bytes = script.as_bytes();
    let mut i = 0usize;
    let mut span_start = 0usize;
    let mut tmpl_braces: Vec<usize> = Vec::new();
    let flush = |start: usize, end: usize, cb: &mut dyn FnMut(usize, usize)| {
        if end > start {
            cb(start, end);
        }
    };
    let skip_template_text = |i: &mut usize, tmpl_braces: &mut Vec<usize>| {
        while *i < bytes.len() {
            if bytes[*i] == b'\\' {
                *i = (*i + 2).min(bytes.len());
            } else if bytes[*i] == b'`' {
                *i += 1;
                break;
            } else if bytes[*i] == b'$' && *i + 1 < bytes.len() && bytes[*i + 1] == b'{' {
                tmpl_braces.push(0);
                *i += 2;
                break;
            } else {
                *i += 1;
            }
        }
    };
    while i < bytes.len() {
        match bytes[i] {
            b'"' | b'\'' => {
                flush(span_start, i, &mut on_span);
                let quote = bytes[i];
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i = (i + 2).min(bytes.len());
                    } else if bytes[i] == quote {
                        i += 1;
                        break;
                    } else {
                        i += 1;
                    }
                }
                span_start = i;
                continue;
            }
            b'`' => {
                flush(span_start, i, &mut on_span);
                i += 1;
                skip_template_text(&mut i, &mut tmpl_braces);
                span_start = i;
                continue;
            }
            b'{' if !tmpl_braces.is_empty() => {
                *tmpl_braces.last_mut().unwrap() += 1;
                i += 1;
                continue;
            }
            b'}' if !tmpl_braces.is_empty() => {
                let depth = tmpl_braces.last_mut().unwrap();
                if *depth > 0 {
                    *depth -= 1;
                    i += 1;
                    continue;
                }
                flush(span_start, i, &mut on_span);
                tmpl_braces.pop();
                i += 1;
                skip_template_text(&mut i, &mut tmpl_braces);
                span_start = i;
                continue;
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'/' => {
                flush(span_start, i, &mut on_span);
                i += 2;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                span_start = i;
                continue;
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => {
                flush(span_start, i, &mut on_span);
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
                span_start = i;
                continue;
            }
            b'/' => {
                // Skip JS regex literals (e.g. `/[!'()*]/g`) so quotes inside regex classes
                // never desync string-literal scanning across the rest of the script.
                let mut p = i;
                while p > 0 && bytes[p - 1].is_ascii_whitespace() {
                    p -= 1;
                }
                let regex_prev = p == 0 || {
                    let prev = bytes[p - 1];
                    if matches!(
                        prev,
                        b'(' | b','
                            | b'='
                            | b':'
                            | b'['
                            | b'!'
                            | b'&'
                            | b'|'
                            | b'?'
                            | b'{'
                            | b'}'
                            | b';'
                            | b'~'
                            | b'^'
                            | b'+'
                            | b'-'
                            | b'*'
                            | b'%'
                            | b'<'
                            | b'>'
                    ) {
                        true
                    } else if prev.is_ascii_alphabetic() {
                        let mut w = p;
                        while w > 0
                            && (bytes[w - 1].is_ascii_alphanumeric()
                                || matches!(bytes[w - 1], b'_' | b'$'))
                        {
                            w -= 1;
                        }
                        matches!(
                            &script[w..p],
                            "return"
                                | "case"
                                | "throw"
                                | "in"
                                | "of"
                                | "typeof"
                                | "void"
                                | "delete"
                                | "new"
                                | "else"
                                | "do"
                        )
                    } else {
                        false
                    }
                };
                if regex_prev {
                    let mut j = i + 1;
                    let mut in_class = false;
                    let mut closed = false;
                    while j < bytes.len() && bytes[j] != b'\n' {
                        match bytes[j] {
                            b'\\' => j = (j + 2).min(bytes.len()),
                            b'[' => {
                                in_class = true;
                                j += 1;
                            }
                            b']' => {
                                in_class = false;
                                j += 1;
                            }
                            b'/' if !in_class => {
                                j += 1;
                                closed = true;
                                break;
                            }
                            _ => j += 1,
                        }
                    }
                    if closed {
                        flush(span_start, i, &mut on_span);
                        while j < bytes.len() && bytes[j].is_ascii_alphabetic() {
                            j += 1;
                        }
                        i = j;
                        span_start = i;
                        continue;
                    }
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    flush(span_start, bytes.len(), &mut on_span);
}

/// The functions that `scripts` call, those that they call in turn, and the lists that these read.
pub(crate) fn definitions(plan: &Plan, scripts: &[&str]) -> String {
    let printed = plan.facts.printed_fns.borrow();
    let mut definitions = BTreeMap::new();
    let mut pending = scripts.to_vec();
    while let Some(script) = pending.pop() {
        if definitions.len() == printed.len() {
            break;
        }
        for name in shared_calls(script).chain(list_names(script)) {
            let Some(function) = printed.get(name) else {
                continue;
            };
            if definitions
                .insert(name, function.definition.as_str())
                .is_none()
            {
                pending.push(&function.definition);
            }
        }
    }
    definitions.into_values().collect()
}

#[test]
fn shared_calls_are_separate_names() {
    let script = "f0(g12(x)) + x.f1(x) + _g2(x) + $f0(x) + λg0(x) + f4g2(x) + g(x) + g3 (x)";
    assert_eq!(shared_calls(script).collect::<Vec<_>>(), ["f0", "g12"]);
}
