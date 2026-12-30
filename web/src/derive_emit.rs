//! Share repeated derive bodies only when the emitted page shrinks.
use super::{BTreeMap, BTreeSet, Plan, VecDeque};
use std::collections::HashMap;

pub(super) const CALLEE_MARK: char = '\0';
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
    if !num.bytes().all(|b| b.is_ascii_digit()) || num.parse::<u32>().is_err() {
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

pub(super) fn instantiate_callees(
    template: &str,
    callees: &[u32],
    route_slots: &[usize],
) -> String {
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

// Generated calls use d<number>(...). A longer name or a property with
// the same suffix does not refer to the page's derive.
pub(super) fn derive_refs(script: &str) -> impl Iterator<Item = (u32, bool)> + '_ {
    let identifier = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$');
    let bytes = script.as_bytes();
    script.match_indices('d').filter_map(move |(at, _)| {
        if at > 0 && (identifier(bytes[at - 1]) || bytes[at - 1] == b'.') {
            return None;
        }
        let start = at + 1;
        let mut end = start;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        if start == end || bytes.get(end).is_some_and(|&b| identifier(b)) {
            return None;
        }
        Some((
            script[start..end].parse().ok()?,
            bytes.get(end) == Some(&b'('),
        ))
    })
}

fn scan_derive_refs(script: &str, entries: &BTreeMap<u32, DeriveEntry>, out: &mut BTreeSet<u32>) {
    out.extend(
        derive_refs(script)
            .map(|(id, _)| id)
            .filter(|id| entries.contains_key(id)),
    );
    let bytes = script.as_bytes();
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
    let mut groups: HashMap<_, Vec<u32>> = HashMap::with_capacity(entries.len() / 4);
    for (&id, entry) in entries.iter() {
        if live.is_some_and(|set| !set.contains(&id)) {
            continue;
        }
        if let DeriveEntry::Structured(t) = entry {
            let key = (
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
                (t.callees.len(), t.route_slots.len()),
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
                    // A group can always keep its original definitions. Charge shared
                    // helpers only against savings that beat both alternatives.
                    let template = first.template_len(g.tpl_idx, g.label_prefix, &g.callee_modes);
                    let alternative = wrap_bytes.min(g.raw_bytes.saturating_sub(template));
                    *save_by_arity
                        .entry((g.param_arity, g.extra_arity))
                        .or_insert(0) += alternative.saturating_sub(dt_bytes);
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
