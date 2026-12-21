//! Keep the URL serialization and the live URLSearchParams in the same realm.
//! Ibex replaces a params object's private record on every successful edit.
//! Its identity tells us exactly when to apply form encoding, even for a sort
//! that leaves the order unchanged.

use super::{host_record, install_class_with_proto, oom, set_host_slot};
use crate::host::borrow_vm_str;
use ibex_heap::{ElementsKind, OutOfMemory};
use ibex_value::{HeapPtr32, Value};
use ibex_vm::coerce::to_string_val;
use ibex_vm::collections::map_get;
use ibex_vm::object::{
    alloc_array, alloc_object_with_proto, array_get, array_push, array_set, get_prop_by_atom,
};
use ibex_vm::{register_external_native, Vm};
use url::{quirks, Url};

const CTOR: u16 = 0;

// The first three slots hold the brand, the params object and the pair record
// used for href. A getter's id is also its cache slot in the URL record.
const KIND_URL: i32 = 4;
const PARAMS: u16 = 1;
const PAIRS: usize = 2;
const HREF: u16 = 3;
const ORIGIN: u16 = 4;
const PROTOCOL: u16 = 5;
const USERNAME: u16 = 6;
const PASSWORD: u16 = 7;
const HOST: u16 = 8;
const HOSTNAME: u16 = 9;
const PORT: u16 = 10;
const PATHNAME: u16 = 11;
const SEARCH: u16 = 12;
const HASH: u16 = 13;
const CAN_PARSE: u16 = 14;
const SET: u16 = 16;

// The VM traces these intrinsics across collections and template resets.
// Never consult guest properties to construct or serialize the pair list.
const PROTOTYPE: usize = 0;
const PARAMS_CTOR: usize = 1;
const SERIALIZE: usize = 2;

fn writable(name: &str, field: u16) -> (&str, u16, Option<u16>) {
    (name, field, Some(SET | field))
}

pub(crate) fn install(vm: &mut Vm) -> Result<(), OutOfMemory> {
    let module = register_external_native(vm, dispatch);
    let proto = install_class_with_proto(
        vm,
        module,
        "URL",
        vm.roots.intrinsics.object_proto,
        CTOR,
        &[("toString", HREF), ("toJSON", HREF)],
        &[
            writable("href", HREF),
            ("origin", ORIGIN, None),
            writable("protocol", PROTOCOL),
            writable("username", USERNAME),
            writable("password", PASSWORD),
            writable("host", HOST),
            writable("hostname", HOSTNAME),
            writable("port", PORT),
            writable("pathname", PATHNAME),
            writable("search", SEARCH),
            ("searchParams", PARAMS, None),
            writable("hash", HASH),
        ],
        &[("canParse", CAN_PARSE)],
    )?;
    vm.set_web_slot(PROTOTYPE, Value::from_object(proto));
    let ctor = vm.get_global("URLSearchParams");
    vm.set_web_slot(PARAMS_CTOR, ctor);
    let proto = get_prop_by_atom(vm, ctor, vm.wk.prototype);
    let key = vm.roots.atoms.intern("toString");
    let serialize = get_prop_by_atom(vm, proto, key);
    vm.set_web_slot(SERIALIZE, serialize);
    Ok(())
}

fn record(vm: &mut Vm, this: usize) -> Result<HeapPtr32, Value> {
    host_record(vm, this, &[KIND_URL], "URL")
}

fn charge(vm: &mut Vm, bytes: usize) -> Result<(), Value> {
    vm.charge_runtime_fuel((bytes / 64).max(1) as u64)
        .map_err(|_| Value::UNDEFINED)
}

// Keep the VM's combined URL input limit and its terminal memory fault.
fn input(vm: &mut Vm, value: Value, prior_bytes: usize) -> Result<String, Value> {
    let text = to_string_val(vm, value)?;
    charge(vm, text.len())?;
    if prior_bytes.saturating_add(text.len()) > vm.heap.max_heap_bytes / 4 {
        vm.state.status = ibex_vm::abi::DISPATCH_OOM;
        return Err(Value::UNDEFINED);
    }
    Ok(text)
}

fn string(vm: &mut Vm, text: &str) -> Result<Value, Value> {
    vm.alloc_str(text)
        .map(Value::from_string)
        .map_err(|_| oom(vm))
}

fn pairs(vm: &mut Vm, params: Value) -> Result<Value, Value> {
    map_get(vm, vm.roots.host_slots, params)
        .ok_or_else(|| vm.make_type_error("Invalid URLSearchParams"))
}

// The VM checks the pair limit as it parses. Finish that check before
// changing either view, including a params object saved by the caller.
fn parse_params(vm: &mut Vm, url: &Url) -> Result<usize, Value> {
    let query = string(vm, quirks::search(url))?;
    let fresh = vm.call_value(vm.web_slot(PARAMS_CTOR), Value::UNDEFINED, &[query])?;
    Ok(vm.push_root(fresh))
}

fn store(vm: &mut Vm, this: usize, url: &Url, params: usize, source: usize) -> Result<(), Value> {
    let list = pairs(vm, vm.root_at(source))?;
    let list = vm.push_root(list);
    let href = string(vm, url.as_str())?;
    let href = vm.push_root(href);
    let kind = vm.push_root(Value::from_i32(KIND_URL));
    let record = alloc_array(vm, 4, ElementsKind::PackedValues).map_err(|_| oom(vm))?;
    let record = vm.push_root(Value::from_object(record));
    for slot in [kind, params, list, href] {
        array_push(vm, vm.root_at(record).as_ptr().unwrap(), vm.root_at(slot))
            .map_err(|_| oom(vm))?;
    }
    if params != source {
        set_host_slot(vm, vm.root_at(params), vm.root_at(list)).map_err(|_| oom(vm))?;
    }
    set_host_slot(vm, vm.root_at(this), vm.root_at(record)).map_err(|_| oom(vm))
}

fn construct(vm: &mut Vm, args: &[Value], op: u16) -> Result<Value, Value> {
    let base = vm.push_root(args.get(1).copied().unwrap_or(Value::UNDEFINED));
    let text = input(vm, args.first().copied().unwrap_or(Value::UNDEFINED), 0)?;
    let base = (!vm.root_at(base).is_undefined())
        .then(|| input(vm, vm.root_at(base), text.len()))
        .transpose()?;
    let url = base
        .as_deref()
        .map(Url::parse)
        .transpose()
        .and_then(|base| Url::options().base_url(base.as_ref()).parse(&text));
    if op == CAN_PARSE {
        return Ok(Value::from_bool(url.is_ok()));
    }
    let url = url.map_err(|_| vm.make_type_error("Invalid URL"))?;
    let proto = vm.web_slot(PROTOTYPE).as_ptr().unwrap();
    let obj = alloc_object_with_proto(vm, proto, 0).map_err(|_| oom(vm))?;
    let obj = vm.push_root(Value::from_object(obj));
    let params = parse_params(vm, &url)?;
    store(vm, obj, &url, params, params)?;
    Ok(vm.root_at(obj))
}

fn component(vm: &mut Vm, url: &Url, field: u16) -> Result<Value, Value> {
    let text = match field {
        ORIGIN => return string(vm, &quirks::origin(url)),
        PROTOCOL => quirks::protocol(url),
        USERNAME => quirks::username(url),
        PASSWORD => quirks::password(url),
        HOST => quirks::host(url),
        HOSTNAME => quirks::hostname(url),
        PORT => quirks::port(url),
        PATHNAME => quirks::pathname(url),
        SEARCH => quirks::search(url),
        HASH => quirks::hash(url),
        _ => unreachable!(),
    };
    string(vm, text)
}

fn assign(vm: &mut Vm, url: &mut Url, field: u16, text: &str) -> Result<(), Value> {
    // Invalid component writes leave the URL unchanged. Only href can throw.
    let _ = match field {
        HREF => return quirks::set_href(url, text).map_err(|_| vm.make_type_error("Invalid URL")),
        PROTOCOL => quirks::set_protocol(url, text),
        USERNAME => quirks::set_username(url, text),
        PASSWORD => quirks::set_password(url, text),
        HOST => quirks::set_host(url, text),
        HOSTNAME => quirks::set_hostname(url, text),
        PORT => quirks::set_port(url, text),
        PATHNAME => Ok(quirks::set_pathname(url, text)),
        SEARCH => Ok(quirks::set_search(url, text)),
        HASH => Ok(quirks::set_hash(url, text)),
        _ => unreachable!(),
    };
    Ok(())
}

fn dispatch(vm: &mut Vm, this: Value, args: &[Value], op: u16) -> Result<Value, Value> {
    let mut scope = vm.root_scope();
    let vm = scope.vm();
    if matches!(op, CTOR | CAN_PARSE) {
        return construct(vm, args, op);
    }
    let this = vm.push_root(this);
    let mut state = record(vm, this)?;
    let field = op & !SET;
    let write = op & SET != 0;
    let text = if write {
        let text = input(vm, args.first().copied().unwrap_or(Value::UNDEFINED), 0)?;
        // Coercion can itself assign to the URL or trigger a collection.
        state = record(vm, this)?;
        Some(text)
    } else {
        None
    };
    let params = array_get(vm, state, PARAMS as usize);
    if field == PARAMS {
        return Ok(params);
    }
    let changed = pairs(vm, params)? != array_get(vm, state, PAIRS);
    if !write && !changed {
        let cached = array_get(vm, state, field as usize);
        if cached.is_string() {
            return Ok(cached);
        }
    }
    let params = vm.push_root(params);
    let href = array_get(vm, state, HREF as usize).as_ptr().unwrap();
    charge(vm, borrow_vm_str(vm, href).len())?;
    let mut url =
        Url::parse(&borrow_vm_str(vm, href)).map_err(|_| vm.make_type_error("Invalid URL"))?;
    let replaces_query = write && matches!(field, HREF | SEARCH);
    if changed && !replaces_query {
        let query = vm.call_value(vm.web_slot(SERIALIZE), vm.root_at(params), &[])?;
        let query = borrow_vm_str(vm, query.as_ptr().unwrap());
        url.set_query((!query.is_empty()).then_some(&query));
    }
    if let Some(text) = text {
        assign(vm, &mut url, field, &text)?;
    }
    if changed || write {
        let source = if replaces_query {
            parse_params(vm, &url)?
        } else {
            params
        };
        store(vm, this, &url, params, source)?;
        if write {
            return Ok(Value::UNDEFINED);
        }
        if field == HREF {
            let state = record(vm, this)?;
            return Ok(array_get(vm, state, HREF as usize));
        }
    }
    let value = component(vm, &url, field)?;
    let state = record(vm, this)?;
    array_set(vm, state, field as usize, value).map_err(|_| oom(vm))?;
    let state = record(vm, this)?;
    Ok(array_get(vm, state, field as usize))
}
