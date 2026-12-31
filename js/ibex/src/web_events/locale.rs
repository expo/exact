//! The locale record holds the canonical tag. Only likely-subtag
//! operations consult Foundation about a missing script or region.
use super::*;
use std::ffi::CString;

const KIND: i32 = 5;
const NEW: u16 = 0;
const MAX: u16 = 1;
const MIN: u16 = 2;
const STRING: u16 = 3;
const BASE: u16 = 4;
const LANGUAGE: u16 = 5;
const SCRIPT: u16 = 6;
const REGION: u16 = 7;

unsafe extern "C" {
    fn exact_locale_language(
        tag: *const i8,
        operation: u16,
        out: *mut u8,
        capacity: usize,
    ) -> usize;
}

fn system(tag: &str, op: u16) -> Option<String> {
    let input = CString::new(tag).ok()?;
    let mut buf = [0u8; 128];
    // The Swift function reads a terminated string, writes at most capacity
    // bytes including the terminator and retains neither pointer.
    let len = unsafe { exact_locale_language(input.as_ptr(), op, buf.as_mut_ptr(), buf.len()) };
    if len == 0 {
        return None;
    }
    Some(std::str::from_utf8(buf.get(..len)?).ok()?.to_owned())
}

struct Tag {
    language: String,
    script: Option<String>,
    region: Option<String>,
    variants: Vec<String>,
    extensions: Vec<String>,
}

fn letters(s: &str) -> bool {
    s.bytes().all(|c| c.is_ascii_alphabetic())
}
fn digits(s: &str) -> bool {
    s.bytes().all(|c| c.is_ascii_digit())
}

// A Unicode extension contains attributes followed by key/type pairs.
// Preserve the first occurrence of each key and sort the canonical keys.
fn unicode_extension(ext: &str) -> Option<String> {
    use std::collections::{BTreeMap, BTreeSet};
    let mut parts = ext.split('-').skip(1).peekable();
    let mut attributes = BTreeSet::new();
    while let Some(attr) = parts.next_if(|v| v.len() >= 3) {
        attributes.insert(attr);
    }
    let mut keywords = BTreeMap::new();
    while let Some(key) = parts.next() {
        if key.len() != 2 || !key.as_bytes()[1].is_ascii_alphabetic() {
            return None;
        }
        let mut value = String::new();
        while let Some(part) = parts.next_if(|v| v.len() >= 3) {
            value.push('-');
            value.push_str(part);
        }
        keywords.entry(key).or_insert(value);
    }
    let mut result = String::from("u");
    for attr in attributes {
        result.push('-');
        result.push_str(attr);
    }
    for (key, value) in keywords {
        result.push('-');
        result.push_str(key);
        if value != "-true" {
            result.push_str(&value);
        }
    }
    Some(result)
}

impl Tag {
    fn parse(text: &str) -> Option<Self> {
        let lower = text.to_ascii_lowercase();
        let mut parts = lower.split('-').peekable();
        let lang = parts.next()?;
        if !letters(lang) || !matches!(lang.len(), 2 | 3 | 5..=8) {
            return None;
        }
        let script = parts.next_if(|s| s.len() == 4 && letters(s)).map(|s| {
            let mut name = s.to_owned();
            name[..1].make_ascii_uppercase();
            name
        });
        let region = parts
            .next_if(|s| (s.len() == 2 && letters(s)) || (s.len() == 3 && digits(s)))
            .map(str::to_ascii_uppercase);
        let mut variants = Vec::new();
        while let Some(v) = parts.next_if(|s| {
            matches!(s.len(), 5..=8) || (s.len() == 4 && s.as_bytes()[0].is_ascii_digit())
        }) {
            if !v.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return None;
            }
            variants.push(v.to_owned());
        }
        variants.sort_unstable();
        if variants.windows(2).any(|w| w[0] == w[1]) {
            return None;
        }
        let mut extensions = Vec::<String>::new();
        while let Some(key) = parts.next() {
            if key.len() != 1
                || !key.as_bytes()[0].is_ascii_alphanumeric()
                || extensions.iter().any(|s| s.starts_with(key))
            {
                return None;
            }
            let mut ext = key.to_owned();
            while let Some(v) = parts.next_if(|v| key == "x" || v.len() != 1) {
                if !(1..=8).contains(&v.len()) || !v.bytes().all(|c| c.is_ascii_alphanumeric()) {
                    return None;
                }
                ext.push('-');
                ext.push_str(v);
            }
            if ext.len() == 1 {
                return None;
            }
            extensions.push(if key == "u" {
                unicode_extension(&ext)?
            } else {
                ext
            });
        }
        extensions.sort_by_key(|s| (s.starts_with('x'), s.as_bytes()[0]));
        Some(Self {
            language: lang.to_owned(),
            script,
            region,
            variants,
            extensions,
        })
    }

    fn core(&self) -> String {
        std::iter::once(&self.language)
            .chain(&self.script)
            .chain(&self.region)
            .cloned()
            .collect::<Vec<_>>()
            .join("-")
    }

    fn name(&self, base: bool) -> String {
        let mut name = self.core();
        for part in self
            .variants
            .iter()
            .chain(self.extensions.iter().filter(|_| !base))
        {
            name.push('-');
            name.push_str(part);
        }
        name
    }

    fn resolve(&mut self, op: u16) -> Option<()> {
        let resolved = Self::parse(&system(&self.core(), op)?)?;
        self.language = resolved.language;
        if op != NEW || self.script.is_none() {
            self.script = resolved.script;
        }
        if op != NEW || resolved.region.is_some() {
            self.region = resolved.region;
        }
        Some(())
    }
}

pub(crate) fn install(vm: &mut Vm, bytes: &[u8]) -> Result<(), VmError> {
    let view = ibex_bc::verify_module_header(bytes).map_err(|e| VmError::Verify(e.to_string()))?;
    if !crate::artifact::uses_locale(&view) {
        return Ok(());
    }
    let mut scope = vm.root_scope();
    let vm = scope.vm();
    let module = register_external_native(vm, dispatch);
    let proto = install_class_with_proto(
        vm,
        module,
        "Locale",
        vm.roots.intrinsics.object_proto,
        NEW,
        &[("maximize", MAX), ("minimize", MIN), ("toString", STRING)],
        &[
            ("baseName", BASE),
            ("language", LANGUAGE),
            ("script", SCRIPT),
            ("region", REGION),
        ],
        &[],
    )
    .map_err(|_| VmError::OutOfMemory)?;
    set_host_slot(
        vm,
        Value::from_object(vm.roots.intrinsics.global_obj),
        Value::from_object(proto),
    )
    .map_err(|_| VmError::OutOfMemory)?;
    let intl = alloc_object_with_proto(vm, vm.roots.intrinsics.object_proto, 1)
        .map_err(|_| VmError::OutOfMemory)?;
    let name = vm.roots.atoms.intern("Locale");
    let ctor = vm.get_global("Locale");
    put_own_prop_unchecked(vm, intl, name, ctor).map_err(|_| VmError::OutOfMemory)?;
    vm.delete_global("Locale");
    vm.set_global("Intl", Value::from_object(intl))
}

fn dispatch(vm: &mut Vm, this: Value, args: &[Value], op: u16) -> Result<Value, Value> {
    let mut scope = vm.root_scope();
    let vm = scope.vm();
    let text = if op == NEW {
        if vm.take_external_new_target().is_none() {
            return Err(vm.make_type_error("Intl.Locale requires new"));
        }
        let arg = args.first().copied().unwrap_or(Value::UNDEFINED);
        if !arg.is_string() && !arg.is_object() {
            return Err(vm.make_type_error("Expected a language tag"));
        }
        to_string_val(vm, arg)?
    } else {
        let receiver = vm.push_root(this);
        let record = host_record(vm, receiver, &[KIND], "Intl.Locale")?;
        let tag = array_get(vm, record, REASON_SLOT);
        if op == STRING {
            return Ok(tag);
        }
        to_string_val(vm, tag)?
    };
    vm.charge_runtime_fuel(text.len() as u64)
        .map_err(|_| Value::UNDEFINED)?;
    let mut tag = Tag::parse(&text).ok_or_else(|| vm.make_range_error("Invalid language tag"))?;
    let field = match op {
        BASE => Some(tag.name(true)),
        LANGUAGE => Some(tag.language),
        SCRIPT => tag.script,
        REGION => tag.region,
        _ => {
            tag.resolve(op)
                .ok_or_else(|| vm.make_range_error("Invalid language tag"))?;
            let key = Value::from_object(vm.roots.intrinsics.global_obj);
            let proto = map_get(vm, vm.roots.host_slots, key)
                .and_then(|p| p.as_ptr())
                .ok_or_else(|| vm.make_type_error("Missing Locale prototype"))?;
            let obj = alloc_object_with_proto(vm, proto, 0).map_err(|_| oom(vm))?;
            let obj = vm.push_root(Value::from_object(obj));
            let s = vm.alloc_str(&tag.name(false)).map_err(|_| oom(vm))?;
            init_host_record(vm, obj, KIND, false, Value::from_string(s))?;
            return Ok(vm.root_at(obj));
        }
    };
    match field {
        Some(text) => vm
            .alloc_str(&text)
            .map(Value::from_string)
            .map_err(|_| oom(vm)),
        None => Ok(Value::UNDEFINED),
    }
}
