use super::{CARRIER_JS, NET_JS, SERVICES_JS, direct_runtime_js, hash12, quote, verify_esm};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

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

    let services_hash = hash12(SERVICES_JS);
    let services_file = format!("exact-services.{services_hash}.mjs");
    let services_path = format!("assets/{services_file}");
    let net_src = NET_JS.replace("'./services.mjs'", &quote(&format!("./{services_file}")));
    let net_bytes = net_src.into_bytes();
    let net_hash = hash12(&net_bytes);
    let net_file = format!("exact-net.{net_hash}.mjs");
    let net_path = format!("assets/{net_file}");
    let carrier_src = CARRIER_JS
        .replace("'./services.mjs'", &quote(&format!("./{services_file}")))
        .replace("'./net.mjs'", &quote(&format!("./{net_file}")));
    let carrier_bytes = carrier_src.into_bytes();
    let carrier_hash = hash12(&carrier_bytes);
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
            exact_js_api::direct::DirectReturn::Table(schema) => {
                let layout = schema.row_layout();
                let cols = table_cols_js(schema, &layout);
                format!(
                    "{{kind:'T',sLo:{},sHi:{},stride:{},hasNull:{},cols:[{cols}]}}",
                    layout.schema_id as u32,
                    (layout.schema_id >> 32) as u32,
                    layout.stride,
                    u8::from(layout.has_null_mask),
                )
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
            let cols = table_cols_js(schema, &layout);
            entries.push(format!(
                "[{}]:r=>$d.makeTable({},{},{},{},[{cols}],r)",
                quote(&schema.name),
                layout.schema_id as u32,
                (layout.schema_id >> 32) as u32,
                layout.stride,
                u8::from(layout.has_null_mask),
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
    assets.insert(services_path, SERVICES_JS.to_vec());
    assets.insert(net_path, net_bytes);
    assets.insert(carrier_path, carrier_bytes);
    assets.insert(wasm_path.clone(), wasm_bytes.to_vec());
    Ok((direct_file, assets, wasm_path))
}

fn table_cols_js(
    schema: &exact_js_api::direct::TableSchema,
    layout: &exact_slab::RowLayout,
) -> String {
    schema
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
        .collect::<Vec<_>>()
        .join(",")
}
