//! The declared dependency graph is emitted data, not discovered by executing a derive.
use crate::control_emission::{optional, select};
use crate::events::Template;
use crate::visit_writes::finite_writes;
use crate::{expr::Scope, plan::Plan, resource::slots};
use exact_plan::bytecode::{
    instructions, page_derive, page_projection, stdlib_checks_string_extent, Instruction,
    PageProjection,
};
use exact_plan::{Code, Opcode, Stdlib, TypeKind};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

pub(crate) type Pending = std::rc::Rc<std::cell::RefCell<VecDeque<u32>>>;
pub(crate) type CalleeMap = std::rc::Rc<std::cell::RefCell<CalleeCapture>>;

const CALLEE_MARK: char = '\0';
const SLOT_MARK: char = '\x01';

#[derive(Default)]
pub(crate) struct CalleeCapture {
    pub(crate) self_id: u32,
    pub(crate) ambiguous: bool,
    pub(crate) callees: Vec<u32>,
    pub(crate) route_slots: Vec<usize>,
}

impl CalleeCapture {
    pub(crate) fn mark_route_slot(&mut self, slot_index: usize) -> String {
        let pos = self
            .route_slots
            .iter()
            .position(|&s| s == slot_index)
            .unwrap_or_else(|| {
                let p = self.route_slots.len();
                self.route_slots.push(slot_index);
                p
            });
        format!("{SLOT_MARK}{pos}{SLOT_MARK}")
    }
}

#[derive(Debug, PartialEq)]
pub(crate) struct StructuredDerive {
    pub(crate) params: Box<str>,
    pub(crate) joined_frames: bool,
    pub(crate) direct: bool,
    pub(crate) unsettled: bool,
    pub(crate) list_steps: bool,
    pub(crate) nested: bool,
    pub(crate) development: bool,
    pub(crate) check_fn: Option<&'static str>,
    pub(crate) label: Box<str>,
    pub(crate) deps_template: Box<str>,
    pub(crate) body_template: Box<str>,
    pub(crate) callees: Box<[u32]>,
    pub(crate) route_slots: Box<[usize]>,
    /// Ordered `routeLocal` declarations emitted before `derived(...)` (indices into `route_slots`).
    pub(crate) route_slot_decls: Box<[usize]>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DeriveEntry {
    Raw(std::sync::Arc<str>),
    Structured(std::sync::Arc<StructuredDerive>),
}

#[inline]
fn digits_len(mut n: usize) -> usize {
    let mut len = 1;
    while n >= 10 {
        n /= 10;
        len += 1;
    }
    len
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CalleeMode {
    AllRaw,
    AllFactored,
    Mixed,
}

/// Extract `(prefix_inside_quotes, numeric_suffix)` from a JSON-quoted label like `"@argument:foo#17"`.
/// Rejects leading-zero suffixes (e.g. `#07`) so `"{prefix}#" + <num>` round-trips byte-identically.
fn split_numeric_label(quoted: &str) -> Option<(&str, &str)> {
    let inner = quoted.strip_prefix('"')?.strip_suffix('"')?;
    let hash = inner.rfind('#')?;
    let num = &inner[hash + 1..];
    if num.is_empty() || !num.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if num.len() > 1 && num.starts_with('0') {
        return None;
    }
    Some((&inner[..=hash], num))
}

fn callee_param_len(idx: usize, mode: CalleeMode) -> usize {
    let d = digits_len(idx);
    match mode {
        CalleeMode::AllRaw => 2 + d,
        CalleeMode::AllFactored => 6 + d,
        CalleeMode::Mixed => 34 + 3 * d,
    }
}

fn write_callee_param(out: &mut String, idx: usize, mode: CalleeMode) {
    use std::fmt::Write;
    match mode {
        CalleeMode::AllRaw => {
            let _ = write!(out, "$c{idx}");
        }
        CalleeMode::AllFactored => {
            let _ = write!(out, "$D[$c{idx}]");
        }
        CalleeMode::Mixed => {
            let _ = write!(out, "(typeof $c{idx}==='function'?$c{idx}:$D[$c{idx}])");
        }
    }
}

fn instantiated_len(
    template: &str,
    callees: &[u32],
    route_slots: &[usize],
    callee_modes: Option<&[CalleeMode]>,
) -> usize {
    let parameterized = callee_modes.is_some();
    if !template.contains(CALLEE_MARK) && !template.contains(SLOT_MARK) {
        return template.len();
    }
    let mut len = 0usize;
    let bytes = template.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == CALLEE_MARK as u8 || b == SLOT_MARK as u8 {
            let start = i + 1;
            let end = bytes[start..]
                .iter()
                .position(|&c| c == b)
                .expect("closing sentinel")
                + start;
            let idx: usize = template[start..end].parse().expect("slot index");
            len += if b == CALLEE_MARK as u8 {
                match callee_modes {
                    Some(modes) => callee_param_len(idx, modes[idx]),
                    None => 1 + digits_len(callees[idx] as usize),
                }
            } else if parameterized {
                2 + digits_len(idx)
            } else {
                1 + digits_len(route_slots[idx])
            };
            i = end + 1;
        } else {
            let start = i;
            i += 1;
            while i < bytes.len() && bytes[i] != CALLEE_MARK as u8 && bytes[i] != SLOT_MARK as u8 {
                i += 1;
            }
            len += i - start;
        }
    }
    len
}

fn write_instantiated(
    out: &mut String,
    template: &str,
    callees: &[u32],
    route_slots: &[usize],
    callee_modes: Option<&[CalleeMode]>,
) {
    use std::fmt::Write;
    let parameterized = callee_modes.is_some();
    if !template.contains(CALLEE_MARK) && !template.contains(SLOT_MARK) {
        out.push_str(template);
        return;
    }
    let bytes = template.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == CALLEE_MARK as u8 || b == SLOT_MARK as u8 {
            let start = i + 1;
            let end = bytes[start..]
                .iter()
                .position(|&c| c == b)
                .expect("closing sentinel")
                + start;
            let idx: usize = template[start..end].parse().expect("slot index");
            if b == CALLEE_MARK as u8 {
                match callee_modes {
                    Some(modes) => write_callee_param(out, idx, modes[idx]),
                    None => {
                        let _ = write!(out, "d{}", callees[idx]);
                    }
                }
            } else if parameterized {
                let _ = write!(out, "$r{idx}");
            } else {
                let _ = write!(out, "s{}", route_slots[idx]);
            }
            i = end + 1;
        } else {
            let start = i;
            i += 1;
            while i < bytes.len() && bytes[i] != CALLEE_MARK as u8 && bytes[i] != SLOT_MARK as u8 {
                i += 1;
            }
            out.push_str(&template[start..i]);
        }
    }
}

fn instantiate_callees(template: &str, callees: &[u32], route_slots: &[usize]) -> String {
    let mut out = String::with_capacity(instantiated_len(template, callees, route_slots, None));
    write_instantiated(&mut out, template, callees, route_slots, None);
    out
}

impl StructuredDerive {
    fn raw_len(&self, id: u32) -> usize {
        let id_len = digits_len(id as usize);
        let mut len = "function d".len() + id_len + "(k".len();
        if !self.params.is_empty() {
            len += 1 + self.params.len();
        }
        len += "){".len();
        if self.joined_frames {
            len += "const v=items[0];".len();
        }
        if self.direct {
            len += "const $input=".len()
                + instantiated_len(&self.body_template, &self.callees, &self.route_slots, None)
                + 1;
        }
        for &pos in self.route_slot_decls.iter() {
            let sl = digits_len(self.route_slots[pos]);
            len += "const s".len() + sl + "=routeLocal(".len() + sl + ",k).value;".len();
        }
        if self.list_steps {
            len += "return $derive('".len()
                + id_len
                + "|'+k,".len()
                + if self.unsettled { 4 } else { 5 }
                + ",$run=>".len();
        } else {
            len += "return ".len();
        }
        len += "derived(".len()
            + id_len
            + ",k,".len()
            + instantiated_len(&self.deps_template, &self.callees, &self.route_slots, None)
            + ",()=>".len();
        if self.list_steps {
            len += "$run(()=>".len();
        }
        if self.development {
            len += "($work.derives[".len()
                + id_len
                + "]=($work.derives[".len()
                + id_len
                + "]||0)+1,".len();
        }
        if let Some(check) = self.check_fn {
            len += check.len() + 1;
        }
        len += if self.direct {
            "$input".len()
        } else {
            instantiated_len(&self.body_template, &self.callees, &self.route_slots, None)
        };
        if self.check_fn.is_some() {
            len += 1 + self.label.len() + 1;
        }
        if self.development {
            len += 1;
        }
        if self.list_steps {
            len += 1;
        }
        if self.nested {
            len += ",1".len();
        }
        len += 1;
        if self.list_steps {
            len += 1;
        }
        len += ";}".len();
        len
    }

    fn write_raw(&self, id: u32, out: &mut String) {
        use std::fmt::Write;
        let comma = if self.params.is_empty() { "" } else { "," };
        let _ = write!(out, "function d{id}(k{comma}{}){{", self.params);
        if self.joined_frames {
            out.push_str("const v=items[0];");
        }
        if self.direct {
            out.push_str("const $input=");
            write_instantiated(
                out,
                &self.body_template,
                &self.callees,
                &self.route_slots,
                None,
            );
            out.push(';');
        }
        for &pos in self.route_slot_decls.iter() {
            let s = self.route_slots[pos];
            let _ = write!(out, "const s{s}=routeLocal({s},k).value;");
        }
        if self.list_steps {
            let _ = write!(out, "return $derive('{id}|'+k,{},$run=>", self.unsettled);
        } else {
            out.push_str("return ");
        }
        let _ = write!(out, "derived({id},k,");
        write_instantiated(
            out,
            &self.deps_template,
            &self.callees,
            &self.route_slots,
            None,
        );
        out.push_str(",()=>");
        if self.list_steps {
            out.push_str("$run(()=>");
        }
        if self.development {
            let _ = write!(out, "($work.derives[{id}]=($work.derives[{id}]||0)+1,");
        }
        if let Some(check) = self.check_fn {
            out.push_str(check);
            out.push('(');
        }
        if self.direct {
            out.push_str("$input");
        } else {
            write_instantiated(
                out,
                &self.body_template,
                &self.callees,
                &self.route_slots,
                None,
            );
        }
        if self.check_fn.is_some() {
            out.push(',');
            out.push_str(&self.label);
            out.push(')');
        }
        if self.development {
            out.push(')');
        }
        if self.list_steps {
            out.push(')');
        }
        if self.nested {
            out.push_str(",1");
        }
        out.push(')');
        if self.list_steps {
            out.push(')');
        }
        out.push_str(";}");
    }

    fn template_len(
        &self,
        tpl_idx: usize,
        label_prefix: Option<&str>,
        callee_modes: &[CalleeMode],
    ) -> usize {
        let name_len = 3 + digits_len(tpl_idx);
        let mut params_len = "$id,k".len();
        if !self.params.is_empty() {
            params_len += 1 + self.params.len();
        }
        if self.check_fn.is_some() {
            params_len += ",$lbl".len();
        }
        for i in 0..self.callees.len() {
            params_len += 3 + digits_len(i);
        }
        for i in 0..self.route_slots.len() {
            params_len += 3 + digits_len(i);
        }
        let mut len = "function ".len() + name_len + 1 + params_len + "){".len();
        if self.joined_frames {
            len += "const v=items[0];".len();
        }
        if self.direct {
            len += "const $input=".len()
                + instantiated_len(
                    &self.body_template,
                    &self.callees,
                    &self.route_slots,
                    Some(callee_modes),
                )
                + 1;
        }
        for &pos in self.route_slot_decls.iter() {
            let pl = digits_len(pos);
            len += "const $r".len() + pl + "=routeLocal($s".len() + pl + ",k).value;".len();
        }
        if self.list_steps {
            len += "return $derive($id+'|'+k,".len()
                + if self.unsettled { 4 } else { 5 }
                + ",$run=>".len();
        } else {
            len += "return ".len();
        }
        len += "derived($id,k,".len()
            + instantiated_len(
                &self.deps_template,
                &self.callees,
                &self.route_slots,
                Some(callee_modes),
            )
            + ",()=>".len();
        if self.list_steps {
            len += "$run(()=>".len();
        }
        if self.development {
            len += "($work.derives[$id]=($work.derives[$id]||0)+1,".len();
        }
        if let Some(check) = self.check_fn {
            len += check.len() + 1;
        }
        len += if self.direct {
            "$input".len()
        } else {
            instantiated_len(
                &self.body_template,
                &self.callees,
                &self.route_slots,
                Some(callee_modes),
            )
        };
        if self.check_fn.is_some() {
            len += match label_prefix {
                Some(pfx) => 1 + 1 + pfx.len() + 1 + "+$lbl)".len(),
                None => ",$lbl)".len(),
            };
        }
        if self.development {
            len += 1;
        }
        if self.list_steps {
            len += 1;
        }
        if self.nested {
            len += ",1".len();
        }
        len += 1;
        if self.list_steps {
            len += 1;
        }
        len += ";}".len();
        len
    }

    fn write_template(
        &self,
        tpl_idx: usize,
        label_prefix: Option<&str>,
        callee_modes: &[CalleeMode],
        out: &mut String,
    ) {
        use std::fmt::Write;
        let _ = write!(out, "function $df{tpl_idx}($id,k");
        if !self.params.is_empty() {
            out.push(',');
            out.push_str(&self.params);
        }
        if self.check_fn.is_some() {
            out.push_str(",$lbl");
        }
        for i in 0..self.callees.len() {
            let _ = write!(out, ",$c{i}");
        }
        for i in 0..self.route_slots.len() {
            let _ = write!(out, ",$s{i}");
        }
        out.push_str("){");
        if self.joined_frames {
            out.push_str("const v=items[0];");
        }
        if self.direct {
            out.push_str("const $input=");
            write_instantiated(
                out,
                &self.body_template,
                &self.callees,
                &self.route_slots,
                Some(callee_modes),
            );
            out.push(';');
        }
        for &pos in self.route_slot_decls.iter() {
            let _ = write!(out, "const $r{pos}=routeLocal($s{pos},k).value;");
        }
        if self.list_steps {
            let _ = write!(out, "return $derive($id+'|'+k,{},$run=>", self.unsettled);
        } else {
            out.push_str("return ");
        }
        out.push_str("derived($id,k,");
        write_instantiated(
            out,
            &self.deps_template,
            &self.callees,
            &self.route_slots,
            Some(callee_modes),
        );
        out.push_str(",()=>");
        if self.list_steps {
            out.push_str("$run(()=>");
        }
        if self.development {
            out.push_str("($work.derives[$id]=($work.derives[$id]||0)+1,");
        }
        if let Some(check) = self.check_fn {
            out.push_str(check);
            out.push('(');
        }
        if self.direct {
            out.push_str("$input");
        } else {
            write_instantiated(
                out,
                &self.body_template,
                &self.callees,
                &self.route_slots,
                Some(callee_modes),
            );
        }
        if self.check_fn.is_some() {
            match label_prefix {
                Some(pfx) => {
                    let _ = write!(out, r#","{pfx}"+$lbl)"#);
                }
                None => out.push_str(",$lbl)"),
            }
        }
        if self.development {
            out.push(')');
        }
        if self.list_steps {
            out.push(')');
        }
        if self.nested {
            out.push_str(",1");
        }
        out.push(')');
        if self.list_steps {
            out.push(')');
        }
        out.push_str(";}");
    }

    fn label_arg<'a>(&'a self, label_prefix: Option<&str>) -> &'a str {
        if label_prefix.is_some() {
            split_numeric_label(&self.label).expect("verified prefix").1
        } else {
            &self.label
        }
    }

    #[inline]
    fn callee_arg_len(c: u32, tabled_ids: &BTreeSet<u32>) -> usize {
        1 + usize::from(!tabled_ids.contains(&c)) + digits_len(c as usize)
    }

    fn write_callee_arg(c: u32, tabled_ids: &BTreeSet<u32>, out: &mut String) {
        use std::fmt::Write;
        out.push(',');
        if tabled_ids.contains(&c) {
            let _ = write!(out, "{c}");
        } else {
            let _ = write!(out, "d{c}");
        }
    }

    fn wrapper_len(
        &self,
        id: u32,
        tpl_idx: usize,
        label_prefix: Option<&str>,
        tabled_ids: &BTreeSet<u32>,
    ) -> usize {
        let id_len = digits_len(id as usize);
        let tpl_name_len = 3 + digits_len(tpl_idx);
        let mut len = "function d".len() + id_len + "(k".len();
        if !self.params.is_empty() {
            len += 1 + self.params.len();
        }
        len += "){return ".len() + tpl_name_len + 1 + id_len + ",k".len();
        if !self.params.is_empty() {
            len += 1 + self.params.len();
        }
        if self.check_fn.is_some() {
            len += 1 + self.label_arg(label_prefix).len();
        }
        for &c in self.callees.iter() {
            len += Self::callee_arg_len(c, tabled_ids);
        }
        for &s in self.route_slots.iter() {
            len += 1 + digits_len(s);
        }
        len += ");}".len();
        len
    }

    fn write_wrapper(
        &self,
        id: u32,
        tpl_idx: usize,
        label_prefix: Option<&str>,
        tabled_ids: &BTreeSet<u32>,
        out: &mut String,
    ) {
        use std::fmt::Write;
        let comma = if self.params.is_empty() { "" } else { "," };
        let _ = write!(
            out,
            "function d{id}(k{comma}{}){{return $df{tpl_idx}({id},k",
            self.params
        );
        if !self.params.is_empty() {
            out.push(',');
            out.push_str(&self.params);
        }
        if self.check_fn.is_some() {
            out.push(',');
            out.push_str(self.label_arg(label_prefix));
        }
        for &c in self.callees.iter() {
            Self::write_callee_arg(c, tabled_ids, out);
        }
        for &s in self.route_slots.iter() {
            let _ = write!(out, ",{s}");
        }
        out.push_str(");}");
    }

    /// Fixed-arity extra-arg count passed through `$dt` flat table (excluding `$id` and `k,<params>`).
    fn extra_arg_count(&self) -> usize {
        usize::from(self.check_fn.is_some()) + self.callees.len() + self.route_slots.len()
    }
}

impl DeriveEntry {
    pub(crate) fn raw_len(&self, id: u32) -> usize {
        match self {
            Self::Raw(s) => s.len(),
            Self::Structured(t) => t.raw_len(id),
        }
    }

    pub(crate) fn write_raw(&self, id: u32, out: &mut String) {
        match self {
            Self::Raw(s) => out.push_str(s),
            Self::Structured(t) => t.write_raw(id, out),
        }
    }

    #[cfg(test)]
    pub(crate) fn render_raw(&self, id: u32) -> String {
        let mut out = String::with_capacity(self.raw_len(id));
        self.write_raw(id, &mut out);
        out
    }
}

pub(crate) fn equality() -> &'static str {
    crate::expr::Helper::Equal.source()
}

// When a map rebuilds a record, every row that captures it would otherwise
// compare its entire nested list again, even if only a label changed.
fn mapped_groups(plan: &Plan, d: &exact_plan::DerivesRow) -> bool {
    use exact_plan::TypeKind::{List, Record};
    let ty = plan.type_(d.ty);
    d.owner.is_none()
        && ty.kind == List
        && ty.elem.is_some_and(|id| {
            let record = plan.type_(id);
            record.kind == Record
                && record
                    .fields
                    .iter()
                    .any(|f| plan.type_(plan.field(f).ty).kind == List)
        })
        && instructions(plan.code(d.body)).any(|op| op.unwrap().op == Opcode::Map)
}

fn group_lists(plan: &Plan) -> bool {
    let eligible = |id: usize| mapped_groups(plan, &plan.derives[id]);
    if plan.facts.tx_split {
        (0..plan.derives.len()).any(eligible)
    } else {
        plan.facts
            .derive_functions
            .borrow()
            .keys()
            .any(|&id| eligible(id as usize))
    }
}

#[cfg(test)]
pub(crate) fn runtime(scoped: bool, journal: bool, root_only: bool) -> String {
    cache_runtime(scoped, journal, root_only, false)
}

pub(crate) fn for_page(plan: &Plan, scoped: bool, journal: bool, root_only: bool) -> String {
    cache_runtime(scoped, journal, root_only, group_lists(plan))
}

fn cache_runtime(scoped: bool, journal: bool, root_only: bool, groups: bool) -> String {
    select(
        include_str!("derive.js"),
        &[
            ("groups", groups),
            // The unscoped range runtime has no owner path or retirement journal.
            ("root", root_only),
            ("journal", journal && !root_only),
            ("scoped", scoped && !root_only),
        ],
    )
}

fn field_view(flat: PageProjection) -> String {
    format!("pageView(resources[{}],{})", flat.resource, flat.field)
}

fn loaded_view(plan: &Plan, op: Opcode, id: u32) -> Option<(String, exact_plan::TypesId)> {
    match op {
        Opcode::LoadResource => {
            let resource = exact_plan::ResourcesId(id);
            plan.pagination(resource)?;
            let item = plan.type_(plan.resource(resource).ty).elem?;
            Some((format!("pageView(resources[{id}],-1)"), item))
        }
        Opcode::LoadDerive => {
            page_derive(plan, id as usize).map(|flat| (field_view(flat), flat.item))
        }
        _ => None,
    }
}

/// A virtualized subject can visit the staged suffix without requesting the aggregate.
pub(crate) fn page_view(plan: &Plan, code: Code) -> Option<String> {
    Some(typed_view(plan, code)?.0)
}

pub(crate) fn scalar_page_item(plan: &Plan, scope: &Scope, depth: u64) -> bool {
    use exact_plan::TypeKind::{Bool, Number, String};
    if plan.resource_pages.is_empty() {
        return false;
    }
    scope
        .frame_region(depth)
        .and_then(|id| typed_view(plan, plan.region(id).subject))
        .is_some_and(|(_, item)| matches!(plan.type_(item).kind, Bool | Number | String))
}

fn typed_view(plan: &Plan, code: Code) -> Option<(String, exact_plan::TypesId)> {
    if plan.resource_pages.is_empty() {
        return None;
    }
    let body = plan.code(code);
    if let Some(flat) = page_projection(plan, body) {
        return Some((field_view(flat), flat.item));
    }
    let first = crate::plan::direct(plan, code)?;
    loaded_view(plan, first.op, first.args[0] as u32)
}

pub(crate) fn length_input(
    plan: &Plan,
    ops: &[Instruction],
    callback_end: Option<usize>,
) -> Option<String> {
    if plan.resource_pages.is_empty() {
        return None;
    }
    let length = ops.get(1)?;
    if callback_end == Some(length.pc)
        || length.op != Opcode::Call
        || length.args[0] != exact_plan::Stdlib::Length as u64
    {
        return None;
    }
    Some(loaded_view(plan, ops[0].op, ops[0].args[0] as u32)?.0)
}

fn resource_input(plan: &Plan, id: u32) -> String {
    if plan.pagination(exact_plan::ResourcesId(id)).is_some() {
        format!("resources[{id}].version")
    } else {
        format!("resources[{id}].value")
    }
}

pub(crate) fn request_input(plan: &Plan, op: Opcode, id: u32) -> Option<String> {
    Some(match op {
        Opcode::LoadResource => resource_input(plan, id),
        Opcode::PendingResource => format!("resources[{id}].pending"),
        Opcode::FailedResource => format!("resources[{id}].failed"),
        Opcode::FailureResource => format!("resources[{id}].failure"),
        Opcode::PendingMutation => format!("mutations[{id}].pending"),
        Opcode::PendingKey => format!("sendKeys(mutations[{id}])"),
        Opcode::FailedMutation | Opcode::FailureMutation => format!("mutations[{id}].failure"),
        _ => return crate::expr::page_read(plan, op, id),
    })
}

pub(crate) fn inputs(plan: &Plan, code: Code, scope: &Scope) -> Result<Vec<String>, String> {
    Ok(binding_inputs(plan, code, scope)?.values)
}

#[derive(PartialEq)]
pub(crate) struct BindingInputs {
    pub values: Vec<String>,
    pub separate_frame: bool,
}

pub(crate) fn binding_inputs(
    plan: &Plan,
    code: Code,
    scope: &Scope,
) -> Result<BindingInputs, String> {
    let mut inputs = BTreeSet::new();
    let conditional = instructions(plan.code(code))
        .any(|i| i.is_ok_and(|i| matches!(i.op, Opcode::JumpIfFalse | Opcode::JumpIfNone)));
    let rows = scope.pending_derives.is_some() && scope.frame_region(0).is_some();
    // Keep instruction adjacency while traversing conditional derives. Pulling
    // one here could evaluate an untaken branch and change its refusal boundary.
    let mut lexical = false;
    let mut pending = vec![(code, 0)];
    let mut seen = BTreeSet::new();
    while let Some((code, offset)) = pending.pop() {
        if !seen.insert((code.offset, code.len, offset)) {
            continue;
        }
        let ops = instructions(plan.code(code))
            .map(Result::unwrap)
            .collect::<Vec<_>>();
        // A call following a callback consumes the map or filter result.
        let direct = !ops
            .iter()
            .any(|i| matches!(i.op, Opcode::Map | Opcode::Filter));
        for (at, i) in ops.iter().enumerate() {
            let id = i.args[0] as u32;
            let depth = || i.args[0] + u64::from(offset);
            let value = match i.op {
                Opcode::LoadIndex if rows => scope.index(plan, depth()).ok_or("derive index")?,
                Opcode::LoadItem | Opcode::LoadBound if rows => {
                    scope.item(plan, depth()).ok_or("derive item")?
                }
                Opcode::LoadItem | Opcode::LoadIndex | Opcode::LoadBound => {
                    lexical = true;
                    continue;
                }
                Opcode::LoadSlot if plan.router.is_some_and(|r| r.0 == id) => "nav".into(),
                Opcode::LoadSlot => scope.slot(
                    plan,
                    id,
                    slots(plan)
                        .binary_search(&id)
                        .map_err(|_| crate::bindings::missing::why(plan, id, code))?,
                ),
                Opcode::LoadDerive
                    if scope
                        .component_def
                        .is_some_and(|(_, start, len, _)| id >= start && id < start + len) =>
                {
                    let (_, start, _, _) = scope.component_def.unwrap();
                    format!("$p[{}]", id - start)
                }
                Opcode::LoadDerive => {
                    let body = plan.derives[id as usize].body;
                    if !effects(plan, body).nonliteral {
                        continue;
                    }
                    if conditional
                        || page_derive(plan, id as usize).is_some()
                        || lazy_input(plan, id)
                        || scope.component_def.is_some()
                    {
                        // A branch reads a dependency in its declaring scope. An arm
                        // with no bound value contributes depth but no array entry.
                        let owner = plan.derives[id as usize].owner;
                        let offset = if rows && owner.is_some() {
                            scope.owner_offset(plan, owner)?
                        } else {
                            0
                        };
                        pending.push((body, offset));
                        continue;
                    }
                    call(plan, id, scope)?
                }
                op => match request_input(plan, op, id) {
                    Some(value) => value,
                    None => continue,
                },
            };
            let collection = direct
                && matches!(
                    i.op,
                    Opcode::LoadSlot | Opcode::LoadDerive | Opcode::LoadItem | Opcode::LoadBound
                );
            inputs.insert(projected(&ops[at + 1..], value, collection));
        }
    }
    // A direct reader outside a cached derive needs the whole frame.
    if lexical && !scope.flat {
        inputs.extend(scope.values(plan));
    }
    Ok(BindingInputs {
        values: inputs.into_iter().collect(),
        separate_frame: !lexical
            && scope.flat
            && !scope.root_text
            && scope.uses_route_frames(plan)
            && !plan.facts.development,
    })
}

// A refusing input stays at the body read. Its declared dependencies still
// determine when the parent's cached value can be reused.
fn lazy_input(plan: &Plan, id: u32) -> bool {
    let derive = &plan.derives[id as usize];
    crate::expr::capture_thunk(plan, derive) || read_may_refuse(plan, id)
}

#[derive(Default)]
pub(crate) struct BodyChecks {
    read: std::cell::OnceCell<bool>,
    candidate: std::cell::OnceCell<bool>,
}

/// Cache only checks of the declared body. Route selection still decides if it validates.
fn checks<'a>(plan: &'a Plan, id: u32) -> &'a BodyChecks {
    &plan
        .facts
        .derive_checks
        .get_or_init(|| plan.derives.iter().map(|_| BodyChecks::default()).collect())[id as usize]
}

pub(crate) fn literal_op(op: Opcode) -> bool {
    use Opcode::*;
    matches!(
        op,
        Str | Number | Bool | List | Record | None | Some | Return
    )
}

pub(crate) fn read_may_refuse(plan: &Plan, id: u32) -> bool {
    *checks(plan, id).read.get_or_init(|| check_read(plan, id))
}

fn check_read(plan: &Plan, id: u32) -> bool {
    let derive = &plan.derives[id as usize];
    let body = derive.body;
    let ops = crate::active::walk(plan, vec![body]);
    // Publication has already settled literal root values. They have no input
    // that could change their evaluation on the page.
    if derive.owner.is_none()
        && !derive.unsettled
        && ops
            .iter()
            .all(|i| i.op == Opcode::LoadDerive || literal_op(i.op))
    {
        return false;
    }
    let scalar = std::cell::OnceCell::new();
    let lower_scalar = || {
        scalar
            .get_or_init(|| crate::lowering::lower(plan, body))
            .as_ref()
    };
    string_checks(plan, body)
        || ops.iter().any(|i| match i.op {
            Opcode::Call => exact_plan::Stdlib::from_wire(i.args[0] as u8).is_some_and(|f| {
                match crate::expr::call_check(f) {
                    crate::expr::CallCheck::Total => false,
                    crate::expr::CallCheck::ListWork => lower_scalar().is_err(),
                    _ => true,
                }
            }),
            Opcode::Unwrap => true,
            Opcode::List => i.args[0] > 1,
            _ => false,
        })
        || crate::active::numeric(plan, derive.ty)
            && crate::resource::guarded(plan, Some(body))
            && lower_scalar().map_or(true, |lowered| !lowered.value.finite_by_construction())
}

// A direct length comparison with zero observes only whether the list is empty.
// Consume only the count and an optional zero. Neither reads another input.
pub(crate) fn count_input(
    ops: &mut std::iter::Peekable<impl Iterator<Item = Instruction>>,
) -> Option<bool> {
    let call = ops.next_if(|i| {
        i.op == Opcode::Call
            && matches!(
                Stdlib::from_wire(i.args[0] as u8),
                Some(Stdlib::Length | Stdlib::IsEmpty)
            )
    })?;
    Some(
        call.args[0] == Stdlib::IsEmpty as u64
            || ops
                .next_if(|i| i.op == Opcode::Number && i.number == 0.0)
                .is_some()
                && ops.peek().is_some_and(|i| {
                    matches!(i.op, Opcode::Gt | Opcode::Le | Opcode::Eq | Opcode::Ne)
                }),
    )
}

pub(crate) fn count_field(presence: bool) -> &'static str {
    if presence {
        "?.length>0"
    } else {
        "?.length"
    }
}

// A direct projection carries exactly the value read. Aliases and dynamic
// indexing retain their whole input; unioning both branches remains sound.
fn projected(ops: &[Instruction], mut value: String, collection: bool) -> String {
    let calls = |i: &Instruction, f: Stdlib| i.op == Opcode::Call && i.args[0] == f as u64;
    let mut reads = ops.iter().copied().peekable();
    if value == "nav" && reads.next_if(|i| calls(i, Stdlib::Top)).is_some() {
        value = "routeTop()".into();
    }
    while let Some(i) = reads.next_if(|i| i.op == Opcode::Field) {
        value.push_str(&format!("?.[{}]", i.args[0]));
    }
    if !collection {
        return value;
    }
    let stack = value == "nav" && reads.next_if(|i| calls(i, Stdlib::Stack)).is_some();
    let field = if let Some(presence) = count_input(&mut reads) {
        count_field(presence)
    } else if reads.next_if(|i| calls(i, Stdlib::First)).is_some() {
        "?.[0]"
    } else {
        let Some(i) = reads.next() else { return value };
        if i.op != Opcode::Number
            || i.number != f64::from(i.number as u32)
            || !reads.next().is_some_and(|op| calls(&op, Stdlib::At))
        {
            return value;
        }
        &format!("?.[{}]", i.number as u32)
    };
    if stack {
        value.push_str(".stack");
    }
    value.push_str(field);
    value
}

// An instance slot needs only the key to find its value. Row reads
// need the surrounding arrays on a joined release page.
fn needs_frames(plan: &Plan, body: Code) -> bool {
    plan.facts.development
        || plan.facts.test_hooks
        || !crate::routes::joined(plan)
        || effects(plan, body).frames
}

pub(crate) fn call(plan: &Plan, mut id: u32, scope: &Scope) -> Result<String, String> {
    // A settled root already answers for its own refusal. Stop at an
    // ownership boundary or an operation with a check of its own.
    if !plan.facts.development && !plan.facts.test_hooks && plan.router.is_none() {
        for _ in 0..plan.derives.len() {
            // Folded records can keep different fields for each derive.
            if plan.facts.tx_constant_derives.contains_key(&id) || !settled_root(plan, id as usize)
            {
                break;
            }
            let d = &plan.derives[id as usize];
            let Some((op, source)) = crate::bindings::stops::direct_read(plan, d.body) else {
                break;
            };
            let i = source as usize;
            match op {
                Opcode::LoadDerive if settled_root(plan, i) && plan.derives[i].ty == d.ty => {
                    id = source
                }
                Opcode::LoadSlot
                    if plan.slots[i].owner.is_none()
                        && plan.slots[i].ty == d.ty
                        && !candidate(plan, id) =>
                {
                    // An initializer can divide by a restored zero before any checked write.
                    if finite_writes::derive_checked(plan, d)
                        && !crate::resource::sources::constant(plan, &plan.slots[i])
                    {
                        break;
                    }
                    let index = slots(plan)
                        .binary_search(&source)
                        .map_err(|_| "derive slot")?;
                    return Ok(scope.slot(plan, source, index));
                }
                _ => break,
            }
        }
    }
    let d = &plan.derives[id as usize];
    if let Some(flat) = page_derive(plan, id as usize) {
        return Ok(format!("{}.value", field_view(flat)));
    }
    let owner = scope.owner(plan, d.owner)?;
    let functions = &plan.facts.derive_functions;
    if d.owner.is_none() {
        if let Some(lit) = plan.facts.tx_constant_derives.get(&id) {
            functions.borrow_mut().entry(id).or_insert_with(|| {
                DeriveEntry::Raw(
                    format!("const d{id}_v={lit};function d{id}(){{return d{id}_v;}}").into(),
                )
            });
            return Ok(format!("d{id}()"));
        }
    }
    let frames = d.owner.is_some() && needs_frames(plan, d.body);
    let local = d.owner.is_some() && (frames || effects(plan, d.body).instance);
    let mut key = if local { "k" } else { "''" };
    let args = if !frames {
        String::new()
    } else if crate::routes::joined(plan) {
        let offset = owner.frame_offset(plan, 0);
        // After dropping one row, all its siblings read the same inputs.
        // Use the enclosing key so removal retires the right cache entry.
        if scope.shift() == 0
            && owner.shift() == 1
            && scope.qualified_keys
            && scope.uses_route_frames(plan)
            && !plan.facts.development
            && !plan.facts.test_hooks
            && matches!(
                plan.type_(d.ty).kind,
                exact_plan::TypeKind::List | exact_plan::TypeKind::Record
            )
            && !effects(plan, d.body).instance
        {
            if let Some(row) = scope
                .frame_region(0)
                .filter(|&r| plan.region(r).kind == exact_plan::RegionKind::Each)
            {
                plan.facts.parent_keys.borrow_mut().insert(row);
                key = "items.parentKey??k";
            }
        }
        if owner.shift() != 0 && plan.facts.flat_view.get() {
            owner.record_inherited_rows(plan, d.body);
        }
        let slice = optional(offset != 0, || format!(".slice({offset})"));
        format!("items{slice}")
    } else {
        owner.values(plan).join(",")
    };
    // The plan interns bytecode. Two component labels that read only shared
    // state can use one reader, even when their components have different keys.
    if d.owner.is_some()
        && !local
        && matches!(
            plan.type_(d.ty).kind,
            exact_plan::TypeKind::Bool | exact_plan::TypeKind::String
        )
    {
        id = *plan
            .facts
            .shared_derives
            .borrow_mut()
            .entry((d.body, d.ty, d.unsettled))
            .or_insert(id);
    }
    if !functions.borrow().contains_key(&id) {
        if let Some(pending) = &scope.pending_derives {
            pending.borrow_mut().push_back(id);
        } else {
            define(plan, id)?;
        }
    }
    let callee = if let Some(capture) = &scope.derive_callees {
        let mut cap = capture.borrow_mut();
        if cap.self_id == id {
            cap.ambiguous = true;
            format!("d{id}")
        } else if let Some(pos) = cap.callees.iter().position(|&c| c == id) {
            format!("{CALLEE_MARK}{pos}{CALLEE_MARK}")
        } else {
            let pos = cap.callees.len();
            cap.callees.push(id);
            format!("{CALLEE_MARK}{pos}{CALLEE_MARK}")
        }
    } else {
        format!("d{id}")
    };
    Ok(format!(
        "{callee}({}{}{args})",
        key,
        if args.is_empty() { "" } else { "," }
    ))
}

/// Define only the deferred `pending` derives whose `d<id>(` call actually survived in `js`.
/// Derives queued during `expr::finite()` probing that were unfolded into static CSS or
/// discarded on probe fallback are dropped without lowering or entering `derive_functions`.
pub(crate) fn flush_pending_in_js(plan: &Plan, pending: &Pending, js: &str) -> Result<(), String> {
    let mut queued = pending.borrow_mut();
    if queued.is_empty() {
        return Ok(());
    }
    let mut retained = BTreeSet::new();
    let bytes = js.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'd' {
            let prev_ok = i == 0
                || !(bytes[i - 1].is_ascii_alphanumeric()
                    || matches!(bytes[i - 1], b'_' | b'$' | b'.'));
            if prev_ok {
                let mut j = i + 1;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if j > i + 1 && bytes.get(j) == Some(&b'(') {
                    if let Ok(id) = js[i + 1..j].parse::<u32>() {
                        retained.insert(id);
                    }
                }
                i = j;
                continue;
            }
        }
        i += 1;
    }
    let to_define: Vec<u32> = queued
        .drain(..)
        .filter(|id| retained.contains(id))
        .collect();
    drop(queued);
    for id in to_define {
        if !plan.facts.derive_functions.borrow().contains_key(&id) {
            define(plan, id)?;
        }
    }
    Ok(())
}

// A short scalar expression can cost less than comparing its enclosing list.
// An ordering can read two long strings unless one operand is numeric.
fn row_scalar(plan: &Plan, body: Code, remaining: &mut usize) -> bool {
    use Opcode::*;
    let mut numeric = false;
    instructions(plan.code(body)).all(|i| {
        if *remaining == 0 {
            return false;
        }
        *remaining -= 1;
        let i = i.unwrap();
        let cheap = match i.op {
            // A root slot has no instance to register or retire.
            LoadSlot => plan.slots[i.args[0] as usize].owner.is_none(),
            LoadItem | LoadIndex | Field | Bool | Number | Str | Not | BindLocal | LoadLocal
            | DropLocal | Jump | JumpIfFalse | Return => true,
            Lt | Gt | Le | Ge => numeric,
            LoadDerive => {
                let child = &plan.derives[i.args[0] as usize];
                child.owner.is_some()
                    && plan.type_(child.ty).kind == TypeKind::Bool
                    && row_scalar(plan, child.body, remaining)
            }
            _ => false,
        };
        numeric = matches!(i.op, Number | LoadIndex);
        cheap
    })
}

// Read a checked record in the body, where a refusal belongs. Caching
// one field separately would pull the record's dependencies all over again.
fn checked_field(plan: &Plan, body: Code) -> bool {
    let Some([read, field]) = crate::plan::pair(plan, body) else {
        return false;
    };
    read.op == Opcode::LoadDerive
        && field.op == Opcode::Field
        && plan.facts.derive_cache.get()
        && lazy_input(plan, read.args[0] as u32)
        && !effects(plan, body).instance
}

// A body needs only the names of its callees. Queue them in read order so
// lowering a dependency never nests another cached derive on the Rust stack.
fn define(plan: &Plan, root: u32) -> Result<(), String> {
    let pending = Pending::default();
    pending.borrow_mut().push_back(root);
    let mut definitions = BTreeMap::new();
    for id in std::iter::from_fn(|| pending.borrow_mut().pop_front()) {
        let std::collections::btree_map::Entry::Vacant(entry) = definitions.entry(id) else {
            continue;
        };
        let d = &plan.derives[id as usize];
        let joined = d.owner.is_some() && crate::routes::joined(plan);
        let thunk = crate::expr::capture_thunk(plan, d);
        let release_scalar = joined
            && !thunk
            && !plan.facts.development
            && !plan.facts.test_hooks
            && matches!(
                plan.type_(d.ty).kind,
                TypeKind::Bool | TypeKind::String | TypeKind::Number
            );
        let field = release_scalar && checked_field(plan, d.body);
        let mut declared = Scope::at_arm(plan, d.owner);
        declared.turns = true;
        declared.shares_fns = true;
        declared.pending_derives = Some(pending.clone());
        // A cached root can be reached first by either a view or a request.
        declared.page = d.owner.is_none() && !plan.resource_pages.is_empty();
        // A single field has no second operand to order against its source.
        declared.ordered = !field
            && (string_checks(plan, d.body)
                || instructions(plan.code(d.body)).any(|i| {
                    i.is_ok_and(|i| {
                        i.op == Opcode::LoadDerive && lazy_input(plan, i.args[0] as u32)
                    })
                }));
        let callee_cap = std::rc::Rc::new(std::cell::RefCell::new(CalleeCapture {
            self_id: id,
            ambiguous: false,
            callees: Vec::new(),
            route_slots: Vec::new(),
        }));
        declared.derive_callees = Some(callee_cap.clone());
        let body_template = crate::expr::lower(plan, d.body, &declared)?;
        // A literal has no input that could change it. Development still counts its evaluation.
        let literal = !plan.facts.development
            && !d.unsettled
            && instructions(plan.code(d.body))
                .map(Result::unwrap)
                .all(|i| literal_op(i.op) && !matches!(i.op, Opcode::List | Opcode::Record));
        let frames = d.owner.is_some() && needs_frames(plan, d.body);
        let params = optional(frames, || {
            crate::shapes::environment(plan, &declared).join(",")
        });
        let comma = if params.is_empty() { "" } else { "," };
        // A row projection and its negation each depend on just one value.
        let mut ops = instructions(plan.code(d.body)).map(Result::unwrap);
        let direct = joined
            && !thunk
            && ops.next().is_some_and(|op| match op.op {
                Opcode::LoadItem | Opcode::LoadIndex => true,
                Opcode::LoadDerive => {
                    page_derive(plan, op.args[0] as usize).is_none()
                        && !lazy_input(plan, op.args[0] as u32)
                }
                _ => false,
            })
            && ops.all(|op| matches!(op.op, Opcode::Field | Opcode::Not | Opcode::Return));
        let scalar = release_scalar && (field || direct || row_scalar(plan, d.body, &mut 64));
        if literal || scalar {
            let cap = callee_cap.borrow();
            let mut body = instantiate_callees(&body_template, &cap.callees, &cap.route_slots);
            if scalar {
                finite_writes::finish_derive(plan, id, &mut body, true);
            }
            let mut definition = format!("function d{id}(k{comma}{params}){{");
            definition.push_if(joined && frames, "const v=items[0];");
            definition.push_str(&format!("return {body};}}"));
            entry.insert(DeriveEntry::Raw(definition.into()));
            continue;
        }
        let deps_template = if direct {
            "[$input]".to_owned()
        } else {
            crate::shapes::inputs(plan, &declared, inputs(plan, d.body, &declared)?)
        };
        // Record `routeLocal` declarations in exact emission order (reusing `callee_cap.route_slots`).
        let mut route_slot_decls = Vec::new();
        if !direct {
            for slot in crate::active::access(plan, d.body, Opcode::LoadSlot) {
                if plan.instance_value(slot) {
                    if let Ok(i) = slots(plan).binary_search(&slot) {
                        let mut cap = callee_cap.borrow_mut();
                        let pos =
                            cap.route_slots
                                .iter()
                                .position(|&s| s == i)
                                .unwrap_or_else(|| {
                                    let p = cap.route_slots.len();
                                    cap.route_slots.push(i);
                                    p
                                });
                        route_slot_decls.push(pos);
                    }
                }
            }
        }
        let list_steps = crate::expr::Helper::ListSteps.needed(plan);
        let nested = mapped_groups(plan, d);
        let cap = callee_cap.borrow();
        if !cap.ambiguous {
            let check_fn = finite_writes::derive_check_fn(plan, id, true);
            entry.insert(DeriveEntry::Structured(std::sync::Arc::new(
                StructuredDerive {
                    params: params.into_boxed_str(),
                    joined_frames: joined && frames,
                    direct,
                    unsettled: d.unsettled,
                    list_steps,
                    nested,
                    development: plan.facts.development,
                    check_fn,
                    label: crate::resource::quote(plan.str(d.name)).into_boxed_str(),
                    deps_template: deps_template.into_boxed_str(),
                    body_template: body_template.into_boxed_str(),
                    callees: cap.callees.as_slice().into(),
                    route_slots: cap.route_slots.as_slice().into(),
                    route_slot_decls: route_slot_decls.into_boxed_slice(),
                },
            )));
        } else {
            let mut body = instantiate_callees(&body_template, &cap.callees, &cap.route_slots);
            let deps = instantiate_callees(&deps_template, &cap.callees, &cap.route_slots);
            let mut definition = format!("function d{id}(k{comma}{params}){{");
            definition.push_if(joined && frames, "const v=items[0];");
            if direct {
                definition.push_str(&format!("const $input={body};"));
                body = "$input".into();
            } else {
                for pos in route_slot_decls {
                    let i = cap.route_slots[pos];
                    definition.push_str(&format!("const s{i}=routeLocal({i},k).value;"));
                }
            }
            finite_writes::finish_derive(plan, id, &mut body, true);
            let nested_arg = if nested { ",1" } else { "" };
            let close = if list_steps {
                definition.push_str(&format!("return $derive('{id}|'+k,{},$run=>", d.unsettled));
                body = format!("$run(()=>{body})");
                ")"
            } else {
                definition.push_str("return ");
                ""
            };
            definition.push_str(&format!(
                "derived({id},k,{deps},()=>{body}{nested_arg}){close};}}"
            ));
            entry.insert(DeriveEntry::Raw(definition.into()));
        }
    }
    // A failed probe must not leave a cached caller with a missing dependency.
    plan.facts.derive_functions.borrow_mut().extend(definitions);
    Ok(())
}

/// Emit a specialized, zero-spread, zero-row-array flat-stride table factory `$dt{p}_{e}`.
/// `param_arity`: number of user params after `k` (0 for `(k)`, 1 for `(k,items)`, etc.).
/// `extra_arity`: number of per-instance metadata args after `id` (label + callees + route_slots).
fn write_dt_helper(param_arity: usize, extra_arity: usize, out: &mut String) {
    use std::fmt::Write;
    let stride = 1 + extra_arity;
    let _ = write!(
        out,
        "function $dt{param_arity}_{extra_arity}(f,r){{const o=[];for(let i=0;i<r.length;i+={stride}){{const x0=r[i]"
    );
    for j in 1..stride {
        let _ = write!(out, ",x{j}=r[i+{j}]");
    }
    out.push_str(";o.push($D[x0]=(k");
    for p in 0..param_arity {
        let _ = write!(out, ",p{p}");
    }
    out.push_str(")=>f(x0,k");
    for p in 0..param_arity {
        let _ = write!(out, ",p{p}");
    }
    for j in 1..stride {
        let _ = write!(out, ",x{j}");
    }
    out.push_str("));}return o;}");
}

fn dt_helper_len(param_arity: usize, extra_arity: usize) -> usize {
    let mut s = String::new();
    write_dt_helper(param_arity, extra_arity, &mut s);
    s.len()
}

fn scan_derive_refs(script: &str, entries: &BTreeMap<u32, DeriveEntry>, out: &mut BTreeSet<u32>) {
    let bytes = script.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'd' {
            let prev_ok = i == 0
                || !(bytes[i - 1].is_ascii_alphanumeric()
                    || matches!(bytes[i - 1], b'_' | b'$' | b'.'));
            if prev_ok {
                let mut j = i + 1;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                let next_ok = j > i + 1
                    && (j == bytes.len()
                        || !(bytes[j].is_ascii_alphanumeric() || matches!(bytes[j], b'_' | b'$')));
                if next_ok {
                    if let Ok(id) = script[i + 1..j].parse::<u32>() {
                        if entries.contains_key(&id) {
                            out.insert(id);
                        }
                    }
                }
                i = j;
                continue;
            }
        }
        i += 1;
    }
    let needle = "deriveCache.get(";
    let mut pos = 0;
    while let Some(rel) = script[pos..].find(needle) {
        let mut k = pos + rel + needle.len();
        if matches!(bytes.get(k), Some(b'\'' | b'"')) {
            k += 1;
        }
        let start = k;
        while k < bytes.len() && bytes[k].is_ascii_digit() {
            k += 1;
        }
        if k > start {
            if let Ok(id) = script[start..k].parse::<u32>() {
                if entries.contains_key(&id) {
                    out.insert(id);
                }
            }
        }
        pos = k;
    }
}

fn reachable_derives(entries: &BTreeMap<u32, DeriveEntry>, root_scripts: &[&str]) -> BTreeSet<u32> {
    let mut live = BTreeSet::new();
    for &s in root_scripts {
        scan_derive_refs(s, entries, &mut live);
    }
    let mut queue: VecDeque<u32> = live.iter().copied().collect();
    while let Some(id) = queue.pop_front() {
        let Some(entry) = entries.get(&id) else {
            continue;
        };
        match entry {
            DeriveEntry::Structured(t) => {
                for &c in t.callees.iter() {
                    if entries.contains_key(&c) && live.insert(c) {
                        queue.push_back(c);
                    }
                }
                let mut found = BTreeSet::new();
                scan_derive_refs(&t.body_template, entries, &mut found);
                scan_derive_refs(&t.deps_template, entries, &mut found);
                for c in found {
                    if c != id && live.insert(c) {
                        queue.push_back(c);
                    }
                }
            }
            DeriveEntry::Raw(s) => {
                let mut found = BTreeSet::new();
                scan_derive_refs(s, entries, &mut found);
                for c in found {
                    if c != id && live.insert(c) {
                        queue.push_back(c);
                    }
                }
            }
        }
    }
    live
}

pub(crate) fn emit_definitions(plan: &Plan) -> String {
    emit_definitions_filtered(plan, None)
}

pub(crate) fn emit_reachable_definitions(plan: &Plan, root_scripts: &[&str]) -> String {
    if root_scripts.is_empty() || plan.facts.tx_split {
        return emit_definitions_filtered(plan, None);
    }
    let live = reachable_derives(&plan.facts.derive_functions.borrow(), root_scripts);
    emit_definitions_filtered(plan, Some(&live))
}

fn dt_table_len(
    ids: &[u32],
    entries: &BTreeMap<u32, DeriveEntry>,
    tpl_idx: usize,
    param_arity: usize,
    extra_arity: usize,
    label_prefix: Option<&str>,
    tabled_ids: &BTreeSet<u32>,
) -> usize {
    let mut len = "var []=$dt_($df,[]);".len()
        + digits_len(param_arity)
        + digits_len(extra_arity)
        + digits_len(tpl_idx);
    for (idx, &id) in ids.iter().enumerate() {
        let DeriveEntry::Structured(t) = &entries[&id] else {
            unreachable!()
        };
        if idx > 0 {
            len += 2;
        }
        len += 1 + digits_len(id as usize);
        len += digits_len(id as usize);
        if t.check_fn.is_some() {
            len += 1 + t.label_arg(label_prefix).len();
        }
        for &c in t.callees.iter() {
            len += StructuredDerive::callee_arg_len(c, tabled_ids);
        }
        for &s in t.route_slots.iter() {
            len += 1 + digits_len(s);
        }
    }
    len
}

fn compute_callee_modes(
    ids: &[u32],
    callee_count: usize,
    entries: &BTreeMap<u32, DeriveEntry>,
    tabled_ids: &BTreeSet<u32>,
) -> Vec<CalleeMode> {
    (0..callee_count)
        .map(|slot| {
            let mut any_tabled = false;
            let mut any_raw = false;
            for &id in ids {
                let DeriveEntry::Structured(t) = &entries[&id] else {
                    unreachable!()
                };
                if tabled_ids.contains(&t.callees[slot]) {
                    any_tabled = true;
                } else {
                    any_raw = true;
                }
            }
            match (any_tabled, any_raw) {
                (false, _) => CalleeMode::AllRaw,
                (true, false) => CalleeMode::AllFactored,
                (true, true) => CalleeMode::Mixed,
            }
        })
        .collect()
}

fn emit_definitions_filtered(plan: &Plan, live: Option<&BTreeSet<u32>>) -> String {
    use std::fmt::Write;
    let entries = plan.facts.derive_functions.borrow();
    type Key<'a> = (
        &'a str,
        bool,
        bool,
        bool,
        bool,
        bool,
        bool,
        Option<&'static str>,
        &'a str,
        &'a str,
        usize,
        usize,
        &'a [usize],
    );
    let mut groups: HashMap<Key<'_>, Vec<u32>> = HashMap::with_capacity(entries.len() / 4);
    for (&id, entry) in entries.iter() {
        if live.is_some_and(|set| !set.contains(&id)) {
            continue;
        }
        if let DeriveEntry::Structured(t) = entry {
            let key: Key<'_> = (
                &t.params,
                t.joined_frames,
                t.direct,
                t.unsettled,
                t.list_steps,
                t.nested,
                t.development,
                t.check_fn,
                &t.deps_template,
                &t.body_template,
                t.callees.len(),
                t.route_slots.len(),
                &t.route_slot_decls,
            );
            groups.entry(key).or_default().push(id);
        }
    }
    let mut multi: Vec<Vec<u32>> = groups.into_values().filter(|ids| ids.len() >= 2).collect();
    multi.sort_unstable_by_key(|ids| ids[0]);

    struct FactoredGroup<'a> {
        tpl_idx: usize,
        ids: Vec<u32>,
        raw_bytes: usize,
        label_prefix: Option<&'a str>,
        use_table: bool,
        param_arity: usize,
        extra_arity: usize,
        callee_modes: Vec<CalleeMode>,
    }

    let empty_tabled = BTreeSet::new();
    let mut selected: Vec<FactoredGroup<'_>> = Vec::new();
    for ids in multi {
        let DeriveEntry::Structured(first) = &entries[&ids[0]] else {
            continue;
        };
        let label_prefix = if first.check_fn.is_some() {
            split_numeric_label(&first.label).and_then(|(pfx, _)| {
                ids.iter()
                    .all(|&id| match &entries[&id] {
                        DeriveEntry::Structured(t) => {
                            split_numeric_label(&t.label).is_some_and(|(p, _)| p == pfx)
                        }
                        DeriveEntry::Raw(_) => false,
                    })
                    .then_some(pfx)
            })
        } else {
            None
        };
        let raw_bytes: usize = ids.iter().map(|&id| entries[&id].raw_len(id)).sum();
        let param_arity = if first.params.is_empty() {
            0
        } else {
            first.params.split(',').count()
        };
        let extra_arity = first.extra_arg_count();
        let can_table = param_arity <= 2 && extra_arity <= 6 && ids.len() >= 2;
        let ti = selected.len();
        let raw_modes = vec![CalleeMode::AllRaw; first.callees.len()];
        let tpl_bytes = first.template_len(ti, label_prefix, &raw_modes);
        let wrap_bytes: usize = ids
            .iter()
            .map(|&id| match &entries[&id] {
                DeriveEntry::Structured(t) => t.wrapper_len(id, ti, label_prefix, &empty_tabled),
                DeriveEntry::Raw(_) => unreachable!(),
            })
            .sum();
        let dt_bytes = if can_table {
            dt_table_len(
                &ids,
                &entries,
                ti,
                param_arity,
                extra_arity,
                label_prefix,
                &empty_tabled,
            )
        } else {
            usize::MAX
        };
        if tpl_bytes + wrap_bytes.min(dt_bytes) >= raw_bytes {
            continue;
        }
        selected.push(FactoredGroup {
            tpl_idx: ti,
            ids,
            raw_bytes,
            label_prefix,
            use_table: dt_bytes < wrap_bytes,
            param_arity,
            extra_arity,
            callee_modes: raw_modes,
        });
    }

    // Monotonic fixed-point pass: groups only transition `tabled -> unbatched -> raw`.
    let mut tabled_ids: BTreeSet<u32> = BTreeSet::new();
    loop {
        for (ti, g) in selected.iter_mut().enumerate() {
            g.tpl_idx = ti;
        }
        tabled_ids.clear();
        for g in &selected {
            if g.use_table {
                tabled_ids.extend(g.ids.iter().copied());
            }
        }
        let mut changed = false;
        let mut save_by_arity: HashMap<(usize, usize), usize> = HashMap::new();
        for g in &mut selected {
            let DeriveEntry::Structured(first) = &entries[&g.ids[0]] else {
                unreachable!()
            };
            g.callee_modes =
                compute_callee_modes(&g.ids, first.callees.len(), &entries, &tabled_ids);
            if g.use_table {
                let wrap_bytes: usize = g
                    .ids
                    .iter()
                    .map(|&id| match &entries[&id] {
                        DeriveEntry::Structured(t) => {
                            t.wrapper_len(id, g.tpl_idx, g.label_prefix, &tabled_ids)
                        }
                        DeriveEntry::Raw(_) => unreachable!(),
                    })
                    .sum();
                let dt_bytes = dt_table_len(
                    &g.ids,
                    &entries,
                    g.tpl_idx,
                    g.param_arity,
                    g.extra_arity,
                    g.label_prefix,
                    &tabled_ids,
                );
                if dt_bytes >= wrap_bytes {
                    g.use_table = false;
                    changed = true;
                } else {
                    *save_by_arity
                        .entry((g.param_arity, g.extra_arity))
                        .or_insert(0) += wrap_bytes - dt_bytes;
                }
            }
        }
        let mut net_after_helpers = 0usize;
        for (&(pa, ea), &saved) in &save_by_arity {
            let h = dt_helper_len(pa, ea);
            if saved > h {
                net_after_helpers += saved - h;
            }
        }
        let disable_all_tables = net_after_helpers <= "const $D={};".len();
        for g in &mut selected {
            if g.use_table {
                let arity = (g.param_arity, g.extra_arity);
                if disable_all_tables
                    || save_by_arity.get(&arity).copied().unwrap_or(0)
                        <= dt_helper_len(arity.0, arity.1)
                {
                    g.use_table = false;
                    changed = true;
                }
            }
        }
        if changed {
            continue;
        }
        let before = selected.len();
        selected.retain(|g| {
            let DeriveEntry::Structured(first) = &entries[&g.ids[0]] else {
                unreachable!()
            };
            let tpl_bytes = first.template_len(g.tpl_idx, g.label_prefix, &g.callee_modes);
            let emit_bytes = if g.use_table {
                dt_table_len(
                    &g.ids,
                    &entries,
                    g.tpl_idx,
                    g.param_arity,
                    g.extra_arity,
                    g.label_prefix,
                    &tabled_ids,
                )
            } else {
                g.ids
                    .iter()
                    .map(|&id| match &entries[&id] {
                        DeriveEntry::Structured(t) => {
                            t.wrapper_len(id, g.tpl_idx, g.label_prefix, &tabled_ids)
                        }
                        DeriveEntry::Raw(_) => unreachable!(),
                    })
                    .sum()
            };
            tpl_bytes + emit_bytes < g.raw_bytes
        });
        if selected.len() == before {
            break;
        }
    }

    let mut needed_helpers: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut wrapper_lookup: HashMap<u32, (usize, bool)> = HashMap::new();
    for (gi, g) in selected.iter().enumerate() {
        if g.use_table {
            needed_helpers.insert((g.param_arity, g.extra_arity));
        }
        for (i, &id) in g.ids.iter().enumerate() {
            wrapper_lookup.insert(id, (gi, i == 0));
        }
    }

    let mut predicted_len = if needed_helpers.is_empty() {
        0
    } else {
        "const $D={};".len()
            + needed_helpers
                .iter()
                .map(|&(pa, ea)| dt_helper_len(pa, ea))
                .sum::<usize>()
    };
    for (&id, entry) in entries.iter() {
        if live.is_some_and(|set| !set.contains(&id)) {
            continue;
        }
        if let Some(&(gi, is_first)) = wrapper_lookup.get(&id) {
            let g = &selected[gi];
            let DeriveEntry::Structured(t) = entry else {
                unreachable!()
            };
            if is_first {
                predicted_len += t.template_len(g.tpl_idx, g.label_prefix, &g.callee_modes);
                if g.use_table {
                    predicted_len += dt_table_len(
                        &g.ids,
                        &entries,
                        g.tpl_idx,
                        g.param_arity,
                        g.extra_arity,
                        g.label_prefix,
                        &tabled_ids,
                    );
                } else {
                    predicted_len += t.wrapper_len(id, g.tpl_idx, g.label_prefix, &tabled_ids);
                }
            } else if !g.use_table {
                predicted_len += t.wrapper_len(id, g.tpl_idx, g.label_prefix, &tabled_ids);
            }
        } else {
            predicted_len += entry.raw_len(id);
        }
    }

    let mut out = String::with_capacity(predicted_len);
    if !needed_helpers.is_empty() {
        out.push_str("const $D={};");
        for &(pa, ea) in &needed_helpers {
            write_dt_helper(pa, ea, &mut out);
        }
    }
    for (&id, entry) in entries.iter() {
        if live.is_some_and(|set| !set.contains(&id)) {
            continue;
        }
        if let Some(&(gi, is_first)) = wrapper_lookup.get(&id) {
            let g = &selected[gi];
            let DeriveEntry::Structured(t) = entry else {
                unreachable!()
            };
            if is_first {
                t.write_template(g.tpl_idx, g.label_prefix, &g.callee_modes, &mut out);
                if g.use_table {
                    out.push_str("var [");
                    for (idx, &mid) in g.ids.iter().enumerate() {
                        if idx > 0 {
                            out.push(',');
                        }
                        let _ = write!(out, "d{mid}");
                    }
                    let _ = write!(
                        out,
                        "]=$dt{}_{}($df{},[",
                        g.param_arity, g.extra_arity, g.tpl_idx
                    );
                    for (idx, &mid) in g.ids.iter().enumerate() {
                        if idx > 0 {
                            out.push(',');
                        }
                        let DeriveEntry::Structured(mt) = &entries[&mid] else {
                            unreachable!()
                        };
                        let _ = write!(out, "{mid}");
                        if mt.check_fn.is_some() {
                            out.push(',');
                            out.push_str(mt.label_arg(g.label_prefix));
                        }
                        for &c in mt.callees.iter() {
                            StructuredDerive::write_callee_arg(c, &tabled_ids, &mut out);
                        }
                        for &s in mt.route_slots.iter() {
                            let _ = write!(out, ",{s}");
                        }
                    }
                    out.push_str("]);");
                } else {
                    t.write_wrapper(id, g.tpl_idx, g.label_prefix, &tabled_ids, &mut out);
                }
            } else if !g.use_table {
                t.write_wrapper(id, g.tpl_idx, g.label_prefix, &tabled_ids, &mut out);
            }
        } else {
            entry.write_raw(id, &mut out);
        }
    }
    debug_assert_eq!(
        out.len(),
        predicted_len,
        "derive emit_definitions byte-length accounting drift"
    );
    out
}

// A trusted browser source runs after commit. Its prior reply may feed a
// different read on the next turn. Only cut those edges if the full graph
// cycles. Pending flags, joins, pages and derive edges still impose order.
pub(crate) fn reply_order(plan: &Plan, resources: bool) -> Result<Vec<usize>, &'static str> {
    let order = if resources {
        exact_core_engine::resource_evaluation_order(plan)
    } else {
        exact_core_engine::derive_evaluation_order(plan)
    };
    if !matches!(order, Err("derives.cycle")) || !plan.facts.app_module.has_owned_sources() {
        return order;
    }
    let n = plan.derives.len();
    let ready = exact_core_engine::deferred_evaluation_order(plan, |i| {
        crate::app_data::esm::resource(plan, &plan.resources[i])
    })?;
    Ok(ready
        .into_iter()
        .filter_map(|i| {
            if resources {
                i.checked_sub(n)
            } else {
                (i < n).then_some(i)
            }
        })
        .collect())
}

// A root that can refuse must settle before the view, even if no binding reads it.
pub(crate) fn validation(plan: &Plan) -> Result<(String, String, String), String> {
    let mut eager = Vec::new();
    let mut boot = String::new();
    let mut boot_ranges = false;
    let mut ranges = BTreeMap::<usize, Vec<usize>>::new();
    // Validation keys are settlement ranks; dN and work counters still use authored IDs.
    let ids = reply_order(plan, false)?;
    for (rank, &id) in ids.iter().enumerate() {
        let derive = &plan.derives[id];
        // An assertion can still read the derive after its last view unmounts.
        let observed = plan.facts.test_hooks && settled_root(plan, id);
        if !observed && !candidate(plan, id as u32) {
            continue;
        }
        if !observed && indexed_range(plan, derive) {
            let initial = range_may_refuse(plan, derive.body, std::iter::empty());
            let deps = dependencies(plan, derive.body);
            let mut edits = deps.intersection(crate::active::writable(plan)).peekable();
            if initial || edits.peek().is_some() {
                crate::expr::Helper::RangeLimit.require(plan);
                let invoke = call(plan, id as u32, &Scope::default())?;
                if initial {
                    boot_ranges = true;
                    boot.push_str(&format!("{invoke};"));
                }
                for slot in edits {
                    let index = slots(plan).binary_search(slot).map_err(|_| "derive slot")?;
                    ranges.entry(index).or_default().push(rank);
                }
            }
        } else if observed || active_on_route(plan, id as u32) {
            if standalone(plan) && range_may_refuse(plan, derive.body, action_bodies(plan)) {
                crate::expr::Helper::RangeLimit.require(plan);
            }
            let invoke = call(plan, id as u32, &Scope::default())?;
            boot.push_str(&format!("{invoke};"));
            eager.push(rank);
        }
    }
    if !boot_ranges {
        boot.clear();
    }
    if ranges.is_empty() {
        let checks = eager
            .iter()
            .map(|&rank| format!("d{}('');", ids[rank]))
            .collect();
        return Ok((String::new(), checks, boot));
    }
    let row = ranges
        .iter()
        .map(|(i, ranks)| format!("{i}:{}", serde_json::to_string(ranks).unwrap()))
        .collect::<Vec<_>>()
        .join(",");
    let functions = ranges
        .values()
        .flatten()
        .chain(&eager)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|&rank| format!("{rank}:d{}", ids[rank]))
        .collect::<Vec<_>>()
        .join(",");
    let (edge, visit, order) = if plan.facts.development {
        (
            "$work.rangeEdges=($work.rangeEdges||0)+1;",
            "$work.rangeChecks=($work.rangeChecks||0)+1;",
            "(a,b)=>{$work.rangeOrder=($work.rangeOrder||0)+1;return a-b}",
        )
    } else {
        ("", "", "(a,b)=>a-b")
    };
    let eager = serde_json::to_string(&eager).unwrap();
    let lookup = format!(
        "const ranges={{{row}}},validators={{{functions}}};function validateRanges(){{const checks=new Set({eager});for(const i of new Set(edits.map(e=>e[0])))for(const d of ranges[i]??[]){{{edge}checks.add(d);}}for(const d of [...checks].sort({order})){{{visit}validators[d]('');}}}}"
    );
    Ok((lookup, "validateRanges();".into(), boot))
}

pub(crate) fn dependencies(plan: &Plan, body: Code) -> BTreeSet<u32> {
    crate::active::access(plan, body, Opcode::LoadSlot)
}

fn standalone(plan: &Plan) -> bool {
    plan.router.is_none()
        && plan.facts.route_arms.is_none()
        && plan.facts.cold_region.is_none()
        && plan.resources.is_empty()
        && plan.mutations.is_empty()
        && plan.timers.is_empty()
}

pub(crate) fn needs_transaction(plan: &Plan) -> bool {
    standalone(plan)
        && *plan.facts.derive_transaction.get_or_init(|| {
            plan.derives.iter().any(|d| {
                d.owner.is_none()
                    && !d.unsettled
                    && (crate::active::depends(plan, d.body)
                        || range_may_refuse(plan, d.body, std::iter::empty()))
                    && (crate::active::numeric(plan, d.ty)
                        && crate::resource::guarded(plan, Some(d.body))
                        || string_checks(plan, d.body)
                        || range_may_refuse(plan, d.body, action_bodies(plan)))
                    && crate::lowering::lower(plan, d.body).is_err()
            })
        })
}

fn action_bodies<'a>(plan: &'a Plan) -> impl Iterator<Item = Code> + 'a {
    plan.view_handlers().map(|h| plan.action(h.action).body)
}

fn indexed_range(plan: &Plan, d: &exact_plan::DerivesRow) -> bool {
    standalone(plan)
        && !crate::resource::guarded(plan, Some(d.body))
        && range_may_refuse(plan, d.body, action_bodies(plan))
}

/// True when validation root `id` is provably invariant on the currently selected route.
pub(crate) fn validator_disjoint_on_route(plan: &Plan, id: u32) -> bool {
    use crate::active;
    !plan.any_instruction(vec![plan.derives[id as usize].body], |i| match i.op {
        Opcode::LoadSlot => {
            let slot = i.args[0] as u32;
            let writes = plan.facts.validation_writes.get_or_init(|| {
                active::stores(plan, crate::regions::codes_with_timer_actions(plan), true)
            });
            plan.router.is_some_and(|r| r.0 == slot) || writes.contains(&slot)
        }
        Opcode::Call => Stdlib::from_wire(i.args[0] as u8).is_some_and(active::reads_host_or_url),
        op => active::reads_request_state(op),
    })
}

/// Validation roots active on the currently selected route (`plan.facts.route_arms`).
pub(crate) fn route_validators(plan: &Plan) -> Vec<u32> {
    (0..plan.derives.len() as u32)
        .filter(|&id| candidate(plan, id) && !validator_disjoint_on_route(plan, id))
        .collect()
}

// Root refusal checks have run before view preparation, so their equal values
// can cut off an enclosing subtree without entering its retained instances.
pub(crate) fn validates(plan: &Plan, id: u32) -> bool {
    let d = &plan.derives[id as usize];
    if !candidate(plan, id) {
        return false;
    }
    if indexed_range(plan, d) {
        return crate::active::depends(plan, d.body);
    }
    active_on_route(plan, id)
}

fn active_on_route(plan: &Plan, id: u32) -> bool {
    if plan.facts.route_arms.is_none() {
        return true;
    }
    if plan.facts.tx_split {
        return !validator_disjoint_on_route(plan, id);
    }
    crate::active::depends_on_route(plan, plan.derives[id as usize].body)
}

// The page transaction validates a projected list before exposing its new version.
fn settled_root(plan: &Plan, id: usize) -> bool {
    let d = &plan.derives[id];
    d.owner.is_none() && !d.unsettled && page_derive(plan, id).is_none()
}

// Skip a reader only when its checks belong to settled inputs. An input
// evaluated at the read can still refuse here.
pub(crate) fn may_need_root_guard(plan: &Plan, id: usize) -> bool {
    use Opcode::{Call, Field, LoadDerive};
    if !settled_root(plan, id) {
        return false;
    }
    let d = &plan.derives[id];
    let numeric = crate::active::numeric(plan, d.ty);
    let reads_item = |id| matches!(Stdlib::from_wire(id), Some(Stdlib::First | Stdlib::At));
    let mut inherited = false;
    for i in instructions(plan.code(d.body)).map(Result::unwrap) {
        match i.op {
            LoadDerive if settled_root(plan, i.args[0] as usize) => inherited = true,
            LoadDerive => return true,
            // A container's finite check does not inspect the numbers inside it.
            Field if numeric => return true,
            Call if numeric && reads_item(i.args[0] as u8) => return true,
            _ if arithmetic(&i) || crate::expr::can_refuse(plan, &i) => return true,
            _ => {}
        }
    }
    !inherited
}

pub(crate) fn may_be_nonfinite(f: Stdlib) -> bool {
    use Stdlib::*;
    matches!(f, Sqrt | Exp | Log | Pow | Sum)
}

pub(crate) fn arithmetic(i: &Instruction) -> bool {
    use Opcode::*;
    matches!(i.op, Add | Sub | Mul | Div | Rem | CallFn)
        || i.op == Call && Stdlib::from_wire(i.args[0] as u8).is_some_and(may_be_nonfinite)
}

fn candidate(plan: &Plan, id: u32) -> bool {
    let index = id as usize;
    *checks(plan, id).candidate.get_or_init(|| {
        may_need_root_guard(plan, index) && validation_candidate(plan, plan.derives[index].body)
    })
}

/// Reachable reads and refusal triggers. Route decisions stay with the caller.
#[derive(Default, Copy, Clone)]
pub(crate) struct Effects {
    frames: bool,
    instance: bool,
    pub nonliteral: bool,
    pub arithmetic: bool,
    pub resource: bool,
    pub concat: bool,
    /// A call whose text can be longer than its operands.
    pub lengthens: bool,
    pub range: bool,
    pub to_fixed: bool,
}

pub(crate) fn effects(plan: &Plan, code: Code) -> Effects {
    let mut cache = plan.facts.effects.borrow_mut();
    *cache.entry(code).or_insert_with(|| summarize(plan, code))
}

fn summarize(plan: &Plan, code: Code) -> Effects {
    let mut e = Effects::default();
    for i in crate::active::walk(plan, vec![code]) {
        if literal_op(i.op) {
            continue;
        }
        e.nonliteral = true;
        match i.op {
            _ if arithmetic(&i) => e.arithmetic = true,
            Opcode::LoadItem | Opcode::LoadIndex | Opcode::LoadBound => e.frames = true,
            Opcode::LoadParam | Opcode::NativeProps => {
                e.frames = true;
                e.instance = true;
            }
            Opcode::LoadSlot => e.instance |= plan.slots[i.args[0] as usize].owner.is_some(),
            Opcode::Concat => e.concat = true,
            Opcode::Call => match Stdlib::from_wire(i.args[0] as u8) {
                Some(Stdlib::PerformanceNow) => {
                    e.frames = true;
                    e.instance = true;
                }
                Some(Stdlib::Range) => e.range = true,
                Some(Stdlib::ToFixed) => e.to_fixed = true,
                Some(f) => e.lengthens |= stdlib_checks_string_extent(f),
                None => (),
            },
            op => e.resource |= crate::active::uses_resource(op),
        }
    }
    e
}

pub(crate) fn string_checks(plan: &Plan, body: Code) -> bool {
    let e = effects(plan, body);
    e.lengthens
        || e.concat
            && crate::lowering::lower(plan, body).map_or(true, |body| !body.checks.is_empty())
}

pub(crate) fn validation_candidate(plan: &Plan, body: Code) -> bool {
    let e = effects(plan, body);
    string_checks(plan, body) || e.arithmetic || e.range || e.to_fixed
}

pub(crate) fn scalar_may_refuse(
    plan: &Plan,
    body: Code,
    actions: impl Iterator<Item = Code>,
) -> bool {
    string_checks(plan, body)
        || crate::resource::guarded(plan, Some(body))
        || range_may_refuse(plan, body, actions)
}

fn range_may_refuse(plan: &Plan, body: Code, actions: impl Iterator<Item = Code>) -> bool {
    if !effects(plan, body).range {
        return false;
    }
    // Contract bounds toFixed's digits at admission. A range count can still
    // trap unless its operand and every possible writer stay within the VM bound.
    let ops = crate::active::walk(plan, vec![body]);
    let is_range = |op: &exact_plan::bytecode::Instruction| {
        op.op == Opcode::Call && op.args[0] == exact_plan::Stdlib::Range as u64
    };
    let mut ranges = ops.iter().enumerate().filter(|(_, op)| is_range(op));
    let Some((at, _)) = ranges.next() else {
        return false;
    };
    if ranges.next().is_some()
        || ops.iter().any(|op| {
            use Opcode::*;
            match op.op {
                Call => !is_range(op) && op.args[0] != exact_plan::Stdlib::Length as u64,
                Number | LoadSlot | LoadDerive | Field | Return => false,
                _ => true,
            }
        })
    {
        return true;
    }
    let Some(count) = ops[..at].last() else {
        return true;
    };
    if count.op != Opcode::LoadSlot {
        return !range_literal(count);
    }
    let slot = count.args[0];
    let mut initial = instructions(plan.code(plan.slots[slot as usize].init));
    let known = initial
        .next()
        .is_some_and(|op| op.is_ok_and(|op| range_literal(&op)))
        && initial.all(|op| op.is_ok_and(|op| op.op == Opcode::Return));
    !known
        || actions
            .into_iter()
            .any(|action| !bounded_range_writes(plan, action, slot))
}

fn range_literal(op: &exact_plan::bytecode::Instruction) -> bool {
    op.op == Opcode::Number
        && op.number.fract() == 0.0
        && (0.0..=f64::from(exact_plan::bytecode::MAX_LIST_STEPS)).contains(&op.number)
}

fn bounded_range_writes(plan: &Plan, action: Code, slot: u64) -> bool {
    let ops = instructions(plan.code(action))
        .map(Result::unwrap)
        .collect::<Vec<_>>();
    let stores =
        |op: &exact_plan::bytecode::Instruction| op.op == Opcode::StoreSlot && op.args[0] == slot;
    !ops.iter().any(stores)
        || !ops.iter().any(|op| crate::expr::fns::target(op.op))
            && ops
                .iter()
                .enumerate()
                .filter(|(_, op)| stores(op))
                .all(|(at, _)| at.checked_sub(1).is_some_and(|i| range_literal(&ops[i])))
}

#[cfg(test)]
#[path = "derive_tests.rs"]
mod tests;
