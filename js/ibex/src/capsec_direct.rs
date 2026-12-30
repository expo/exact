//! Direct functions (`exact:app`) and zero-copy shared tables (`exact:table`) for compiled app
//! code (LLP 1279 D1, D4). Compiled only when the `direct` feature is enabled (P9).

use crate::capsec::wrap_frozen_binding;
use exact_js_api::direct::{
    check_direct_exports, DirectFunction, DirectParam, DirectReturn, DirectTrailer, ReturnLayout,
    ReturnScalar, TableScalar, TableSchema, MAX_DIRECT_PARAMS,
};
use exact_library_abi as abi;
use exact_library_carrier::Library;
use exact_slab::{MAX_BYTES, SLAB_DIR_ENTRY_BYTES, SLAB_HEADER_BYTES};
use ibex_heap::{ArrayCell, CellHeader, CellKind, ProxyCell};
use ibex_seam::slab::{
    RegisteredSlabShape, SlabError, SlabFieldKind, StringOffsetMode, TypedSlab, TypedSlabBuilder,
    TypedSlabSchema,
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
use std::fmt::Display;
use std::rc::Rc;
use std::sync::Arc;

pub(crate) type Mint = Arc<dyn Fn(&mut Vm, &str) -> Result<JsValue, JsValue> + Send + Sync>;

/// Backing payload attached to a JS `Table<Row>` wrapper; GC drops this and releases the slab.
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

/// Checks that `libraries` offer every direct function in `ibc_bytes` with the exact SHA-256 type
/// digest. Returns `Ok(())` when `ibc_bytes` has no `XD01` trailer.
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

pub(crate) fn bind(
    trailer: &DirectTrailer,
    libraries: &[Library],
) -> Result<(Option<Mint>, Option<Mint>), String> {
    let bound = Arc::new(resolve_functions(trailer, libraries)?);
    let tables = Arc::new(trailer.tables.clone());
    let app_mint = (!bound.is_empty()).then(|| {
        let bound = bound.clone();
        Arc::new(move |vm: &mut Vm, _: &str| mint_app_binding(vm, &bound)) as Mint
    });
    let table_mint = (!tables.is_empty()).then(|| {
        let tables = tables.clone();
        Arc::new(move |vm: &mut Vm, _: &str| mint_table_binding(vm, &tables)) as Mint
    });
    Ok((app_mint, table_mint))
}

/// Bindings for host-side export verification where the target native library cannot be dlopened
/// on the build host (e.g. Android APK verification on macOS/Linux).
pub(crate) fn bind_stub(trailer: &DirectTrailer) -> (Option<Mint>, Option<Mint>) {
    let names: Arc<Vec<String>> =
        Arc::new(trailer.functions.iter().map(|f| f.name.clone()).collect());
    let tables = Arc::new(trailer.tables.clone());
    let app_mint = (!names.is_empty()).then(|| {
        Arc::new(move |vm: &mut Vm, _: &str| {
            let mut scope = vm.root_scope();
            let mut fns = Vec::with_capacity(names.len());
            for name in names.iter() {
                let n = name.clone();
                let (js_fn, _) = scope
                    .vm()
                    .mint_host_cap(
                        "exact:app.stub",
                        Box::new(move |vm, _, _| {
                            Err(type_err(
                                vm,
                                format!(
                                    "direct function `{n}` cannot run during export verification"
                                ),
                            ))
                        }),
                    )
                    .map_err(|_| range_err(scope.vm(), "capability table exhausted"))?;
                fns.push((name.as_str(), scope.root(js_fn)));
            }
            let entries: Vec<_> = fns.iter().map(|&(n, h)| (n, scope.get(h))).collect();
            wrap_frozen_binding(scope.vm(), &entries)
        }) as Mint
    });
    let table_mint = (!tables.is_empty())
        .then(|| Arc::new(move |vm: &mut Vm, _: &str| mint_table_binding(vm, &tables)) as Mint);
    (app_mint, table_mint)
}

fn resolve_functions(
    trailer: &DirectTrailer,
    libraries: &[Library],
) -> Result<Vec<BoundDirectFn>, String> {
    let offered: Vec<_> = libraries
        .iter()
        .flat_map(Library::exports)
        .filter(|e| e.function)
        .map(|e| (e.name.clone(), e.digest.clone()))
        .collect();
    let required: Vec<_> = trailer
        .functions
        .iter()
        .map(|f| (f.name.clone(), f.digest()))
        .collect();
    check_direct_exports(&required, &offered)?;

    Ok(trailer
        .functions
        .iter()
        .map(|spec| {
            let raw = libraries
                .iter()
                .find_map(|lib| lib.function(&spec.name, &spec.digest()))
                .expect("verified by check_direct_exports");
            // SAFETY: `check_direct_exports` and `Library::function` matched the SHA-256 digest.
            let fn_ptr: abi::DirectFn = unsafe { core::mem::transmute(raw) };
            let param_schemas = spec
                .params
                .iter()
                .map(|p| match p {
                    DirectParam::Table(s) => Some(s.schema_id()),
                    _ => None,
                })
                .collect();
            BoundDirectFn {
                ret_layout: spec.ret.c_layout(),
                spec: spec.clone(),
                fn_ptr,
                param_schemas,
            }
        })
        .collect())
}

fn type_err(vm: &mut Vm, msg: impl Display) -> JsValue {
    vm.make_type_error(&msg.to_string())
}

fn range_err(vm: &mut Vm, msg: impl Display) -> JsValue {
    vm.make_range_error(&msg.to_string())
}

const MAX_SAFE_INT: f64 = 9_007_199_254_740_991.0;

fn non_neg_int(v: JsValue) -> Option<usize> {
    v.as_f64()
        .filter(|n| n.is_finite() && *n >= 0.0 && *n <= MAX_SAFE_INT && n.fract() == 0.0)
        .and_then(|n| usize::try_from(n as u64).ok())
}

fn mint_table_binding(vm: &mut Vm, schemas: &[TableSchema]) -> Result<JsValue, JsValue> {
    let mut scope = vm.root_scope();
    let (get_fn, _) = scope
        .vm()
        .mint_host_method_cap(
            "exact:table.get",
            Box::new(|vm, _cap, this, args| {
                let index = args
                    .first()
                    .copied()
                    .and_then(non_neg_int)
                    .ok_or_else(|| range_err(vm, "table.get(index) index out of range"))?;
                let (slab, reg) = {
                    let Some((h, _)) = vm.host_data::<TableHandle>(this) else {
                        return Err(type_err(vm, "table.get must be called on a Table"));
                    };
                    if index >= h.slab.row_count() {
                        return Err(range_err(vm, "table.get(index) index out of range"));
                    }
                    (h.slab.clone(), h.reg.clone())
                };
                slab.materialize_row_to_js(vm, &reg, index)
                    .map_err(|e| type_err(vm, e))
            }),
        )
        .map_err(|_| range_err(scope.vm(), "capability table exhausted"))?;
    let proto = wrap_frozen_binding(scope.vm(), &[("get", get_fn)])?;
    let h_proto = scope.root(proto);
    let proto_slot = scope.vm().roots.atoms.intern_internal("ExactTableProto");
    let global = scope.vm().roots.intrinsics.global_obj;
    let live_proto = scope.get(h_proto);
    put_own_prop_with_attrs(scope.vm(), global, proto_slot, live_proto, 0)
        .map_err(|_| range_err(scope.vm(), "out of memory"))?;

    let mut ctors = Vec::with_capacity(schemas.len());
    for schema in schemas {
        let Some(slab_schema) = to_ibex_schema(schema) else {
            return Err(type_err(
                scope.vm(),
                format!(
                    "Record `{}` has a field type that flat tables do not support.",
                    schema.name
                ),
            ));
        };
        let reg = Rc::new(
            slab_schema
                .register_in_vm(scope.vm())
                .map_err(|e| type_err(scope.vm(), e))?,
        );
        let schema_id = schema.schema_id();
        let (ctor, _) = scope
            .vm()
            .mint_host_cap(
                "exact:table.ctor",
                Box::new(move |vm, _cap, args| {
                    let slab = encode_js_array_to_slab(
                        vm,
                        &reg,
                        args.first().copied().unwrap_or(JsValue::UNDEFINED),
                    )?;
                    let row_count = slab.row_count();
                    let global = JsValue::from_object(vm.roots.intrinsics.global_obj);
                    let proto_ptr = get_prop_by_atom(vm, global, proto_slot)
                        .as_ptr()
                        .ok_or_else(|| type_err(vm, "exact:table prototype missing"))?;
                    let mut s = vm.root_scope();
                    let obj = alloc_object_with_proto(s.vm(), proto_ptr, 2)
                        .map_err(|_| range_err(s.vm(), "out of memory"))?;
                    let h_obj = s.root(JsValue::from_object(obj));
                    let len_atom = s.vm().roots.atoms.intern("length");
                    let ptr = s.get_ptr(h_obj);
                    put_own_prop_unchecked(
                        s.vm(),
                        ptr,
                        len_atom,
                        JsValue::from_f64(row_count as f64),
                    )
                    .map_err(|_| range_err(s.vm(), "out of memory"))?;
                    let live = s.get(h_obj);
                    let attached = s
                        .vm()
                        .attach_host_data(
                            live,
                            TableHandle {
                                slab,
                                schema_id,
                                reg: reg.clone(),
                            },
                            JsValue::UNDEFINED,
                        )
                        .map_err(|_| range_err(s.vm(), "capability table exhausted"))?;
                    freeze_object(s.vm(), attached.as_ptr().unwrap());
                    Ok(attached)
                }),
            )
            .map_err(|_| range_err(scope.vm(), "capability table exhausted"))?;
        ctors.push((schema.name.as_str(), scope.root(ctor)));
    }

    let entries: Vec<_> = ctors.iter().map(|&(n, h)| (n, scope.get(h))).collect();
    let table_obj = wrap_frozen_binding(scope.vm(), &entries)?;
    let h_table = scope.root(table_obj);
    let live_table = scope.get(h_table);
    wrap_frozen_binding(scope.vm(), &[("table", live_table)])
}

fn to_ibex_schema(schema: &TableSchema) -> Option<TypedSlabSchema> {
    let fields: Vec<_> = schema
        .columns
        .iter()
        .map(|col| {
            let kind = match col.kind {
                TableScalar::F64 => SlabFieldKind::F64,
                TableScalar::Bool => SlabFieldKind::Bool,
                TableScalar::Str => SlabFieldKind::Str,
                _ => return None,
            };
            Some((col.name.clone(), kind, col.nullable))
        })
        .collect::<Option<_>>()?;
    TypedSlabSchema::new(schema.schema_id(), fields).ok()
}

fn is_js_array(vm: &mut Vm, mut val: JsValue) -> Result<bool, JsValue> {
    for _ in 0..64 {
        let Some((ptr, hdr)) = cell_hdr(vm, val) else {
            return Ok(false);
        };
        match hdr.kind() {
            Some(CellKind::Array) => return Ok(true),
            Some(CellKind::Object) if ptr == vm.roots.intrinsics.array_proto => return Ok(true),
            Some(CellKind::Proxy) => {
                // SAFETY: `hdr.kind()` verified `CellKind::Proxy`.
                let (revoked, target) = unsafe {
                    let c = &*(vm.heap.ptr_to_raw(ptr) as *const ProxyCell);
                    (c.header.extra != 0, c.target)
                };
                if revoked || target.is_null() {
                    return Err(type_err(
                        vm,
                        "Cannot perform 'IsArray' on a proxy that has been revoked",
                    ));
                }
                val = JsValue::from_object(target);
            }
            _ => return Ok(false),
        }
    }
    Ok(false)
}

fn encode_js_array_to_slab(
    vm: &mut Vm,
    reg: &RegisteredSlabShape,
    arr_val: JsValue,
) -> Result<TypedSlab, JsValue> {
    if !is_js_array(vm, arr_val)? {
        return Err(type_err(
            vm,
            "table constructor requires an array of records",
        ));
    }
    let mut scope = vm.root_scope();
    let h_arr = scope.root(arr_val);
    let is_direct_array =
        cell_hdr(scope.vm(), arr_val).is_some_and(|(_, h)| h.kind() == Some(CellKind::Array));
    let len = if is_direct_array {
        array_len(scope.vm(), arr_val.as_ptr().unwrap())
    } else {
        let len_atom = scope.vm().wk.length;
        let v = get_prop_result(scope.vm(), arr_val, len_atom, None)?;
        non_neg_int(v).ok_or_else(|| {
            range_err(
                scope.vm(),
                "table rows.length must be a non-negative integer",
            )
        })?
    };
    let per_row = SLAB_DIR_ENTRY_BYTES.saturating_add(reg.schema.row_stride as usize);
    let min_bytes = len
        .checked_mul(per_row)
        .and_then(|n| SLAB_HEADER_BYTES.checked_add(n));
    if min_bytes.is_none_or(|b| b > MAX_BYTES) {
        return Err(range_err(scope.vm(), "table exceeds 16 MiB limit"));
    }
    let mut builder =
        TypedSlabBuilder::new(&reg.schema, 1, len, StringOffsetMode::Utf8Bytes, MAX_BYTES);
    for i in 0..len {
        let live_arr = scope.get(h_arr);
        let row_val = if is_direct_array && array_has_no_own_props(scope.vm(), live_arr) {
            let direct = array_get(scope.vm(), live_arr.as_ptr().unwrap(), i);
            if direct.is_object() {
                direct
            } else {
                let key = scope.vm().roots.atoms.intern(&i.to_string());
                get_prop_result(scope.vm(), live_arr, key, None)?
            }
        } else {
            let key = scope.vm().roots.atoms.intern(&i.to_string());
            get_prop_result(scope.vm(), live_arr, key, None)?
        };
        if !row_val.is_object() {
            return Err(type_err(
                scope.vm(),
                format!("table row {i} must be an object"),
            ));
        }
        encode_js_row(scope.vm(), reg, row_val, i, &mut builder)?;
    }
    let slab = builder.finish().map_err(|e| range_err(scope.vm(), e))?;
    if slab.as_bytes().len() > MAX_BYTES {
        return Err(range_err(scope.vm(), "table exceeds 16 MiB limit"));
    }
    Ok(slab)
}

#[inline]
fn array_has_no_own_props(vm: &Vm, arr_val: JsValue) -> bool {
    let Some(ptr) = arr_val.as_ptr().filter(|p| !p.is_null()) else {
        return false;
    };
    // SAFETY: caller checked `CellKind::Array` for `arr_val`.
    unsafe {
        (*(vm.heap.ptr_to_raw(ptr) as *const ArrayCell))
            .props
            .is_null()
    }
}

fn encode_js_row(
    vm: &mut Vm,
    reg: &RegisteredSlabShape,
    row_val: JsValue,
    row_index: usize,
    builder: &mut TypedSlabBuilder<'_>,
) -> Result<(), JsValue> {
    let mut scope = vm.root_scope();
    let h_row = scope.root(row_val);
    let fast_ptr = cell_hdr(scope.vm(), row_val)
        .filter(|(_, h)| {
            h.kind() == Some(CellKind::Object)
                && h.extra == reg.record.shape_id
                && !scope.vm().shapes.has_accessor(h.extra)
        })
        .map(|(ptr, _)| ptr);
    builder
        .begin_row(0, 1, 0)
        .map_err(|e| range_err(scope.vm(), e))?;

    for (i, ((atom, slot, _, _), field)) in
        reg.record.fields.iter().zip(&reg.schema.fields).enumerate()
    {
        let fv = if let Some(ptr) = fast_ptr {
            read_own_slot(scope.vm(), ptr, *slot)
        } else {
            let live = scope.get(h_row);
            get_prop_result(scope.vm(), live, *atom, None)?
        };
        if fv.is_null() || fv.is_undefined() || fv.is_empty() {
            if field.nullable {
                builder.set_null(i).map_err(|e| type_err(scope.vm(), e))?;
                continue;
            }
            return Err(type_err(
                scope.vm(),
                format!(
                    "table row {row_index} field `{}` cannot be null",
                    field.name
                ),
            ));
        }
        let bad = |want| {
            format!(
                "table row {row_index} field `{}` expects {want}",
                field.name
            )
        };
        match field.kind {
            SlabFieldKind::F64 => {
                let Some(n) = fv.as_f64().filter(|n| n.is_finite()) else {
                    return Err(type_err(scope.vm(), bad("a finite number")));
                };
                builder.set_f64(i, n).map_err(|e| type_err(scope.vm(), e))?;
            }
            SlabFieldKind::Bool => {
                let Some(b) = fv.as_bool() else {
                    return Err(type_err(scope.vm(), bad("a boolean")));
                };
                builder
                    .set_bool(i, b)
                    .map_err(|e| type_err(scope.vm(), e))?;
            }
            SlabFieldKind::Str => {
                let Some(s) = as_str_cow(scope.vm(), fv) else {
                    return Err(type_err(scope.vm(), bad("a string")));
                };
                if let Err(e) = builder.set_str(i, &s) {
                    return Err(match e {
                        SlabError::BudgetExceeded { .. } => range_err(scope.vm(), e),
                        other => type_err(scope.vm(), other),
                    });
                }
            }
            _ => return Err(type_err(scope.vm(), bad("a supported scalar"))),
        }
    }
    builder.finish_row().map_err(|e| range_err(scope.vm(), e))
}

#[inline]
fn cell_hdr(vm: &Vm, val: JsValue) -> Option<(HeapPtr32, CellHeader)> {
    let ptr = val.as_ptr().filter(|p| !p.is_null())?;
    // SAFETY: `ptr` is a live JS heap pointer from `val`.
    Some((ptr, unsafe {
        *(vm.heap.ptr_to_raw(ptr) as *const CellHeader)
    }))
}

fn mint_app_binding(vm: &mut Vm, functions: &[BoundDirectFn]) -> Result<JsValue, JsValue> {
    let mut scope = vm.root_scope();
    let mut fns = Vec::with_capacity(functions.len());

    for func in functions {
        let ret_shape = match &func.spec.ret {
            DirectReturn::Record { fields, .. } => {
                let slab_fields: Vec<_> = fields
                    .iter()
                    .map(|f| {
                        let k = match f.kind {
                            ReturnScalar::Number => SlabFieldKind::F64,
                            ReturnScalar::Bool => SlabFieldKind::Bool,
                        };
                        (f.name.clone(), k, false)
                    })
                    .collect();
                let reg = TypedSlabSchema::new(0, slab_fields)
                    .and_then(|s| s.register_in_vm(scope.vm()))
                    .map_err(|e| type_err(scope.vm(), e))?;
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

        let (js_fn, _) = scope
            .vm()
            .mint_host_cap(
                "exact:app.call",
                Box::new(move |vm, _cap, args| {
                    if args.len() != params.len() {
                        return Err(type_err(
                            vm,
                            format!(
                                "direct function `{name}` expects {} arguments, got {}",
                                params.len(),
                                args.len()
                            ),
                        ));
                    }
                    let mut raw_args = [abi::DirectArg::ZERO; MAX_DIRECT_PARAMS];
                    let mut owned_strings: Vec<Box<str>> = Vec::new();
                    for (i, param) in params.iter().enumerate() {
                        raw_args[i] = marshal_arg(
                            vm,
                            &name,
                            i,
                            param,
                            param_schemas[i],
                            args[i],
                            &mut owned_strings,
                        )?;
                    }
                    // 64 words = 512 bytes: covers the maximum 64-field `f64` return struct.
                    let mut out_words = [core::mem::MaybeUninit::<u64>::uninit(); 64];
                    // SAFETY: `raw_args` views/strings stay live until after the call and
                    // `out_words` is 8-byte-aligned with at least `ret_layout.size` bytes.
                    let status =
                        unsafe { (fn_ptr)(raw_args.as_ptr(), out_words.as_mut_ptr().cast()) };
                    drop(owned_strings);
                    if status != 0 {
                        return Err(direct_call_error(vm, &name, status));
                    }
                    // SAFETY: `fn_ptr` returned 0 and initialized every field of `ret` in `out_words`.
                    unsafe {
                        decode_direct_return(
                            vm,
                            &ret,
                            &ret_layout,
                            ret_shape.as_deref(),
                            out_words.as_ptr().cast(),
                        )
                    }
                }),
            )
            .map_err(|_| range_err(scope.vm(), "capability table exhausted"))?;
        fns.push((func.spec.name.as_str(), scope.root(js_fn)));
    }

    let entries: Vec<_> = fns.iter().map(|&(n, h)| (n, scope.get(h))).collect();
    wrap_frozen_binding(scope.vm(), &entries)
}

#[inline]
fn marshal_arg(
    vm: &mut Vm,
    name: &str,
    i: usize,
    param: &DirectParam,
    expected_schema: Option<u64>,
    arg: JsValue,
    owned_strings: &mut Vec<Box<str>>,
) -> Result<abi::DirectArg, JsValue> {
    let bad = |vm: &mut Vm, want: &str| {
        type_err(
            vm,
            format!("direct function `{name}` argument {i} expects {want}"),
        )
    };
    Ok(match param {
        DirectParam::Table(_) => {
            let Some((h, _)) = vm.host_data::<TableHandle>(arg) else {
                return Err(bad(vm, "a Table"));
            };
            if Some(h.schema_id) != expected_schema {
                return Err(bad(vm, "a matching Table schema"));
            }
            let bytes = h.slab.as_bytes();
            abi::DirectArg {
                view: abi::View {
                    handle: 1,
                    bytes: abi::Bytes {
                        data: bytes.as_ptr(),
                        length: bytes.len(),
                    },
                },
            }
        }
        DirectParam::Number => abi::DirectArg {
            number: arg
                .as_f64()
                .filter(|n| n.is_finite())
                .ok_or_else(|| bad(vm, "a finite number"))?,
        },
        DirectParam::Bool => abi::DirectArg {
            boolean: u8::from(arg.as_bool().ok_or_else(|| bad(vm, "a boolean"))?),
        },
        DirectParam::String => {
            let Some(text) = as_str_cow(vm, arg) else {
                return Err(bad(vm, "a string"));
            };
            let (data, length) = match text {
                std::borrow::Cow::Borrowed(s) => (s.as_ptr(), s.len()),
                std::borrow::Cow::Owned(s) => {
                    owned_strings.push(s.into_boxed_str());
                    let slot = owned_strings.last().unwrap();
                    (slot.as_ptr(), slot.len())
                }
            };
            abi::DirectArg {
                bytes: abi::Bytes { data, length },
            }
        }
    })
}

#[inline]
unsafe fn decode_direct_return(
    vm: &mut Vm,
    ret: &DirectReturn,
    layout: &ReturnLayout,
    shape: Option<&RegisteredRecordShape>,
    out_ptr: *const u8,
) -> Result<JsValue, JsValue> {
    match ret {
        DirectReturn::Number => {
            // SAFETY: `fn_ptr` wrote an `f64` at offset 0 of the 8-byte-aligned buffer.
            let v = unsafe { out_ptr.cast::<f64>().read() };
            Ok(JsValue::from_f64(v))
        }
        DirectReturn::Bool => {
            // SAFETY: `fn_ptr` wrote a `bool` byte at offset 0.
            let b = unsafe { *out_ptr != 0 };
            Ok(JsValue::from_bool(b))
        }
        DirectReturn::Record { fields, .. } => {
            if let Ok(mut writer) = RowWriter::new(vm, shape.expect("record shape")) {
                let mut ok = true;
                for (i, (field, &off)) in fields.iter().zip(&layout.field_offsets).enumerate() {
                    match field.kind {
                        ReturnScalar::Number => {
                            // SAFETY: `fn_ptr` initialized this `f64` field at `off` (skipping padding).
                            let v = unsafe { out_ptr.add(off).cast::<f64>().read_unaligned() };
                            if writer.set_f64(i, v).is_err() {
                                ok = false;
                                break;
                            }
                        }
                        ReturnScalar::Bool => {
                            // SAFETY: `fn_ptr` initialized this `bool` field at `off`.
                            let b = unsafe { *out_ptr.add(off) != 0 };
                            writer.set_bool(i, b);
                        }
                    }
                }
                if ok {
                    return Ok(writer.finish());
                }
            }
            Err(range_err(vm, "out of memory"))
        }
    }
}

fn direct_call_error(vm: &mut Vm, name: &str, status: i32) -> JsValue {
    let err = type_err(
        vm,
        format!("direct function `{name}` failed with status {status}"),
    );
    let Some(ptr) = err.as_ptr().filter(|_| err.is_object()) else {
        return err;
    };
    let mut scope = vm.root_scope();
    let h = scope.root(err);
    let atom = scope.vm().roots.atoms.intern("code");
    let live = scope.get(h).as_ptr().unwrap_or(ptr);
    let _ = put_own_prop_unchecked(scope.vm(), live, atom, JsValue::from_f64(f64::from(status)));
    scope.get(h)
}

#[cfg(test)]
#[path = "capsec_direct_tests.rs"]
mod tests;
