//! Unified in-place span sharing for conditional arms and pure action-RHS subexpressions.
//!
//! Replaces repeated closed single-entry/single-exit spans IN PLACE with `<arg loads> CallFn(id)`
//! without moving any lazy read, side effect, write, command, event read, or trap across a
//! branch or statement boundary.

use crate::bytecode::{self, Instruction};
use crate::bytes::Writer;
use crate::code_share::{
    emit_instruction, insn_len, is_env_load_op, is_jump_or_cb, is_param_load_op,
    is_pure_function_op, is_pure_stdlib, is_safe_hoist_load,
};
use crate::{Code, FunctionsId, Opcode, Plan, Stdlib};
use std::collections::{BTreeMap, HashMap};

const MAX_SPAN_ARITY: usize = 16;
const MIN_SPAN_BYTES: usize = 48;
const MIN_SPAN_SAVINGS: usize = 42;

struct SpanOcc {
    body_code: Code,
    start_idx: usize,
    end_idx: usize,
    span_bytes: usize,
    insns: Vec<Instruction>,
    outer_locals: u16,
}

fn is_effect_boundary(op: Opcode) -> bool {
    matches!(
        op,
        Opcode::StoreSlot
            | Opcode::Command
            | Opcode::Send
            | Opcode::SendKey
            | Opcode::Refresh
            | Opcode::CallActionProp
            | Opcode::MoreResource
            | Opcode::RetryResource
    )
}

fn is_stmt_boundary(op: Opcode) -> bool {
    is_effect_boundary(op) || matches!(op, Opcode::BindLocal | Opcode::DropLocal)
}

/// Compute exact CFG `(local_depth, stack_height)` for a closed pure expression span.
/// Returns `Some(true)` iff every reachable path stays at `local_depth >= outer_locals` and
/// `stack_height >= 0`, joins with matching `(local_depth, stack_height)`, never leaves an
/// unclosed callback, and exits at `(outer_locals, 1)`.
fn verify_closed_pure_span(plan: &Plan, span: &[Instruction], outer_locals: u16) -> bool {
    let n = span.len();
    let mut pc_to_idx: HashMap<usize, usize> = HashMap::with_capacity(n + 1);
    let mut end_pc = 0usize;
    for (i, ins) in span.iter().enumerate() {
        pc_to_idx.insert(ins.pc, i);
        end_pc = ins.pc + insn_len(ins.op);
    }
    pc_to_idx.insert(end_pc, n);
    let mut states: Vec<Option<(u16, usize)>> = vec![None; n + 1];
    states[0] = Some((outer_locals, 0));
    let mut callbacks: Vec<(usize, u16, usize)> = Vec::new();
    let reach = |states: &mut [Option<(u16, usize)>], idx: usize, d: u16, s: usize| -> Option<()> {
        if d < outer_locals {
            return None;
        }
        match states[idx] {
            None => {
                states[idx] = Some((d, s));
                Some(())
            }
            Some(prev) if prev == (d, s) => Some(()),
            Some(_) => None,
        }
    };
    for (i, ins) in span.iter().enumerate() {
        while callbacks.last().is_some_and(|&(end, _, _)| end == i) {
            let (_, after_d, after_s) = callbacks.pop().unwrap();
            // Callback body must exit with +1 value on the stack and matching cb local depth.
            if let Some((cur_d, cur_s)) = states[i] {
                if cur_d != after_d + 2 || cur_s != after_s {
                    return false;
                }
                // Replace callback-end state with post-callback state `(after_d, after_s)`.
                states[i] = Some((after_d, after_s));
            } else if reach(&mut states, i, after_d, after_s).is_none() {
                return false;
            }
        }
        let Some((d, s)) = states[i] else {
            continue;
        };
        match ins.op {
            Opcode::BindLocal => {
                let Some(ns) = s.checked_sub(1) else { return false; };
                let Some(nd) = d.checked_add(1) else { return false; };
                if reach(&mut states, i + 1, nd, ns).is_none() { return false; }
            }
            Opcode::DropLocal => {
                let Some(nd) = d.checked_sub(1) else { return false; };
                if reach(&mut states, i + 1, nd, s).is_none() { return false; }
            }
            Opcode::Jump => {
                let Some(&tgt) = pc_to_idx.get(&(ins.args[0] as usize)) else { return false; };
                if tgt <= i || reach(&mut states, tgt, d, s).is_none() { return false; }
            }
            Opcode::JumpIfFalse => {
                let Some(ns) = s.checked_sub(1) else { return false; };
                let Some(&tgt) = pc_to_idx.get(&(ins.args[0] as usize)) else { return false; };
                if tgt <= i
                    || reach(&mut states, tgt, d, ns).is_none()
                    || reach(&mut states, i + 1, d, ns).is_none()
                {
                    return false;
                }
            }
            Opcode::JumpIfNone => {
                // JumpIfNone peeks top of stack (does not pop; Unwrap/Pop consume it in each arm).
                if s < 1 { return false; }
                let Some(&tgt) = pc_to_idx.get(&(ins.args[0] as usize)) else { return false; };
                if tgt <= i
                    || reach(&mut states, tgt, d, s).is_none()
                    || reach(&mut states, i + 1, d, s).is_none()
                {
                    return false;
                }
            }
            Opcode::Map | Opcode::Filter => {
                // Consumes 1 list, runs callback body `(d+2, s-1 -> d+2, s)`, leaves 1 result list `(d, s)`.
                let Some(base_s) = s.checked_sub(1) else { return false; };
                let Some(&end) = pc_to_idx.get(&(ins.args[0] as usize)) else { return false; };
                let Some(cb_d) = d.checked_add(2) else { return false; };
                if end <= i { return false; }
                callbacks.push((end, d, base_s + 1));
                if reach(&mut states, i + 1, cb_d, base_s).is_none() { return false; }
            }
            _ => {
                let (pops, pushes) = match ins.op {
                    Opcode::Number
                    | Opcode::Bool
                    | Opcode::Str
                    | Opcode::None
                    | Opcode::Unit
                    | Opcode::LoadLocal
                    | Opcode::LoadDerive
                    | Opcode::LoadSlot
                    | Opcode::LoadResource
                    | Opcode::LoadParam
                    | Opcode::LoadItem
                    | Opcode::LoadBound => (0, 1),
                    Opcode::Pop => (1, 0),
                    Opcode::Some
                    | Opcode::Neg
                    | Opcode::Not
                    | Opcode::Field
                    | Opcode::Unwrap
                    | Opcode::CountScalars => (1, 1),
                    Opcode::Add
                    | Opcode::Sub
                    | Opcode::Mul
                    | Opcode::Div
                    | Opcode::Rem
                    | Opcode::Eq
                    | Opcode::Ne
                    | Opcode::Lt
                    | Opcode::Le
                    | Opcode::Gt
                    | Opcode::Ge
                    | Opcode::Concat => (2, 1),
                    Opcode::List => (ins.args[0] as usize, 1),
                    Opcode::Record => {
                        let Some(ty) = plan.types.get(ins.args[0] as usize) else { return false; };
                        (ty.fields.len as usize, 1)
                    }
                    Opcode::Call => {
                        let Some(f) = Stdlib::from_wire(ins.args[0] as u8) else { return false; };
                        (f.arity(), 1)
                    }
                    _ => return false,
                };
                let Some(ns) = s.checked_sub(pops) else { return false; };
                if reach(&mut states, i + 1, d, ns + pushes).is_none() { return false; }
            }
        }
    }
    while callbacks.last().is_some_and(|&(end, _, _)| end == n) {
        let (_, after_d, after_s) = callbacks.pop().unwrap();
        if let Some((cur_d, cur_s)) = states[n] {
            if cur_d != after_d + 2 || cur_s != after_s {
                return false;
            }
            states[n] = Some((after_d, after_s));
        } else if reach(&mut states, n, after_d, after_s).is_none() {
            return false;
        }
    }
    callbacks.is_empty() && states[n] == Some((outer_locals, 1))
}

fn cfg_local_depths(
    slice: &[Instruction],
    start_depth: u16,
    floor: u16,
    allow_cb: bool,
) -> Option<Vec<Option<u16>>> {
    let n = slice.len();
    let mut pc_to_idx: HashMap<usize, usize> = HashMap::with_capacity(n + 1);
    let mut end_pc = 0usize;
    for (i, ins) in slice.iter().enumerate() {
        pc_to_idx.insert(ins.pc, i);
        end_pc = ins.pc + insn_len(ins.op);
    }
    pc_to_idx.insert(end_pc, n);
    let mut depths: Vec<Option<u16>> = vec![None; n + 1];
    depths[0] = Some(start_depth);
    let mut callbacks: Vec<(usize, u16)> = Vec::new();
    let reach = |depths: &mut [Option<u16>], idx: usize, d: u16| -> Option<()> {
        if d < floor {
            return None;
        }
        match depths[idx] {
            None => {
                depths[idx] = Some(d);
                Some(())
            }
            Some(prev) if prev == d => Some(()),
            Some(_) => None,
        }
    };
    for (i, ins) in slice.iter().enumerate() {
        while callbacks.last().is_some_and(|&(end, _)| end == i) {
            let (_, after_cb) = callbacks.pop().unwrap();
            if let Some(cur_d) = depths[i] {
                if cur_d != after_cb + 2 {
                    return None;
                }
                depths[i] = Some(after_cb);
            } else {
                reach(&mut depths, i, after_cb)?;
            }
        }
        let Some(mut d) = depths[i] else {
            continue;
        };
        match ins.op {
            Opcode::BindLocal => {
                d = d.checked_add(1)?;
                reach(&mut depths, i + 1, d)?;
            }
            Opcode::DropLocal => {
                d = d.checked_sub(1)?;
                reach(&mut depths, i + 1, d)?;
            }
            Opcode::Jump => {
                let tgt = *pc_to_idx.get(&(ins.args[0] as usize))?;
                if tgt <= i {
                    return None;
                }
                reach(&mut depths, tgt, d)?;
            }
            Opcode::JumpIfFalse | Opcode::JumpIfNone => {
                let tgt = *pc_to_idx.get(&(ins.args[0] as usize))?;
                if tgt <= i {
                    return None;
                }
                reach(&mut depths, tgt, d)?;
                reach(&mut depths, i + 1, d)?;
            }
            Opcode::Map | Opcode::Filter => {
                if !allow_cb {
                    return None;
                }
                let end = *pc_to_idx.get(&(ins.args[0] as usize))?;
                if end <= i {
                    return None;
                }
                callbacks.push((end, d));
                let cb_d = d.checked_add(2)?;
                reach(&mut depths, i + 1, cb_d)?;
            }
            Opcode::Return => {}
            _ => {
                reach(&mut depths, i + 1, d)?;
            }
        }
    }
    while callbacks.last().is_some_and(|&(end, _)| end == n) {
        let (_, after_cb) = callbacks.pop().unwrap();
        if let Some(cur_d) = depths[n] {
            if cur_d != after_cb + 2 {
                return None;
            }
            depths[n] = Some(after_cb);
        } else {
            reach(&mut depths, n, after_cb)?;
        }
    }
    if !callbacks.is_empty() {
        return None;
    }
    Some(depths)
}



fn is_closed_span(
    plan: &Plan,
    insns: &[Instruction],
    a_start: usize,
    a_end: usize,
    outer_locals: u16,
) -> Option<usize> {
    if a_end <= a_start + 3 {
        return None;
    }
    let span = &insns[a_start..a_end];
    if matches!(span[0].op, Opcode::Unwrap | Opcode::DropLocal | Opcode::Pop) {
        return None;
    }
    let lo = span[0].pc;
    let hi = span.last()?.pc + insn_len(span.last()?.op);
    let bytes = hi - lo;
    if bytes < MIN_SPAN_BYTES {
        return None;
    }
    for (idx, ins) in insns.iter().enumerate() {
        if idx >= a_start && idx < a_end {
            continue;
        }
        if is_jump_or_cb(ins.op) {
            let tgt = ins.args[0] as usize;
            if tgt > lo && tgt < hi {
                return None;
            }
        }
    }
    for ins in span {
        if is_jump_or_cb(ins.op) {
            let tgt = ins.args[0] as usize;
            if tgt < lo || tgt > hi {
                return None;
            }
        }
        if ins.op == Opcode::Call
            && !Stdlib::from_wire(ins.args[0] as u8).is_some_and(is_pure_stdlib)
        {
            return None;
        }
        if (!is_pure_function_op(ins.op) && !is_param_load_op(ins.op))
            || matches!(ins.op, Opcode::Return | Opcode::CallFn)
        {
            return None;
        }
    }
    // Verify CFG-exact local depth AND operand stack balance (`0 -> +1`, never underflowing).
    verify_closed_pure_span(plan, span, outer_locals).then_some(bytes)
}

fn find_conditional_arms(plan: &Plan, insns: &[Instruction]) -> Vec<(usize, usize, usize, u16)> {
    let mut out = Vec::new();
    let Some(depths) = cfg_local_depths(insns, 0, 0, false) else {
        return out;
    };
    let mut pc_to_idx: HashMap<usize, usize> = HashMap::with_capacity(insns.len());
    for (i, ins) in insns.iter().enumerate() {
        pc_to_idx.insert(ins.pc, i);
    }
    for (i, ins) in insns.iter().enumerate() {
        if !matches!(ins.op, Opcode::JumpIfFalse | Opcode::JumpIfNone) {
            continue;
        }
        let Some(&else_idx) = pc_to_idx.get(&(ins.args[0] as usize)) else {
            continue;
        };
        if else_idx <= i + 1 {
            continue;
        }
        let jump_idx = else_idx - 1;
        if insns[jump_idx].op != Opcode::Jump {
            continue;
        }
        let Some(&end_idx) = pc_to_idx.get(&(insns[jump_idx].args[0] as usize)) else {
            continue;
        };
        if end_idx <= else_idx {
            continue;
        }
        for (a_start, a_end) in [(i + 1, jump_idx), (else_idx, end_idx)] {
            // Short-circuit `&&` / `||` lowers as `BindLocal; LoadLocal; JumpIfFalse; DropLocal; <rhs>; Jump`.
            // Skip a leading `DropLocal` so the closed `<rhs>` expression is still eligible.
            let start = if a_start < a_end && insns[a_start].op == Opcode::DropLocal {
                a_start + 1
            } else {
                a_start
            };
            if let Some(outer_locals) = depths.get(start).copied().flatten() {
                if let Some(bytes) = is_closed_span(plan, insns, start, a_end, outer_locals) {
                    out.push((start, a_end, bytes, outer_locals));
                }
            }
        }
    }
    out
}

fn find_action_pure_spans(plan: &Plan, insns: &[Instruction]) -> Vec<(usize, usize, usize, u16)> {
    let mut out = Vec::new();
    // Allow Map/Filter inside action bodies so pure RHS spans containing list callbacks are reachable.
    let Some(depths) = cfg_local_depths(insns, 0, 0, true) else {
        return out;
    };
    let mut pc_to_idx: HashMap<usize, usize> = HashMap::with_capacity(insns.len() + 1);
    let mut end_pc = 0usize;
    for (i, ins) in insns.iter().enumerate() {
        pc_to_idx.insert(ins.pc, i);
        end_pc = ins.pc + insn_len(ins.op);
    }
    pc_to_idx.insert(end_pc, insns.len());
    // Mark jump targets so `if cond { ... }` / `else { ... }` arm entries start clean candidates.
    let mut is_jump_target = vec![false; insns.len() + 1];
    for ins in insns {
        if matches!(ins.op, Opcode::Jump | Opcode::JumpIfFalse | Opcode::JumpIfNone) {
            if let Some(&t) = pc_to_idx.get(&(ins.args[0] as usize)) {
                is_jump_target[t] = true;
            }
        }
    }
    // Track callback end indices so we never split inside a Map/Filter callback body.
    let mut cb_depth = 0usize;
    let mut cb_ends: Vec<usize> = Vec::new();
    let mut stmt_start = 0usize;
    let mut block_start = 0usize;
    let try_push = |out: &mut Vec<(usize, usize, usize, u16)>, cand: usize, end: usize| {
        if end > cand + 3 {
            if let Some(outer_locals) = depths.get(cand).copied().flatten() {
                if let Some(bytes) = is_closed_span(plan, insns, cand, end, outer_locals) {
                    if !out.iter().any(|&(s, e, _, _)| s == cand && e == end) {
                        out.push((cand, end, bytes, outer_locals));
                    }
                }
            }
        }
    };
    // Also track jump targets and check backward-balanced single-value expressions ending at
    // `StoreSlot | BindLocal | JumpIfFalse | JumpIfNone | Send | Command`.
    let mut pure_starts: Vec<usize> = vec![0];
    for (i, ins) in insns.iter().enumerate() {
        while cb_ends.last().is_some_and(|&e| e == i) {
            cb_ends.pop();
            cb_depth -= 1;
        }
        let op = ins.op;
        if matches!(op, Opcode::Map | Opcode::Filter) {
            if let Some(&end) = pc_to_idx.get(&(ins.args[0] as usize)) {
                cb_ends.push(end);
                cb_depth += 1;
            }
            continue;
        }
        if cb_depth > 0 {
            continue;
        }
        if matches!(
            op,
            Opcode::StoreSlot | Opcode::BindLocal | Opcode::JumpIfFalse | Opcode::JumpIfNone | Opcode::Send | Opcode::Command
        ) {
            for &cand in &pure_starts {
                try_push(&mut out, cand, i);
            }
            try_push(&mut out, block_start, i);
            try_push(&mut out, stmt_start, i);
            stmt_start = i + 1;
            if matches!(op, Opcode::StoreSlot | Opcode::Send | Opcode::Command) {
                block_start = i + 1;
                pure_starts.clear();
            }
            if !pure_starts.contains(&(i + 1)) {
                pure_starts.push(i + 1);
            }
        } else if is_effect_boundary(op) {
            stmt_start = i + 1;
            block_start = i + 1;
            pure_starts.clear();
            pure_starts.push(i + 1);
        } else if is_stmt_boundary(op) {
            stmt_start = i + 1;
            if !pure_starts.contains(&(i + 1)) {
                pure_starts.push(i + 1);
            }
        } else if is_jump_target[i] && !pure_starts.contains(&i) {
            pure_starts.push(i);
        }
    }
    out
}

fn reencode_span_body(
    span: &[Instruction],
    param_slot: &[Option<u16>],
    arity: u16,
    outer_locals: u16,
) -> Option<Vec<u8>> {
    let mut pc_to_idx: HashMap<usize, usize> = HashMap::with_capacity(span.len() + 1);
    let mut end_pc = 0usize;
    for (i, ins) in span.iter().enumerate() {
        pc_to_idx.insert(ins.pc, i);
        end_pc = ins.pc + insn_len(ins.op);
    }
    pc_to_idx.insert(end_pc, span.len());

    let mut new_pc = Vec::with_capacity(span.len() + 1);
    let mut cur = 0usize;
    for (i, ins) in span.iter().enumerate() {
        new_pc.push(cur);
        let op = if param_slot[i].is_some() { Opcode::LoadLocal } else { ins.op };
        cur += insn_len(op);
    }
    new_pc.push(cur);

    let mut w = Writer::default();
    let mut max_bound_in_span: u16 = 0;
    for (i, ins) in span.iter().enumerate() {
        if let Some(slot) = param_slot[i] {
            emit_instruction(&mut w, Opcode::LoadLocal, [u64::from(slot), 0, 0], 0.0);
            continue;
        }
        if ins.op == Opcode::BindLocal {
            max_bound_in_span = max_bound_in_span.checked_add(1)?;
        } else if matches!(ins.op, Opcode::Map | Opcode::Filter) {
            max_bound_in_span = max_bound_in_span.checked_add(2)?;
        }
        if ins.op == Opcode::LoadLocal {
            let old = u16::try_from(ins.args[0]).ok()?;
            let rel = old.checked_sub(outer_locals)?;
            if rel >= max_bound_in_span {
                return None;
            }
            let shifted = rel.checked_add(arity)?;
            emit_instruction(&mut w, Opcode::LoadLocal, [u64::from(shifted), 0, 0], 0.0);
            continue;
        }
        if is_jump_or_cb(ins.op) {
            let target_idx = *pc_to_idx.get(&(ins.args[0] as usize))?;
            let relocated = u32::try_from(new_pc[target_idx]).ok()?;
            let mut args = ins.args;
            args[0] = u64::from(relocated);
            emit_instruction(&mut w, ins.op, args, ins.number);
            continue;
        }
        emit_instruction(&mut w, ins.op, ins.args, ins.number);
    }
    w.u8(Opcode::Return as u8);
    Some(w.into_vec())
}

fn is_straight_line_stack_valid(plan: &Plan, shared_body: &[u8], arity: u16) -> bool {
    let mut has_ctrl = false;
    let mut insns = Vec::new();
    for step in bytecode::instructions(shared_body) {
        let Ok(step) = step else { return false; };
        if is_jump_or_cb(step.op) {
            has_ctrl = true;
        }
        insns.push(step);
    }
    if has_ctrl {
        return true;
    }
    let mut depth = 0usize;
    let mut locs = u64::from(arity);
    for op in &insns {
        let pair = match op.op {
            Opcode::Number | Opcode::Bool | Opcode::Str | Opcode::None | Opcode::Unit => Some((0, 1)),
            Opcode::LoadLocal if op.args[0] < locs => Some((0, 1)),
            Opcode::BindLocal => { locs += 1; Some((1, 0)) }
            Opcode::DropLocal if locs > u64::from(arity) => { locs -= 1; Some((0, 0)) }
            Opcode::Pop => Some((1, 0)),
            Opcode::Some | Opcode::Neg | Opcode::Not | Opcode::Field | Opcode::Unwrap | Opcode::CountScalars => Some((1, 1)),
            Opcode::Add | Opcode::Sub | Opcode::Mul | Opcode::Div | Opcode::Rem | Opcode::Eq | Opcode::Ne | Opcode::Lt | Opcode::Le | Opcode::Gt | Opcode::Ge | Opcode::Concat => Some((2, 1)),
            Opcode::List => Some((op.args[0] as usize, 1)),
            Opcode::Record => plan.types.get(op.args[0] as usize).map(|t| (t.fields.len as usize, 1)),
            Opcode::Call => Stdlib::from_wire(op.args[0] as u8).map(|f| (f.arity(), 1)),
            Opcode::Return if depth == 1 => Some((1, 0)),
            _ => None,
        };
        let Some((pops, pushes)) = pair else { return false; };
        let Some(after) = depth.checked_sub(pops) else { return false; };
        depth = after + pushes;
    }
    true
}

fn rewrite_body_with_span_calls(
    insns: &[Instruction],
    mut edits: Vec<(usize, usize, Vec<(Opcode, [u64; 3], f64)>, FunctionsId)>,
) -> Option<Vec<u8>> {
    edits.sort_by_key(|e| e.0);
    let mut clean = Vec::new();
    let mut last_end = 0usize;
    for e in edits {
        if e.0 >= last_end {
            last_end = e.1;
            clean.push(e);
        }
    }
    if clean.is_empty() {
        return None;
    }
    let mut pc_to_idx: HashMap<usize, usize> = HashMap::with_capacity(insns.len() + 1);
    let mut end_pc = 0usize;
    for (i, ins) in insns.iter().enumerate() {
        pc_to_idx.insert(ins.pc, i);
        end_pc = ins.pc + insn_len(ins.op);
    }
    pc_to_idx.insert(end_pc, insns.len());

    let mut new_pc = vec![0usize; insns.len() + 1];
    let mut cur = 0usize;
    let mut edit_pos = 0usize;
    let mut idx = 0usize;
    while idx < insns.len() {
        new_pc[idx] = cur;
        if edit_pos < clean.len() && clean[edit_pos].0 == idx {
            let (_, end_idx, ref args, _) = clean[edit_pos];
            for &(op, _, _) in args {
                cur += insn_len(op);
            }
            cur += insn_len(Opcode::CallFn);
            for k in (idx + 1)..end_idx {
                new_pc[k] = cur;
            }
            idx = end_idx;
            edit_pos += 1;
        } else {
            cur += insn_len(insns[idx].op);
            idx += 1;
        }
    }
    new_pc[insns.len()] = cur;

    let mut w = Writer::default();
    let mut edit_pos = 0usize;
    let mut idx = 0usize;
    while idx < insns.len() {
        if edit_pos < clean.len() && clean[edit_pos].0 == idx {
            let (_, end_idx, ref args, fn_id) = clean[edit_pos];
            for &(op, a, num) in args {
                emit_instruction(&mut w, op, a, num);
            }
            emit_instruction(&mut w, Opcode::CallFn, [u64::from(fn_id.0), 0, 0], 0.0);
            idx = end_idx;
            edit_pos += 1;
        } else {
            let ins = &insns[idx];
            if is_jump_or_cb(ins.op) {
                let target_idx = *pc_to_idx.get(&(ins.args[0] as usize))?;
                let relocated = u32::try_from(new_pc[target_idx]).ok()?;
                let mut args = ins.args;
                args[0] = u64::from(relocated);
                emit_instruction(&mut w, ins.op, args, ins.number);
            } else {
                emit_instruction(&mut w, ins.op, ins.args, ins.number);
            }
            idx += 1;
        }
    }
    let out = w.into_vec();
    debug_assert_eq!(out.len(), cur);
    Some(out)
}

/// Unified span-selection and in-place rewrite engine shared by conditional arms and action RHS.
#[cfg(exact_functions)]
fn collect_span_shares(
    plan: &Plan,
    ranges: &[Code],
    decoded: &mut HashMap<Code, Vec<Instruction>>,
    base_fn_id: u32,
    new_functions: &mut Vec<(u16, Vec<u8>)>,
    replacements: &mut HashMap<Code, Vec<u8>>,
    allow_slot_param_hoist: bool,
    check_straight_line_stack: bool,
    find_spans: fn(&Plan, &[Instruction]) -> Vec<(usize, usize, usize, u16)>,
) {
    let mut span_groups: BTreeMap<Vec<u8>, Vec<SpanOcc>> = BTreeMap::new();
    for &c in ranges {
        let Some(insns) = decoded.get(&c) else { continue; };
        for (start_idx, end_idx, span_bytes, outer_locals) in find_spans(plan, insns) {
            let slice = insns[start_idx..end_idx].to_vec();
            let ops: Vec<u8> = slice.iter().map(|x| x.op as u8).collect();
            span_groups.entry(ops).or_default().push(SpanOcc {
                body_code: c,
                start_idx,
                end_idx,
                span_bytes,
                insns: slice,
                outer_locals,
            });
        }
    }

    let mut body_edits: HashMap<Code, Vec<(usize, usize, Vec<(Opcode, [u64; 3], f64)>, FunctionsId)>> = HashMap::new();
    let mut groups: Vec<_> = span_groups.into_values().collect();
    groups.sort_by_key(|occs| std::cmp::Reverse(occs.iter().map(|o| o.span_bytes).sum::<usize>()));

    for mut occs in groups {
        occs.retain(|occ| {
            body_edits.get(&occ.body_code).is_none_or(|existing| {
                existing.iter().all(|e| occ.end_idx <= e.0 || occ.start_idx >= e.1)
            })
        });
        if occs.len() < 2 {
            continue;
        }
        let first = &occs[0].insns;
        let n = first.len();
        let lo0 = first[0].pc;
        let mut diff = vec![false; n];
        for occ in &occs[1..] {
            let lo = occ.insns[0].pc;
            for (k, (a, b)) in first.iter().zip(&occ.insns).enumerate() {
                let same = if is_jump_or_cb(a.op) {
                    (a.args[0] as usize - lo0) == (b.args[0] as usize - lo)
                } else if a.op == Opcode::LoadLocal {
                    let a_rel = (a.args[0] as u16).checked_sub(occs[0].outer_locals);
                    let b_rel = (b.args[0] as u16).checked_sub(occ.outer_locals);
                    a_rel.is_some() && a_rel == b_rel
                } else {
                    a.args == b.args && a.number.to_bits() == b.number.to_bits()
                };
                if !same {
                    diff[k] = true;
                }
            }
        }

        let first_branch = first.iter().position(|x| is_jump_or_cb(x.op)).unwrap_or(n);
        let mut valid = true;
        let mut must_param = vec![false; n];
        for (k, ins) in first.iter().enumerate() {
            let span_binds_before_k = first[..k]
                .iter()
                .any(|x| matches!(x.op, Opcode::BindLocal | Opcode::Map | Opcode::Filter));
            let is_outer_local = ins.op == Opcode::LoadLocal
                && (!span_binds_before_k
                    || occs.iter().any(|o| o.insns[k].args[0] < u64::from(o.outer_locals)));
            if diff[k] || is_env_load_op(ins.op) || is_outer_local {
                // Never hoist a `LoadLocal` that reads a local bound inside the span!
                if ins.op == Opcode::LoadLocal
                    && occs.iter().any(|o| o.insns[k].args[0] >= u64::from(o.outer_locals))
                {
                    valid = false;
                    break;
                }
                if !is_param_load_op(ins.op) && ins.op != Opcode::LoadLocal {
                    valid = false;
                    break;
                }
                let safe = is_safe_hoist_load(
                    plan,
                    ins.op,
                    k,
                    first_branch,
                    &must_param,
                    allow_slot_param_hoist,
                    occs.iter().map(|o| o.insns.as_slice()),
                ) || (allow_slot_param_hoist
                    && ins.op == Opcode::LoadLocal);
                if !safe {
                    valid = false;
                    break;
                }
                must_param[k] = true;
            }
        }
        if !valid {
            continue;
        }

        let mut param_slot: Vec<Option<u16>> = vec![None; n];
        let mut param_positions: Vec<usize> = Vec::new();
        for k in 0..n {
            if !must_param[k] {
                continue;
            }
            let existing = param_positions.iter().position(|&p| {
                occs.iter().all(|o| {
                    o.insns[k].op == o.insns[p].op
                        && o.insns[k].args == o.insns[p].args
                        && o.insns[k].number.to_bits() == o.insns[p].number.to_bits()
                })
            });
            if let Some(slot) = existing {
                param_slot[k] = Some(slot as u16);
            } else {
                let slot = param_positions.len();
                if slot >= MAX_SPAN_ARITY {
                    valid = false;
                    break;
                }
                param_positions.push(k);
                param_slot[k] = Some(slot as u16);
            }
        }
        if !valid || param_positions.is_empty() {
            continue;
        }
        let arity = param_positions.len() as u16;
        let Some(shared_body) = reencode_span_body(first, &param_slot, arity, occs[0].outer_locals) else {
            continue;
        };
        if check_straight_line_stack && !is_straight_line_stack_valid(plan, &shared_body, arity) {
            continue;
        }

        let before_bytes: usize = occs.iter().map(|o| o.span_bytes).sum();
        let call_bytes: usize = occs
            .iter()
            .map(|o| {
                param_positions.iter().map(|&p| insn_len(o.insns[p].op)).sum::<usize>()
                    + insn_len(Opcode::CallFn)
            })
            .sum();
        let after_bytes = shared_body.len() + 10 + call_bytes;
        if after_bytes + MIN_SPAN_SAVINGS > before_bytes {
            continue;
        }

        let fn_id = FunctionsId(base_fn_id + new_functions.len() as u32);
        new_functions.push((arity, shared_body));
        for occ in occs {
            let args: Vec<_> = param_positions
                .iter()
                .map(|&p| (occ.insns[p].op, occ.insns[p].args, occ.insns[p].number))
                .collect();
            body_edits
                .entry(occ.body_code)
                .or_default()
                .push((occ.start_idx, occ.end_idx, args, fn_id));
        }
    }

    for (code, edits) in body_edits {
        if let Some(insns) = decoded.get(&code) {
            if let Some(rewritten) = rewrite_body_with_span_calls(insns, edits) {
                if let Ok(re_insns) = bytecode::instructions(&rewritten).collect::<Result<Vec<_>, _>>() {
                    decoded.insert(code, re_insns);
                }
                replacements.insert(code, rewritten);
            }
        }
    }
}

#[cfg(exact_functions)]
pub(crate) fn collect_conditional_arm_shares(
    plan: &Plan,
    step_ranges: &[Code],
    decoded: &mut HashMap<Code, Vec<Instruction>>,
    base_fn_id: u32,
    new_functions: &mut Vec<(u16, Vec<u8>)>,
    replacements: &mut HashMap<Code, Vec<u8>>,
) {
    collect_span_shares(
        plan,
        step_ranges,
        decoded,
        base_fn_id,
        new_functions,
        replacements,
        false,
        false,
        find_conditional_arms,
    );
}

#[cfg(exact_functions)]
pub(crate) fn collect_action_subexpr_shares(
    plan: &Plan,
    action_ranges: &[Code],
    decoded: &mut HashMap<Code, Vec<Instruction>>,
    base_fn_id: u32,
    new_functions: &mut Vec<(u16, Vec<u8>)>,
    replacements: &mut HashMap<Code, Vec<u8>>,
) {
    collect_span_shares(
        plan,
        action_ranges,
        decoded,
        base_fn_id,
        new_functions,
        replacements,
        true,
        true,
        find_action_pure_spans,
    );
}
