//! Lazy, deduplicated lowering storage for [`super::Forest`].
#[cfg(exact_core_no_std)]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::rc::Rc;
use exact_core::keyed::tree::Sparse;
use exact_core::{layout_seam::LayoutKind, scene_delta::Field};
use exact_core_eval::{run, Scope, Step, Trap};
use exact_plan::{BindingsId, Code, NodesId, Opcode, Plan, RegionKind, SlotsId, Value};

use super::components::{Call, ComponentScope};
use super::Lower;

pub(super) const LITERAL_BODY: u32 = u32::MAX;
pub(super) const NO_BODY: u32 = u32::MAX - 1;
const SCOPE_CAPTURED: u32 = 1 << 31;
const SCOPE_NONE_ARM: u32 = 0x7fff_ffff;
const FIELD_CHUNK_CAP: usize = 4096;

#[inline]
fn mark_bit(bits: &mut Vec<u64>, len: usize, idx: usize) -> bool {
    if bits.is_empty() {
        bits.resize(len.div_ceil(64), 0u64);
    }
    let word = &mut bits[idx >> 6];
    let bit = 1u64 << (idx & 63);
    let fresh = (*word & bit) == 0;
    *word |= bit;
    fresh
}

/// Validate every distinct bytecode body reachable in the forest, including closed arms,
/// without retaining any lowered step vectors or maps after lowering completes.
pub(super) fn validate_bodies(
    template: &super::Template,
    p: &Plan,
    lower: Lower,
) -> Result<(), String> {
    let mut checked_strings: Vec<u64> = Vec::new();
    let mut seen_bodies: BTreeSet<&[u8]> = BTreeSet::new();
    let mut validate = |code: Code| -> Result<(), String> {
        let bytes = p.code(code);
        if let [op, a, b, c, d, end] = *bytes {
            if op == Opcode::Str as u8 && end == Opcode::Return as u8 {
                let i = u32::from_le_bytes([a, b, c, d]) as usize;
                if i < p.strings.len() {
                    if mark_bit(&mut checked_strings, p.strings.len(), i)
                        && lower(bytes)?.len() != 2
                    {
                        return Err("regions.arm-bindings".to_string());
                    }
                    return Ok(());
                }
            }
        }
        if seen_bodies.insert(bytes) {
            lower(bytes)?;
        }
        Ok(())
    };
    let (fact_count, fact_slot) = p.bindings.fact_slots();
    let use_facts = fact_count < p.bindings.len();
    let mut checked_facts: Vec<u64> = Vec::new();
    template.tree.visit_nodes_with_uses(
        |i| {
            let a = p.regions[i as usize].arms;
            a.start..a.start + a.len
        },
        |use_idx| {
            let u = &p.component_uses[use_idx as usize];
            (
                Some(p.component_def(u.def).arm.0),
                template.scopes[use_idx as usize].slot_arm.map(|a| a.0),
            )
        },
        || "regions.depth".to_string(),
        |id| {
            for b in p.node(NodesId(id)).bindings.iter() {
                if use_facts && !mark_bit(&mut checked_facts, fact_count, fact_slot(b)) {
                    continue;
                }
                let binding = p.binding(b);
                // Admission checks the literal shape of rows with no runtime reader.
                if !template.unread.is_some_and(|unread| unread(&binding)) {
                    validate(binding.expr)?;
                }
            }
            Ok(())
        },
    )?;
    for r in &p.regions {
        validate(r.subject)?;
        if r.kind == RegionKind::Each {
            validate(r.key)?;
        }
    }
    for s in &p.slots {
        if s.owner.is_some() {
            validate(s.init)?;
        }
    }
    for caller in &p.component_uses {
        for arg in caller.args.iter() {
            validate(p.arg(arg).expr)?;
        }
    }
    Ok(())
}

/// Direct literal bytecode recognition and evaluation without lowering to `Vec<Step>`.
#[inline]
pub(super) fn literal_return_pc(bytes: &[u8]) -> Option<usize> {
    const RET: u8 = Opcode::Return as u8;
    match *bytes {
        [op, _, _, _, _, RET] if op == Opcode::Str as u8 => Some(5),
        [op, _, _, _, _, _, _, _, _, RET] if op == Opcode::Number as u8 => Some(9),
        [op, _, RET] if op == Opcode::Bool as u8 => Some(2),
        [op, RET] if op == Opcode::Unit as u8 || op == Opcode::None as u8 => Some(1),
        _ => None,
    }
}

#[inline]
pub(crate) fn eval_literal(p: &Plan, bytes: &[u8]) -> Option<Result<(Value, usize), Trap>> {
    const RET: u8 = Opcode::Return as u8;
    match *bytes {
        [op, a, b, c, d, RET] if op == Opcode::Str as u8 => {
            let id = u32::from_le_bytes([a, b, c, d]) as usize;
            Some(
                p.strings
                    .get(id)
                    .map(|s| (Value::str(s), 5))
                    .ok_or(Trap::Malformed { pc: 0 }),
            )
        }
        [op, b0, b1, b2, b3, b4, b5, b6, b7, RET] if op == Opcode::Number as u8 => Some(Ok((
            Value::Number(f64::from_le_bytes([b0, b1, b2, b3, b4, b5, b6, b7])),
            9,
        ))),
        [op, v, RET] if op == Opcode::Bool as u8 => Some(Ok((Value::Bool(v != 0), 2))),
        [op, RET] if op == Opcode::Unit as u8 => Some(Ok((Value::Unit, 1))),
        [op, RET] if op == Opcode::None as u8 => Some(Ok((Value::Option(None), 1))),
        _ => None,
    }
}

/// An executable bytecode unit: either a zero-allocation direct literal or shared lowered steps.
#[derive(Clone)]
pub(crate) enum ExecBody {
    Literal { code: Code, return_pc: usize },
    Steps(Rc<[Step]>),
}

impl ExecBody {
    #[inline]
    pub(crate) fn return_pc(&self) -> usize {
        match self {
            Self::Literal { return_pc, .. } => *return_pc,
            Self::Steps(s) => s.last().map_or(0, |st| st.pc),
        }
    }

    #[inline]
    pub(crate) fn run(&self, p: &Plan, scope: &mut dyn Scope) -> Result<Value, Trap> {
        match self {
            Self::Literal { code, .. } => eval_literal(p, p.code(*code))
                .ok_or(Trap::Malformed { pc: 0 })?
                .map(|(v, _)| v),
            Self::Steps(s) => run(s, p, scope),
        }
    }
}

/// Deduplicated on-demand bytecode lowering table.
pub(super) struct StepArena {
    lower: Lower,
    bodies: Vec<Rc<[Step]>>,
    spans: Vec<Code>,
    by_span: BTreeMap<(u32, u32), u32>,
    by_hash: BTreeMap<u64, u32>,
}

impl StepArena {
    pub(super) fn new(lower: Lower) -> Self {
        Self {
            lower,
            bodies: Vec::new(),
            spans: Vec::new(),
            by_span: BTreeMap::new(),
            by_hash: BTreeMap::new(),
        }
    }

    pub(super) fn intern_with_pc(&mut self, p: &Plan, code: Code) -> Result<(u32, u32), Trap> {
        if let Some(pc) = literal_return_pc(p.code(code)) {
            return Ok((LITERAL_BODY, pc as u32));
        }
        let id = self.intern_steps(p, code)?;
        let pc = self.bodies[id as usize].last().map_or(0, |s| s.pc as u32);
        Ok((id, pc))
    }

    pub(super) fn intern_steps(&mut self, p: &Plan, code: Code) -> Result<u32, Trap> {
        let key = (code.offset, code.len);
        if let Some(&id) = self.by_span.get(&key) {
            return Ok(id);
        }
        let bytes = p.code(code);
        let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        });
        if let Some(&id) = self.by_hash.get(&hash) {
            if p.code(self.spans[id as usize]) == bytes {
                self.by_span.insert(key, id);
                return Ok(id);
            }
        }
        let steps: Rc<[Step]> =
            Rc::from((self.lower)(bytes).map_err(|_| Trap::Malformed { pc: 0 })?);
        let id = self.bodies.len() as u32;
        self.bodies.push(steps);
        self.spans.push(code);
        self.by_span.insert(key, id);
        self.by_hash.entry(hash).or_insert(id);
        Ok(id)
    }

    pub(super) fn exec(&self, body_id: u32, code: Code, return_pc: u32) -> ExecBody {
        if body_id == LITERAL_BODY {
            ExecBody::Literal {
                code,
                return_pc: return_pc as usize,
            }
        } else {
            ExecBody::Steps(self.bodies[body_id as usize].clone())
        }
    }

    #[cfg(test)]
    pub(super) fn is_empty(&self) -> bool {
        self.bodies.is_empty()
    }
}

#[derive(Clone, Copy)]
pub(super) struct NodeEntry {
    pub(super) chunk: u32,
    pub(super) start: u32,
    pub(super) len: u32,
    pub(super) stored: u32,
    pub(super) kind: LayoutKind,
}

#[derive(Clone, Copy)]
pub(super) struct FieldEntry {
    pub(super) field: Field,
    pub(super) binding: BindingsId,
    pub(super) body: u32,
}

#[derive(Default)]
pub(super) struct LazyNodes {
    entries: Sparse<NodeEntry>,
    chunks: Vec<Vec<FieldEntry>>,
    scratch: Vec<(Field, BindingsId)>,
}

impl LazyNodes {
    #[inline]
    pub(super) fn slice(&self, entry: NodeEntry) -> &[FieldEntry] {
        if entry.len == 0 {
            return &[];
        }
        let start = entry.start as usize;
        &self.chunks[entry.chunk as usize][start..start + entry.len as usize]
    }
}

#[derive(Clone, Copy)]
pub(super) struct RegionEntry {
    pub(super) subject: u32,
    pub(super) key: u32,
    pub(super) subject_pc: u32,
    pub(super) key_pc: u32,
    pub(super) computed: bool,
}

pub(super) struct LazyCalls {
    scopes: Vec<u32>,
    pub(super) entries: Sparse<Rc<Call>>,
}

impl LazyCalls {
    pub(super) fn new(scopes: &[ComponentScope]) -> Self {
        Self {
            scopes: scopes
                .iter()
                .map(|s| {
                    s.slot_arm.map_or(SCOPE_NONE_ARM, |a| a.0)
                        | if s.captured { SCOPE_CAPTURED } else { 0 }
                })
                .collect(),
            entries: Sparse::default(),
        }
    }

    #[inline]
    pub(super) fn scope(&self, id: u32) -> ComponentScope {
        let raw = self.scopes[id as usize];
        let arm = raw & SCOPE_NONE_ARM;
        ComponentScope {
            captured: (raw & SCOPE_CAPTURED) != 0,
            slot_arm: (arm != SCOPE_NONE_ARM).then_some(exact_plan::ArmsId(arm)),
        }
    }
}

impl super::Forest {
    pub(super) fn arm_slots(&self, arm: u32) -> &[(u32, SlotsId)] {
        let start = self.initializers.partition_point(|&(a, _)| a < arm);
        let end = start
            + self.initializers[start..]
                .iter()
                .take_while(|&&(a, _)| a == arm)
                .count();
        &self.initializers[start..end]
    }

    pub(super) fn steps_for_entry(&self, p: &Plan, fe: FieldEntry) -> Result<Rc<[Step]>, Trap> {
        if fe.body != LITERAL_BODY {
            return Ok(self.bodies.borrow().bodies[fe.body as usize].clone());
        }
        let mut bodies = self.bodies.borrow_mut();
        let id = bodies.intern_steps(p, p.binding(fe.binding).expr)?;
        Ok(bodies.bodies[id as usize].clone())
    }

    pub(super) fn initial_slot(
        &self,
        slot: SlotsId,
        p: &Plan,
        scope: &mut dyn Scope,
    ) -> Result<Value, Trap> {
        let code = p.slot(slot).init;
        let value = if let Some(res) = eval_literal(p, p.code(code)) {
            res?.0
        } else {
            let steps = {
                let mut bodies = self.bodies.borrow_mut();
                let id = bodies.intern_steps(p, code)?;
                bodies.bodies[id as usize].clone()
            };
            run(&steps, p, scope)?
        };
        let ty = p.slot(slot).ty;
        if !value.conforms(p, ty) {
            return Err(Trap::SlotValue {
                slot: slot.0 as usize,
                typed: value.typed(p, ty),
            });
        }
        Ok(value)
    }

    pub(super) fn eval_field_body(
        &self,
        p: &Plan,
        fe: FieldEntry,
        scope: &mut dyn Scope,
    ) -> Result<Value, Trap> {
        if fe.body == LITERAL_BODY {
            return eval_literal(p, p.code(p.binding(fe.binding).expr))
                .ok_or(Trap::Malformed { pc: 0 })?
                .map(|(v, _)| v);
        }
        let steps = self.bodies.borrow().bodies[fe.body as usize].clone();
        run(&steps, p, scope)
    }

    pub(super) fn ensure_node(&self, p: &Plan, id: u32) -> Result<NodeEntry, Trap> {
        if let Some(&entry) = self.nodes.borrow().entries.get(id) {
            return Ok(entry);
        }
        let mut raw = core::mem::take(&mut self.nodes.borrow_mut().scratch);
        let result = (|| {
            let kind = (self.resolver)(p, id, &mut raw).map_err(|_| Trap::Malformed { pc: 0 })?;
            let mut bodies = self.bodies.borrow_mut();
            let mut nodes = self.nodes.borrow_mut();
            if let Some(&existing) = nodes.entries.get(id) {
                return Ok(existing);
            }
            let (chunk, start) = if raw.is_empty() {
                (0, 0)
            } else {
                // Keep each node contiguous. A small forest pays for a small first chunk.
                let last = nodes.chunks.last();
                if last.is_none_or(|c| c.capacity() - c.len() < raw.len()) {
                    let capacity = last.map_or(32, |c| (2 * c.capacity()).min(FIELD_CHUNK_CAP));
                    nodes
                        .chunks
                        .push(Vec::with_capacity(capacity.max(raw.len())));
                }
                let i = nodes.chunks.len() - 1;
                (i as u32, nodes.chunks[i].len())
            };
            let mut stored = 0u32;
            for &(field, binding) in &raw {
                let (body, _) = bodies
                    .intern_with_pc(p, p.binding(binding).expr)
                    .inspect_err(|_| nodes.chunks[chunk as usize].truncate(start))?;
                stored += u32::from(!field.unsets_on_refusal());
                nodes.chunks[chunk as usize].push(FieldEntry {
                    field,
                    binding,
                    body,
                });
            }
            let entry = NodeEntry {
                chunk,
                start: start as u32,
                len: raw.len() as u32,
                stored,
                kind,
            };
            nodes.entries.insert(id, entry);
            Ok(entry)
        })();
        raw.clear();
        self.nodes.borrow_mut().scratch = raw;
        result
    }

    pub(super) fn evaluate_node(
        &self,
        p: &Plan,
        id: u32,
        key: String,
        mut evaluate: impl FnMut(Field, BindingsId, Option<&[Step]>) -> Result<Option<Value>, Trap>,
    ) -> Result<exact_core::keyed::tree::Node<Value>, Trap> {
        let entry = self.ensure_node(p, id)?;
        let mut row = exact_core::keyed::text::Row {
            key,
            text: None,
            test_id: None,
        };
        let mut fields = Vec::with_capacity(entry.stored as usize);
        let nodes = self.nodes.borrow();
        let bodies = self.bodies.borrow();
        for &fe in nodes.slice(entry) {
            let steps = (fe.body != LITERAL_BODY).then(|| bodies.bodies[fe.body as usize].as_ref());
            let value = evaluate(fe.field, fe.binding, steps)?;
            match fe.field {
                Field::Text => row.text = value,
                Field::String(exact_core::scene_delta::StringProperty::TestId) => {
                    row.test_id = value
                }
                f => fields.push((f, value)),
            }
        }
        Ok(exact_core::keyed::tree::Node {
            row,
            declaration: id,
            kind: entry.kind,
            fields,
            children: Vec::new(),
        })
    }

    pub(super) fn ensure_region(&self, p: &Plan, region: u32) -> Result<RegionEntry, Trap> {
        if let Some(&entry) = self.regions.borrow().get(region) {
            return Ok(entry);
        }
        let r = &p.regions[region as usize];
        let held = match *p.code(r.subject) {
            [load, a, b, c, d, end] if end == Opcode::Return as u8 => {
                let id = u32::from_le_bytes([a, b, c, d]);
                load == Opcode::LoadSlot as u8
                    || (load == Opcode::LoadDerive as u8
                        && p.derives.get(id as usize).is_some_and(|d| !d.unsettled))
            }
            _ => false,
        };
        let (subject, subject_pc, key, key_pc) = {
            let mut bodies = self.bodies.borrow_mut();
            let (subject, subject_pc) = bodies.intern_with_pc(p, r.subject)?;
            let (key, key_pc) = if r.kind == RegionKind::Each {
                bodies.intern_with_pc(p, r.key)?
            } else {
                (NO_BODY, 0)
            };
            (subject, subject_pc, key, key_pc)
        };
        let entry = RegionEntry {
            subject,
            key,
            subject_pc,
            key_pc,
            computed: !held,
        };
        let mut regions = self.regions.borrow_mut();
        if let Some(&existing) = regions.get(region) {
            return Ok(existing);
        }
        regions.insert(region, entry);
        Ok(entry)
    }

    pub(super) fn region_exec(&self, p: &Plan, region: u32) -> Result<crate::Region, Trap> {
        let entry = self.ensure_region(p, region)?;
        let r = &p.regions[region as usize];
        let bodies = self.bodies.borrow();
        Ok(crate::Region {
            subject: bodies.exec(entry.subject, r.subject, entry.subject_pc),
            key: (entry.key != NO_BODY).then(|| bodies.exec(entry.key, r.key, entry.key_pc)),
            computed: entry.computed,
        })
    }
}

#[test]
fn seeded_bound_field_capacity_excludes_text_and_test_id() {
    use exact_core::scene_delta::StringProperty;
    use exact_plan::{builder::PlanBuilder, BindingKind, BindingsRow};

    let mut b = PlanBuilder::new(1, 1);
    let root = b.node(0, None, None, 0, &[], &[], None);
    let off = b.constant(&Value::Bool(false));
    let (_, arms) = b.region(RegionKind::When, Some(root), None, 0, off, off, 2);
    let expr = b.constant(&Value::Number(1.0));
    let mut sites = Vec::new();
    for width in [0, 1, 10, 4097] {
        let fields = (0..width + 2)
            .map(|id| BindingsRow {
                kind: BindingKind::Prop,
                id,
                expr,
                written: true,
            })
            .collect::<Vec<_>>();
        let id = b.node(0, None, Some(arms[0]), width.into(), &fields, &[], None);
        sites.push((id.0, width));
    }
    let plan = b.finish().unwrap();
    let forest = super::Template::declared(
        &plan,
        Vec::new(),
        None,
        |_, _| Some(LayoutKind::Container),
        |_, b| {
            Ok(Some(match b.id {
                0 => Field::Text,
                1 => Field::String(StringProperty::TestId),
                n => Field::HostStyle(n - 2),
            }))
        },
    )
    .unwrap()
    .lower_forest(&plan, exact_core_eval::lower)
    .unwrap();

    assert!(forest.nodes.borrow().chunks.is_empty());
    for &(id, width) in sites.iter().chain(sites.iter().rev()) {
        let node = forest
            .evaluate_node(&plan, id, String::new(), |_, binding, _| {
                Ok(Some(Value::Number(plan.binding(binding).id.into())))
            })
            .unwrap();
        assert_eq!(node.row.text, Some(Value::Number(0.0)));
        assert_eq!(node.row.test_id, Some(Value::Number(1.0)));
        assert_eq!(node.fields.len(), usize::from(width));
        assert_eq!(node.fields.capacity(), node.fields.len());
        for (i, pair) in node.fields.into_iter().enumerate() {
            assert_eq!(
                pair,
                (
                    Field::HostStyle(i as u16),
                    Some(Value::Number((i + 2) as f64))
                )
            );
        }
    }
    let nodes = forest.nodes.borrow();
    assert!(nodes.chunks[0].capacity() <= 32);
    assert_eq!(
        nodes.chunks.iter().map(Vec::len).sum::<usize>(),
        plan.bindings.len()
    );
}

#[test]
fn direct_literals_match_the_evaluator_and_its_return_offset() {
    struct Empty;
    impl Scope for Empty {
        fn slot(&mut self, _: SlotsId, _: usize) -> Result<Value, Trap> {
            unreachable!()
        }
        fn executable(&self, _: u32) -> Option<Rc<[Step]>> {
            None
        }
        fn cut(&self, _: Option<u32>) -> Option<u16> {
            None
        }
    }

    let mut b = exact_plan::builder::PlanBuilder::new(1, 1);
    let mut arena = StepArena::new(exact_core_eval::lower);
    for value in [
        Value::str("label"),
        Value::Number(-0.0),
        Value::Number(f64::from_bits(0x7ff8_0000_0000_0001)),
        Value::Bool(true),
        Value::Bool(false),
        Value::Unit,
        Value::Option(None),
    ] {
        let code = b.constant(&value);
        let p = b.plan();
        let steps = exact_core_eval::lower(p.code(code)).unwrap();
        let (id, pc) = arena.intern_with_pc(p, code).unwrap();
        assert_eq!(id, LITERAL_BODY);
        let body = arena.exec(id, code, pc);
        assert_eq!(body.return_pc(), steps.last().unwrap().pc);
        let direct = body.run(p, &mut Empty).unwrap();
        let expected = run(&steps, p, &mut Empty).unwrap();
        match (direct, expected) {
            (Value::Number(a), Value::Number(b)) => assert_eq!(a.to_bits(), b.to_bits()),
            (a, b) => assert_eq!(a, b),
        }
    }
    assert!(arena.is_empty());
}
