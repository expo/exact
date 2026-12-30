//! Proven O(1) scalar-leaf value-binding `kept()` elision.
//!
//! Structural rows rely on `kept()` for `node._row === row` object identity in `patch()`, so
//! structural rows keep exact-equality domination only. Scalar value bindings (text, attribute,
//! and style strings) never carry row identity; eliding `kept()` on proven O(1) scalar leaves
//! eliminates thousands of `bindingCache` / `cacheRefs` / `scopeRetire` entries on dynamic lists
//! while keeping derive calls, resource reads, and non-scalar (recursive list/record) equality
//! cached under `P1`.
use crate::{expr::Scope, plan::Plan};
use exact_plan::{Code, Opcode, Stdlib, TypeKind};
use std::collections::HashMap;

/// Maximum bytecode instruction count for a proven O(1) scalar leaf binding.
const MAX_LEAF_OPS: usize = 32;

pub(crate) enum RowPlan {
    Shared(std::rc::Rc<str>),
    Local(String, Vec<usize>),
}

/// True when a dynamic scalar value binding in `bindings::wrap` should omit `kept()` wrapping.
pub(crate) fn elide_value_binding(
    plan: &Plan,
    code: Code,
    scope: &Scope,
    development: bool,
) -> Result<bool, String> {
    if development {
        return Ok(false);
    }
    if let Some(enclosing) = scope.enclosing_kept.as_deref() {
        // A row can compare the entire viewport while this binding reads only its width.
        let norm = if crate::resource::sources::platforms(plan) {
            crate::derive::inputs(plan, code, scope)?
        } else {
            crate::bindings::inputs(plan, vec![code], scope)?
        };
        let key = crate::shapes::inputs(plan, scope, norm);
        if key == enclosing {
            return Ok(true);
        }
    }
    let cached =
        scope.flat && plan.facts.derive_cache.get() && !scope.alternatives && scope.visit.is_none();
    Ok(scalar_leaf(plan, code, cached).is_some())
}

/// Statically prove that `code` executes in bounded O(1) time with zero derive/resource calls
/// and zero recursive composite equality (`equal(listA, listB)`).
pub(crate) fn is_proven_o1_scalar_leaf(plan: &Plan, code: Code) -> bool {
    scalar_leaf(plan, code, false).is_some()
}

fn scalar_leaf(plan: &Plan, code: Code, cached_condition: bool) -> Option<()> {
    let ops = crate::plan::decode(plan, code).ok()?;
    (1..=MAX_LEAF_OPS).contains(&ops.len()).then_some(())?;
    // A flat row already reads the cached condition. Neither literal adds
    // another input, so the choice needs no cache entry of its own.
    if cached_condition && ops[0].op == Opcode::LoadDerive {
        use Opcode as Op;
        let literal = |op| matches!(op, Op::Bool | Op::Number | Op::Str | Op::None);
        let (end, body) = ops[1..].split_last()?;
        let choice = match body {
            // An inlined function can bind its argument to a local.
            [bind, read, inner @ .., drop]
                if bind.op == Op::BindLocal
                    && read.op == Op::LoadLocal
                    && read.args[0] == 0
                    && drop.op == Op::DropLocal =>
            {
                inner
            }
            _ => body,
        };
        if matches!(choice, [branch, yes, jump, no]
            if branch.op == Op::JumpIfFalse && jump.op == Op::Jump && end.op == Op::Return
                && literal(yes.op) && literal(no.op))
        {
            return Some(());
        }
    }
    let mut remaining = MAX_LEAF_OPS - ops.len();

    // Abstract stack tracks whether each value is statically proven to be a primitive scalar
    // (number, bool, string, none, unit). `Eq`/`Ne` require at least one proven scalar operand
    // so composite list/record equality (which lowers to recursive `equal()`) stays cached.
    let mut stack: Vec<bool> = Vec::with_capacity(8);
    let mut locals: Vec<bool> = Vec::new();
    // Pending conditional branches: (saved_locals, saved_stack) for matching `Jump` / join.
    let mut branches: Vec<(Vec<bool>, Vec<bool>)> = Vec::new();
    // A join combines the result of the first branch with the top of the second.
    let mut joins: Vec<(usize, bool)> = Vec::new();

    for ins in &ops {
        while joins.last().is_some_and(|&(end, _)| end <= ins.pc) {
            let (_, yes) = joins.pop()?;
            let no = stack.last_mut()?;
            *no &= yes;
        }
        let id = ins.args[0] as usize;
        match ins.op {
            Opcode::Number
            | Opcode::Bool
            | Opcode::Str
            | Opcode::None
            | Opcode::Unit
            | Opcode::LoadIndex => stack.push(true),
            Opcode::LoadSlot => {
                let slot = plan.slots.get(id)?;
                stack.push(matches!(
                    plan.type_(slot.ty).kind,
                    TypeKind::Number | TypeKind::Bool | TypeKind::String
                ));
            }
            Opcode::LoadItem | Opcode::LoadParam | Opcode::LoadBound => stack.push(false),
            // A record field or an optional payload can be composite.
            Opcode::Field | Opcode::Some | Opcode::Unwrap => *stack.last_mut()? = false,
            Opcode::JumpIfFalse | Opcode::JumpIfNone => {
                (id > ins.pc).then_some(())?;
                if ins.op == Opcode::JumpIfFalse {
                    stack.pop()?;
                } else {
                    stack.last()?;
                }
                branches.push((locals.clone(), stack.clone()));
            }
            Opcode::Jump => {
                let (saved_locals, saved_stack) = branches.pop()?;
                let yes = stack.pop()?;
                (id > ins.pc && stack.len() == saved_stack.len()).then_some(())?;
                locals = saved_locals;
                stack = saved_stack;
                joins.push((id, yes));
            }
            Opcode::Pop => {
                stack.pop()?;
            }
            Opcode::BindLocal => locals.push(stack.pop()?),
            Opcode::LoadLocal => stack.push(*locals.get(id)?),
            Opcode::DropLocal => {
                locals.pop()?;
            }
            Opcode::Return if branches.is_empty() && joins.is_empty() => {}
            op => {
                let arity = if op == Opcode::Call {
                    let function = Stdlib::from_wire(id as u8)?;
                    match function {
                        f if crate::expr::scalar_math(f) => f.arity(),
                        Stdlib::ToString
                        | Stdlib::Length
                        | Stdlib::IsEmpty
                        | Stdlib::ToFixed
                        | Stdlib::FormatDecimal => function.arity(),
                        _ => return None,
                    }
                } else if op == Opcode::CallFn {
                    // Validation restricts the body to numeric operations on arguments.
                    // Count its work at every call, even when several calls share it.
                    let row = plan.functions.get(id)?;
                    for step in exact_plan::bytecode::instructions_of(plan.code_at(row.body)) {
                        step.ok()?;
                        remaining = remaining.checked_sub(1)?;
                    }
                    usize::from(row.arity)
                } else {
                    crate::expr::primitive_arity(op)?
                };
                let base = stack.len().checked_sub(arity)?;
                if matches!(op, Opcode::Eq | Opcode::Ne) && !stack[base..].contains(&true) {
                    return None;
                }
                stack.truncate(base);
                stack.push(true);
            }
        }
    }
    (branches.is_empty() && joins.is_empty()).then_some(())
}

/// A list of scalar text has no per-item state to retire. The containing
/// row owns its one cached expansion. Platform observations also need to
/// skip unchanged subtrees outside the list.
pub(crate) fn passive_lists(plan: &Plan) -> bool {
    use exact_core_regions::template::delivered;
    use exact_kernel_style::NodeType;
    use exact_plan::RegionKind;
    if !plan.facts.release_single_session
        || plan.facts.derive_cache.get()
        || plan.mutations.is_empty()
        || plan.router.is_some()
    {
        return false;
    }
    *plan.facts.passive_lists.get_or_init(|| {
        if !plan.component_uses.is_empty()
            || !plan.resource_pages.is_empty()
            || crate::resource::sources::platforms(plan)
            || crate::bindings::row_controls_or_local_state(plan)
            || crate::mode::retained(plan)
        {
            return false;
        }
        let mut lists = plan
            .regions
            .iter()
            .filter(|r| r.kind == RegionKind::Each)
            .peekable();
        lists.peek().is_some()
            && lists.all(|r| {
                let Some(id) = r.parent else { return false };
                let container = plan.node(id);
                if r.arm.is_some()
                    || container.arm.is_some()
                    || container.node_type != NodeType::View as u8
                    || plan.nodes_at(Some(id), None).next().is_some()
                    || plan.regions_at(Some(id), None).count() != 1
                    || delivered::resource(plan.code(r.subject)).is_none()
                    || !delivered::own(plan.code(r.key))
                {
                    return false;
                }
                scalar_text_arm(plan, r.arms.iter().next())
            })
    })
}

fn scalar_text_arm(plan: &Plan, arm: Option<exact_plan::ArmsId>) -> bool {
    use exact_core_regions::template::delivered;
    let ([index], []) = plan.children(None, arm) else {
        return false;
    };
    let child = exact_plan::NodesId(*index as u32);
    let row = plan.node(child);
    row.node_type == exact_kernel_style::NodeType::Text as u8
        && row.handlers.len == 0
        && matches!(plan.children(Some(child), arm), ([], []))
        && row.bindings.iter().all(|b| {
            let code = plan.binding(b).expr;
            delivered::own(plan.code(code)) && is_proven_o1_scalar_leaf(plan, code)
        })
}

// The outer item already owns the entire expansion. Keep the qualified DOM
// key on every child, but no separate cache for text computed from that child.
fn nested_text(plan: &Plan, site: exact_plan::NodesId) -> bool {
    use exact_core_regions::template::delivered;
    use exact_plan::RegionKind;
    let row = plan.node(site);
    let Some(arm) = row.arm else { return false };
    let list = plan.region(plan.arm(arm).region);
    let (Some(outer), Some(parent)) = (list.arm, list.parent) else {
        return false;
    };
    list.kind == RegionKind::Each
        && plan.region(plan.arm(outer).region).kind == RegionKind::Each
        && row.parent.is_none()
        && plan.node(parent).arm == Some(outer)
        && plan.node(parent).node_type == exact_kernel_style::NodeType::View as u8
        && matches!(plan.children(Some(parent), Some(outer)), ([], [_]))
        && !plan.facts.tx_split
        && plan.component_uses.is_empty()
        && plan.slots.iter().all(|s| s.owner.is_none())
        && plan.derives.iter().all(|d| d.owner.is_none())
        && !crate::mode::retained(plan)
        && !crate::list_window::enabled(plan)
        && delivered::own(plan.code(list.subject))
        && delivered::own(plan.code(list.key))
        && scalar_text_arm(plan, Some(arm))
}

pub(crate) fn enter_row(
    plan: &Plan,
    id: usize,
    shaped: bool,
    scope: &Scope,
    development: bool,
) -> Result<(Option<RowPlan>, Option<Scope>), String> {
    if shaped
        || scope.direct_rows
        || !plan.facts.binding_graph.get()
        || (passive_lists(plan)
            && !plan
                .regions_at(Some(exact_plan::NodesId(id as u32)), None)
                .any(|(_, r)| r.kind == exact_plan::RegionKind::Each))
    {
        return Ok((None, None));
    }
    if !development && nested_text(plan, exact_plan::NodesId(id as u32)) {
        let mut inner = scope.clone();
        inner.direct_rows = true;
        return Ok((None, Some(inner)));
    }
    let crate::bindings::RowInputs { deps, fast } = crate::bindings::row_plan(plan, id, scope)?;
    let keyed = (plan.facts.tx_split || plan.facts.release_single_session)
        && !development
        && fast.is_empty();
    let constant = deps.is_empty() && fast.is_empty();
    // The same script compares a child with its parent and guards the row at runtime.
    let inputs = crate::shapes::inputs(plan, scope, deps);
    if keyed {
        if scope.enclosing_kept.as_deref() == Some(&inputs) {
            return Ok((None, None));
        }
        let inputs: std::rc::Rc<str> = inputs.into();
        let mut inner = scope.clone();
        inner.enclosing_kept = Some(inputs.clone());
        return Ok((Some(RowPlan::Shared(inputs)), Some(inner)));
    }
    let rp = RowPlan::Local(inputs, fast);
    // Without a key, a button with no changing inputs can still own its literal caption.
    if !development && constant {
        let site = exact_plan::NodesId(id as u32);
        let node = plan.node(site);
        if node.node_type == exact_kernel_style::NodeType::Control as u8
            && crate::resource::range_rows::sole_text(plan, site, &node)
                .and_then(|text| crate::plan::literal_string(plan, plan.binding(text).expr))
                .is_some()
        {
            let mut inner = scope.clone();
            inner.direct_rows = true;
            return Ok((Some(rp), Some(inner)));
        }
    }
    Ok((Some(rp), None))
}

pub(crate) fn row_with(
    plan: &Plan,
    id: usize,
    scope: &Scope,
    rp: RowPlan,
    row: String,
    site_key: bool,
    census: &mut crate::census::Census,
) -> Result<String, String> {
    let (inputs, fast): (&str, &[usize]) = match &rp {
        RowPlan::Shared(inputs) => (inputs, &[]),
        RowPlan::Local(inputs, fast) => (inputs, fast),
    };
    let node_key = format!("'n{id}'");
    if fast.is_empty() {
        let body = if scope.flat { row } else { format!("({row})") };
        if scope.flat
            && census.development
            && plan.node(exact_plan::NodesId(id as u32)).handlers.len == 0
        {
            let derive_fns = plan.facts.derive_functions.borrow();
            let parameterized = parameterize_vnode_row_holes(
                id,
                &body,
                site_key,
                census.view_functions.prefix(),
                |did| derive_fns.contains_key(&did),
            );
            drop(derive_fns);
            if let Some((templated, holes)) = parameterized {
                let site_ref = census.view_functions.static_descriptor_holes(holes);
                return Ok(crate::bindings::keep_with_inputs_site(
                    plan,
                    scope,
                    &node_key,
                    inputs,
                    &templated,
                    Some(&site_ref),
                    census,
                ));
            }
        }
        if site_key {
            return Ok(crate::bindings::keep_with_inputs_site(
                plan,
                scope,
                &node_key,
                inputs,
                &body,
                Some(&node_key),
                census,
            ));
        }
        return Ok(crate::bindings::keep_with_inputs(
            plan, scope, &node_key, inputs, &body, census,
        ));
    }
    let id = node_key;
    let slots = crate::resource::comma(fast.iter());
    Ok(if scope.flat {
        let version = census.view_functions.read(plan, scope, inputs);
        let compute = census
            .view_functions
            .callback(plan, scope, &census.css_sheet, &row);
        let env = crate::shapes::capture(plan, scope);
        format!("leaf({id},k,{version},{compute},[{slots}]{env})")
    } else {
        format!("leaf({id},k,()=>{inputs},()=>({row}),[{slots}])")
    })
}

/// B2 handler-free vnode structural parameterization for containers (`key:'n<id>'+k`) and
/// leaf keyed rows (`site_key == true`, `key:s+k`). Handles compact base-62 binding keys
/// (`"binding:<b62>[:<b62>]"`), short worker prefixes (`j_<b62>_<b62>`, `jd<b62>_<b62>`),
/// descriptor refs (`_v<prefix>(<idx>)`), repeated child node keys `'n<digits>'` (deduplicated
/// per descriptor), compiler-known bare derive site refs (`,d<id>)`), and dev `'data-site':<digits>`.
pub(crate) fn parameterize_vnode_row_holes(
    node_id: usize,
    body: &str,
    site_key: bool,
    self_prefix: &str,
    is_emitted_derive: impl Fn(u32) -> bool,
) -> Option<(String, Vec<crate::shapes::DescriptorHole>)> {
    parameterize_row(node_id, body, site_key, true, Some(self_prefix), &is_emitted_derive)
}

fn parameterize_row(
    node_id: usize,
    body: &str,
    site_key: bool,
    child_keys: bool,
    self_prefix: Option<&str>,
    is_emitted_derive: &dyn Fn(u32) -> bool,
) -> Option<(String, Vec<crate::shapes::DescriptorHole>)> {
    let self_key = if site_key {
        "key:s+k".to_owned()
    } else {
        format!("key:'n{node_id}'+k")
    };
    if !body.contains(&self_key) {
        return None;
    }
    let bytes = body.as_bytes();
    let is_id = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'$';
    let mut holes: Vec<crate::shapes::DescriptorHole> = Vec::new();
    let mut hole_idx: HashMap<String, usize> = HashMap::new();
    let push_expr = |holes: &mut Vec<crate::shapes::DescriptorHole>,
                     hole_idx: &mut HashMap<String, usize>,
                     val: String|
     -> usize {
        if let Some(&idx) = hole_idx.get(&val) {
            return idx;
        }
        let idx = holes.len();
        hole_idx.insert(val.clone(), idx);
        holes.push(crate::shapes::DescriptorHole::Expr(val));
        idx
    };
    let push_self = |holes: &mut Vec<crate::shapes::DescriptorHole>,
                     hole_idx: &mut HashMap<String, usize>,
                     key: String,
                     self_idx: usize|
     -> usize {
        if let Some(&idx) = hole_idx.get(&key) {
            return idx;
        }
        let idx = holes.len();
        hole_idx.insert(key, idx);
        holes.push(crate::shapes::DescriptorHole::SelfIndex(self_idx));
        idx
    };
    let mut out = String::with_capacity(body.len());
    let mut i = 0usize;
    let mut prev_sig = 0u8;
    let mut replaced_self = false;
    while i < bytes.len() {
        if !replaced_self
            && body[i..].starts_with(&self_key)
            && (i == 0 || !is_id(bytes[i - 1]))
        {
            let idx = push_expr(&mut holes, &mut hole_idx, format!("'n{node_id}'"));
            out.push_str(&format!("key:s[{idx}]+k"));
            replaced_self = true;
            i += self_key.len();
            prev_sig = b'k';
            continue;
        }
        if child_keys && body[i..].starts_with("'data-site':") {
            let d_start = i + "'data-site':".len();
            let mut d_end = d_start;
            while d_end < bytes.len() && bytes[d_end].is_ascii_digit() {
                d_end += 1;
            }
            if d_end > d_start {
                let idx = push_expr(&mut holes, &mut hole_idx, body[d_start..d_end].to_owned());
                out.push_str(&format!("'data-site':s[{idx}]"));
                i = d_end;
                prev_sig = b']';
                continue;
            }
        }
        let b = bytes[i];
        if b == b'\'' || b == b'"' || b == b'`' {
            let start = i;
            let q = b;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                    continue;
                }
                if q == b'`' && bytes[i] == b'$' && bytes.get(i + 1) == Some(&b'{') {
                    return None;
                }
                if bytes[i] == q {
                    i += 1;
                    break;
                }
                i += 1;
            }
            let lit = &body[start..i];
            if child_keys && q == b'\'' {
                if let Some(digits) = lit
                    .strip_prefix("'n")
                    .and_then(|rest| rest.strip_suffix('\''))
                {
                    if !digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit()) {
                        let idx = push_expr(&mut holes, &mut hole_idx, lit.to_owned());
                        out.push_str(&format!("s[{idx}]"));
                        prev_sig = b']';
                        continue;
                    }
                }
            }
            if q == b'"' {
                if let Some(rest) = lit
                    .strip_prefix("\"binding:")
                    .and_then(|rest| rest.strip_suffix('"'))
                {
                    let valid = !rest.is_empty()
                        && rest
                            .split(':')
                            .all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_alphanumeric()));
                    if valid {
                        let idx = push_expr(&mut holes, &mut hole_idx, format!("'binding:{rest}'"));
                        out.push_str(&format!("s[{idx}]"));
                        prev_sig = b']';
                        continue;
                    }
                }
            }
            out.push_str(lit);
            prev_sig = q;
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' || b == b'$' {
            let start = i;
            i += 1;
            while i < bytes.len() && is_id(bytes[i]) {
                i += 1;
            }
            let ident = &body[start..i];
            let is_prop = prev_sig == b'.'
                || (matches!(prev_sig, b'{' | b',') && bytes.get(i) == Some(&b':'));
            if !is_prop {
                if ident == "s" {
                    return None;
                }
                if ident == "$bv" && bytes.get(i) == Some(&b'[') {
                    let d_start = i + 1;
                    let mut d_end = d_start;
                    while d_end < bytes.len() && bytes[d_end].is_ascii_digit() {
                        d_end += 1;
                    }
                    if d_end > d_start && bytes.get(d_end) == Some(&b']') {
                        let idx = push_expr(&mut holes, &mut hole_idx, body[d_start..d_end].to_owned());
                        out.push_str(&format!("{ident}[s[{idx}]]"));
                        i = d_end + 1;
                        prev_sig = b']';
                        continue;
                    }
                }
                if child_keys && is_descriptor_call_ident(ident) && bytes.get(i) == Some(&b'(') {
                    let d_start = i + 1;
                    let mut d_end = d_start;
                    while d_end < bytes.len() && bytes[d_end].is_ascii_digit() {
                        d_end += 1;
                    }
                    if d_end > d_start && bytes.get(d_end) == Some(&b')') {
                        let call = &body[start..=d_end];
                        let idx = if let (Some(prefix), Ok(target_idx)) =
                            (self_prefix, body[d_start..d_end].parse::<usize>())
                        {
                            if ident.strip_prefix("_v") == Some(prefix) {
                                push_self(&mut holes, &mut hole_idx, call.to_owned(), target_idx)
                            } else {
                                push_expr(&mut holes, &mut hole_idx, call.to_owned())
                            }
                        } else {
                            push_expr(&mut holes, &mut hole_idx, call.to_owned())
                        };
                        out.push_str(&format!("s[{idx}]"));
                        i = d_end + 1;
                        prev_sig = b']';
                        continue;
                    }
                }
                let is_derive = ident.len() >= 2
                    && ident.as_bytes()[0] == b'd'
                    && ident.as_bytes()[1..].iter().all(u8::is_ascii_digit)
                    && (bytes.get(i) == Some(&b'(')
                        || (bytes.get(i) == Some(&b',') && body[..start].ends_with("$fc("))
                        || (prev_sig == b','
                            && bytes.get(i) == Some(&b')')
                            && ident[1..].parse::<u32>().is_ok_and(is_emitted_derive)));
                if is_derive || is_view_fn_ident(ident) {
                    let idx = push_expr(&mut holes, &mut hole_idx, ident.to_owned());
                    out.push_str(&format!("s[{idx}]"));
                    prev_sig = b']';
                    continue;
                }
            }
            out.push_str(ident);
            prev_sig = b'a';
            continue;
        }
        out.push(b as char);
        if !b.is_ascii_whitespace() {
            prev_sig = b;
        }
        i += 1;
    }
    if !replaced_self || holes.len() < 2 {
        return None;
    }
    Some((out, holes))
}

fn is_view_fn_ident(ident: &str) -> bool {
    let Some(rest) = ident.strip_prefix('j') else {
        return false;
    };
    if !rest.is_empty() && rest.bytes().all(|c| c.is_ascii_digit()) {
        return true;
    }
    if let Some(arm_rest) = rest.strip_prefix("ca").or_else(|| rest.strip_prefix("cd")) {
        if let Some((a, b)) = arm_rest.split_once('_') {
            return !a.is_empty()
                && !b.is_empty()
                && a.bytes().all(|c| c.is_ascii_digit())
                && b.bytes().all(|c| c.is_ascii_alphanumeric());
        }
    }
    if let Some(b62_rest) = rest.strip_prefix('_').or_else(|| rest.strip_prefix('d')) {
        if let Some((a, b)) = b62_rest.split_once('_') {
            return !a.is_empty()
                && !b.is_empty()
                && a.bytes().all(|c| c.is_ascii_alphanumeric())
                && b.bytes().all(|c| c.is_ascii_alphanumeric());
        }
    }
    false
}

fn is_descriptor_call_ident(ident: &str) -> bool {
    let Some(rest) = ident.strip_prefix("_v") else {
        return false;
    };
    rest.bytes()
        .all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

#[cfg(test)]
#[path = "binding_elide_tests.rs"]
mod tests;
