//! `ibex_vm` bridge for `CapSecSession` (only compiled with the `vm` feature).
use super::{CapSecSession, DenialReason, DenialRecord, LOCAL_NETWORK_GRANT};
use crate::capsec_carriers::{
    ExactEnvCarrier, ExactFsCarrier, ExactHttpCarrier, ExactNativeModuleCarrier, FsBackend,
    HttpTransport, NativeModuleDispatcher,
};
use crate::download::{self, Download, Written};
use crate::host::borrow_vm_str;
use crate::upload::{self, RequestBody};
use ibex_bc::CapManifest;
use ibex_heap::ElementsKind;
use ibex_value::Value as JsValue;
use ibex_vm::descriptor::freeze_object;
use ibex_vm::modules_rt::CapabilityResolver;
use ibex_vm::object::{
    alloc_array, alloc_object_with_proto, array_push, get_prop_result, put_own_prop_unchecked,
};
use ibex_vm::Vm;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

/// Gate 1 + Gate 2 [`CapabilityResolver`] bridging [`CapSecSession`] into `ibex_vm::Vm`.
#[derive(Clone)]
pub struct CapSecResolver {
    session: CapSecSession,
    env: Option<Arc<ExactEnvCarrier>>,
    fs: Option<Arc<ExactFsCarrier>>,
    http: Option<Arc<ExactHttpCarrier>>,
    secrets: Option<crate::capsec_secrets::Mint>,
    #[cfg(feature = "direct")]
    direct_app: Option<crate::capsec_direct::Mint>,
    #[cfg(feature = "direct")]
    direct_table: Option<crate::capsec_direct::Mint>,
    native_modules: Option<Arc<ExactNativeModuleCarrier>>,
}

impl CapSecResolver {
    /// Create a resolver wired to `session`. Attach carriers via builder methods before installing
    /// on `vm.set_cap_resolver(Box::new(resolver))`.
    pub fn new(session: CapSecSession) -> Self {
        Self {
            session,
            env: None,
            fs: None,
            http: None,
            secrets: None,
            #[cfg(feature = "direct")]
            direct_app: None,
            #[cfg(feature = "direct")]
            direct_table: None,
            native_modules: None,
        }
    }

    pub fn with_env(mut self, backend: BTreeMap<String, String>) -> Self {
        self.env = Some(Arc::new(ExactEnvCarrier::new(
            self.session.clone(),
            backend,
        )));
        self
    }

    pub fn with_fs(mut self, backend: Arc<dyn FsBackend>) -> Self {
        self.fs = Some(Arc::new(ExactFsCarrier::new(self.session.clone(), backend)));
        self
    }

    pub fn with_http(mut self, backend: Arc<dyn HttpTransport>) -> Self {
        self.http = Some(Arc::new(ExactHttpCarrier::new(
            self.session.clone(),
            backend,
        )));
        self
    }

    /// Like [`Self::with_http`], but a request leaves only while `armed` is set. The host sets
    /// it for the duration of a declared operation, so evaluating the module or calling any
    /// other export sends nothing.
    pub fn with_gated_http(
        mut self,
        backend: Arc<dyn HttpTransport>,
        armed: Arc<std::sync::atomic::AtomicBool>,
    ) -> Self {
        self.http = Some(Arc::new(
            ExactHttpCarrier::new(self.session.clone(), backend).gated(armed),
        ));
        self
    }

    /// Bind `exact:secrets` to what `mint` makes.
    pub(crate) fn with_secrets(mut self, mint: crate::capsec_secrets::Mint) -> Self {
        self.secrets = Some(mint);
        self
    }

    #[cfg(feature = "direct")]
    pub(crate) fn with_direct_app(mut self, mint: crate::capsec_direct::Mint) -> Self {
        self.direct_app = Some(mint);
        self
    }

    #[cfg(feature = "direct")]
    pub(crate) fn with_direct_table(mut self, mint: crate::capsec_direct::Mint) -> Self {
        self.direct_table = Some(mint);
        self
    }

    pub(crate) fn has_direct(&self) -> bool {
        #[cfg(feature = "direct")]
        {
            self.direct_app.is_some() || self.direct_table.is_some()
        }
        #[cfg(not(feature = "direct"))]
        {
            false
        }
    }

    pub fn with_native_modules(mut self, backend: Arc<dyn NativeModuleDispatcher>) -> Self {
        self.native_modules = Some(Arc::new(ExactNativeModuleCarrier::new(
            self.session.clone(),
            backend,
        )));
        self
    }

    fn mint_env_binding(&self, vm: &mut Vm, principal: &str) -> Result<JsValue, JsValue> {
        let Some(carrier) = self.env.clone() else {
            return Err(vm.make_cap_denied_error(
                DenialReason::OutsideGrant.as_str(),
                "env.read",
                "exact:env carrier not configured",
            ));
        };
        let pkg = principal.to_string();
        let (get_fn, _) = vm
            .mint_host_cap(
                "exact:env.get",
                Box::new(move |vm, _this, args| {
                    let Some(name_val) = args.first().copied() else {
                        return Err(vm.make_type_error("env.get(name) requires a string key"));
                    };
                    let Some(name) = js_str(vm, name_val) else {
                        return Err(vm.make_type_error("env.get(name) requires a string key"));
                    };
                    let got = carrier.get(&pkg, &name);
                    drop(name);
                    match got {
                        Ok(Some(v)) => {
                            let sp = vm
                                .alloc_str(&v)
                                .map_err(|_| vm.make_range_error("out of memory"))?;
                            Ok(JsValue::from_string(sp))
                        }
                        Ok(None) => Ok(JsValue::UNDEFINED),
                        Err(denial) => Err(cap_denied_js(vm, &denial)),
                    }
                }),
            )
            .map_err(|_| vm.make_range_error("capability table exhausted"))?;
        wrap_frozen_binding(vm, &[("get", get_fn)])
    }

    fn mint_fs_binding(&self, vm: &mut Vm, principal: &str) -> Result<JsValue, JsValue> {
        let Some(carrier) = self.fs.clone() else {
            return Err(vm.make_cap_denied_error(
                DenialReason::OutsideGrant.as_str(),
                "fs.read",
                "exact:fs carrier not configured",
            ));
        };
        let read_carrier = carrier.clone();
        let pkg_r = principal.to_string();
        let (read_fn, _) = vm
            .mint_host_cap(
                "exact:fs.readText",
                Box::new(move |vm, _this, args| {
                    let Some(path) = args.first().copied().and_then(|v| js_str(vm, v)) else {
                        return Err(vm.make_type_error("fs.readText(path) requires a string path"));
                    };
                    let heap_headroom = vm
                        .heap
                        .max_heap_bytes
                        .saturating_sub(vm.heap.charged_bytes());
                    let read_res = read_carrier.read_text(&pkg_r, &path, heap_headroom);
                    drop(path);
                    match read_res {
                        Ok(text) => {
                            let sp = vm
                                .alloc_str(&text)
                                .map_err(|_| vm.make_range_error("out of memory"))?;
                            Ok(JsValue::from_string(sp))
                        }
                        Err(err) => Err(err.into_js_error(vm)),
                    }
                }),
            )
            .map_err(|_| vm.make_range_error("capability table exhausted"))?;

        let write_carrier = carrier;
        let pkg_w = principal.to_string();
        let saved_r = vm.push_root(read_fn);
        let write_res = vm.mint_host_cap(
            "exact:fs.writeText",
            Box::new(move |vm, _this, args| {
                let Some(path) = args.first().copied().and_then(|v| js_str(vm, v)) else {
                    return Err(vm.make_type_error("fs.writeText(path, text) requires strings"));
                };
                let Some(text) = args.get(1).copied().and_then(|v| js_str(vm, v)) else {
                    return Err(vm.make_type_error("fs.writeText(path, text) requires strings"));
                };
                let write_res = write_carrier.write_text(&pkg_w, &path, &text);
                drop(text);
                drop(path);
                match write_res {
                    Ok(()) => Ok(JsValue::UNDEFINED),
                    Err(err) => Err(err.into_js_error(vm)),
                }
            }),
        );
        let read_live = vm.root_at(saved_r);
        vm.pop_roots(saved_r);
        let (write_fn, _) =
            write_res.map_err(|_| vm.make_range_error("capability table exhausted"))?;
        wrap_frozen_binding(vm, &[("readText", read_live), ("writeText", write_fn)])
    }

    fn mint_http_binding(&self, vm: &mut Vm, principal: &str) -> Result<JsValue, JsValue> {
        let Some(carrier) = self.http.clone() else {
            return Err(vm.make_cap_denied_error(
                DenialReason::OutsideGrant.as_str(),
                "net.fetch",
                "exact:http carrier not configured",
            ));
        };
        let pkg = principal.to_string();
        let (fetch_fn, _) = vm
            .mint_host_cap(
                "exact:http.fetch",
                Box::new(move |vm, _this, args| {
                    let Some(url) = args.first().copied().and_then(|v| js_str(vm, v)) else {
                        return Err(vm.make_type_error("http.fetch(url, method?) requires a URL"));
                    };
                    if let Some(options) = args.get(1).copied().filter(|v| v.is_object()) {
                        let url = url.into_owned();
                        let files = carrier.transport.file_bodies();
                        let replies = carrier.transport.file_replies();
                        let (method, headers, body, to) =
                            http_options(vm, options, files, replies)?;
                        let limit = http_headroom(vm);
                        let began = Instant::now();
                        let answer =
                            carrier.fetch_to(&pkg, &url, &method, headers, body, limit, to);
                        exclude_wait(vm, began);
                        return match answer {
                            Ok((resp, written)) => http_response_js(vm, resp, written),
                            Err(err) => Err(err.into_js_error(vm)),
                        };
                    }
                    let method = args
                        .get(1)
                        .copied()
                        .and_then(|v| js_str(vm, v))
                        .unwrap_or(Cow::Borrowed("GET"));
                    let body = args
                        .get(2)
                        .copied()
                        .and_then(|v| js_str(vm, v))
                        .map(Cow::into_owned)
                        .unwrap_or_default();
                    let began = Instant::now();
                    let fetch_res = carrier.fetch_simple(
                        &pkg,
                        &url,
                        &method,
                        body.into_bytes(),
                        http_headroom(vm),
                    );
                    drop(method);
                    drop(url);
                    exclude_wait(vm, began);
                    match fetch_res {
                        Ok(resp) => {
                            let text = String::from_utf8_lossy(&resp.body);
                            let sp = vm
                                .alloc_str(&text)
                                .map_err(|_| vm.make_range_error("out of memory"))?;
                            Ok(JsValue::from_string(sp))
                        }
                        Err(err) => Err(err.into_js_error(vm)),
                    }
                }),
            )
            .map_err(|_| vm.make_range_error("capability table exhausted"))?;
        wrap_frozen_binding(vm, &[("fetch", fetch_fn)])
    }

    fn mint_native_module_binding(
        &self,
        vm: &mut Vm,
        principal: &str,
        module_name: &str,
    ) -> Result<JsValue, JsValue> {
        let Some(carrier) = self.native_modules.clone() else {
            return Err(vm.make_cap_denied_error(
                DenialReason::OutsideGrant.as_str(),
                "native.module",
                "exact:mod carrier not configured",
            ));
        };
        let pkg = principal.to_string();
        let module = module_name.to_string();
        let cap_label = format!("exact:mod/{module_name}.invoke");
        let (invoke_fn, _) = vm
            .mint_host_cap(
                &cap_label,
                Box::new(move |vm, _this, args| {
                    let Some(op) = args.first().copied().and_then(|v| js_str(vm, v)) else {
                        return Err(vm.make_type_error("invoke(op, payload?) requires string op"));
                    };
                    let payload = args
                        .get(1)
                        .copied()
                        .and_then(|v| js_str(vm, v))
                        .unwrap_or(Cow::Borrowed(""));
                    let headroom = vm
                        .heap
                        .max_heap_bytes
                        .saturating_sub(vm.heap.charged_bytes());
                    let invoke_res = carrier.invoke(&pkg, &module, &op, &payload, headroom);
                    drop(payload);
                    drop(op);
                    match invoke_res {
                        Ok(out) => {
                            let sp = vm
                                .alloc_str(&out)
                                .map_err(|_| vm.make_range_error("out of memory"))?;
                            Ok(JsValue::from_string(sp))
                        }
                        Err(err) => Err(err.into_js_error(vm)),
                    }
                }),
            )
            .map_err(|_| vm.make_range_error("capability table exhausted"))?;
        wrap_frozen_binding(vm, &[("invoke", invoke_fn)])
    }
}

/// A script's time limit stops a loop that never ends. Waiting for a server or sending
/// a file does not count.
fn exclude_wait(vm: &mut Vm, began: Instant) {
    if let Some(deadline) = vm.deadline() {
        vm.set_deadline(deadline.checked_add(began.elapsed()));
    }
}

impl CapabilityResolver for CapSecResolver {
    /// Lock-free Gate 1 capability ceiling check (NEVER consults narrowed `session_grant`).
    fn allows(&self, package_id: &str, cap_spec: &str) -> bool {
        #[cfg(feature = "direct")]
        if package_id == "app"
            && ((cap_spec == "exact:app" && self.direct_app.is_some())
                || (cap_spec == "exact:table" && self.direct_table.is_some()))
        {
            return true;
        }
        self.session
            .policy
            .allows_capability_binding(package_id, cap_spec)
    }

    /// Gate 1 whole-module check verifying [`ApprovedDeployRecord`] (if configured) and
    /// every `(package_id, cap_spec)` declared in `CapManifest`.
    fn verify_module_load(
        &self,
        ibc_bytes: &[u8],
        manifest: Option<&CapManifest>,
    ) -> Result<(), String> {
        if let Some(record) = self.session.approval_record() {
            record.verify_module_load(ibc_bytes, &self.session.policy)?;
        }
        if let Some(m) = manifest {
            for (pkg, cap) in &m.capabilities {
                if !self.allows(pkg, cap) {
                    return Err(format!(
                        "Gate 1 refusal: capability `{cap}` denied for package `{pkg}`"
                    ));
                }
            }
        }
        Ok(())
    }

    /// Gate 2 bind-time minting invoked by manifest-checked `BuiltinId::HostCapResolve` (`405`).
    fn resolve(
        &mut self,
        vm: &mut Vm,
        package_id: &str,
        cap_spec: &str,
    ) -> Result<JsValue, JsValue> {
        if !self.allows(package_id, cap_spec) {
            return Err(vm.make_cap_denied_error(
                DenialReason::OutsideGrant.as_str(),
                cap_spec,
                "capability denied by resolved policy",
            ));
        }
        match cap_spec {
            "exact:env" => self.mint_env_binding(vm, package_id),
            "exact:fs" => self.mint_fs_binding(vm, package_id),
            "exact:http" => self.mint_http_binding(vm, package_id),
            "exact:secrets" => match &self.secrets {
                Some(mint) => mint(vm, package_id),
                None => Err(vm.make_cap_denied_error(
                    DenialReason::OutsideGrant.as_str(),
                    "secret.keep",
                    "exact:secrets carrier not configured",
                )),
            },
            #[cfg(feature = "direct")]
            "exact:app" => match &self.direct_app {
                Some(mint) => mint(vm, package_id),
                None => Err(vm.make_cap_denied_error(
                    DenialReason::OutsideGrant.as_str(),
                    "exact:app",
                    "exact:app direct functions not configured",
                )),
            },
            #[cfg(feature = "direct")]
            "exact:table" => match &self.direct_table {
                Some(mint) => mint(vm, package_id),
                None => Err(vm.make_cap_denied_error(
                    DenialReason::OutsideGrant.as_str(),
                    "exact:table",
                    "exact:table carrier not configured",
                )),
            },
            other if other.starts_with("exact:mod/") => {
                let module_name = &other["exact:mod/".len()..];
                self.mint_native_module_binding(vm, package_id, module_name)
            }
            other => Err(vm.make_cap_denied_error(
                DenialReason::OutsideGrant.as_str(),
                other,
                "unsupported virtual capability specifier",
            )),
        }
    }
}

pub(crate) fn cap_denied_js(vm: &mut Vm, denial: &DenialRecord) -> JsValue {
    let message = match denial.suggested_minimal_grant.as_deref() {
        Some(LOCAL_NETWORK_GRANT) => {
            "the address is on the local network. Add `net.fetch local-network` to `grants`"
        }
        _ => "capability denied",
    };
    vm.make_cap_denied_error(denial.reason.as_str(), &denial.cap, message)
}

pub(crate) fn js_str(vm: &Vm, val: JsValue) -> Option<Cow<'_, str>> {
    if !val.is_string() {
        return None;
    }
    let ptr = val.as_ptr()?;
    Some(borrow_vm_str(vm, ptr))
}

type HttpOptions = (String, Vec<(String, String)>, RequestBody, Option<Download>);

pub(crate) fn http_headroom(vm: &Vm) -> usize {
    vm.heap
        .max_heap_bytes
        .saturating_sub(vm.heap.charged_bytes())
}

pub(crate) fn http_bytes(vm: &Vm, body: JsValue) -> Option<&[u8]> {
    use ibex_heap::{ArrayBufferCell, CellHeader, CellKind, TypedArrayCell};
    let view = ibex_vm::dataview::try_dataview_parts(vm, body);
    let source = view.map_or(body, |(buffer, _, _)| JsValue::from_object(buffer));
    let bytes = ibex_seam::views::as_bytes(vm, source)?;
    if bytes.is_empty() {
        // as_bytes also returns an empty slice after transfer. Only an attached
        // buffer can mean an intentionally empty upload.
        let raw = vm.heap.ptr_to_raw(source.as_ptr()?);
        // SAFETY: as_bytes verified the cell kind and the borrow prevents GC.
        let handle = unsafe {
            match (*raw.cast::<CellHeader>()).kind()? {
                CellKind::ArrayBuffer => (*raw.cast::<ArrayBufferCell>()).ept_handle,
                CellKind::TypedArray => (*raw.cast::<TypedArrayCell>()).ept_handle,
                _ => return None,
            }
        };
        if !vm.heap.ept.is_buffer_attached(handle) {
            return None;
        }
    }
    match view {
        Some((_, start, len)) => bytes.get(start..start.checked_add(len)?),
        None => Some(bytes),
    }
}

fn http_body(vm: &mut Vm, body: JsValue) -> Result<Vec<u8>, JsValue> {
    use ibex_seam::views::{as_latin1_bytes, as_utf16_bytes};
    fn encode(chars: impl Iterator<Item = char> + Clone, limit: usize) -> Option<Vec<u8>> {
        let len = chars.clone().map(char::len_utf8).sum::<usize>();
        (len <= limit).then(|| {
            let mut text = String::with_capacity(len);
            text.extend(chars);
            text.into_bytes()
        })
    }
    if body.is_undefined() {
        return Ok(Vec::new());
    }
    let limit = http_headroom(vm);
    let copy = |bytes: &[u8]| (bytes.len() <= limit).then(|| bytes.to_vec());
    let bytes = if let Some(raw) = as_latin1_bytes(vm, body) {
        if raw.is_ascii() {
            copy(raw)
        } else {
            encode(raw.iter().copied().map(char::from), limit)
        }
    } else if let Some(raw) = as_utf16_bytes(vm, body) {
        let units = raw
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_le_bytes);
        encode(
            char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)),
            limit,
        )
    } else if let Some(bytes) = http_bytes(vm, body) {
        copy(bytes)
    } else {
        return Err(vm.make_type_error(
            "fetch: body must be a string, an attached ArrayBuffer or an in-bounds view",
        ));
    };
    bytes.ok_or_else(|| vm.make_range_error("request exceeds VM heap headroom"))
}

pub(crate) fn http_options(
    vm: &mut Vm,
    options: JsValue,
    files: Result<upload::Read, &str>,
    replies: Result<download::Read, &str>,
) -> Result<HttpOptions, JsValue> {
    use ibex_seam::views::ArrayView;
    let mut scope = vm.root_scope();
    let options = scope.root(options);
    let vm = scope.vm();
    let field = |vm: &mut Vm, name: &str| {
        let atom = vm.roots.atoms.intern(name);
        get_prop_result(vm, vm.root_at(options.index()), atom, None)
    };
    let method = field(vm, "method")?;
    let method = if method.is_undefined() {
        "GET".to_owned()
    } else {
        match js_str(vm, method) {
            Some(text) => text.into_owned(),
            None => return Err(vm.make_type_error("fetch: method must be a string")),
        }
    };
    let file = field(vm, "exactBodyFrom")?;
    let file = match files {
        _ if file.is_undefined() => None,
        Ok(read) => Some(read(vm, file, &method)?),
        Err(why) => return Err(vm.make_type_error(why)),
    };
    let body = field(vm, "body")?;
    if file.is_some() && !body.is_undefined() {
        let why = "fetch: a request has one body: body or exactBodyFrom";
        return Err(vm.make_type_error(why));
    }
    let bytes = http_body(vm, body)?;
    let held = bytes.len();
    let body = file.map_or(RequestBody::Bytes(bytes), RequestBody::File);
    let to = field(vm, "exactBodyTo")?;
    let to = match replies {
        _ if to.is_undefined() => None,
        Ok(read) => Some(read(vm, to, &method)?),
        Err(why) => return Err(vm.make_type_error(why)),
    };
    let headers = field(vm, "headers")?;
    if headers.is_undefined() {
        return Ok((method, Vec::new(), body, to));
    }
    if !headers.is_object() {
        return Err(vm.make_type_error("fetch: headers must be an object"));
    }
    let entries = ibex_vm::descriptor::builtin_object_keys_values_entries(vm, headers, 2)?;
    let Some(list) = ArrayView::new(vm, entries) else {
        return Err(vm.make_type_error("fetch: expected header entries"));
    };
    // Many fields can reference one string. Bound their combined size before
    // expanding those references into separate native copies.
    let Some(mut remaining) = http_headroom(vm).checked_sub(held) else {
        return Err(vm.make_range_error("request exceeds VM heap headroom"));
    };
    let mut pairs = Vec::new();
    for entry in list {
        let pair = ArrayView::new(vm, entry);
        let text = |i| js_str(vm, pair?.get(i)?);
        let (Some(name), Some(value)) = (text(0), text(1)) else {
            return Err(vm.make_type_error("fetch: each header value must be a string"));
        };
        let Some(left) = remaining.checked_sub(name.len() + value.len()) else {
            return Err(vm.make_range_error("request exceeds VM heap headroom"));
        };
        remaining = left;
        pairs.push((name.into_owned(), value.into_owned()));
    }
    Ok((method, pairs, body, to))
}

#[test]
fn an_oversized_body_is_refused_before_reading_headers() {
    for binary in [false, true] {
        let mut vm = Vm::new(ibex_vm::VmConfig::default()).unwrap();
        let body = if binary {
            JsValue::from_object(ibex_vm::typed_array::alloc_array_buffer(&mut vm, 8193).unwrap())
        } else {
            JsValue::from_string(vm.alloc_str(&"語".repeat(3000)).unwrap())
        };
        // Reading the invalid headers first would give a TypeError.
        let options =
            wrap_frozen_binding(&mut vm, &[("body", body), ("headers", JsValue::FALSE)]).unwrap();
        vm.heap.max_heap_bytes = vm.heap.charged_bytes() + 8192;
        let exception = http_options(&mut vm, options, Err(""), Err("")).unwrap_err();
        let name = vm.roots.atoms.intern("name");
        let kind = get_prop_result(&mut vm, exception, name, None).unwrap();
        assert_eq!(js_str(&vm, kind).as_deref(), Some("RangeError"));
    }
}

pub(crate) fn http_response_js(
    vm: &mut Vm,
    resp: crate::capsec_carriers::HttpResponse,
    written: Option<Written>,
) -> Result<JsValue, JsValue> {
    let mut joined = BTreeMap::<String, String>::new();
    let mut set_cookies = Vec::<String>::new();
    for (name, value) in resp.headers {
        let lower = name.to_ascii_lowercase();
        if lower == "set-cookie" {
            set_cookies.push(value.clone());
        }
        joined
            .entry(lower)
            .and_modify(|all| {
                all.push_str(", ");
                all.push_str(&value);
            })
            .or_insert(value);
    }
    let mut scope = vm.root_scope();
    let vm = scope.vm();
    let oom = |vm: &mut Vm| vm.make_range_error("out of memory");
    let object =
        alloc_object_with_proto(vm, ibex_value::HeapPtr32::NULL, 8).map_err(|_| oom(vm))?;
    let r_headers = vm.push_root(JsValue::from_object(object));
    for (name, value) in &joined {
        let text = vm.alloc_str(value).map_err(|_| oom(vm))?;
        let atom = vm.roots.atoms.intern(name);
        let live = vm.root_at(r_headers).as_ptr().unwrap();
        put_own_prop_unchecked(vm, live, atom, JsValue::from_string(text)).map_err(|_| oom(vm))?;
    }
    freeze_object(vm, vm.root_at(r_headers).as_ptr().unwrap());
    let cookies_arr =
        alloc_array(vm, set_cookies.len(), ElementsKind::PackedValues).map_err(|_| oom(vm))?;
    let r_cookies = vm.push_root(JsValue::from_object(cookies_arr));
    for value in &set_cookies {
        let text = vm.alloc_str(value).map_err(|_| oom(vm))?;
        let live = vm.root_at(r_cookies).as_ptr().unwrap();
        array_push(vm, live, JsValue::from_string(text)).map_err(|_| oom(vm))?;
    }
    freeze_object(vm, vm.root_at(r_cookies).as_ptr().unwrap());
    let buffer =
        ibex_vm::typed_array::alloc_array_buffer_from_box(vm, resp.body.into_boxed_slice())
            .map_err(|_| oom(vm))?;
    let r_body = vm.push_root(JsValue::from_object(buffer));
    let written = match written {
        Some(Written { path, bytes }) => {
            let path = vm.alloc_str(&path).map_err(|_| oom(vm))?;
            let (path, bytes) = (JsValue::from_string(path), JsValue::from_f64(bytes as f64));
            Some(wrap_frozen_binding(
                vm,
                &[("path", path), ("bytes", bytes)],
            )?)
        }
        None => None,
    };
    let fields = [
        ("status", JsValue::from_f64(f64::from(resp.status))),
        ("headers", vm.root_at(r_headers)),
        ("setCookies", vm.root_at(r_cookies)),
        ("body", vm.root_at(r_body)),
        ("exactBodyTo", written.unwrap_or(JsValue::UNDEFINED)),
    ];
    let set = fields.len() - usize::from(written.is_none());
    wrap_frozen_binding(vm, &fields[..set])
}

#[test]
fn http_response_preserves_individual_set_cookies() {
    use ibex_seam::views::ArrayView;
    let mut vm = Vm::new(ibex_vm::VmConfig::default()).unwrap();
    let first = "session=abc; Path=/; Expires=Wed, 21 Oct 2026 07:28:00 GMT; HttpOnly";
    let second = "csrf=xyz; Path=/; SameSite=Lax";
    let response = http_response_js(
        &mut vm,
        crate::capsec_carriers::HttpResponse {
            status: 200,
            headers: vec![
                ("Set-Cookie".into(), first.into()),
                ("set-cookie".into(), second.into()),
                ("Content-Type".into(), "application/json".into()),
            ],
            body: Vec::new(),
        },
        None,
    )
    .unwrap();
    let cookies_atom = vm.roots.atoms.intern("setCookies");
    let cookies = get_prop_result(&mut vm, response, cookies_atom, None).unwrap();
    let view = ArrayView::new(&vm, cookies).unwrap();
    assert_eq!(view.len(), 2);
    assert_eq!(js_str(&vm, view.get(0).unwrap()).as_deref(), Some(first));
    assert_eq!(js_str(&vm, view.get(1).unwrap()).as_deref(), Some(second));
    let headers_atom = vm.roots.atoms.intern("headers");
    let headers = get_prop_result(&mut vm, response, headers_atom, None).unwrap();
    let set_cookie_atom = vm.roots.atoms.intern("set-cookie");
    let joined = get_prop_result(&mut vm, headers, set_cookie_atom, None).unwrap();
    assert_eq!(
        js_str(&vm, joined).as_deref(),
        Some(format!("{first}, {second}").as_str()),
    );
    let without = crate::capsec_carriers::HttpResponse {
        status: 200,
        headers: Vec::new(),
        body: Vec::new(),
    };
    let response = http_response_js(&mut vm, without, None).unwrap();
    let cookies = get_prop_result(&mut vm, response, cookies_atom, None).unwrap();
    assert_eq!(ArrayView::new(&vm, cookies).unwrap().len(), 0);
}

pub(crate) fn wrap_frozen_binding(
    vm: &mut Vm,
    entries: &[(&str, JsValue)],
) -> Result<JsValue, JsValue> {
    let saved = vm.push_root(JsValue::UNDEFINED);
    for (_, val) in entries {
        vm.push_root(*val);
    }
    let obj_ptr = alloc_object_with_proto(
        vm,
        ibex_value::HeapPtr32::NULL,
        entries.len().max(1).min(u16::MAX as usize) as u16,
    )
    .map_err(|_| {
        vm.pop_roots(saved);
        vm.make_range_error("out of memory")
    })?;
    let r_obj = vm.push_root(JsValue::from_object(obj_ptr));
    for (idx, (name, _)) in entries.iter().enumerate() {
        let atom = vm.roots.atoms.intern(name);
        let live_obj = vm.root_at(r_obj).as_ptr().unwrap();
        let live_val = vm.root_at(saved + 1 + idx);
        if put_own_prop_unchecked(vm, live_obj, atom, live_val).is_err() {
            vm.pop_roots(saved);
            return Err(vm.make_range_error("out of memory"));
        }
    }
    let final_ptr = vm.root_at(r_obj).as_ptr().unwrap();
    freeze_object(vm, final_ptr);
    let out = JsValue::from_object(final_ptr);
    vm.pop_roots(saved);
    Ok(out)
}
