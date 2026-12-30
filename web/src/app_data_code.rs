//! Compiles `app.rs` to plain WebAssembly and generates the browser ES module that calls it
//! through `app-library/web/carrier.mjs` (LLP 1279 D1, D2; LLP 1279.000 D2, D3).
use crate::app_data::esm::AppModule;
use crate::resource::quote;
use exact_grants::{FetchTarget, Grant, GrantSet, Origin};
use exact_library_build::{CrateType, Package, FILE};
use exact_plan::{Plan, RenderPolicy, TypeKind, TypesId};
use oxc_allocator::Allocator;
use oxc_ast::ast;
use oxc_parser::Parser as OxcParser;
use oxc_span::SourceType;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};
use wasmparser::{ExternalKind, Parser as WasmParser, Payload, Validator};

const CARRIER_JS: &[u8] = include_bytes!("../../app-library/web/carrier.mjs");
const DIRECT_RUNTIME_JS: &str = include_str!("../../app-library/web/direct.mjs");
const TARGET: &str = "wasm32-unknown-unknown";

const REQUIRED_EXPORTS: &[(&str, ExternalKind)] = &[
    ("memory", ExternalKind::Memory),
    ("exact_library", ExternalKind::Func),
    ("exact_reserve", ExternalKind::Func),
    ("exact_open", ExternalKind::Func),
    ("exact_turn", ExternalKind::Func),
    ("exact_release", ExternalKind::Func),
    ("exact_close", ExternalKind::Func),
];

/// Keeps the compiled `.wasm` between the builds of `exact dev web`, so that an edit to none of the
/// files it was compiled from does not start Cargo.
#[derive(Default)]
pub(crate) struct Cache {
    last: Option<Compiled>,
    builds: usize,
}

struct Compiled {
    app: PathBuf,
    release: bool,
    /// Digest of flat Contract record schemas and direct function signatures.
    direct_digest: Option<[u8; 32]>,
    /// Every file it was compiled from. One that changed while Cargo ran has no digest.
    files: Vec<(PathBuf, Option<[u8; 32]>)>,
    wasm: Vec<u8>,
}

impl Cache {
    #[cfg(test)]
    pub(crate) fn builds(&self) -> usize {
        self.builds
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FetchGrants {
    pub(crate) rules: Vec<FetchRule>,
    pub(crate) csp_origins: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FetchRule {
    pub(crate) target: RuleTarget,
    pub(crate) methods: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RuleTarget {
    SelfOrigin,
    Origin(String),
    Subdomains {
        proto: String,
        host: String,
        port: String,
    },
    Scheme(String),
}

pub(crate) fn has_app_rs(app: &Path) -> bool {
    exact_library_build::file(app).is_some()
}

pub(crate) fn read_and_parse_sources(app: &Path) -> Result<(Vec<u8>, Vec<String>), String> {
    let path = app.join(FILE);
    let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = std::str::from_utf8(&bytes).map_err(|_| "app.rs must be valid UTF-8".to_owned())?;
    let sources = exact_library_build::sources_in(text)?;
    Ok((bytes, sources))
}

/// Parses `net.fetch` lines from `app.json` `"grants"` using `exact_grants`.
pub(crate) fn parse_fetch_grants(manifest: &serde_json::Value) -> Result<FetchGrants, String> {
    let mut out = FetchGrants::default();
    let lines = manifest["grants"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str);
    for raw in lines {
        let line = raw.trim();
        let mut words = line.split_whitespace();
        if words.next() != Some("net.fetch") {
            continue;
        }
        let rest: Vec<&str> = words.collect();
        if rest.first().copied() == Some("self") {
            if rest.len() != 1 {
                return Err(format!(
                    "Invalid net.fetch grant `{line}`; use `net.fetch self` or one origin per line."
                ));
            }
            out.rules.push(FetchRule {
                target: RuleTarget::SelfOrigin,
                methods: None,
            });
            continue;
        }
        let parsed = GrantSet::parse(line)?;
        for grant in parsed.iter() {
            match grant {
                Grant::Fetch(origin) => {
                    push_target(&mut out, FetchTarget::Origin(origin.clone()), None)?
                }
                Grant::FetchSubdomains(origin) => {
                    push_target(&mut out, FetchTarget::Subdomains(origin.clone()), None)?
                }
                Grant::FetchScheme(scheme) => {
                    push_target(&mut out, FetchTarget::Scheme(scheme.clone()), None)?
                }
                Grant::FetchLocalNetwork { .. } => {
                    return Err("A web page cannot tell which hosts are on the local network; replace `net.fetch local-network` in app.json with the origin of each server.".into());
                }
                Grant::FetchMethods { target, methods } => {
                    let list = methods.iter().map(|m| m.as_str().to_owned()).collect();
                    push_target(&mut out, target.clone(), Some(list))?;
                }
                _ => {}
            }
        }
    }
    Ok(out)
}

fn format_origin(origin: &Origin) -> String {
    let port = match (origin.scheme.as_str(), origin.port) {
        ("http", 80) | ("https", 443) => String::new(),
        (_, port) => format!(":{port}"),
    };
    format!("{}://{}{port}", origin.scheme, origin.host)
}

fn push_target(
    out: &mut FetchGrants,
    target: FetchTarget,
    methods: Option<Vec<String>>,
) -> Result<(), String> {
    let rule_target = match target {
        FetchTarget::Origin(origin) => {
            let formatted = format_origin(&origin);
            if !out.csp_origins.contains(&formatted) {
                out.csp_origins.push(formatted.clone());
            }
            RuleTarget::Origin(formatted)
        }
        FetchTarget::Subdomains(origin) => {
            let port = match (origin.scheme.as_str(), origin.port) {
                ("http", 80) | ("https", 443) => String::new(),
                (_, port) => format!(":{port}"),
            };
            let formatted = format!("{}://*.{}{port}", origin.scheme, origin.host);
            if !out.csp_origins.contains(&formatted) {
                out.csp_origins.push(formatted);
            }
            RuleTarget::Subdomains {
                proto: format!("{}:", origin.scheme),
                host: origin.host,
                port: origin.port.to_string(),
            }
        }
        FetchTarget::Scheme(scheme) => {
            let formatted = format!("{scheme}:");
            if !out.csp_origins.contains(&formatted) {
                out.csp_origins.push(formatted.clone());
            }
            RuleTarget::Scheme(formatted)
        }
        FetchTarget::LocalNetwork { .. } => {
            return Err("A web page cannot tell which hosts are on the local network; replace `net.fetch local-network` in app.json with the origin of each server.".into());
        }
    };
    out.rules.push(FetchRule {
        target: rule_target,
        methods,
    });
    Ok(())
}

/// Refuses any build-time route or snapshot that would have to run a source in `app.rs`.
pub(crate) fn check_build_time_rendering(
    compiled: &Plan,
    manifest: &serde_json::Value,
    rust_sources: &[String],
) -> Result<(), String> {
    if rust_sources.is_empty() {
        return Ok(());
    }
    let rust: BTreeSet<&str> = rust_sources.iter().map(String::as_str).collect();
    let view = crate::plan::Plan::new(compiled);

    for (index, route) in compiled.routes.iter().enumerate() {
        if route.render != RenderPolicy::Build {
            continue;
        }
        let pattern = compiled.str(route.pattern);
        let pages = compiled.str(route.pages);
        if !pages.is_empty() && pages != exact_plan::STATIC_PAGES {
            return Err(format!(
                "Route `{pattern}` renders at build time with dynamic pages and cannot run app.rs; render the route on the client or use static pages."
            ));
        }
        for guard in compiled
            .route_guards
            .iter()
            .filter(|g| g.route.0 as usize == index)
        {
            for res_idx in compiled.route_guard_resources(guard) {
                let source = compiled.str(compiled.resources[res_idx as usize].source);
                if rust.contains(source) {
                    return Err(format!(
                        "Route `{pattern}` renders at build time and its guard reads `{source}` from app.rs; render the route on the client or remove `{source}` from build-time routes."
                    ));
                }
            }
        }
        let sample = if route.notfound {
            crate::routes::unmatched_address(&view)
        } else if crate::static_pages::is_static_pages_route(&view, route) {
            crate::static_pages::expand_route_documents(&view, route)
                .ok()
                .and_then(|docs| docs.into_iter().next().map(|(url, _)| url))
                .unwrap_or_else(|| crate::routes::requests::sample(pattern))
        } else {
            crate::routes::requests::sample(pattern)
        };
        if let Some(source) = route_rust_resource(&view, &sample, &rust) {
            let label = if route.notfound { "notfound" } else { pattern };
            return Err(format!(
                "Route `{label}` renders at build time and reads `{source}` from app.rs; render the route on the client or move `{source}` out of build-time pages."
            ));
        }
    }

    if let Some(urls) = manifest
        .pointer("/web/url_states")
        .and_then(serde_json::Value::as_array)
    {
        for url in urls.iter().filter_map(serde_json::Value::as_str) {
            if let Some(source) = route_rust_resource(&view, url, &rust) {
                return Err(format!(
                    "Snapshot route `{url}` renders at build time and reads `{source}` from app.rs; remove `{url}` from web.url_states or move `{source}` out of snapshot routes."
                ));
            }
        }
    }
    Ok(())
}

fn route_rust_resource<'a>(
    plan: &'a crate::plan::Plan<'a>,
    url: &str,
    rust: &BTreeSet<&'a str>,
) -> Option<&'a str> {
    let runner = plan.boot(url).ok()?;
    let arms = if plan.router.is_some() {
        Some(crate::regions::selection(plan, &runner))
    } else {
        None
    };
    let reached = crate::page_data::reached_resource_sources(plan, arms);
    reached
        .into_iter()
        .find_map(|name| rust.get(name.as_str()).copied())
}

fn exact_root() -> PathBuf {
    let sdk = contract::root::sdk_root();
    if sdk.join("app-library/sdk/Cargo.toml").is_file() {
        return sdk.canonicalize().unwrap_or_else(|_| sdk.to_path_buf());
    }
    let fallback = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root");
    fallback
        .canonicalize()
        .unwrap_or_else(|_| fallback.to_path_buf())
}

fn work_dir(app: &Path) -> PathBuf {
    for apps in app.ancestors().filter(|path| path.ends_with("apps")) {
        let Some(root) = apps.parent() else { continue };
        if root.join("loop/tables/units.toml").is_file()
            && root.join("cli/tables/operations.toml").is_file()
        {
            if let Ok(relative) = app.strip_prefix(root) {
                return root.join("target/app-code-web").join(relative);
            }
        }
    }
    app.join(".exact/app-code-web")
}

fn digest(file: &Path) -> Option<[u8; 32]> {
    Some(Sha256::digest(fs::read(file).ok()?).into())
}

fn direct_digest(app: &Path) -> Option<[u8; 32]> {
    let surface = exact_library_build::direct::inspect(app).ok()?;
    let bytes = exact_js_api::direct::DirectTrailer {
        tables: surface.tables,
        functions: surface.functions,
    }
    .encode();
    Some(Sha256::digest(&bytes).into())
}

/// Compiles `app.rs` to WebAssembly, unless `cache` holds the result for the same files. Shows each
/// of those files to `resolve`, so that development watches it.
pub(crate) fn compile_wasm(
    app: &Path,
    release: bool,
    cache: Option<&mut Cache>,
    resolve: &mut crate::ResolveInput,
) -> Result<Vec<u8>, String> {
    let current_direct = direct_digest(app);
    let last = cache.as_deref().and_then(|cache| cache.last.as_ref());
    if let Some(last) = last.filter(|last| {
        last.app == app && last.release == release && last.direct_digest == current_direct
    }) {
        // Also when this build fails, because the error can be in one of them.
        for (file, _) in &last.files {
            let _ = resolve(file);
        }
        let mut files = last.files.iter();
        if files.all(|(file, was)| was.is_some() && digest(file) == *was) {
            return Ok(last.wasm.clone());
        }
    }
    let work = work_dir(app);
    let began = SystemTime::now();
    let built = Package {
        app,
        root: &exact_root(),
        work: &work,
        target: TARGET,
        crate_type: CrateType::Cdylib,
        env: &[],
    }
    .build(release)?;
    for file in &built.files {
        let _ = resolve(file);
    }
    let library = &built.library;
    let wasm = fs::read(library).map_err(|e| format!("{}: {e}", library.display()))?;
    check_wasm(&wasm)?;
    if let Some(cache) = cache {
        let files = built.files.into_iter().map(|file| {
            let generated = file.starts_with(&work);
            let changed = fs::metadata(&file).and_then(|file| file.modified());
            let of =
                digest(&file).filter(|_| generated || changed.is_ok_and(|changed| changed < began));
            (file, of)
        });
        cache.last = Some(Compiled {
            app: app.to_owned(),
            release,
            direct_digest: current_direct,
            files: files.collect(),
            wasm: wasm.clone(),
        });
        cache.builds += 1;
    }
    Ok(wasm)
}

/// Validates that a compiled `app.rs` WebAssembly module fits the plain web carrier ABI.
pub(crate) fn check_wasm(module: &[u8]) -> Result<(), String> {
    Validator::new()
        .validate_all(module)
        .map_err(|e| format!("app.rs built an invalid WebAssembly module: {e}"))?;
    let mut memories = 0usize;
    let mut exports = BTreeMap::new();
    for payload in WasmParser::new(0).parse_all(module) {
        match payload.map_err(|e| e.to_string())? {
            Payload::ImportSection(section) => {
                for import in section {
                    let import = import.map_err(|e| e.to_string())?;
                    let allowed = import.module == "exact"
                        && matches!(import.name, "wake" | "read")
                        && matches!(import.ty, wasmparser::TypeRef::Func(_));
                    if !allowed {
                        return Err(format!(
                            "app.rs imports `{}.{}`, which plain WebAssembly app code does not allow; remove the host import or crate feature that requires it.",
                            import.module, import.name
                        ));
                    }
                }
            }
            Payload::MemorySection(section) => {
                for memory in section {
                    let memory = memory.map_err(|e| e.to_string())?;
                    memories += 1;
                    if memory.shared || memory.memory64 {
                        return Err("app.rs must use one private 32-bit WebAssembly memory.".into());
                    }
                }
            }
            Payload::ExportSection(section) => {
                for export in section {
                    let export = export.map_err(|e| e.to_string())?;
                    exports.insert(export.name.to_owned(), export.kind);
                }
            }
            _ => {}
        }
    }
    if memories != 1 {
        return Err(format!(
            "app.rs produced {memories} WebAssembly memories and requires one."
        ));
    }
    for &(name, kind) in REQUIRED_EXPORTS {
        if exports.get(name) != Some(&kind) {
            return Err(format!(
                "app.rs WebAssembly module does not export `{name}`; export it with exact_app::export!."
            ));
        }
    }
    Ok(())
}

fn hash12(bytes: &[u8]) -> String {
    let hex = format!("{:x}", Sha256::digest(bytes));
    hex[..12].to_owned()
}

/// Generates `assets/exact-direct.<hash>.mjs` for `exact:app` and `exact:table`, sharing the
/// compiled `.wasm` and `carrier.mjs` on the main thread (LLP 1279 D1, D4).
pub(crate) fn build_direct_module(
    surface: &exact_js_ts_build::direct::DirectSurface,
    imported_fns: &BTreeSet<String>,
    uses_table: bool,
    wasm_bytes: &[u8],
) -> Result<(String, BTreeMap<String, Vec<u8>>, String), String> {
    let wasm_hash = hash12(wasm_bytes);
    let wasm_file = format!("app.{wasm_hash}.wasm");
    let wasm_path = format!("assets/{wasm_file}");

    let carrier_hash = hash12(CARRIER_JS);
    let carrier_file = format!("exact-library.{carrier_hash}.mjs");
    let carrier_path = format!("assets/{carrier_file}");

    let runtime_js = direct_runtime_js(&carrier_file);
    let runtime_hash = hash12(runtime_js.as_bytes());
    let runtime_file = format!("exact-direct-rt.{runtime_hash}.mjs");
    let runtime_path = format!("assets/{runtime_file}");

    let mut imports_spec = Vec::with_capacity(imported_fns.len());
    let mut fn_exports = String::new();
    for name in imported_fns {
        let func = surface
            .functions
            .iter()
            .find(|f| f.name == *name)
            .ok_or_else(|| {
                format!("app.ts imports direct function `{name}`, which app.rs does not offer.")
            })?;
        imports_spec.push(format!("[{},{}]", quote(&func.name), quote(&func.digest())));
        let params: Vec<String> = func
            .params
            .iter()
            .map(|p| match p {
                exact_js_api::direct::DirectParam::Table(schema) => {
                    let layout = schema.row_layout();
                    format!(
                        "['T',{},{}]",
                        layout.schema_id as u32,
                        (layout.schema_id >> 32) as u32
                    )
                }
                exact_js_api::direct::DirectParam::Number => "['N']".into(),
                exact_js_api::direct::DirectParam::Bool => "['B']".into(),
                exact_js_api::direct::DirectParam::String => "['S']".into(),
            })
            .collect();
        let ret = match &func.ret {
            exact_js_api::direct::DirectReturn::Number => "'N'".into(),
            exact_js_api::direct::DirectReturn::Bool => "'B'".into(),
            exact_js_api::direct::DirectReturn::Record { fields, .. } => {
                let c = func.ret.c_layout();
                let list: Vec<String> = fields
                    .iter()
                    .zip(&c.field_offsets)
                    .map(|(f, off)| {
                        let k = match f.kind {
                            exact_js_api::direct::ReturnScalar::Number => "'N'",
                            exact_js_api::direct::ReturnScalar::Bool => "'B'",
                        };
                        format!("[{},{k},{off}]", quote(&f.name))
                    })
                    .collect();
                format!("{{size:{},fields:[{}]}}", c.size, list.join(","))
            }
        };
        writeln!(
            fn_exports,
            "export const {name}=$d.bind({},[{}],{ret});",
            quote(name),
            params.join(","),
        )
        .unwrap();
    }

    let mut js = String::new();
    writeln!(
        js,
        "import {{openDirect}} from {};",
        quote(&format!("./{runtime_file}"))
    )
    .unwrap();
    writeln!(
        js,
        "const $W=new URL({},import.meta.url),$m=await WebAssembly.compileStreaming(fetch($W)),$d=openDirect($m,[{}]);",
        quote(&format!("./{wasm_file}")),
        imports_spec.join(","),
    )
    .unwrap();
    if uses_table {
        let mut entries = Vec::with_capacity(surface.tables.len());
        for schema in &surface.tables {
            let layout = schema.row_layout();
            let cols: Vec<String> = schema
                .columns
                .iter()
                .zip(&layout.cols)
                .map(|(col, laid)| {
                    format!(
                        "[{},{},{},{}]",
                        quote(&col.name),
                        laid.kind as u8,
                        u8::from(laid.nullable),
                        laid.offset
                    )
                })
                .collect();
            entries.push(format!(
                "[{}]:r=>$d.makeTable({},{},{},{},[{}],r)",
                quote(&schema.name),
                layout.schema_id as u32,
                (layout.schema_id >> 32) as u32,
                layout.stride,
                u8::from(layout.has_null_mask),
                cols.join(","),
            ));
        }
        writeln!(
            js,
            "export const table=Object.freeze({{{}}});",
            entries.join(",")
        )
        .unwrap();
    }
    js.push_str(&fn_exports);
    verify_esm(&js)?;

    let direct_hash = hash12(js.as_bytes());
    let direct_file = format!("exact-direct.{direct_hash}.mjs");
    let direct_path = format!("assets/{direct_file}");

    let mut assets = BTreeMap::new();
    assets.insert(direct_path, js.into_bytes());
    assets.insert(runtime_path, runtime_js.into_bytes());
    assets.insert(carrier_path, CARRIER_JS.to_vec());
    assets.insert(wasm_path.clone(), wasm_bytes.to_vec());
    Ok((direct_file, assets, wasm_path))
}

fn direct_runtime_js(carrier_file: &str) -> String {
    DIRECT_RUNTIME_JS.replace("'./carrier.mjs'", &quote(&format!("./{carrier_file}")))
}

/// Generates the ES module for `rust_sources` alongside the content-addressed `.wasm` and carrier.
pub(crate) fn build_module(
    plan: &Plan,
    rust_sources: &[String],
    wasm_bytes: Vec<u8>,
    grants: &FetchGrants,
    account: bool,
    module_prefix: &str,
) -> Result<AppModule, String> {
    let wasm_hash = hash12(&wasm_bytes);
    let wasm_file = format!("app.{wasm_hash}.wasm");
    let wasm_path = format!("assets/{wasm_file}");

    let carrier_hash = hash12(CARRIER_JS);
    let carrier_file = format!("exact-library.{carrier_hash}.mjs");
    let carrier_path = format!("assets/{carrier_file}");

    let runtime_js = direct_runtime_js(&carrier_file);
    let runtime_hash = hash12(runtime_js.as_bytes());
    let runtime_file = format!("exact-direct-rt.{runtime_hash}.mjs");
    let runtime_path = format!("assets/{runtime_file}");

    let (js, uses_direct_rt) = generate_esm(
        plan,
        rust_sources,
        &wasm_file,
        &carrier_file,
        &runtime_file,
        grants,
        account,
    )?;
    verify_esm(&js)?;

    let js_hash = hash12(js.as_bytes());
    let asset_path = format!("assets/{module_prefix}.{js_hash}.mjs");

    let mut extra_modules = vec![carrier_path.clone()];
    let mut assets = BTreeMap::new();
    assets.insert(asset_path.clone(), js.into_bytes());
    assets.insert(carrier_path, CARRIER_JS.to_vec());
    if uses_direct_rt {
        assets.insert(runtime_path.clone(), runtime_js.into_bytes());
        extra_modules.push(runtime_path);
    }
    assets.insert(wasm_path.clone(), wasm_bytes);

    Ok(AppModule {
        asset_path,
        exports: rust_sources.iter().cloned().collect(),
        assets,
        wasm_path: Some(wasm_path),
        extra_modules,
        fetch_origins: grants.csp_origins.clone(),
        ..AppModule::default()
    })
}

/// Value export names declared by a TypeScript `app.ts` file.
pub(super) fn ts_exported_names(source: &str) -> Result<BTreeSet<String>, String> {
    let allocator = Allocator::default();
    let parsed = OxcParser::new(&allocator, source, SourceType::ts()).parse();
    if let Some(error) = parsed.diagnostics.first() {
        return Err(format!("app.ts failed to parse: {error}"));
    }
    let mut exports = BTreeSet::new();
    for stmt in &parsed.program.body {
        match stmt {
            ast::Statement::ExportDeclaration(decl) => match &decl.declaration {
                ast::Declaration::FunctionDeclaration(f) => {
                    if let Some(id) = &f.id {
                        exports.insert(id.name.as_str().to_owned());
                    }
                }
                ast::Declaration::VariableDeclaration(v) => {
                    for d in &v.declarations {
                        if let ast::BindingPattern::BindingIdentifier(id) = &d.id {
                            exports.insert(id.name.as_str().to_owned());
                        }
                    }
                }
                ast::Declaration::ClassDeclaration(c) => {
                    if let Some(id) = &c.id {
                        exports.insert(id.name.as_str().to_owned());
                    }
                }
                _ => {}
            },
            ast::Statement::ExportNamedDeclaration(decl) if !decl.export_kind.is_type() => {
                for spec in decl.specifiers.iter().filter(|s| !s.export_kind.is_type()) {
                    exports.insert(spec.exported.name().as_str().to_owned());
                }
            }
            _ => {}
        }
    }
    Ok(exports)
}

/// Combines a prepared `app.ts` `AppModule` with an `app.rs` `AppModule` into one ES module.
pub(crate) fn combine_modules(
    ts: AppModule,
    ts_sources: &[String],
    rs: AppModule,
    rust_sources: &[String],
    account: bool,
) -> Result<AppModule, String> {
    let ts_rel = ts
        .asset_path
        .strip_prefix("assets/")
        .ok_or("unexpected app.ts asset path")?;
    let rs_rel = rs
        .asset_path
        .strip_prefix("assets/")
        .ok_or("unexpected app.rs asset path")?;

    let mut js = String::new();
    if ts.local_imports {
        writeln!(
            js,
            "import {{bind as $b}} from {};",
            quote(&format!("./{ts_rel}"))
        )
        .unwrap();
        let mut names = Vec::with_capacity(rust_sources.len());
        let mut bindings = Vec::with_capacity(rust_sources.len());
        for (i, name) in rust_sources.iter().enumerate() {
            let local = format!("$r{i}");
            names.push(format!("{} as {local}", quote(name)));
            bindings.push(format!("[{}]:{local}", quote(name)));
        }
        writeln!(
            js,
            "import {{{}}} from {};",
            names.join(","),
            quote(&format!("./{rs_rel}"))
        )
        .unwrap();
        writeln!(
            js,
            "export function bind(c){{return Object.assign($b(c),{{{}}});}}",
            bindings.join(",")
        )
        .unwrap();
        writeln!(
            js,
            "export {{{0} as {0}}} from {1};",
            quote(CLOSE),
            quote(&format!("./{rs_rel}"))
        )
        .unwrap();
    } else if account {
        writeln!(js, "import * as $t from {};", quote(&format!("./{ts_rel}"))).unwrap();
        writeln!(js, "import * as $r from {};", quote(&format!("./{rs_rel}"))).unwrap();
        writeln!(
            js,
            "export async function create(c){{return Object.assign(await $t.create(c),$r.create());}}"
        )
        .unwrap();
    } else {
        if !ts_sources.is_empty() {
            let list = ts_sources
                .iter()
                .map(|s| quote(s))
                .collect::<Vec<_>>()
                .join(",");
            writeln!(
                js,
                "export {{{list}}} from {};",
                quote(&format!("./{ts_rel}"))
            )
            .unwrap();
        }
        let list = rust_sources
            .iter()
            .map(|s| quote(s))
            .collect::<Vec<_>>()
            .join(",");
        writeln!(
            js,
            "export {{{list}}} from {};",
            quote(&format!("./{rs_rel}"))
        )
        .unwrap();
    }
    verify_esm(&js)?;

    let hash = hash12(js.as_bytes());
    let asset_path = format!("assets/app.{hash}.mjs");

    let ts_local_imports = ts.local_imports;
    let mut exports = ts.exports;
    exports.extend(rs.exports);

    let mut extra_modules = Vec::new();
    let mut assets = ts.assets;
    for path in assets.keys() {
        if path.ends_with(".mjs") {
            extra_modules.push(path.clone());
        }
    }
    let wasm_path = rs.wasm_path;
    let fetch_origins = rs.fetch_origins;
    for (path, bytes) in rs.assets {
        if path.ends_with(".mjs") && !extra_modules.contains(&path) {
            extra_modules.push(path.clone());
        }
        assets.insert(path, bytes);
    }
    assets.insert(asset_path.clone(), js.into_bytes());

    Ok(AppModule {
        asset_path,
        exports,
        assets,
        local_imports: ts_local_imports,
        wasm_path,
        extra_modules,
        fetch_origins,
        ..AppModule::default()
    })
}

fn generate_esm(
    plan: &Plan,
    rust_sources: &[String],
    wasm_file: &str,
    carrier_file: &str,
    runtime_file: &str,
    grants: &FetchGrants,
    account: bool,
) -> Result<(String, bool), String> {
    let mut rows = Vec::with_capacity(rust_sources.len());
    let mut needs_writer = false;
    let mut needs_empty_args = false;
    let mut needs_ibsl = false;
    for name in rust_sources {
        let row = plan
            .sources
            .iter()
            .find(|s| plan.str(s.name) == name)
            .ok_or_else(|| format!("Contract declares no source `{name}`."))?;
        let mut scalar_count = 0usize;
        for pid in row.params.iter() {
            let ty = plan.source_params[pid.0 as usize].ty;
            if flat_list_layout(plan, ty).is_some() {
                needs_ibsl = true;
            } else {
                scalar_count += 1;
            }
        }
        if scalar_count == 0 {
            needs_empty_args = true;
        } else {
            needs_writer = true;
        }
        rows.push((name.as_str(), row));
    }

    let mut js = String::new();
    writeln!(
        js,
        "import {{start}} from {};",
        quote(&format!("./{carrier_file}"))
    )
    .unwrap();
    if needs_ibsl {
        writeln!(
            js,
            "import {{encodeIbsl as $ibsl}} from {};",
            quote(&format!("./{runtime_file}"))
        )
        .unwrap();
    }
    writeln!(
        js,
        "const $W=new URL({},import.meta.url),$d=new TextDecoder('utf-8',{{fatal:true,ignoreBOM:true}}),$K=['a number','a bool','a string','unit','null','an option','an array','an object'];",
        quote(&format!("./{wasm_file}"))
    )
    .unwrap();
    if needs_empty_args {
        writeln!(js, "const $A0=new Uint8Array([6,0,0,0,0]);").unwrap();
    }
    if needs_writer {
        js.push_str("const $e=new TextEncoder();\n");
        js.push_str(WRITER_JS);
    }
    js.push_str(READER_JS);
    if grants.rules.is_empty() {
        js.push_str(NO_FETCH_JS);
    } else {
        emit_fetch_service(&mut js, grants);
    }
    js.push_str(
        "let $mod;const $load=()=>$mod??=WebAssembly.compileStreaming(fetch($W)).catch(e=>{$mod=null;throw e;});\n",
    );

    let mut body = String::new();
    for (i, (name, row)) in rows.iter().enumerate() {
        let params: Vec<String> = (0..row.params.len).map(|j| format!("$a{j}")).collect();
        let mut scalar_params = Vec::new();
        let mut table_exprs = Vec::new();
        for (j, pid) in row.params.iter().enumerate() {
            let ty = plan.source_params[pid.0 as usize].ty;
            if let Some(layout) = flat_list_layout(plan, ty) {
                let spec = ibsl_spec_js(plan, ty, &layout)?;
                table_exprs.push(format!("$ibsl($a{j},{spec})"));
            } else {
                scalar_params.push((j, ty));
            }
        }
        let mut encode = String::new();
        let args_expr = if scalar_params.is_empty() {
            "$A0"
        } else {
            writeln!(
                encode,
                "const $w=new $Wr();$w.c(6,{});",
                scalar_params.len()
            )
            .unwrap();
            for (j, ty) in scalar_params {
                let expr = encode_value(plan, ty, &format!("$a{j}"), 0)?;
                writeln!(encode, "{expr};").unwrap();
            }
            "$w.out()"
        };
        let tables_arg = if table_exprs.is_empty() {
            String::new()
        } else {
            format!(",[{}]", table_exprs.join(","))
        };
        let decode = decode_value(plan, row.ty, 0)?;
        writeln!(
            body,
            "async function $f{i}({}){{{encode}const $r=new $Rd(await $ask({},{args_expr}{tables_arg})),$v={decode};$r.end();return $v;}}",
            params.join(","),
            quote(name),
        )
        .unwrap();
    }

    js.push_str(LIBRARY_JS);
    js.push_str(&body);
    let close = quote(CLOSE);
    if account {
        let sources = rows.iter().enumerate();
        let sources = sources.map(|(i, (name, _))| format!("[{}]:of($f{i})", quote(name)));
        let sources: Vec<String> = sources.collect();
        writeln!(
            js,
            "export function create(){{const g=$g,of=f=>async(...a)=>{{if(g!==$g)throw $gone();return f(...a);}};return {{{},{close}:$close}};}}",
            sources.join(",")
        )
        .unwrap();
    } else {
        let sources = rows.iter().enumerate();
        let sources = sources.map(|(i, (name, _))| format!("$f{i} as {}", quote(name)));
        let sources: Vec<String> = sources.collect();
        writeln!(js, "export {{{},$close as {close}}};", sources.join(",")).unwrap();
    }
    Ok((js, needs_ibsl))
}

fn emit_fetch_service(js: &mut String, grants: &FetchGrants) {
    let checks: Vec<String> = grants
        .rules
        .iter()
        .map(|rule| {
            let target = match &rule.target {
                RuleTarget::SelfOrigin => {
                    "u.origin===globalThis.location?.origin".to_owned()
                }
                RuleTarget::Origin(origin) => format!("u.origin==={}", quote(origin)),
                RuleTarget::Subdomains { proto, host, port } => {
                    let dot_host = format!(".{host}");
                    format!(
                        "(u.protocol==={}&&(u.port||(u.protocol==='https:'?'443':'80'))==={}&&!/^\\.|\\.\\./.test(u.hostname)&&u.hostname.endsWith({}))",
                        quote(proto),
                        quote(port),
                        quote(&dot_host),
                    )
                }
                RuleTarget::Scheme(scheme) => format!("u.protocol==={}", quote(scheme)),
            };
            match &rule.methods {
                Some(methods) => {
                    let list = methods
                        .iter()
                        .map(|m| quote(m))
                        .collect::<Vec<_>>()
                        .join(",");
                    format!("({target}&&[{list}].includes(m))")
                }
                None => target,
            }
        })
        .collect();
    writeln!(
        js,
        "function $allow(u,m){{return (u.protocol==='http:'||u.protocol==='https:')&&({});}}",
        checks.join("||")
    )
    .unwrap();
    js.push_str(FETCH_JS);
}

fn encode_value(plan: &Plan, ty: TypesId, expr: &str, depth: usize) -> Result<String, String> {
    if depth > 64 {
        return Err("a source argument type nests deeper than 64".into());
    }
    let row = plan.type_(ty);
    Ok(match row.kind {
        TypeKind::Number => format!("$w.f({expr})"),
        TypeKind::Bool => format!("$w.o({expr})"),
        TypeKind::String => format!("$w.s({expr})"),
        TypeKind::Unit => "$w.u()".into(),
        TypeKind::Option => {
            let elem = row.elem.ok_or("option element")?;
            let v = format!("$x{depth}");
            let inner = encode_value(plan, elem, &v, depth + 1)?;
            format!("$w.q({expr},{v}=>{inner})")
        }
        TypeKind::List => {
            let elem = row.elem.ok_or("list element")?;
            let v = format!("$x{depth}");
            let inner = encode_value(plan, elem, &v, depth + 1)?;
            format!("$w.l({expr},{v}=>{inner})")
        }
        TypeKind::Record => {
            let v = format!("$x{depth}");
            let mut parts = Vec::with_capacity(row.fields.len as usize + 1);
            parts.push(format!("$w.c(7,{})", row.fields.len));
            for fid in row.fields.iter() {
                let field = plan.field(fid);
                let access = format!("{v}[{}]", quote(plan.str(field.name)));
                parts.push(encode_value(plan, field.ty, &access, depth + 1)?);
            }
            format!("(({v})=>({}))({expr})", parts.join(","))
        }
    })
}

fn decode_value(plan: &Plan, ty: TypesId, depth: usize) -> Result<String, String> {
    if depth > 64 {
        return Err("a source answer type nests deeper than 64".into());
    }
    let row = plan.type_(ty);
    Ok(match row.kind {
        TypeKind::Number => "$r.f()".into(),
        TypeKind::Bool => "$r.o()".into(),
        TypeKind::String => "$r.s()".into(),
        TypeKind::Unit => "$r.u()".into(),
        TypeKind::Option => {
            let elem = row.elem.ok_or("option element")?;
            let inner = decode_value(plan, elem, depth + 1)?;
            format!("$r.q(()=>({inner}))")
        }
        TypeKind::List => {
            let elem = row.elem.ok_or("list element")?;
            let inner = decode_value(plan, elem, depth + 1)?;
            format!("$r.l(()=>({inner}))")
        }
        TypeKind::Record => {
            let fields = row
                .fields
                .iter()
                .map(|fid| {
                    let field = plan.field(fid);
                    // `__proto__` is a field like any other in a computed key.
                    Ok(format!(
                        "[{}]:{}",
                        quote(plan.str(field.name)),
                        decode_value(plan, field.ty, depth + 1)?
                    ))
                })
                .collect::<Result<Vec<_>, String>>()?
                .join(",");
            format!("($r.r({}),{{{fields}}})", row.fields.len)
        }
    })
}

fn scalar_of(plan: &Plan, ty: TypesId) -> Option<(exact_slab::ColKind, bool)> {
    let row = plan.types.get(ty.0 as usize)?;
    match row.kind {
        TypeKind::Number => Some((exact_slab::ColKind::F64, false)),
        TypeKind::Bool => Some((exact_slab::ColKind::Bool, false)),
        TypeKind::String => Some((exact_slab::ColKind::Str, false)),
        TypeKind::Unit => Some((exact_slab::ColKind::Unit, false)),
        TypeKind::Option => {
            let (kind, nested) = scalar_of(plan, row.elem?)?;
            (!nested).then_some((kind, true))
        }
        TypeKind::List | TypeKind::Record => None,
    }
}

fn flat_list_layout(plan: &Plan, ty: TypesId) -> Option<exact_slab::RowLayout> {
    let list = plan.types.get(ty.0 as usize)?;
    let elem = (list.kind == TypeKind::List).then(|| plan.types.get(list.elem?.0 as usize))??;
    if elem.kind != TypeKind::Record
        || elem.fields.is_empty()
        || elem.fields.len as usize > exact_slab::MAX_FIELDS
    {
        return None;
    }
    let cols: Vec<_> = elem
        .fields
        .iter()
        .map(|fid| {
            let field = plan.field(fid);
            let (kind, nullable) = scalar_of(plan, field.ty)?;
            Some((plan.str(field.name), kind, nullable))
        })
        .collect::<Option<_>>()?;
    exact_slab::RowLayout::new(&cols)
}

/// Formats the static IBSL layout arguments for `$ibsl` from a flat-record list type.
fn ibsl_spec_js(
    plan: &Plan,
    list_ty: TypesId,
    layout: &exact_slab::RowLayout,
) -> Result<String, String> {
    let elem = plan
        .type_(list_ty)
        .elem
        .ok_or("flat list missing element type")?;
    let fields = plan.type_(elem).fields;
    let cols: Vec<String> = fields
        .iter()
        .zip(&layout.cols)
        .map(|(fid, col)| {
            let name = quote(plan.str(plan.field(fid).name));
            format!(
                "[{name},{},{},{}]",
                col.kind as u8,
                u8::from(col.nullable),
                col.offset
            )
        })
        .collect();
    Ok(format!(
        "{},{},{},{},[{}]",
        layout.schema_id as u32,
        (layout.schema_id >> 32) as u32,
        layout.stride,
        u8::from(layout.has_null_mask),
        cols.join(",")
    ))
}

fn verify_esm(js: &str) -> Result<(), String> {
    let alloc = Allocator::default();
    let parsed = OxcParser::new(&alloc, js, SourceType::mjs()).parse();
    if let Some(error) = parsed.diagnostics.first() {
        return Err(format!("generated app.rs module is not valid ESM: {error}"));
    }
    Ok(())
}

/// What the page calls as a login ends. No source can have this name.
const CLOSE: &str = "exact:close";

/// One library for the page. Closing ends its calls and requests, also those that still wait for
/// the file, and the next call opens a new one. A page that the browser keeps for Back keeps its library.
const LIBRARY_JS: &str = "\
let $car=null,$g=0;\n\
const $gone=()=>Error('the session closed');\n\
function $close(){$g++;const c=$car;$car=null;c?.close();}\n\
globalThis.addEventListener?.('pagehide',e=>{if(!e.persisted)$close();});\n\
async function $ask(s,a,t){const g=$g,m=await $load();if(g!==$g)throw $gone();\
try{return await ($car??=$open(m)).ask(s,a,t);}catch(e){if(e?.unknown)e.code='E_UNKNOWN';throw e;}}\n";

const WRITER_JS: &str = "\
class $Wr{\n\
constructor(){this.b=new Uint8Array(64);this.v=new DataView(this.b.buffer);this.n=0;}\n\
g(x){let m=this.n+x;if(m<=this.b.length)return;let c=this.b.length;while(c<m)c*=2;const b=new Uint8Array(c);b.set(this.b.subarray(0,this.n));this.b=b;this.v=new DataView(b.buffer);}\n\
f(x){this.g(9);this.b[this.n++]=0;this.v.setFloat64(this.n,x,true);this.n+=8;}\n\
o(x){this.g(2);this.b[this.n++]=1;this.b[this.n++]=x?1:0;}\n\
s(x){const u=$e.encode(x);this.g(5+u.length);this.b[this.n++]=2;this.v.setUint32(this.n,u.length,true);this.n+=4;this.b.set(u,this.n);this.n+=u.length;}\n\
u(){this.g(1);this.b[this.n++]=3;}\n\
q(x,f){if(x==null){this.g(1);this.b[this.n++]=4;}else{this.g(1);this.b[this.n++]=5;f(x);}}\n\
c(t,k){this.g(5);this.b[this.n++]=t;this.v.setUint32(this.n,k,true);this.n+=4;}\n\
l(a,f){this.c(6,a.length);for(const x of a)f(x);}\n\
out(){return this.b.subarray(0,this.n);}\n\
}\n";

const READER_JS: &str = "\
function $bad(exp,got){return Object.assign(Error('the answer does not fit its type: expected '+exp+(got===undefined?'':', got '+($K[got]??'tag '+got))),{code:'shape'});}\n\
class $Rd{\n\
constructor(b){this.b=b;this.v=new DataView(b.buffer,b.byteOffset,b.byteLength);this.i=0;}\n\
t(e){if(this.i>=this.b.length)throw $bad($K[e]);const g=this.b[this.i++];if(g!==e)throw $bad($K[e],g);}\n\
k(){if(this.i+4>this.b.length)throw $bad('a length');const n=this.v.getUint32(this.i,true);this.i+=4;return n;}\n\
f(){this.t(0);if(this.i+8>this.b.length)throw $bad($K[0]);const n=this.v.getFloat64(this.i,true);this.i+=8;return n;}\n\
o(){this.t(1);if(this.i>=this.b.length)throw $bad($K[1]);const b=this.b[this.i++];if(b>1)throw $bad($K[1]);return b===1;}\n\
s(){this.t(2);const n=this.k();if(this.i+n>this.b.length)throw $bad($K[2]);try{const s=$d.decode(this.b.subarray(this.i,this.i+n));this.i+=n;return s;}catch{throw $bad($K[2]);}}\n\
u(){this.t(3);return undefined;}\n\
q(f){if(this.i>=this.b.length)throw $bad($K[5]);const g=this.b[this.i++];if(g===4)return null;if(g===5)return f();throw $bad($K[5],g);}\n\
l(f){this.t(6);const n=this.k(),a=[];for(let j=0;j<n;j++)a.push(f());return a;}\n\
r(e){this.t(7);const n=this.k();if(n!==e)throw $bad('a record of '+e+' fields');}\n\
end(){if(this.i!==this.b.length)throw $bad('end of value');}\n\
}\n";

const NO_FETCH_JS: &str = "\
function $open(mod){\n\
return start(mod,(replies)=>({\n\
send(token,req){let o=req.url;try{o=new URL(req.url,globalThis.location?.href).origin;}catch{}replies.give(token,{ok:false,reason:'Grant net.fetch for '+o});},\n\
stop(){},\n\
}));\n\
}\n";

/// A browser follows a redirect before a page can compare it with the grants, so none is followed.
const FETCH_JS: &str = "\
const $FH=/^(accept-charset|accept-encoding|access-control-request-headers|access-control-request-method|connection|content-length|cookie|cookie2|date|dnt|expect|host|keep-alive|origin|referer|set-cookie|te|trailer|transfer-encoding|upgrade|via|proxy-.*|sec-.*)$/;\n\
const $MO=/^(x-http-method|x-http-method-override|x-method-override)$/;\n\
const $FM=/^(CONNECT|TRACE|TRACK)$/;\n\
const $MT=/^[!#$%&'*+\\-.^_`|~0-9A-Z]+$/;\n\
async function $read(res){\n\
const limit=16<<20;\n\
if(!res.body){const b=new Uint8Array(await res.arrayBuffer());if(b.byteLength>limit)throw RangeError('The reply is larger than '+limit+' bytes');return b;}\n\
const reader=res.body.getReader(),chunks=[];let size=0;\n\
for(;;){const {done,value}=await reader.read();if(done){const out=new Uint8Array(size);let at=0;for(const c of chunks){out.set(c,at);at+=c.byteLength;}return out;}\n\
size+=value.byteLength;if(size>limit){reader.cancel().catch(()=>{});throw RangeError('The reply is larger than '+limit+' bytes');}chunks.push(value);}\n\
}\n\
function $open(mod){\n\
const active=new Map();\n\
return start(mod,(replies)=>({\n\
send(token,req){\n\
let target;try{target=new URL(req.url,globalThis.location?.href);}catch{replies.give(token,{ok:false,reason:'Invalid URL: '+req.url});return;}\n\
const method=String(req.method).toUpperCase();\n\
if(!$MT.test(method)||$FM.test(method)){replies.give(token,{ok:false,reason:'Invalid or forbidden HTTP method: '+req.method});return;}\n\
if(!$allow(target,method)){replies.give(token,{ok:false,reason:'Grant net.fetch for '+target.origin});return;}\n\
let headers;\n\
if(req.headers&&req.headers.length){\n\
headers=new Headers();\n\
for(const [name,value] of req.headers){\n\
const lower=name.toLowerCase();\n\
if($FH.test(lower)||($MO.test(lower)&&value.split(',').some(v=>$FM.test(v.trim().toUpperCase())))){replies.give(token,{ok:false,reason:'The browser forbids the `'+name+'` request header'});return;}\n\
try{if(/[\\0-\\x08\\n-\\x1f\\x7f]/.test(value))throw 0;headers.append(name,value);}catch{replies.give(token,{ok:false,reason:'Invalid request header `'+name+'`'});return;}\n\
}\n\
}\n\
const key=token.opening+':'+token.request,ac=new AbortController();\n\
active.set(key,ac);\n\
const body=req.body&&req.body.byteLength?req.body:undefined;\n\
fetch(target,{method,headers,body,credentials:'omit',redirect:'error',signal:ac.signal}).then(async(res)=>{\n\
const bytes=await $read(res);\n\
if(active.delete(key))replies.give(token,{ok:true,status:res.status,headers:[...res.headers],body:bytes});\n\
}).catch((err)=>{\n\
if(active.delete(key))replies.give(token,{ok:false,reason:String(err?.message??err)});\n\
});\n\
},\n\
stop(token){const key=token.opening+':'+token.request,ac=active.get(key);if(ac){active.delete(key);ac.abort();}},\n\
}));\n\
}\n";

#[cfg(test)]
#[path = "app_data_code_tests.rs"]
mod tests;
