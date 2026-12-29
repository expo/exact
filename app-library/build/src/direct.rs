//! Parses direct functions in `app.rs` and flat record types in `app.contract`, and generates
//! the typed Rust row/return crate (`exact_types`) plus C-ABI wrappers with SHA-256 type digests
//! (LLP 1279 D1, D4).

use contract_syntax::ast::{IdCarrier, ShapeDecl, TypeExpr};
use exact_js_api::direct::{
    DirectFunction, DirectParam, DirectReturn, ReturnField, ReturnScalar, TableColumn, TableScalar,
    TableSchema, MAX_DIRECT_PARAMS, MAX_FIELDS,
};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

/// Parsed `exact_app::export!(...)` header in `app.rs`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExportDecl {
    /// `None` for `exact_app::export!(direct: ...)`.
    pub app_type: Option<String>,
    pub sources: Vec<String>,
    pub direct: Vec<String>,
}

/// Complete direct-function and flat-table surface of an app directory.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppDirectSurface {
    pub tables: Vec<TableSchema>,
    pub functions: Vec<DirectFunction>,
    pub fallible: Vec<bool>,
}

/// Generated files written into the `app.rs` build package directory.
#[derive(Clone, Debug, Default)]
pub struct GeneratedPackage {
    pub has_types_crate: bool,
    pub direct_file: Option<PathBuf>,
}

/// Parse `exact_app::export!(...)` from the text of `app.rs`.
///
/// Accepts:
/// - `exact_app::export!(Notes: notes, addNote);`
/// - `exact_app::export!(Notes: notes; best, check);`
/// - `exact_app::export!(direct: best, check);`
pub fn parse_export_header(text: &str) -> Result<ExportDecl, String> {
    const EXPORT: &str = "exact_app::export!(";
    let body = text
        .match_indices(EXPORT)
        .map(|(at, _)| at)
        .find(|at| {
            let line = text[..*at].rfind('\n').map_or(0, |end| end + 1);
            text[line..*at].trim().is_empty()
        })
        .and_then(|at| {
            let lines = text[at + EXPORT.len()..].lines();
            let code = lines.map(|line| line.split("//").next().unwrap_or_default());
            let code = code.collect::<Vec<_>>().join("\n");
            Some(code.split_once(");")?.0.to_owned())
        })
        .ok_or("app.rs names its sources in a line that starts with exact_app::export!, such as exact_app::export!(Notes: notes, addNote);")?;

    let (head, direct_part) = match body.split_once(';') {
        Some((head, tail)) => (head.trim(), Some(tail.trim())),
        None => (body.trim(), None),
    };

    let (app_type, sources, direct_inline) = if let Some(rest) = head.strip_prefix("direct:") {
        if direct_part.is_some() {
            return Err(
                "exact_app::export!(direct: ...) takes a comma-separated list of direct functions without `;`."
                    .into(),
            );
        }
        (None, Vec::new(), Some(rest))
    } else {
        let (ty, srcs) = head.rsplit_once(':').ok_or(
            "app.rs names its sources in a line that starts with exact_app::export!, such as exact_app::export!(Notes: notes, addNote);",
        )?;
        let ty = ty.trim();
        if ty.is_empty() {
            return Err("exact_app::export! requires an App type before `:`.".into());
        }
        (Some(ty.to_owned()), parse_ident_list(srcs, "source")?, None)
    };

    let direct = match direct_inline.or(direct_part) {
        Some(list) => parse_ident_list(list, "direct function")?,
        None => Vec::new(),
    };

    if sources.is_empty() && direct.is_empty() {
        return Err(
            "app.rs exports no source. Name one in exact_app::export!, or remove app.rs.".into(),
        );
    }

    Ok(ExportDecl {
        app_type,
        sources,
        direct,
    })
}

fn parse_ident_list(raw: &str, kind: &str) -> Result<Vec<String>, String> {
    let mut names: Vec<String> = Vec::new();
    for name in raw
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        if names.iter().any(|seen| seen == name) {
            return Err(format!(
                "app.rs names `{name}` twice in exact_app::export!. Name each {kind} once."
            ));
        }
        names.push(name.to_owned());
    }
    Ok(names)
}

/// Read all flat Contract record types declared in `app.contract` (if present beside `app.rs`).
pub fn contract_tables(app: &Path) -> Result<Vec<TableSchema>, String> {
    let path = app.join("app.contract");
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    contract_tables_in(&text)
}

pub fn contract_tables_in(contract_text: &str) -> Result<Vec<TableSchema>, String> {
    let file = contract_syntax::parse(contract_text)
        .map_err(|e| format!("app.contract: {}", e.message))?;
    let mut tables = Vec::new();
    for shape in &file.shapes {
        if let Some(schema) = flat_table_schema(shape) {
            tables.push(schema);
        }
    }
    Ok(tables)
}

fn flat_table_schema(shape: &ShapeDecl) -> Option<TableSchema> {
    if shape.fields.is_empty() || shape.fields.len() > MAX_FIELDS {
        return None;
    }
    let mut columns = Vec::with_capacity(shape.fields.len());
    for field in &shape.fields {
        let (kind, nullable) = scalar_of(&field.ty)?;
        columns.push(TableColumn {
            name: field.name.clone(),
            kind,
            nullable,
        });
    }
    Some(TableSchema {
        name: shape.name.clone(),
        columns,
    })
}

fn scalar_of(ty: &TypeExpr) -> Option<(TableScalar, bool)> {
    match ty {
        TypeExpr::Option(inner, _) => {
            let (kind, nested_opt) = scalar_of(inner)?;
            if nested_opt {
                return None;
            }
            Some((kind, true))
        }
        TypeExpr::Named(name, _) => match name.as_str() {
            "number" => Some((TableScalar::Number, false)),
            "bool" => Some((TableScalar::Bool, false)),
            "string" => Some((TableScalar::String, false)),
            "unit" => Some((TableScalar::Unit, false)),
            _ => None,
        },
        TypeExpr::Enum(..) => Some((TableScalar::String, false)),
        TypeExpr::Id(_, carrier, _) => Some((
            match carrier {
                IdCarrier::Number => TableScalar::Number,
                IdCarrier::String => TableScalar::String,
            },
            false,
        )),
        _ => None,
    }
}

fn return_record_of(schema: &TableSchema) -> Option<Vec<ReturnField>> {
    let mut fields = Vec::with_capacity(schema.columns.len());
    for col in &schema.columns {
        if col.nullable {
            return None;
        }
        let kind = match col.kind {
            TableScalar::Number => ReturnScalar::Number,
            TableScalar::Bool => ReturnScalar::Bool,
            TableScalar::String | TableScalar::Unit => return None,
        };
        fields.push(ReturnField {
            name: col.name.clone(),
            kind,
        });
    }
    Some(fields)
}

/// Whether `app.rs` beside `app.contract` exports any direct function.
pub fn has_direct_functions(app: &Path) -> Result<bool, String> {
    let Some(file) = crate::file(app) else {
        return Ok(false);
    };
    let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(!parse_export_header(&text)?.direct.is_empty())
}

/// Inspect `app.contract` and `app.rs` to build the typed direct-function and table surface.
pub fn inspect(app: &Path) -> Result<AppDirectSurface, String> {
    let tables = contract_tables(app)?;
    let Some(file) = crate::file(app) else {
        return Ok(AppDirectSurface {
            tables,
            functions: Vec::new(),
            fallible: Vec::new(),
        });
    };
    let rs_text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    inspect_sources(&tables, &rs_text)
}

/// Pure version of [`inspect`] for unit tests.
pub fn inspect_sources(tables: &[TableSchema], rs_text: &str) -> Result<AppDirectSurface, String> {
    let decl = parse_export_header(rs_text)?;
    if decl.direct.is_empty() {
        return Ok(AppDirectSurface {
            tables: tables.to_vec(),
            functions: Vec::new(),
            fallible: Vec::new(),
        });
    }
    let parsed = syn::parse_file(rs_text).map_err(|e| format!("app.rs: {e}"))?;
    let mut fns_by_name: BTreeMap<String, &syn::ItemFn> = BTreeMap::new();
    for item in &parsed.items {
        if let syn::Item::Fn(item_fn) = item {
            fns_by_name.insert(item_fn.sig.ident.to_string(), item_fn);
        }
    }
    let table_map: BTreeMap<&str, &TableSchema> =
        tables.iter().map(|t| (t.name.as_str(), t)).collect();

    let mut functions = Vec::with_capacity(decl.direct.len());
    let mut fallible = Vec::with_capacity(decl.direct.len());
    for name in &decl.direct {
        let Some(item_fn) = fns_by_name.get(name) else {
            return Err(format!(
                "app.rs exports direct function `{name}`, but defines no `fn {name}(...)`."
            ));
        };
        if item_fn.sig.asyncness.is_some() {
            return Err(format!(
                "Direct function `{name}` in app.rs cannot be `async`; remove `async` or export it as a source."
            ));
        }
        if !item_fn.sig.generics.params.is_empty() {
            return Err(format!(
                "Direct function `{name}` in app.rs cannot take generic parameters."
            ));
        }
        if item_fn.sig.inputs.len() > MAX_DIRECT_PARAMS {
            return Err(format!(
                "Direct function `{name}` in app.rs takes more than {MAX_DIRECT_PARAMS} parameters."
            ));
        }
        let mut params = Vec::with_capacity(item_fn.sig.inputs.len());
        for input in &item_fn.sig.inputs {
            let syn::FnArg::Typed(pat_ty) = input else {
                return Err(format!(
                    "Direct function `{name}` in app.rs cannot take `self`."
                ));
            };
            params.push(parse_param_type(name, &pat_ty.ty, &table_map)?);
        }
        let (ret, is_fallible) = parse_return_type(name, &item_fn.sig.output, &table_map)?;
        functions.push(DirectFunction {
            name: name.clone(),
            params,
            ret,
        });
        fallible.push(is_fallible);
    }
    Ok(AppDirectSurface {
        tables: tables.to_vec(),
        functions,
        fallible,
    })
}

fn parse_param_type(
    fn_name: &str,
    ty: &syn::Type,
    tables: &BTreeMap<&str, &TableSchema>,
) -> Result<DirectParam, String> {
    match ty {
        syn::Type::Path(path) => {
            let seg = path
                .path
                .segments
                .last()
                .ok_or_else(|| format!("Direct function `{fn_name}` has an unsupported parameter type."))?;
            match seg.ident.to_string().as_str() {
                "f64" if seg.arguments.is_empty() => Ok(DirectParam::Number),
                "bool" if seg.arguments.is_empty() => Ok(DirectParam::Bool),
                "Rows" => {
                    let row_name = extract_rows_type_ident(&seg.arguments).ok_or_else(|| {
                        format!(
                            "Direct function `{fn_name}` must write table parameters as `Rows<'_, RecordName>`."
                        )
                    })?;
                    let schema = tables.get(row_name.as_str()).ok_or_else(|| {
                        format!(
                            "Direct function `{fn_name}` takes `Rows<'_, {row_name}>`, which is not a flat record type in app.contract."
                        )
                    })?;
                    Ok(DirectParam::Table((*schema).clone()))
                }
                other => Err(format!(
                    "Direct function `{fn_name}` parameter type `{other}` is not supported; use `Rows<'_, Record>`, `f64`, `bool`, or `&str`."
                )),
            }
        }
        syn::Type::Reference(r) if r.mutability.is_none() => {
            if let syn::Type::Path(path) = r.elem.as_ref() {
                if path.path.is_ident("str") {
                    return Ok(DirectParam::String);
                }
            }
            Err(format!(
                "Direct function `{fn_name}` reference parameter must be `&str`."
            ))
        }
        _ => Err(format!(
            "Direct function `{fn_name}` parameter type is not supported; use `Rows<'_, Record>`, `f64`, `bool`, or `&str`."
        )),
    }
}

fn parse_return_type(
    fn_name: &str,
    output: &syn::ReturnType,
    tables: &BTreeMap<&str, &TableSchema>,
) -> Result<(DirectReturn, bool), String> {
    let syn::ReturnType::Type(_, ty) = output else {
        return Err(format!(
            "Direct function `{fn_name}` must return `f64`, `bool`, a flat record of numbers and booleans, or `Result<T, i32>`."
        ));
    };
    if let syn::Type::Path(path) = ty.as_ref() {
        if let Some(seg) = path.path.segments.last() {
            if seg.ident == "Result" {
                let syn::PathArguments::AngleBracketed(args) = &seg.arguments else {
                    return Err(format!(
                        "Direct function `{fn_name}` must write `Result<T, i32>`."
                    ));
                };
                if args.args.len() != 2 {
                    return Err(format!(
                        "Direct function `{fn_name}` must write `Result<T, i32>`."
                    ));
                }
                let syn::GenericArgument::Type(ok_ty) = &args.args[0] else {
                    return Err(format!(
                        "Direct function `{fn_name}` has an invalid `Result` ok type."
                    ));
                };
                let syn::GenericArgument::Type(err_ty) = &args.args[1] else {
                    return Err(format!(
                        "Direct function `{fn_name}` must use `i32` as the `Result` error type."
                    ));
                };
                let is_i32 = matches!(err_ty, syn::Type::Path(p) if p.path.is_ident("i32"));
                if !is_i32 {
                    return Err(format!(
                        "Direct function `{fn_name}` must use `i32` as its `Result` error type."
                    ));
                }
                return Ok((parse_plain_return(fn_name, ok_ty, tables)?, true));
            }
        }
    }
    Ok((parse_plain_return(fn_name, ty, tables)?, false))
}

fn parse_plain_return(
    fn_name: &str,
    ty: &syn::Type,
    tables: &BTreeMap<&str, &TableSchema>,
) -> Result<DirectReturn, String> {
    let syn::Type::Path(path) = ty else {
        return Err(format!(
            "Direct function `{fn_name}` must return `f64`, `bool`, or a flat record of numbers and booleans."
        ));
    };
    let Some(seg) = path.path.segments.last().filter(|s| s.arguments.is_empty()) else {
        return Err(format!(
            "Direct function `{fn_name}` must return `f64`, `bool`, or a flat record of numbers and booleans."
        ));
    };
    match seg.ident.to_string().as_str() {
        "f64" => Ok(DirectReturn::Number),
        "bool" => Ok(DirectReturn::Bool),
        name => {
            let schema = tables.get(name).ok_or_else(|| {
                format!(
                    "Direct function `{fn_name}` returns `{name}`, which is not a flat record type in app.contract."
                )
            })?;
            let fields = return_record_of(schema).ok_or_else(|| {
                format!(
                    "Direct function `{fn_name}` cannot return `{name}`; direct return records may hold only non-optional numbers and booleans."
                )
            })?;
            Ok(DirectReturn::Record {
                name: name.to_owned(),
                fields,
            })
        }
    }
}

fn extract_rows_type_ident(args: &syn::PathArguments) -> Option<String> {
    let syn::PathArguments::AngleBracketed(angle) = args else {
        return None;
    };
    let ty_arg = match angle.args.len() {
        1 => &angle.args[0],
        2 => {
            if !matches!(angle.args[0], syn::GenericArgument::Lifetime(_)) {
                return None;
            }
            &angle.args[1]
        }
        _ => return None,
    };
    let syn::GenericArgument::Type(syn::Type::Path(path)) = ty_arg else {
        return None;
    };
    let seg = path.path.segments.last()?;
    if !seg.arguments.is_empty() {
        return None;
    }
    Some(seg.ident.to_string())
}

/// Generate `exact_types` (when `app.contract` exists) and `direct.rs` (when `app.rs` exports
/// direct functions) inside `package_dir`.
pub fn generate_for_package(
    app: &Path,
    package_dir: &Path,
    sdk_path: &Path,
) -> Result<GeneratedPackage, String> {
    let contract_path = app.join("app.contract");
    let has_contract = contract_path.is_file();
    let rs_text = fs::read_to_string(app.join(crate::FILE))
        .map_err(|e| format!("{}: {e}", app.join(crate::FILE).display()))?;
    let decl = parse_export_header(&rs_text)?;
    let tables = contract_tables(app)?;
    let surface = inspect_sources(&tables, &rs_text)?;

    let mut out = GeneratedPackage::default();
    if has_contract {
        let types_dir = package_dir.join("types");
        let src_dir = types_dir.join("src");
        fs::create_dir_all(&src_dir).map_err(|e| e.to_string())?;
        let sdk_toml = toml::Value::try_from(sdk_path).map_err(|e| e.to_string())?;
        let cargo_toml = format!(
            "[package]\nname = \"exact-types\"\nversion = \"0.0.0\"\nedition = \"2021\"\npublish = false\n\n\
             [dependencies]\nexact-app = {{ path = {sdk_toml} }}\n"
        );
        crate::write_changed(&types_dir.join("Cargo.toml"), &cargo_toml)?;
        let types_rs = render_types_crate(&surface.tables);
        crate::write_changed(&src_dir.join("lib.rs"), &types_rs)?;
        out.has_types_crate = true;
    }

    if !decl.direct.is_empty() {
        let direct_rs = render_direct_glue(&decl, &surface);
        let direct_file = package_dir.join("direct.rs");
        crate::write_changed(&direct_file, &direct_rs)?;
        out.direct_file = Some(direct_file);
    }

    Ok(out)
}

fn rust_ident(name: &str) -> String {
    const KEYWORDS: &[&str] = &[
        "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn",
        "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
        "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe",
        "use", "where", "while", "async", "await", "dyn", "abstract", "become", "box", "do",
        "final", "macro", "override", "priv", "typeof", "unsized", "virtual", "yield", "try",
    ];
    if KEYWORDS.contains(&name) {
        format!("r#{name}")
    } else {
        name.to_owned()
    }
}

/// Emit `exact_types/src/lib.rs` with typed `Row` + `<Name>Row<'a>` readers and `#[repr(C)]`
/// return structs for every flat record in `app.contract`.
pub fn render_types_crate(tables: &[TableSchema]) -> String {
    let mut out = String::from(
        "// @generated from app.contract record types; do not edit.\n\
         #![allow(dead_code, non_snake_case, unused_imports)]\n\
         use exact_app::slab::{self, Row};\n\n",
    );
    for schema in tables {
        let name = &schema.name;
        let row_name = format!("{name}Row");
        let (stride, offsets) = schema.layout();
        let has_null = schema.has_null_mask();
        let schema_id = schema.schema_id();

        if let Some(fields) = return_record_of(schema) {
            let ret = DirectReturn::Record {
                name: name.clone(),
                fields: fields.clone(),
            };
            let c_layout = ret.c_layout();
            writeln!(out, "#[repr(C)]").unwrap();
            writeln!(out, "#[derive(Clone, Copy, Debug, Default, PartialEq)]").unwrap();
            writeln!(out, "pub struct {name} {{").unwrap();
            for field in &fields {
                let ty = match field.kind {
                    ReturnScalar::Number => "f64",
                    ReturnScalar::Bool => "bool",
                };
                writeln!(out, "    pub {}: {ty},", rust_ident(&field.name)).unwrap();
            }
            writeln!(out, "}}\n").unwrap();
            writeln!(
                out,
                "const _: () = {{\n    assert!(core::mem::size_of::<{name}>() == {});\n    assert!(core::mem::align_of::<{name}>() == {});",
                c_layout.size, c_layout.align
            )
            .unwrap();
            for (field, off) in fields.iter().zip(&c_layout.field_offsets) {
                writeln!(
                    out,
                    "    assert!(core::mem::offset_of!({name}, {}) == {off});",
                    rust_ident(&field.name)
                )
                .unwrap();
            }
            writeln!(out, "}};\n").unwrap();
        } else {
            writeln!(out, "pub struct {name};\n").unwrap();
        }

        writeln!(out, "#[derive(Clone, Copy)]").unwrap();
        writeln!(out, "pub struct {row_name}<'a> {{").unwrap();
        writeln!(out, "    bytes: &'a [u8],").unwrap();
        writeln!(out, "    pool: &'a [u8],").unwrap();
        writeln!(out, "}}\n").unwrap();

        writeln!(out, "impl<'a> {row_name}<'a> {{").unwrap();
        for (idx, (col, &off)) in schema.columns.iter().zip(&offsets).enumerate() {
            let method = rust_ident(&col.name);
            let read_expr = match col.kind {
                TableScalar::Number => format!("slab::read_f64(self.bytes, {off})"),
                TableScalar::Bool => format!("slab::read_bool(self.bytes, {off})"),
                TableScalar::String => format!("slab::read_str(self.bytes, self.pool, {off})"),
                TableScalar::Unit => "()".to_owned(),
            };
            let ret_ty = match col.kind {
                TableScalar::Number => "f64",
                TableScalar::Bool => "bool",
                TableScalar::String => "&'a str",
                TableScalar::Unit => "()",
            };
            writeln!(out, "    #[inline]").unwrap();
            if col.nullable {
                writeln!(out, "    pub fn {method}(&self) -> Option<{ret_ty}> {{").unwrap();
                writeln!(
                    out,
                    "        if slab::is_null(self.bytes, {idx}) {{ None }} else {{ Some({read_expr}) }}"
                )
                .unwrap();
                writeln!(out, "    }}").unwrap();
            } else {
                writeln!(out, "    pub fn {method}(&self) -> {ret_ty} {{").unwrap();
                writeln!(out, "        {read_expr}").unwrap();
                writeln!(out, "    }}").unwrap();
            }
        }
        writeln!(out, "}}\n").unwrap();

        writeln!(out, "impl Row for {name} {{").unwrap();
        writeln!(out, "    const NAME: &'static str = {name:?};").unwrap();
        writeln!(out, "    const SCHEMA_ID: u64 = 0x{schema_id:016x};").unwrap();
        writeln!(out, "    const ROW_STRIDE: usize = {stride};").unwrap();
        writeln!(out, "    const HAS_NULL_MASK: bool = {has_null};").unwrap();
        writeln!(out, "    type Ref<'a> = {row_name}<'a>;").unwrap();
        writeln!(out, "    #[inline]").unwrap();
        writeln!(
            out,
            "    fn row<'a>(row_bytes: &'a [u8], pool: &'a [u8]) -> Self::Ref<'a> {{"
        )
        .unwrap();
        writeln!(out, "        {row_name} {{ bytes: row_bytes, pool }}").unwrap();
        writeln!(out, "    }}").unwrap();
        writeln!(out, "}}\n").unwrap();
    }
    out
}

/// Emit `direct.rs` included by `exact_app::export!` when `app.rs` exports direct functions.
pub fn render_direct_glue(decl: &ExportDecl, surface: &AppDirectSurface) -> String {
    let mut out = String::from("// @generated direct function exports; do not edit.\n");
    let app_ty = decl.app_type.as_deref().unwrap_or("exact_app::DirectOnly");

    for (func, &is_fallible) in surface.functions.iter().zip(&surface.fallible) {
        let name = &func.name;
        let wrapper = format!("__exact_direct_{name}");
        let ret_ty = match &func.ret {
            DirectReturn::Number => "f64".to_owned(),
            DirectReturn::Bool => "bool".to_owned(),
            DirectReturn::Record { name, .. } => format!("exact_types::{name}"),
        };
        let fn_ret_ty = if is_fallible {
            format!("Result<{ret_ty}, i32>")
        } else {
            ret_ty.clone()
        };
        let mut lifetimes = Vec::new();
        let param_tys: Vec<String> = func
            .params
            .iter()
            .map(|p| match p {
                DirectParam::Table(schema) => {
                    let lt = format!("'a{}", lifetimes.len());
                    lifetimes.push(lt.clone());
                    format!("exact_app::Rows<{lt}, exact_types::{}>", schema.name)
                }
                DirectParam::Number => "f64".to_owned(),
                DirectParam::Bool => "bool".to_owned(),
                DirectParam::String => {
                    let lt = format!("'a{}", lifetimes.len());
                    lifetimes.push(lt.clone());
                    format!("&{lt} str")
                }
            })
            .collect();
        let for_clause = if lifetimes.is_empty() {
            String::new()
        } else {
            format!("for<{}> ", lifetimes.join(", "))
        };

        writeln!(
            out,
            "unsafe extern \"C\" fn {wrapper}(args: *const exact_app::abi::DirectArg, out: *mut core::ffi::c_void) -> i32 {{"
        )
        .unwrap();
        writeln!(
            out,
            "    let _signature_check: {for_clause}fn({}) -> {fn_ret_ty} = {name};",
            param_tys.join(", ")
        )
        .unwrap();
        if !func.params.is_empty() {
            writeln!(
                out,
                "    if args.is_null() || out.is_null() {{ return exact_app::slab::ERR_INVALID; }}"
            )
            .unwrap();
        } else {
            writeln!(
                out,
                "    if out.is_null() {{ return exact_app::slab::ERR_INVALID; }}"
            )
            .unwrap();
        }
        writeln!(
            out,
            "    let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<{ret_ty}, i32> {{"
        )
        .unwrap();
        for (i, param) in func.params.iter().enumerate() {
            match param {
                DirectParam::Table(schema) => {
                    writeln!(
                        out,
                        "        let a{i} = unsafe {{ exact_app::Rows::<exact_types::{}>::open_direct(&(*args.add({i})).view) }}?;",
                        schema.name
                    )
                    .unwrap();
                }
                DirectParam::Number => {
                    writeln!(
                        out,
                        "        let a{i} = unsafe {{ (*args.add({i})).number }};"
                    )
                    .unwrap();
                }
                DirectParam::Bool => {
                    writeln!(
                        out,
                        "        let a{i} = unsafe {{ (*args.add({i})).boolean != 0 }};"
                    )
                    .unwrap();
                }
                DirectParam::String => {
                    writeln!(
                        out,
                        "        let a{i} = unsafe {{ exact_app::slab::read_str_arg(&(*args.add({i})).bytes) }}?;"
                    )
                    .unwrap();
                }
            }
        }
        let call_args: Vec<String> = (0..func.params.len()).map(|i| format!("a{i}")).collect();
        if is_fallible {
            writeln!(out, "        {name}({})", call_args.join(", ")).unwrap();
        } else {
            writeln!(out, "        Ok({name}({}))", call_args.join(", ")).unwrap();
        }
        writeln!(out, "    }}));").unwrap();
        writeln!(out, "    match ran {{").unwrap();
        writeln!(out, "        Ok(Ok(value)) => {{").unwrap();
        writeln!(
            out,
            "            unsafe {{ *out.cast::<{ret_ty}>() = value }};"
        )
        .unwrap();
        writeln!(out, "            0").unwrap();
        writeln!(out, "        }}").unwrap();
        writeln!(
            out,
            "        Ok(Err(code)) => if code == 0 {{ 1 }} else {{ code }},"
        )
        .unwrap();
        writeln!(out, "        Err(_) => exact_app::slab::ERR_PANIC,").unwrap();
        writeln!(out, "    }}").unwrap();
        writeln!(out, "}}\n").unwrap();
    }

    writeln!(
        out,
        "static __EXACT_DIRECT_FUNCTIONS: [exact_app::Function; {}] = [",
        surface.functions.len()
    )
    .unwrap();
    for func in &surface.functions {
        writeln!(
            out,
            "    exact_app::Function(__exact_direct_{} as exact_app::abi::DirectFn as *const core::ffi::c_void),",
            func.name
        )
        .unwrap();
    }
    writeln!(out, "];\n").unwrap();

    writeln!(
        out,
        "fn exact_app_library() -> *const exact_app::abi::Library {{"
    )
    .unwrap();
    writeln!(
        out,
        "    static LIBRARY: std::sync::OnceLock<exact_app::abi::Library> = std::sync::OnceLock::new();"
    )
    .unwrap();
    write!(out, "    LIBRARY.get_or_init(|| exact_app::library::<{app_ty}>(exact_app::exports_with_functions(&[").unwrap();
    for src in &decl.sources {
        write!(out, "{src:?}, ").unwrap();
    }
    write!(out, "], &[").unwrap();
    for func in &surface.functions {
        let digest = func.digest();
        write!(out, "({:?}, {digest:?}), ", func.name).unwrap();
    }
    writeln!(out, "]), &__EXACT_DIRECT_FUNCTIONS))").unwrap();
    writeln!(out, "}}\n").unwrap();

    writeln!(out, "#[cfg(not(target_arch = \"wasm32\"))]").unwrap();
    writeln!(out, "#[no_mangle]").unwrap();
    writeln!(
        out,
        "pub extern \"C\" fn exact_library_app(_: *const exact_app::abi::Platform) -> *const exact_app::abi::Library {{"
    )
    .unwrap();
    writeln!(out, "    exact_app_library()").unwrap();
    writeln!(out, "}}\n").unwrap();

    writeln!(out, "#[cfg(target_arch = \"wasm32\")]").unwrap();
    writeln!(out, "exact_app::export_wasm!({app_ty}, exact_app_library);").unwrap();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTRACT: &str = r#"
type Order = { price: number, quantity: number, active: bool, name: string }
type Best = { total: number, active: number }
type Nested = { order: Order }

component App:
  view:
    text "ok"
"#;

    #[test]
    fn parses_export_headers_and_direct_signatures() {
        let both = r#"
use exact_app::Rows;
use exact_types::{Best, Order};
exact_app::export!(Orders: sumOrders; best, flag);
fn best(orders: Rows<'_, Order>, min_price: f64, label: &str) -> Result<Best, i32> {
    let _ = (orders, min_price, label);
    Ok(Best { total: 0.0, active: 0.0 })
}
fn flag(ok: bool) -> bool { !ok }
"#;
        let decl = parse_export_header(both).unwrap();
        assert_eq!(decl.app_type.as_deref(), Some("Orders"));
        assert_eq!(decl.sources, ["sumOrders"]);
        assert_eq!(decl.direct, ["best", "flag"]);

        let tables = contract_tables_in(CONTRACT).unwrap();
        assert_eq!(tables.len(), 2);
        let surface = inspect_sources(&tables, both).unwrap();
        assert_eq!(surface.functions.len(), 2);
        assert_eq!(surface.fallible, [true, false]);
        assert_eq!(
            surface.functions[0].canonical_signature(),
            "(table{price:number,quantity:number,active:bool,name:string},number,string)->{total:number,active:number}"
        );
        assert_eq!(surface.functions[1].canonical_signature(), "(bool)->bool");
    }

    #[test]
    fn refuses_non_flat_return_and_missing_fn() {
        let tables = contract_tables_in(CONTRACT).unwrap();
        let bad_return = r#"
exact_app::export!(direct: bad);
fn bad() -> Order { unreachable!() }
"#;
        let err = inspect_sources(&tables, bad_return).unwrap_err();
        assert!(
            err.contains("only non-optional numbers and booleans"),
            "{err}"
        );

        let missing = "exact_app::export!(direct: absent);\n";
        let err = inspect_sources(&tables, missing).unwrap_err();
        assert!(err.contains("defines no `fn absent"), "{err}");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn builds_app_rs_with_generated_contract_types_and_direct_function() {
        let app = tempfile::tempdir().unwrap();
        let work = tempfile::tempdir().unwrap();
        fs::write(app.path().join("app.contract"), CONTRACT).unwrap();
        let app_rs = r#"use exact_app::{Answering, App, Error, Rows, Table, Value};
use exact_types::{Best, Order};
use std::rc::Rc;

struct Orders;

exact_app::export!(Orders: sumOrders; best);

fn best(orders: Rows<'_, Order>, min_price: f64, prefix: &str) -> Result<Best, i32> {
    if min_price < 0.0 {
        return Err(7);
    }
    let mut total = 0.0;
    let mut active = 0.0;
    for row in orders.iter() {
        if row.active() && row.price() >= min_price && row.name().starts_with(prefix) {
            total += row.price() * row.quantity();
            active += 1.0;
        }
    }
    Ok(Best { total, active })
}

impl App for Orders {
    fn open(_: bool) -> Self {
        Orders
    }
    fn call(self: Rc<Self>, source: &str, _: Vec<Value>, tables: Vec<Table>) -> Answering {
        let source = source.to_owned();
        Box::pin(async move {
            match (source.as_str(), &tables[..]) {
                ("sumOrders", [table]) => {
                    let sum: f64 = table.rows::<Order, _>(|rows| {
                        rows.iter()
                            .filter(|r| r.active())
                            .map(|r| r.price() * r.quantity())
                            .sum()
                    })?;
                    Ok(Value::Number(sum))
                }
                _ => Err(Error::code("E_ARGUMENTS", source)),
            }
        })
    }
}
"#;
        fs::write(app.path().join(crate::FILE), app_rs).unwrap();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .canonicalize()
            .unwrap();
        let target = format!("{}-apple-darwin", std::env::consts::ARCH);
        let built = crate::Package {
            app: app.path(),
            root: &root,
            work: work.path(),
            target: &target,
            crate_type: crate::CrateType::StaticLib,
            env: &[],
        }
        .build(false)
        .unwrap();
        assert!(built.library.is_file());

        // Attempting to keep a Rows<'_, Order> view beyond the direct call fails to compile.
        let kept_rs = r#"use exact_app::Rows;
use exact_types::Order;
use std::cell::RefCell;

thread_local! {
    static KEPT: RefCell<Option<Rows<'static, Order>>> = const { RefCell::new(None) };
}

exact_app::export!(direct: stash);

fn stash(orders: Rows<'_, Order>) -> f64 {
    KEPT.with(|slot| *slot.borrow_mut() = Some(orders));
    0.0
}
"#;
        fs::write(app.path().join(crate::FILE), kept_rs).unwrap();
        let err = crate::Package {
            app: app.path(),
            root: &root,
            work: work.path(),
            target: &target,
            crate_type: crate::CrateType::StaticLib,
            env: &[],
        }
        .build(false)
        .err()
        .unwrap();
        assert!(err.contains("lifetime") || err.contains("E0521"), "{err}");
    }
}
