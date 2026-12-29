//! Direct functions (`exact:app`) and zero-copy shared tables (`exact:table`) for compiled app
//! code (LLP 1279 D1, D4). Compiled only when the `direct` feature is enabled (P9).

use crate::capsec::wrap_frozen_binding;
use exact_js_api::direct::{
    check_direct_exports, DirectFunction, DirectParam, DirectReturn, DirectTrailer, ReturnLayout,
    ReturnScalar, TableScalar, TableSchema, MAX_DIRECT_PARAMS,
};
use exact_library_abi as abi;
use exact_library_carrier::Library;
use ibex_heap::{CellHeader, CellKind};
use ibex_seam::slab::{
    RegisteredSlabShape, SlabFieldKind, StringOffsetMode, TypedSlab, TypedSlabBuilder,
    TypedSlabSchema, DEFAULT_DECODE_BUDGET_BYTES,
};
use ibex_seam::views::as_str_cow;
use ibex_seam::{RegisteredRecordShape, RowWriter};
use ibex_value::{HeapPtr32, Value as JsValue};
use ibex_vm::descriptor::freeze_object;
use ibex_vm::object::{
    alloc_object_with_proto, array_get, array_len, get_prop_by_atom, get_prop_result,
    put_own_prop_unchecked, put_own_prop_with_attrs, read_own_slot,
};
use ibex_vm::Vm;
use std::rc::Rc;
use std::sync::Arc;

/// Mints the frozen `exact:app` or `exact:table` namespace for a VM realm.
pub(crate) type Mint = Arc<dyn Fn(&mut Vm, &str) -> Result<JsValue, JsValue> + Send + Sync>;

/// Per-table host payload attached to the JS `Table<Row>` wrapper via `Vm::attach_host_data`.
/// Dropping the JS wrapper lets Ibex GC drop this struct and release the underlying `Arc<[u8]>`.
pub(crate) struct TableHandle {
    pub(crate) slab: TypedSlab,
    pub(crate) schema_id: u64,
    pub(crate) reg: Rc<RegisteredSlabShape>,
}

struct BoundDirectFn {
    spec: DirectFunction,
    fn_ptr: abi::DirectFn,
    param_schemas: Vec<Option<u64>>,
    ret_layout: ReturnLayout,
}

/// Checks that `libraries` offer every direct function required by `ibc_bytes` with the exact
/// SHA-256 type digest. Returns `Ok(())` when `ibc_bytes` carries no `XD01` trailer.
pub fn check_direct_libraries(ibc_bytes: &[u8], libraries: &[Library]) -> Result<(), String> {
    let verified = crate::verified_module(ibc_bytes).map_err(|e| e.to_string())?;
    if verified.direct.is_empty() {
        return Ok(());
    }
    let trailer = DirectTrailer::decode(&verified.direct).ok_or_else(|| {
        "Invalid direct-function metadata in app.ibc. Rebuild the app.".to_owned()
    })?;
    resolve_functions(&trailer, libraries).map(drop)
}

/// Resolves all direct functions and builds the `exact:app` and `exact:table` binders.
pub(crate) fn bind(
    trailer: &DirectTrailer,
    libraries: &[Library],
) -> Result<(Option<Mint>, Option<Mint>), String> {
    let bound = Arc::new(resolve_functions(trailer, libraries)?);
    let tables = Arc::new(trailer.tables.clone());
    let app_mint: Option<Mint> = (!bound.is_empty()).then(|| {
        let bound = bound.clone();
        Arc::new(move |vm: &mut Vm, _principal: &str| mint_app_binding(vm, &bound)) as Mint
    });
    let table_mint: Option<Mint> = (!tables.is_empty()).then(|| {
        let tables = tables.clone();
        Arc::new(move |vm: &mut Vm, _principal: &str| mint_table_binding(vm, &tables)) as Mint
    });
    Ok((app_mint, table_mint))
}

fn resolve_functions(
    trailer: &DirectTrailer,
    libraries: &[Library],
) -> Result<Vec<BoundDirectFn>, String> {
    let offered: Vec<(String, String)> = libraries
        .iter()
        .flat_map(|lib| lib.exports().iter())
        .filter(|e| e.function)
        .map(|e| (e.name.clone(), e.digest.clone()))
        .collect();
    let required: Vec<(String, String)> = trailer
        .functions
        .iter()
        .map(|f| (f.name.clone(), f.digest()))
        .collect();
    check_direct_exports(&required, &offered)?;

    let mut bound = Vec::with_capacity(trailer.functions.len());
    for spec in &trailer.functions {
        let digest = spec.digest();
        let raw = libraries
            .iter()
            .find_map(|lib| lib.function(&spec.name, &digest))
            .ok_or_else(|| {
                format!(
                    "app.ts imports direct function `{}`, which app.rs does not offer.",
                    spec.name
                )
            })?;
        // SAFETY: `check_direct_exports` and `Library::function` matched the SHA-256 digest of
        // this function's exact types against the build-generated `DirectFn` wrapper.
        let fn_ptr: abi::DirectFn = unsafe { core::mem::transmute(raw) };
        let param_schemas = spec
            .params
            .iter()
            .map(|p| match p {
                DirectParam::Table(schema) => Some(schema.schema_id()),
                _ => None,
            })
            .collect();
        let ret_layout = spec.ret.c_layout();
        bound.push(BoundDirectFn {
            spec: spec.clone(),
            fn_ptr,
            param_schemas,
            ret_layout,
        });
    }
    Ok(bound)
}

fn mint_table_binding(vm: &mut Vm, schemas: &[TableSchema]) -> Result<JsValue, JsValue> {
    let saved = vm.push_root(JsValue::UNDEFINED);
    let mut ctor_roots: Vec<(&str, usize)> = Vec::with_capacity(schemas.len());

    // One shared `get(index)` method checks `this`'s `TableHandle` and materializes only row `i`.
    let (get_fn, _) = vm
        .mint_host_method_cap(
            "exact:table.get",
            Box::new(|vm, _cap, this, args| {
                let idx_val = args.first().copied().unwrap_or(JsValue::UNDEFINED);
                let Some(n) = idx_val.as_f64() else {
                    return Err(vm.make_range_error("table.get(index) requires an integer index"));
                };
                if !n.is_finite() || n < 0.0 || n.fract() != 0.0 {
                    return Err(vm.make_range_error("table.get(index) index out of range"));
                }
                let index = n as usize;
                let (slab, reg) = {
                    let Some((handle, _)) = vm.host_data::<TableHandle>(this) else {
                        return Err(vm.make_type_error("table.get must be called on a Table"));
                    };
                    if index >= handle.slab.row_count() {
                        return Err(vm.make_range_error("table.get(index) index out of range"));
                    }
                    (handle.slab.clone(), handle.reg.clone())
                };
                slab.materialize_row_to_js(vm, &reg, index)
                    .map_err(|e| vm.make_type_error(&e.to_string()))
            }),
        )
        .map_err(|_| {
            vm.pop_roots(saved);
            vm.make_range_error("capability table exhausted")
        })?;
    let proto = wrap_frozen_binding(vm, &[("get", get_fn)]).map_err(|e| {
        vm.pop_roots(saved);
        e
    })?;
    let r_proto = vm.push_root(proto);
    let proto_slot = vm.roots.atoms.intern_internal("ExactTableProto");
    let global = vm.roots.intrinsics.global_obj;
    let live_proto = vm.root_at(r_proto);
    if put_own_prop_with_attrs(vm, global, proto_slot, live_proto, 0).is_err() {
        vm.pop_roots(saved);
        return Err(vm.make_range_error("out of memory"));
    }

    for schema in schemas {
        let Some(slab_schema) = to_ibex_schema(schema) else {
            continue;
        };
        let reg = Rc::new(slab_schema.register_in_vm(vm).map_err(|e| {
            vm.pop_roots(saved);
            vm.make_type_error(&e.to_string())
        })?);
        let schema_id = schema.schema_id();
        let (ctor, _) = vm
            .mint_host_cap(
                "exact:table.ctor",
                Box::new(move |vm, _cap, args| {
                    let rows_val = args.first().copied().unwrap_or(JsValue::UNDEFINED);
                    let slab = encode_js_array_to_slab(vm, &reg, rows_val)?;
                    let row_count = slab.row_count();
                    let global = JsValue::from_object(vm.roots.intrinsics.global_obj);
                    let Some(proto_ptr) = get_prop_by_atom(vm, global, proto_slot).as_ptr() else {
                        return Err(vm.make_type_error("exact:table prototype missing"));
                    };
                    let obj = alloc_object_with_proto(vm, proto_ptr, 2)
                        .map_err(|_| vm.make_range_error("out of memory"))?;
                    let r_obj = vm.push_root(JsValue::from_object(obj));
                    let len_atom = vm.roots.atoms.intern("length");
                    let live = vm.root_at(r_obj).as_ptr().unwrap();
                    if put_own_prop_unchecked(
                        vm,
                        live,
                        len_atom,
                        JsValue::from_f64(row_count as f64),
                    )
                    .is_err()
                    {
                        vm.pop_roots(r_obj);
                        return Err(vm.make_range_error("out of memory"));
                    }
                    let live_val = vm.root_at(r_obj);
                    let attached = match vm.attach_host_data(
                        live_val,
                        TableHandle {
                            slab,
                            schema_id,
                            reg: reg.clone(),
                        },
                        JsValue::UNDEFINED,
                    ) {
                        Ok(v) => v,
                        Err(_) => {
                            vm.pop_roots(r_obj);
                            return Err(vm.make_range_error("capability table exhausted"));
                        }
                    };
                    let live_ptr = attached.as_ptr().unwrap();
                    freeze_object(vm, live_ptr);
                    vm.pop_roots(r_obj);
                    Ok(attached)
                }),
            )
            .map_err(|_| {
                vm.pop_roots(saved);
                vm.make_range_error("capability table exhausted")
            })?;
        let r_ctor = vm.push_root(ctor);
        ctor_roots.push((schema.name.as_str(), r_ctor));
    }

    let entries: Vec<(&str, JsValue)> = ctor_roots
        .iter()
        .map(|&(name, r)| (name, vm.root_at(r)))
        .collect();
    let table_obj = wrap_frozen_binding(vm, &entries).map_err(|e| {
        vm.pop_roots(saved);
        e
    })?;
    let r_table = vm.push_root(table_obj);
    let _ = vm.root_at(r_proto);
    let namespace = wrap_frozen_binding(vm, &[("table", vm.root_at(r_table))]);
    vm.pop_roots(saved);
    namespace
}

fn to_ibex_schema(schema: &TableSchema) -> Option<TypedSlabSchema> {
    let mut fields = Vec::with_capacity(schema.columns.len());
    for col in &schema.columns {
        let kind = match col.kind {
            TableScalar::Number => SlabFieldKind::F64,
            TableScalar::Bool => SlabFieldKind::Bool,
            TableScalar::String => SlabFieldKind::Str,
            TableScalar::Unit => return None,
        };
        fields.push((col.name.clone(), kind, col.nullable));
    }
    TypedSlabSchema::new(schema.schema_id(), fields).ok()
}

fn encode_js_array_to_slab(
    vm: &mut Vm,
    reg: &RegisteredSlabShape,
    arr_val: JsValue,
) -> Result<TypedSlab, JsValue> {
    if !arr_val.is_object() {
        return Err(vm.make_type_error("table constructor requires an array of records"));
    }
    let r_arr = vm.push_root(arr_val);
    let res = encode_js_array_rooted(vm, reg, r_arr);
    vm.pop_roots(r_arr);
    res
}

fn encode_js_array_rooted(
    vm: &mut Vm,
    reg: &RegisteredSlabShape,
    r_arr: usize,
) -> Result<TypedSlab, JsValue> {
    let arr_val = vm.root_at(r_arr);
    let is_fast_array = is_plain_array(vm, arr_val);
    let len = if is_fast_array {
        array_len(vm, arr_val.as_ptr().unwrap())
    } else {
        let len_v = get_prop_result(vm, arr_val, vm.wk.length, None)?;
        let Some(n) = len_v.as_f64() else {
            return Err(vm.make_type_error("table rows.length must be a non-negative integer"));
        };
        if !n.is_finite() || n < 0.0 || n.fract() != 0.0 {
            return Err(vm.make_range_error("table rows.length must be a non-negative integer"));
        }
        n as usize
    };
    let mut builder = TypedSlabBuilder::new(
        &reg.schema,
        1,
        len,
        StringOffsetMode::Utf8Bytes,
        DEFAULT_DECODE_BUDGET_BYTES,
    );

    for i in 0..len {
        let live_arr = vm.root_at(r_arr);
        let row_val = if is_fast_array {
            array_get(vm, live_arr.as_ptr().unwrap(), i)
        } else {
            let key = vm.roots.atoms.intern(&i.to_string());
            get_prop_result(vm, live_arr, key, None)?
        };
        if !row_val.is_object() {
            return Err(vm.make_type_error(&format!("table row {i} must be an object")));
        }
        let r_row = vm.push_root(row_val);
        let row_res = encode_js_row(vm, reg, r_row, i, &mut builder);
        vm.pop_roots(r_row);
        row_res?;
    }

    let slab = builder
        .finish()
        .map_err(|e| vm.make_range_error(&e.to_string()))?;
    if slab.as_bytes().len() > DEFAULT_DECODE_BUDGET_BYTES {
        return Err(vm.make_range_error("table exceeds 16 MiB limit"));
    }
    Ok(slab)
}

fn encode_js_row(
    vm: &mut Vm,
    reg: &RegisteredSlabShape,
    r_row: usize,
    row_index: usize,
    builder: &mut TypedSlabBuilder<'_>,
) -> Result<(), JsValue> {
    let row_val = vm.root_at(r_row);
    let fast_ptr = is_fast_shape_match(vm, row_val, reg.record.shape_id);
    builder
        .begin_row(0, 1, 0)
        .map_err(|e| vm.make_range_error(&e.to_string()))?;

    for (i, ((atom, slot, _, _), field)) in reg
        .record
        .fields
        .iter()
        .zip(reg.schema.fields.iter())
        .enumerate()
    {
        let fv = if let Some(ptr) = fast_ptr {
            read_own_slot(vm, ptr, *slot)
        } else {
            let live_row = vm.root_at(r_row);
            get_prop_result(vm, live_row, *atom, None)?
        };
        if fv.is_null() || fv.is_undefined() || fv.is_empty() {
            if field.nullable {
                builder
                    .set_null(i)
                    .map_err(|e| vm.make_type_error(&e.to_string()))?;
                continue;
            }
            return Err(vm.make_type_error(&format!(
                "table row {row_index} field `{}` cannot be null",
                field.name
            )));
        }
        match field.kind {
            SlabFieldKind::F64 => {
                let Some(n) = fv.as_f64().filter(|n| n.is_finite()) else {
                    return Err(vm.make_type_error(&format!(
                        "table row {row_index} field `{}` expects a finite number",
                        field.name
                    )));
                };
                builder
                    .set_f64(i, n)
                    .map_err(|e| vm.make_type_error(&e.to_string()))?;
            }
            SlabFieldKind::Bool => {
                let Some(b) = fv.as_bool() else {
                    return Err(vm.make_type_error(&format!(
                        "table row {row_index} field `{}` expects a boolean",
                        field.name
                    )));
                };
                builder
                    .set_bool(i, b)
                    .map_err(|e| vm.make_type_error(&e.to_string()))?;
            }
            SlabFieldKind::Str => {
                let Some(text) = as_str_cow(vm, fv) else {
                    return Err(vm.make_type_error(&format!(
                        "table row {row_index} field `{}` expects a string",
                        field.name
                    )));
                };
                builder
                    .set_str(i, &text)
                    .map_err(|e| vm.make_range_error(&e.to_string()))?;
            }
            SlabFieldKind::I64 | SlabFieldKind::U32 => unreachable!(),
        }
    }
    builder
        .finish_row()
        .map_err(|e| vm.make_range_error(&e.to_string()))?;
    Ok(())
}

#[inline]
fn is_plain_array(vm: &Vm, val: JsValue) -> bool {
    let Some(ptr) = val.as_ptr() else {
        return false;
    };
    if ptr.is_null() {
        return false;
    }
    // SAFETY: `ptr` is a live JS object pointer from `val`.
    let hdr = unsafe { *(vm.heap.ptr_to_raw(ptr) as *const CellHeader) };
    hdr.kind() == Some(CellKind::Array)
}

#[inline]
fn is_fast_shape_match(vm: &Vm, row_val: JsValue, shape_id: u32) -> Option<HeapPtr32> {
    let ptr = row_val.as_ptr()?;
    if ptr.is_null() {
        return None;
    }
    // SAFETY: `ptr` is a live JS object pointer from `row_val`.
    let hdr = unsafe { *(vm.heap.ptr_to_raw(ptr) as *const CellHeader) };
    if hdr.kind() == Some(CellKind::Object)
        && hdr.extra == shape_id
        && !vm.shapes.has_accessor(hdr.extra)
    {
        Some(ptr)
    } else {
        None
    }
}

fn mint_app_binding(vm: &mut Vm, functions: &[BoundDirectFn]) -> Result<JsValue, JsValue> {
    let saved = vm.push_root(JsValue::UNDEFINED);
    let mut fn_roots: Vec<(&str, usize)> = Vec::with_capacity(functions.len());

    for func in functions {
        let ret_shape: Option<Rc<RegisteredRecordShape>> = match &func.spec.ret {
            DirectReturn::Record { fields, .. } => {
                let slab_fields: Vec<(String, SlabFieldKind, bool)> = fields
                    .iter()
                    .map(|f| {
                        (
                            f.name.clone(),
                            match f.kind {
                                ReturnScalar::Number => SlabFieldKind::F64,
                                ReturnScalar::Bool => SlabFieldKind::Bool,
                            },
                            false,
                        )
                    })
                    .collect();
                let schema = TypedSlabSchema::new(0, slab_fields).map_err(|e| {
                    vm.pop_roots(saved);
                    vm.make_type_error(&e.to_string())
                })?;
                let reg = schema.register_in_vm(vm).map_err(|e| {
                    vm.pop_roots(saved);
                    vm.make_type_error(&e.to_string())
                })?;
                Some(Rc::new(reg.record))
            }
            _ => None,
        };

        let fn_ptr = func.fn_ptr;
        let name = func.spec.name.clone();
        let params = func.spec.params.clone();
        let param_schemas = func.param_schemas.clone();
        let ret = func.spec.ret.clone();
        let ret_layout = func.ret_layout.clone();

        let (js_fn, _) = vm
            .mint_host_cap(
                "exact:app.call",
                Box::new(move |vm, _cap, args| {
                    if args.len() < params.len() {
                        return Err(vm.make_type_error(&format!(
                            "direct function `{name}` expects {} arguments, got {}",
                            params.len(),
                            args.len()
                        )));
                    }
                    let mut raw_args = [abi::DirectArg::ZERO; MAX_DIRECT_PARAMS];
                    let mut owned_strings: Vec<Box<str>> = Vec::new();

                    for (i, param) in params.iter().enumerate() {
                        let arg = args[i];
                        match param {
                            DirectParam::Table(_) => {
                                let Some((handle, _)) = vm.host_data::<TableHandle>(arg) else {
                                    return Err(vm.make_type_error(&format!(
                                        "direct function `{name}` argument {i} expects a Table"
                                    )));
                                };
                                if Some(handle.schema_id) != param_schemas[i] {
                                    return Err(vm.make_type_error(&format!(
                                        "direct function `{name}` argument {i} has the wrong table schema"
                                    )));
                                }
                                let bytes = handle.slab.as_bytes();
                                raw_args[i] = abi::DirectArg {
                                    view: abi::View {
                                        handle: 1,
                                        bytes: abi::Bytes {
                                            data: bytes.as_ptr(),
                                            length: bytes.len(),
                                        },
                                    },
                                };
                            }
                            DirectParam::Number => {
                                let Some(n) = arg.as_f64().filter(|n| n.is_finite()) else {
                                    return Err(vm.make_type_error(&format!(
                                        "direct function `{name}` argument {i} expects a finite number"
                                    )));
                                };
                                raw_args[i] = abi::DirectArg { number: n };
                            }
                            DirectParam::Bool => {
                                let Some(b) = arg.as_bool() else {
                                    return Err(vm.make_type_error(&format!(
                                        "direct function `{name}` argument {i} expects a boolean"
                                    )));
                                };
                                raw_args[i] = abi::DirectArg {
                                    boolean: u8::from(b),
                                };
                            }
                            DirectParam::String => {
                                let Some(text) = as_str_cow(vm, arg) else {
                                    return Err(vm.make_type_error(&format!(
                                        "direct function `{name}` argument {i} expects a string"
                                    )));
                                };
                                let (data, length) = match text {
                                    std::borrow::Cow::Borrowed(s) => (s.as_ptr(), s.len()),
                                    std::borrow::Cow::Owned(s) => {
                                        owned_strings.push(s.into_boxed_str());
                                        let slot = owned_strings.last().unwrap();
                                        (slot.as_ptr(), slot.len())
                                    }
                                };
                                raw_args[i] = abi::DirectArg {
                                    bytes: abi::Bytes { data, length },
                                };
                            }
                        }
                    }

                    if ret_layout.size <= 64 {
                        let mut small = [0u64; 8];
                        // SAFETY: `raw_args` points to valid table/string slices for the call, and
                        // `small` is 8-byte-aligned with 64 bytes (>= `ret_layout.size`).
                        let status = unsafe {
                            (fn_ptr)(raw_args.as_ptr(), small.as_mut_ptr().cast())
                        };
                        drop(owned_strings);
                        if status != 0 {
                            return Err(direct_call_error(vm, &name, status));
                        }
                        decode_direct_return(vm, &ret, &ret_layout, ret_shape.as_deref(), &small)
                    } else {
                        let mut large = [0u64; 64];
                        // SAFETY: `raw_args` points to valid table/string slices for the call, and
                        // `large` is 8-byte-aligned with 512 bytes (>= any <=64-field flat record).
                        let status = unsafe {
                            (fn_ptr)(raw_args.as_ptr(), large.as_mut_ptr().cast())
                        };
                        drop(owned_strings);
                        if status != 0 {
                            return Err(direct_call_error(vm, &name, status));
                        }
                        decode_direct_return(vm, &ret, &ret_layout, ret_shape.as_deref(), &large)
                    }
                }),
            )
            .map_err(|_| {
                vm.pop_roots(saved);
                vm.make_range_error("capability table exhausted")
            })?;
        let r_fn = vm.push_root(js_fn);
        fn_roots.push((func.spec.name.as_str(), r_fn));
    }

    let entries: Vec<(&str, JsValue)> = fn_roots
        .iter()
        .map(|&(name, r)| (name, vm.root_at(r)))
        .collect();
    let binding = wrap_frozen_binding(vm, &entries);
    vm.pop_roots(saved);
    binding
}

#[inline]
fn decode_direct_return(
    vm: &mut Vm,
    ret: &DirectReturn,
    layout: &ReturnLayout,
    shape: Option<&RegisteredRecordShape>,
    out_words: &[u64],
) -> Result<JsValue, JsValue> {
    // SAFETY: `out_words` is an initialized `&[u64]`.
    let out_bytes = unsafe {
        core::slice::from_raw_parts(out_words.as_ptr().cast::<u8>(), out_words.len() * 8)
    };
    match ret {
        DirectReturn::Number => Ok(JsValue::from_f64(f64::from_bits(out_words[0]))),
        DirectReturn::Bool => Ok(JsValue::from_bool(out_bytes[0] != 0)),
        DirectReturn::Record { fields, .. } => {
            let reg = shape.expect("registered record shape");
            if let Ok(mut writer) = RowWriter::new(vm, reg) {
                let mut oom = false;
                for (i, (field, &off)) in fields.iter().zip(&layout.field_offsets).enumerate() {
                    match field.kind {
                        ReturnScalar::Number => {
                            let v = f64::from_le_bytes(out_bytes[off..off + 8].try_into().unwrap());
                            if writer.set_f64(i, v).is_err() {
                                oom = true;
                                break;
                            }
                        }
                        ReturnScalar::Bool => {
                            writer.set_bool(i, out_bytes[off] != 0);
                        }
                    }
                }
                if !oom {
                    return Ok(writer.finish());
                }
            }
            Err(vm.make_range_error("out of memory"))
        }
    }
}

fn direct_call_error(vm: &mut Vm, name: &str, status: i32) -> JsValue {
    let err = vm.make_type_error(&format!(
        "direct function `{name}` failed with status {status}"
    ));
    let Some(ptr) = err.as_ptr().filter(|_| err.is_object()) else {
        return err;
    };
    let saved = vm.push_root(err);
    let atom = vm.roots.atoms.intern("code");
    let live = vm.root_at(saved).as_ptr().unwrap_or(ptr);
    let _ = put_own_prop_unchecked(vm, live, atom, JsValue::from_f64(f64::from(status)));
    let err = vm.root_at(saved);
    vm.pop_roots(saved);
    err
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::IbexAppCarrier;
    use exact_engine_api::Reply;
    use exact_js_api::direct::{ReturnField, TableColumn};
    use exact_js_api::EngineConfig;
    use exact_js_ibex_compile::{compile_bundle, BundleInput};
    use exact_library_carrier::Library;
    use exact_plan::builder::PlanBuilder;
    use exact_plan::Value;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn order_schema() -> TableSchema {
        TableSchema {
            name: "Order".into(),
            columns: vec![
                TableColumn {
                    name: "price".into(),
                    kind: TableScalar::Number,
                    nullable: false,
                },
                TableColumn {
                    name: "active".into(),
                    kind: TableScalar::Bool,
                    nullable: false,
                },
                TableColumn {
                    name: "name".into(),
                    kind: TableScalar::String,
                    nullable: false,
                },
            ],
        }
    }

    fn best_spec() -> DirectFunction {
        DirectFunction {
            name: "best".into(),
            params: vec![
                DirectParam::Table(order_schema()),
                DirectParam::Number,
                DirectParam::Bool,
                DirectParam::String,
            ],
            ret: DirectReturn::Record {
                name: "Best".into(),
                fields: vec![
                    ReturnField {
                        name: "total".into(),
                        kind: ReturnScalar::Number,
                    },
                    ReturnField {
                        name: "active".into(),
                        kind: ReturnScalar::Bool,
                    },
                ],
            },
        }
    }

    fn fail_spec() -> DirectFunction {
        DirectFunction {
            name: "failCode".into(),
            params: vec![DirectParam::Number],
            ret: DirectReturn::Number,
        }
    }

    fn panic_spec() -> DirectFunction {
        DirectFunction {
            name: "willPanic".into(),
            params: vec![],
            ret: DirectReturn::Number,
        }
    }

    static SEEN_PTRS: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];
    static CALL_COUNT: AtomicUsize = AtomicUsize::new(0);

    #[repr(C)]
    struct BestResult {
        total: f64,
        active: u8,
    }

    // Minimal direct reader over IBSL v1 matching `exact_app::Rows`: header is 64 bytes,
    // row stride is 24 bytes (price@0: f64, active@8: u32, name@12: (u32, u32)).
    unsafe extern "C" fn direct_best(args: *const abi::DirectArg, out: *mut c_void) -> i32 {
        let view = (*args).view;
        let idx = CALL_COUNT.fetch_add(1, Ordering::Relaxed);
        if idx < SEEN_PTRS.len() {
            SEEN_PTRS[idx].store(view.bytes.data as usize, Ordering::Relaxed);
        }
        let min_price = (*args.add(1)).number;
        let only_active = (*args.add(2)).boolean != 0;
        let tag_bytes = (*args.add(3)).bytes;
        let tag = if tag_bytes.length == 0 {
            ""
        } else {
            let slice = core::slice::from_raw_parts(tag_bytes.data, tag_bytes.length);
            match core::str::from_utf8(slice) {
                Ok(s) => s,
                Err(_) => return -22,
            }
        };
        let bytes = core::slice::from_raw_parts(view.bytes.data, view.bytes.length);
        if bytes.len() < 64 || &bytes[0..4] != b"IBSL" {
            return -22;
        }
        let row_count = u32::from_le_bytes(bytes[24..28].try_into().unwrap()) as usize;
        let row_stride = u32::from_le_bytes(bytes[28..32].try_into().unwrap()) as usize;
        let rows_off = u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as usize;
        let pool_off = u32::from_le_bytes(bytes[44..48].try_into().unwrap()) as usize;
        let pool_len = u32::from_le_bytes(bytes[48..52].try_into().unwrap()) as usize;
        let pool = &bytes[pool_off..pool_off + pool_len];

        let mut total = 0.0f64;
        let mut any = false;
        for i in 0..row_count {
            let row = &bytes[rows_off + i * row_stride..rows_off + (i + 1) * row_stride];
            let price = f64::from_le_bytes(row[0..8].try_into().unwrap());
            let active = u32::from_le_bytes(row[8..12].try_into().unwrap()) != 0;
            let name_off = u32::from_le_bytes(row[12..16].try_into().unwrap()) as usize;
            let name_len = u32::from_le_bytes(row[16..20].try_into().unwrap()) as usize;
            let name = core::str::from_utf8_unchecked(&pool[name_off..name_off + name_len]);
            if (!only_active || active)
                && price >= min_price
                && (tag.is_empty() || name.starts_with(tag))
            {
                total += price;
                any = true;
            }
        }
        out.cast::<BestResult>().write(BestResult {
            total,
            active: u8::from(any),
        });
        0
    }

    unsafe extern "C" fn direct_fail(args: *const abi::DirectArg, _out: *mut c_void) -> i32 {
        (*args).number as i32
    }

    unsafe extern "C" fn direct_panic(_args: *const abi::DirectArg, _out: *mut c_void) -> i32 {
        match std::panic::catch_unwind(|| {
            panic!("simulated panic inside direct function");
        }) {
            Ok(()) => 0,
            Err(_) => -1,
        }
    }

    unsafe extern "C" fn noop_open(_: *const abi::Host) -> *mut c_void {
        core::ptr::null_mut()
    }
    unsafe extern "C" fn noop_turn(
        _: *mut c_void,
        _: *const abi::Batch,
        _: *mut abi::Batch,
    ) -> i32 {
        0
    }
    unsafe extern "C" fn noop_release(_: *mut c_void) {}
    unsafe extern "C" fn noop_close(_: *mut c_void) {}

    fn make_library(entries: Vec<(String, String, *const c_void)>) -> Library {
        let mut items = Vec::with_capacity(entries.len());
        let mut ptrs = Vec::with_capacity(entries.len());
        for (name, digest, func) in entries {
            items.push(Value::list(vec![
                Value::Number(f64::from(abi::export::FUNCTION)),
                Value::str(&name),
                Value::str(&digest),
            ]));
            ptrs.push(func);
        }
        let encoded = Value::list(items).to_bytes();
        let exports_bytes: &'static [u8] = Box::leak(encoded.into_boxed_slice());
        let fn_slice: &'static [*const c_void] = Box::leak(ptrs.into_boxed_slice());
        let table: &'static abi::Library = Box::leak(Box::new(abi::Library {
            version: abi::VERSION,
            size: core::mem::size_of::<abi::Library>() as u32,
            exports: abi::Bytes {
                data: exports_bytes.as_ptr(),
                length: exports_bytes.len(),
            },
            functions: if fn_slice.is_empty() {
                core::ptr::null()
            } else {
                fn_slice.as_ptr()
            },
            function_count: fn_slice.len(),
            open: noop_open,
            turn: noop_turn,
            release: noop_release,
            close: noop_close,
        }));
        // SAFETY: `table` is leaked `'static` valid library metadata for the unit test.
        unsafe { Library::new(table as *const abi::Library).unwrap() }
    }

    fn compile_direct_ibc(js: &str, trailer: &DirectTrailer) -> Vec<u8> {
        let export_clause = "export { run };";
        let full = format!("{js}\n{export_clause}");
        let start = full.len() - export_clause.len();
        let range = start..full.len();
        let bindings = vec![("run".to_owned(), "run".to_owned())];
        let mut input = BundleInput::admit(&full, range.clone(), &bindings).expect("admit");
        if !trailer.functions.is_empty() {
            input = input.with_direct_app();
        }
        if !trailer.tables.is_empty() {
            input = input.with_tables();
        }
        let compiled = compile_bundle("app.mjs", &input, Some(range)).expect("compile_bundle");
        compiled.with_direct_trailer(trailer).bytes
    }

    fn number_plan(source_name: &str) -> exact_plan::Plan {
        let mut b = PlanBuilder::new(0, 0);
        let num = b.primitive(exact_plan::TypeKind::Number);
        b.source(source_name, &[], num);
        b.finish().unwrap()
    }

    fn run_number_call(carrier: &mut IbexAppCarrier, source_name: &str) -> Result<f64, String> {
        let args = Value::list(vec![]).to_bytes();
        match carrier.reply(None, source_name, &args) {
            Reply::Called(Ok(bytes)) => match Value::from_bytes(&bytes).unwrap() {
                Value::Number(n) => Ok(n),
                other => Err(format!("expected Number, got {other:?}")),
            },
            Reply::Called(Err(fail)) => Err(fail.message),
            other => Err(format!("unexpected reply: {other:?}")),
        }
    }

    #[test]
    fn direct_call_zero_copy_reads_table_and_returns_record() {
        let trailer = DirectTrailer {
            tables: vec![order_schema()],
            functions: vec![best_spec()],
        };
        let js = r#"
import { best } from "exact:app";
import { table } from "exact:table";
function run() {
    const orders = table.Order([
        { price: 5, active: true, name: "apple" },
        { price: 15, active: true, name: "apricot" },
        { price: 25, active: false, name: "avocado" },
        { price: 30, active: true, name: "banana" },
    ]);
    const r1 = best(orders, 10, true, "a");
    const r2 = best(orders, 10, true, "a");
    if (orders.length !== 4) throw new Error("bad length");
    const row1 = orders.get(1);
    if (row1.name !== "apricot" || row1.price !== 15 || row1.active !== true) {
        throw new Error("bad row1");
    }
    return r1.active && r2.active ? r1.total + r2.total : -1;
}
"#;
        let ibc = compile_direct_ibc(js, &trailer);
        let lib = make_library(vec![(
            "best".into(),
            best_spec().digest(),
            direct_best as *const c_void,
        )]);
        let plan = number_plan("run");
        CALL_COUNT.store(0, Ordering::Relaxed);
        SEEN_PTRS[0].store(0, Ordering::Relaxed);
        SEEN_PTRS[1].store(0, Ordering::Relaxed);
        let mut carrier = IbexAppCarrier::from_plan(plan, ibc, EngineConfig::default())
            .unwrap()
            .with_direct_libraries(vec![lib])
            .unwrap();
        let val = run_number_call(&mut carrier, "run").unwrap();
        assert_eq!(val, 30.0);
        // Both direct calls saw the exact same backing slab pointer: zero bytes copied.
        let p0 = SEEN_PTRS[0].load(Ordering::Relaxed);
        let p1 = SEEN_PTRS[1].load(Ordering::Relaxed);
        assert!(
            p0 != 0 && p0 == p1,
            "expected identical slab pointers, got {p0:#x} vs {p1:#x}"
        );
    }

    #[test]
    fn lazy_table_unread_rows_allocate_no_js_objects_and_gc_drops_table() {
        let schema = order_schema();
        let mut vm = Vm::new(ibex_vm::VmConfig::default()).unwrap();
        let ns = mint_table_binding(&mut vm, &[schema.clone()]).unwrap();
        let saved = vm.push_root(ns);
        let table_atom = vm.roots.atoms.intern("table");
        let v = vm.root_at(saved);
        let table_obj = get_prop_result(&mut vm, v, table_atom, None).unwrap();
        let r_table = vm.push_root(table_obj);
        let order_atom = vm.roots.atoms.intern("Order");
        let v = vm.root_at(r_table);
        let ctor = get_prop_result(&mut vm, v, order_atom, None).unwrap();
        let r_ctor = vm.push_root(ctor);

        // Build a 1,000-row JS array via a tiny module so we can pass it to `table.Order(rows)`.
        let bc = ibex_compile::compile_source(
            "export function make() { const out = []; for (let i = 0; i < 1000; i++) out.push({ price: i, active: i % 2 === 0, name: 'item-' + i }); return out; }",
            &ibex_compile::CompileOptions {
                filename: "make.js".into(),
                return_module_namespace: true,
                ..Default::default()
            },
        )
        .unwrap();
        let make_ns = vm.run_module(bc).unwrap();
        let r_make_ns = vm.push_root(make_ns);
        let make_atom = vm.roots.atoms.intern("make");
        let v = vm.root_at(r_make_ns);
        let make_fn = get_prop_result(&mut vm, v, make_atom, None).unwrap();
        let rows_js = vm.call_value(make_fn, JsValue::UNDEFINED, &[]).unwrap();
        vm.pop_roots(r_make_ns);

        let r_rows = vm.push_root(rows_js);
        let caps_before = vm.cap_live_count();
        let ctor_v = vm.root_at(r_ctor);
        let rows_v = vm.root_at(r_rows);
        let tbl = vm
            .call_value(ctor_v, JsValue::UNDEFINED, &[rows_v])
            .unwrap();
        // Release the input array and collect so only the Table object remains live.
        vm.pop_roots(r_rows);
        let r_tbl = vm.push_root(tbl);
        vm.collect_major().unwrap();
        let caps_with_table = vm.cap_live_count();
        assert_eq!(
            caps_with_table,
            caps_before + 1,
            "Table must hold exactly one host-data cap slot"
        );

        // Reading `length` and zero rows allocates zero row objects.
        let charged_before_get = vm.heap.charged_bytes();
        let len_atom = vm.roots.atoms.intern("length");
        let tbl_v = vm.root_at(r_tbl);
        let len_val = get_prop_result(&mut vm, tbl_v, len_atom, None).unwrap();
        assert_eq!(len_val.as_f64(), Some(1000.0));
        assert_eq!(vm.heap.charged_bytes(), charged_before_get);

        // Reading row 999 materializes only that single row.
        let get_atom = vm.roots.atoms.intern("get");
        let tbl_v = vm.root_at(r_tbl);
        let get_fn = get_prop_result(&mut vm, tbl_v, get_atom, None).unwrap();
        let tbl_v = vm.root_at(r_tbl);
        let row = vm
            .call_value(get_fn, tbl_v, &[JsValue::from_f64(999.0)])
            .unwrap();
        let r_row = vm.push_root(row);
        let charged_after_one = vm.heap.charged_bytes();
        let one_row_bytes = charged_after_one - charged_before_get;
        // One row is tiny (a few dozen bytes), far smaller than 1,000 materialized rows.
        assert!(one_row_bytes > 0 && one_row_bytes < 4096);
        let price_atom = vm.roots.atoms.intern("price");
        let row_v = vm.root_at(r_row);
        assert_eq!(
            get_prop_result(&mut vm, row_v, price_atom, None)
                .unwrap()
                .as_f64(),
            Some(999.0)
        );
        vm.pop_roots(r_row);

        // Dropping the last JS reference to the table lets GC reclaim its `TableHandle` slot.
        vm.pop_roots(r_tbl);
        vm.collect_major().unwrap();
        assert_eq!(
            vm.cap_live_count(),
            caps_before,
            "GC must drop TableHandle and release the underlying slab when unreachable"
        );
        vm.pop_roots(saved);
    }

    #[test]
    fn nonzero_return_and_panic_become_js_exceptions() {
        let trailer = DirectTrailer {
            tables: vec![],
            functions: vec![fail_spec(), panic_spec()],
        };
        let js = r#"
import { failCode, willPanic } from "exact:app";
function run() {
    let seen = 0;
    try {
        failCode(42);
        return -1;
    } catch (e) {
        seen += e.code;
    }
    try {
        willPanic();
        return -2;
    } catch (e) {
        seen += (e.code === -1 ? 100 : 0);
    }
    return seen;
}
"#;
        let ibc = compile_direct_ibc(js, &trailer);
        let lib = make_library(vec![
            (
                "failCode".into(),
                fail_spec().digest(),
                direct_fail as *const c_void,
            ),
            (
                "willPanic".into(),
                panic_spec().digest(),
                direct_panic as *const c_void,
            ),
        ]);
        let mut carrier =
            IbexAppCarrier::from_plan(number_plan("run"), ibc, EngineConfig::default())
                .unwrap()
                .with_direct_libraries(vec![lib])
                .unwrap();
        assert_eq!(run_number_call(&mut carrier, "run").unwrap(), 142.0);
    }

    #[test]
    fn open_check_refuses_missing_or_mismatched_direct_function_and_unbound_host() {
        let trailer = DirectTrailer {
            tables: vec![order_schema()],
            functions: vec![best_spec()],
        };
        let js = r#"
import { best } from "exact:app";
import { table } from "exact:table";
function run() {
    return best(table.Order([]), 0, false, "").total;
}
"#;
        let ibc = compile_direct_ibc(js, &trailer);

        // Missing function refused on open.
        let empty_lib = make_library(vec![]);
        let err = check_direct_libraries(&ibc, &[empty_lib.clone()]).unwrap_err();
        assert!(
            err.contains("best") && err.contains("does not offer"),
            "{err}"
        );

        // Wrong digest (type mismatch) refused on open.
        let wrong_digest_lib = make_library(vec![(
            "best".into(),
            "0000000000000000000000000000000000000000000000000000000000000000".into(),
            direct_best as *const c_void,
        )]);
        let err = check_direct_libraries(&ibc, &[wrong_digest_lib.clone()]).unwrap_err();
        assert!(err.contains("best") && err.contains("other types"), "{err}");

        let err =
            IbexAppCarrier::from_plan(number_plan("run"), ibc.clone(), EngineConfig::default())
                .unwrap()
                .with_direct_libraries(vec![wrong_digest_lib])
                .err()
                .expect("mismatch must fail");
        assert!(err.contains("other types"), "{err}");

        // Running without binding direct libraries is refused.
        let mut unbound =
            IbexAppCarrier::from_plan(number_plan("run"), ibc, EngineConfig::default()).unwrap();
        let err = run_number_call(&mut unbound, "run").unwrap_err();
        assert!(err.contains("exact:app"), "{err}");
    }
}
