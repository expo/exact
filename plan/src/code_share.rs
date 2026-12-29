//! Post-lowering bytecode deduplication via the existing `functions` table (`Opcode::CallFn`).
//!
//! Finds structurally identical pure expression bodies in `plan.code` whose only differences are
//! unconditional leading/closed value loads (`LoadDerive`, `LoadSlot`, `LoadResource`, `LoadParam`,
//! `LoadItem`, `LoadBound`, `Str`, `Number`, `Bool`), extracts one canonical `FunctionsRow` body
//! parameterized via `LoadLocal`, replaces each call site with `<arg loads> CallFn(id) Return`,
//! and repacks `plan.code` deterministically with exact-content interning.
//!
//! Zero wire-format changes: preserves every table row ID, diagnostic span, relocation, and
//! native/web evaluator semantics.

use crate::bytecode::{self, Instruction};
use crate::bytes::Writer;
use crate::{Code, FunctionsId, FunctionsRow, Opcode, Operand, Plan, Stdlib};
use std::collections::{BTreeMap, HashMap};

/// Maximum parameters accepted by an extracted shared function.
const MAX_SHARED_ARITY: usize = 16;

/// Minimum net byte savings required before extracting a shared function.
/// Matches the 41-byte extension-header/row budget in `contract/lower/src/functions.rs`.
const MIN_NET_SAVINGS: usize = 42;

/// Opcodes safe inside a closed, pure `FunctionsRow` body.
pub(crate) fn is_pure_function_op(op: Opcode) -> bool {
    matches!(
        op,
        Opcode::Number
            | Opcode::Bool
            | Opcode::Str
            | Opcode::None
            | Opcode::Unit
            | Opcode::Some
            | Opcode::LoadLocal
            | Opcode::BindLocal
            | Opcode::DropLocal
            | Opcode::Pop
            | Opcode::Field
            | Opcode::Record
            | Opcode::List
            | Opcode::Add
            | Opcode::Sub
            | Opcode::Mul
            | Opcode::Div
            | Opcode::Rem
            | Opcode::Neg
            | Opcode::Eq
            | Opcode::Ne
            | Opcode::Lt
            | Opcode::Le
            | Opcode::Gt
            | Opcode::Ge
            | Opcode::Not
            | Opcode::Concat
            | Opcode::Jump
            | Opcode::JumpIfFalse
            | Opcode::JumpIfNone
            | Opcode::Unwrap
            | Opcode::Call
            | Opcode::Map
            | Opcode::Filter
            | Opcode::CountScalars
            | Opcode::Return
    )
}

/// Environment-reading value-push opcodes that must always be lifted into `CallFn` parameters.
pub(crate) fn is_env_load_op(op: Opcode) -> bool {
    matches!(
        op,
        Opcode::LoadDerive
            | Opcode::LoadSlot
            | Opcode::LoadResource
            | Opcode::LoadParam
            | Opcode::LoadItem
            | Opcode::LoadBound
    )
}

/// Pure value-push opcodes that may be lifted into `CallFn` arguments at each call site.
pub(crate) fn is_param_load_op(op: Opcode) -> bool {
    is_env_load_op(op) || matches!(op, Opcode::Str | Opcode::Number | Opcode::Bool)
}

/// Whether parameterizing `op` at position `idx` (across `bodies`) is safe to hoist before
/// `CallFn` — either because it precedes `first_branch`, is total (literal, param/item/bound,
/// unconditional non-late root slot), or repeats a pre-branch parameter at every call site.
pub(crate) fn is_safe_hoist_load<'a>(
    plan: &Plan,
    op: Opcode,
    idx: usize,
    first_branch: usize,
    must_param: &[bool],
    allow_param_hoist: bool,
    bodies: impl Clone + Iterator<Item = &'a [Instruction]>,
) -> bool {
    idx < first_branch
        || matches!(
            op,
            Opcode::Str
                | Opcode::Number
                | Opcode::Bool
                | Opcode::LoadItem
                | Opcode::LoadBound
        )
        || (allow_param_hoist && op == Opcode::LoadParam)
        || (op == Opcode::LoadSlot
            && bodies.clone().all(|b| {
                plan.slots
                    .get(b[idx].args[0] as usize)
                    .is_some_and(|s| s.owner.is_none() && !s.late)
            }))
        || ((allow_param_hoist || op != Opcode::LoadParam)
            && (0..first_branch).any(|p| {
                must_param[p]
                    && bodies.clone().all(|b| {
                        b[idx].op == b[p].op
                            && b[idx].args == b[p].args
                            && b[idx].number.to_bits() == b[p].number.to_bits()
                    })
            }))
}

pub(crate) fn is_jump_or_cb(op: Opcode) -> bool {
    matches!(
        op,
        Opcode::Jump | Opcode::JumpIfFalse | Opcode::JumpIfNone | Opcode::Map | Opcode::Filter
    )
}

/// Pure stdlib functions safe inside a closed `FunctionsRow` body (no host geometry or router reads).
pub(crate) fn is_pure_stdlib(f: Stdlib) -> bool {
    !matches!(
        f,
        Stdlib::Map
            | Stdlib::Filter
            | Stdlib::Frame
            | Stdlib::Measure
            | Stdlib::RangeFrame
            | Stdlib::ScrollMetrics
            | Stdlib::Stack
            | Stdlib::Top
            | Stdlib::UtcOffsetAt
            | Stdlib::TimestampAt
    )
}

/// Compute instruction byte width from its opcode operand layout.
pub(crate) fn insn_len(op: Opcode) -> usize {
    1 + op
        .operands()
        .iter()
        .map(|o| match o {
            Operand::U8 | Operand::Enum(_) => 1,
            Operand::U16 => 2,
            Operand::U32 | Operand::Idx(_) | Operand::Str => 4,
            Operand::F64 => 8,
        })
        .sum::<usize>()
}

pub(crate) fn emit_instruction(w: &mut Writer, op: Opcode, args: [u64; 3], number: f64) {
    w.u8(op as u8);
    for (i, operand) in op.operands().iter().enumerate() {
        match operand {
            Operand::U8 | Operand::Enum(_) => w.u8(args[i] as u8),
            Operand::U16 => w.u16(args[i] as u16),
            Operand::U32 | Operand::Idx(_) | Operand::Str => w.u32(args[i] as u32),
            Operand::F64 => w.f64(number),
        }
    }
}

/// Re-encode `insns` into bytes, replacing instruction indices in `param_slot[idx] = Some(slot)`
/// with `LoadLocal(slot)` and shifting all existing `LoadLocal(n)` by `arity`, while relocating
/// every forward jump/callback target byte offset accurately.
fn reencode_shared_body(
    insns: &[Instruction],
    param_slot: &[Option<u16>],
    arity: u16,
) -> Option<Vec<u8>> {
    // Map old PC -> instruction index (and end-of-body PC -> insns.len()).
    let mut pc_to_idx: HashMap<usize, usize> = HashMap::with_capacity(insns.len() + 1);
    let mut end_pc = 0usize;
    for (i, ins) in insns.iter().enumerate() {
        pc_to_idx.insert(ins.pc, i);
        end_pc = ins.pc + insn_len(ins.op);
    }
    pc_to_idx.insert(end_pc, insns.len());

    // Compute new byte offset for every instruction index.
    let mut new_pc = Vec::with_capacity(insns.len() + 1);
    let mut cur = 0usize;
    for (i, ins) in insns.iter().enumerate() {
        new_pc.push(cur);
        let op = if param_slot[i].is_some() {
            Opcode::LoadLocal
        } else {
            ins.op
        };
        cur += insn_len(op);
    }
    new_pc.push(cur);

    let last = insns.last()?;
    if last.op != Opcode::Return {
        return None;
    }
    let mut w = Writer::default();
    for (i, ins) in insns[..insns.len() - 1].iter().enumerate() {
        if let Some(slot) = param_slot[i] {
            emit_instruction(&mut w, Opcode::LoadLocal, [u64::from(slot), 0, 0], 0.0);
            continue;
        }
        if ins.op == Opcode::LoadLocal {
            let shifted = u16::try_from(ins.args[0]).ok()?.checked_add(arity)?;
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
    let bytes = w.into_vec();
    debug_assert_eq!(bytes.len(), cur);
    Some(bytes)
}

/// Build the call-site stub `<arg0> <arg1> ... CallFn(fn_id) Return`.
fn encode_call_stub(arg_insns: &[(Opcode, [u64; 3], f64)], fn_id: FunctionsId) -> Vec<u8> {
    let mut w = Writer::default();
    for &(op, args, num) in arg_insns {
        emit_instruction(&mut w, op, args, num);
    }
    emit_instruction(&mut w, Opcode::CallFn, [u64::from(fn_id.0), 0, 0], 0.0);
    w.u8(Opcode::Return as u8);
    w.into_vec()
}

/// Summary of one `Plan::share_code` pass.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ShareCodeReport {
    /// Number of new shared `FunctionsRow` bodies extracted.
    pub functions_added: usize,
    /// Number of distinct code bodies rewritten to `CallFn` stubs.
    pub bodies_rewritten: usize,
    /// Code pool bytes before sharing.
    pub pool_bytes_before: usize,
    /// Code pool bytes after sharing.
    pub pool_bytes_after: usize,
}

impl Plan {

    /// Single-pass consolidated bytecode sharing pipeline: scans and decodes step bodies once,
    /// runs whole-body sharing -> conditional-arm sharing -> pure action-RHS sharing in exact
    /// order, and repacks `self.code` once with exact-content interning.
    #[cfg(not(exact_functions))]
    pub fn share_all_code(&mut self) -> ShareCodeReport {
        ShareCodeReport {
            pool_bytes_before: self.code.len(),
            pool_bytes_after: self.code.len(),
            ..ShareCodeReport::default()
        }
    }

    /// Single-pass consolidated bytecode sharing pipeline: scans and decodes step bodies once,
    /// runs whole-body sharing -> conditional-arm sharing -> pure action-RHS sharing in exact
    /// order, and repacks `self.code` once with exact-content interning.
    #[cfg(exact_functions)]
    pub fn share_all_code(&mut self) -> ShareCodeReport {
        let pool_bytes_before = self.code.len();
        let pool_snapshot: Vec<u8> = self.code.to_vec();
        let mut step_ranges: Vec<Code> = Vec::new();
        self.each_step_body(&mut |c| {
            if c.len > 0 {
                step_ranges.push(c);
            }
        });
        step_ranges.sort_by_key(|c| (c.offset, c.len));
        step_ranges.dedup();

        // Decode every unique step body ONCE.
        let mut decoded: HashMap<Code, Vec<Instruction>> = HashMap::with_capacity(step_ranges.len());
        for &c in &step_ranges {
            let s = &pool_snapshot[c.offset as usize..(c.offset + c.len) as usize];
            if let Ok(insns) = bytecode::instructions(s).collect::<Result<Vec<_>, _>>() {
                decoded.insert(c, insns);
            }
        }

        let mut new_functions: Vec<(u16, Vec<u8>)> = Vec::new();
        let mut replacements: HashMap<Code, Vec<u8>> = HashMap::new();
        let base_fn_id = self.functions.len() as u32;

        // Stage 1: whole-body pure CallFn extraction.
        let mut by_ops: BTreeMap<Vec<u8>, Vec<Code>> = BTreeMap::new();
        for &c in &step_ranges {
            if let Some(insns) = decoded.get(&c) {
                if insns.len() >= 3 {
                    let ops: Vec<u8> = insns.iter().map(|i| i.op as u8).collect();
                    by_ops.entry(ops).or_default().push(c);
                }
            }
        }
        for (_ops, locs) in by_ops {
            if locs.len() < 2 {
                continue;
            }
            let first = &decoded[&locs[0]];
            let n = first.len();
            if locs.iter().any(|c| decoded[c].len() != n) {
                continue;
            }
            let mut diff_pos = vec![false; n];
            for c in &locs[1..] {
                let d = &decoded[c];
                for (i, (a, b)) in first.iter().zip(d).enumerate() {
                    if a.args != b.args || a.number.to_bits() != b.number.to_bits() {
                        diff_pos[i] = true;
                    }
                }
            }
            let first_branch_idx = first.iter().position(|ins| is_jump_or_cb(ins.op)).unwrap_or(n);
            let mut valid = true;
            let mut must_param = vec![false; n];
            for (i, ins) in first.iter().enumerate() {
                if diff_pos[i] || is_env_load_op(ins.op) {
                    if !is_param_load_op(ins.op)
                        || !is_safe_hoist_load(
                            self,
                            ins.op,
                            i,
                            first_branch_idx,
                            &must_param,
                            true,
                            locs.iter().map(|c| decoded[c].as_slice()),
                        )
                    {
                        valid = false;
                        break;
                    }
                    must_param[i] = true;
                } else {
                    if !is_pure_function_op(ins.op) {
                        valid = false;
                        break;
                    }
                    if ins.op == Opcode::Call
                        && !Stdlib::from_wire(ins.args[0] as u8).is_some_and(is_pure_stdlib)
                    {
                        valid = false;
                        break;
                    }
                }
            }
            if !valid {
                continue;
            }
            let mut param_slot: Vec<Option<u16>> = vec![None; n];
            let mut param_positions: Vec<usize> = Vec::new();
            for i in 0..n {
                if !must_param[i] {
                    continue;
                }
                let existing = param_positions.iter().position(|&p| {
                    locs.iter().all(|c| {
                        let d = &decoded[c];
                        d[i].op == d[p].op
                            && d[i].args == d[p].args
                            && d[i].number.to_bits() == d[p].number.to_bits()
                    })
                });
                if let Some(slot) = existing {
                    param_slot[i] = Some(slot as u16);
                } else {
                    let slot = param_positions.len();
                    if slot >= MAX_SHARED_ARITY {
                        valid = false;
                        break;
                    }
                    param_positions.push(i);
                    param_slot[i] = Some(slot as u16);
                }
            }
            if !valid || param_positions.is_empty() {
                continue;
            }
            let arity = param_positions.len() as u16;
            let Some(shared_body) = reencode_shared_body(first, &param_slot, arity) else {
                continue;
            };
            let fn_id = FunctionsId(base_fn_id + new_functions.len() as u32);
            let stubs: Vec<Vec<u8>> = locs
                .iter()
                .map(|c| {
                    let d = &decoded[c];
                    let args: Vec<_> = param_positions
                        .iter()
                        .map(|&p| (d[p].op, d[p].args, d[p].number))
                        .collect();
                    encode_call_stub(&args, fn_id)
                })
                .collect();
            let before_bytes: usize = locs.iter().map(|c| c.len as usize).sum();
            let after_bytes: usize =
                shared_body.len() + 10 + stubs.iter().map(Vec::len).sum::<usize>();
            if after_bytes + MIN_NET_SAVINGS > before_bytes {
                continue;
            }
            new_functions.push((arity, shared_body));
            for (&loc, stub) in locs.iter().zip(stubs) {
                // Rewritten whole-body stubs are short `<args> CallFn Return`; update decoded map.
                if let Ok(stub_insns) = bytecode::instructions(&stub).collect::<Result<Vec<_>, _>>() {
                    decoded.insert(loc, stub_insns);
                }
                replacements.insert(loc, stub);
            }
        }

        // Stage 2: conditional-arm subexpression sharing on the already-decoded bodies.
        crate::code_share_arms::collect_conditional_arm_shares(
            self,
            &step_ranges,
            &mut decoded,
            base_fn_id,
            &mut new_functions,
            &mut replacements,
        );

        // Stage 3: pure action-RHS subexpression sharing on the already-decoded action bodies.
        let mut action_ranges: Vec<Code> = self
            .actions
            .iter()
            .map(|a| a.body)
            .filter(|c| c.len > 0)
            .collect();
        action_ranges.sort_by_key(|c| (c.offset, c.len));
        action_ranges.dedup();
        crate::code_share_arms::collect_action_subexpr_shares(
            self,
            &action_ranges,
            &mut decoded,
            base_fn_id,
            &mut new_functions,
            &mut replacements,
        );

        if new_functions.is_empty() {
            return ShareCodeReport {
                pool_bytes_before,
                pool_bytes_after: pool_bytes_before,
                ..ShareCodeReport::default()
            };
        }
        self.repack_shared_code(&pool_snapshot, new_functions, &replacements)
    }

    /// Single canonical pool repacker shared by all bytecode-sharing passes.
    #[cfg(exact_functions)]
    pub(crate) fn repack_shared_code(
        &mut self,
        pool_snapshot: &[u8],
        new_functions: Vec<(u16, Vec<u8>)>,
        replacements: &HashMap<Code, Vec<u8>>,
    ) -> ShareCodeReport {
        let pool_bytes_before = pool_snapshot.len();
        if new_functions.is_empty() || replacements.is_empty() {
            return ShareCodeReport {
                pool_bytes_before,
                pool_bytes_after: pool_bytes_before,
                ..ShareCodeReport::default()
            };
        }
        let mut new_pool: Vec<u8> = Vec::with_capacity(pool_bytes_before);
        let mut interned: HashMap<Vec<u8>, Code> = HashMap::new();
        let mut intern = |bytes: Vec<u8>| -> Code {
            if let Some(&existing) = interned.get(&bytes) {
                return existing;
            }
            let code = Code {
                offset: new_pool.len() as u32,
                len: bytes.len() as u32,
            };
            new_pool.extend_from_slice(&bytes);
            interned.insert(bytes, code);
            code
        };

        let mut fn_codes: Vec<Code> = Vec::with_capacity(self.functions.len());
        for row in &self.functions {
            let slice = pool_snapshot[row.body.offset as usize..(row.body.offset + row.body.len) as usize].to_vec();
            fn_codes.push(intern(slice));
        }
        for (row, code) in self.functions.iter_mut().zip(fn_codes) {
            row.body = code;
        }
        let functions_added = new_functions.len();
        for (arity, body_bytes) in new_functions {
            let body = intern(body_bytes);
            self.functions.push(FunctionsRow { arity, body });
        }

        let saved_fns = std::mem::take(&mut self.functions);
        let mut old_to_new: HashMap<Code, Code> = HashMap::new();
        self.each_code_mut(&mut |c| {
            if c.len == 0 {
                *c = Code::default();
                return;
            }
            if let Some(&mapped) = old_to_new.get(c) {
                *c = mapped;
                return;
            }
            let bytes = if let Some(rep) = replacements.get(c) {
                rep.clone()
            } else {
                pool_snapshot[c.offset as usize..(c.offset + c.len) as usize].to_vec()
            };
            let mapped = intern(bytes);
            old_to_new.insert(*c, mapped);
            *c = mapped;
        });
        self.functions = saved_fns;

        let pool_bytes_after = new_pool.len();
        self.code = new_pool.into();
        ShareCodeReport {
            functions_added,
            bodies_rewritten: replacements.len(),
            pool_bytes_before,
            pool_bytes_after,
        }
    }
}
