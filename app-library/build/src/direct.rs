//! Parses direct functions in `app.rs` and flat record types in `app.contract`, and generates
//! `exact_types` plus C-ABI direct wrappers with SHA-256 type digests (LLP 1279 D1, D4).

use contract_syntax::ast::{IdCarrier, ShapeDecl, TypeExpr};
use exact_js_api::direct::{
    DirectFunction, DirectParam, DirectReturn, ReturnField, ReturnScalar, TableColumn, TableScalar,
    TableSchema, MAX_DIRECT_PARAMS, MAX_FIELDS,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ExportDecl {
    pub app_type: Option<String>,
    pub sources: Vec<String>,
    pub direct: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppDirectSurface {
    pub tables: Vec<TableSchema>,
    pub functions: Vec<DirectFunction>,
    pub(crate) fallible: Vec<bool>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct GeneratedPackage {
    pub has_types_crate: bool,
    pub direct_file: Option<PathBuf>,
}

pub(crate) fn parse_export_header(text: &str) -> Result<ExportDecl, String> {
    const EXPORT: &str = "exact_app::export!(";
    const HELP: &str = "app.rs names its sources in a line that starts with exact_app::export!, such as exact_app::export!(Notes: notes, addNote);";
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut start = None;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if line.starts_with(EXPORT) {
            if start.is_some() {
                return Err(
                    "app.rs has more than one exact_app::export! line starting in column 1; keep only one (indent or remove any other, including in comments)."
                        .into(),
                );
            }
            start = Some(offset + EXPORT.len());
        }
        offset += line.len();
    }
    let Some(body_start) = start else {
        return Err(HELP.into());
    };
    let body = scan_rust_export_body(&text[body_start..]).ok_or(HELP)?;

    let (head, tail) = body
        .split_once(';')
        .map_or((body.trim(), None), |(h, t)| (h.trim(), Some(t.trim())));
    let (app_type, sources, direct_raw) = if let Some(rest) = head.strip_prefix("direct:") {
        if tail.is_some() {
            return Err(
                "exact_app::export!(direct: ...) takes a comma-separated list without `;`.".into(),
            );
        }
        (None, Vec::new(), Some(rest))
    } else {
        let Some((ty, srcs)) = split_last_single_colon(head) else {
            return Err(HELP.into());
        };
        let ty = ty.trim();
        if ty.is_empty() {
            return Err("exact_app::export! requires an App type before `:`.".into());
        }
        (Some(ty.to_owned()), parse_ident_list(srcs, "source")?, tail)
    };
    let direct = direct_raw.map_or(Ok(Vec::new()), |s| parse_ident_list(s, "direct function"))?;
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

fn scan_rust_export_body(rest: &str) -> Option<String> {
    let bytes = rest.as_bytes();
    let (mut out, mut i, mut depth) = (String::new(), 0, 1usize);
    while i < bytes.len() {
        if bytes[i] == b'/' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'/' {
                i = rest[i + 2..].find('\n').map_or(bytes.len(), |n| i + 2 + n);
                continue;
            }
            if bytes[i + 1] == b'*' {
                i = i + 2 + rest[i + 2..].find("*/")? + 2;
                out.push(' ');
                continue;
            }
        }
        let ch = rest[i..].chars().next()?;
        i += ch.len_utf8();
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth -= 1;
                if depth == 0 {
                    return (ch == ')').then_some(out);
                }
            }
            _ => {}
        }
        out.push(ch);
    }
    None
}

fn split_last_single_colon(head: &str) -> Option<(&str, &str)> {
    let bytes = head.as_bytes();
    for i in (0..bytes.len()).rev() {
        if bytes[i] == b':' {
            let prev = i > 0 && bytes[i - 1] == b':';
            let next = i + 1 < bytes.len() && bytes[i + 1] == b':';
            if !prev && !next {
                return Some((&head[..i], &head[i + 1..]));
            }
        }
    }
    None
}

fn parse_ident_list(raw: &str, kind: &str) -> Result<Vec<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let mut parts: Vec<&str> = trimmed.split(',').map(str::trim).collect();
    if parts.len() > 1 && parts.last().is_some_and(|s| s.is_empty()) {
        parts.pop();
    }
    let mut names = Vec::with_capacity(parts.len());
    for name in parts {
        if name.is_empty() {
            return Err(
                "app.rs has an empty slot in exact_app::export!. Remove the extra comma.".into(),
            );
        }
        if !crate::is_ident(name) {
            return Err(format!(
                "app.rs has an invalid {kind} name `{name}` in exact_app::export!."
            ));
        }
        if names.iter().any(|seen| seen == name) {
            return Err(format!(
                "app.rs names `{name}` twice in exact_app::export!. Name each {kind} once."
            ));
        }
        names.push(name.to_owned());
    }
    Ok(names)
}

#[derive(Clone, Debug, Default)]
struct ContractShapes {
    tables: Vec<TableSchema>,
    unit_fields: BTreeMap<String, String>,
}

fn contract_shapes(app: &Path) -> Result<ContractShapes, String> {
    let path = app.join("app.contract");
    if !path.is_file() {
        return Ok(ContractShapes::default());
    }
    let root = app.canonicalize().unwrap_or_else(|_| app.to_path_buf());
    let mut visited = BTreeSet::new();
    let shapes = collect_contract_shapes(&root, &path, &mut visited)?;
    classify_shapes(&shapes)
}

fn collect_contract_shapes(
    root: &Path,
    path: &Path,
    visited: &mut BTreeSet<PathBuf>,
) -> Result<Vec<ShapeDecl>, String> {
    let canon = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if !canon.starts_with(root) || !visited.insert(canon.clone()) {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&canon).map_err(|e| format!("{}: {e}", canon.display()))?;
    let file =
        contract_syntax::parse(&text).map_err(|e| format!("{}: {}", canon.display(), e.message))?;
    let mut shapes = file.shapes;
    let mut seen: BTreeSet<String> = shapes.iter().map(|s| s.name.clone()).collect();
    let parent = canon.parent().unwrap_or(root);
    for u in &file.uses {
        if !(u.path.starts_with("./") || u.path.starts_with("../")) {
            continue;
        }
        let target = resolve_contract_use(parent, &u.path);
        let Some(target) = target else { continue };
        let imported = collect_contract_shapes(root, &target, visited)?;
        if u.namespace.is_some() && u.names.is_empty() {
            for shape in imported {
                if seen.insert(shape.name.clone()) {
                    shapes.push(shape);
                }
            }
        } else {
            for name in &u.names {
                if let Some(shape) = imported.iter().find(|s| s.name == name.name) {
                    let alias = name.alias.as_deref().unwrap_or(&name.name).to_owned();
                    if seen.insert(alias.clone()) {
                        let mut aliased = shape.clone();
                        aliased.name = alias;
                        shapes.push(aliased);
                    }
                }
            }
        }
    }
    Ok(shapes)
}

fn resolve_contract_use(parent: &Path, spec: &str) -> Option<PathBuf> {
    let direct = parent.join(spec);
    if direct.is_file() {
        return Some(direct);
    }
    if direct.extension().is_none() {
        let with_ext = direct.with_extension("contract");
        if with_ext.is_file() {
            return Some(with_ext);
        }
    }
    None
}

fn classify_shapes(shapes: &[ShapeDecl]) -> Result<ContractShapes, String> {
    let mut out = ContractShapes::default();
    for shape in shapes {
        if shape.fields.is_empty() || shape.fields.len() > MAX_FIELDS {
            continue;
        }
        if let Some(field) = shape.fields.iter().find(|f| has_unit_type(&f.ty)) {
            out.unit_fields
                .insert(shape.name.clone(), field.name.clone());
            continue;
        }
        let Some(columns) = shape
            .fields
            .iter()
            .map(|f| {
                let (kind, nullable, variants) = scalar_of(&f.ty)?;
                Some(TableColumn {
                    name: f.name.clone(),
                    kind,
                    nullable,
                    variants,
                })
            })
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        for col in &columns {
            if is_non_raw_rust_keyword(&col.name) {
                return Err(format!(
                    "Record `{}` has field `{}`, which is a reserved Rust keyword; rename `{}` in app.contract.",
                    shape.name, col.name, col.name
                ));
            }
        }
        out.tables.push(TableSchema {
            name: shape.name.clone(),
            columns,
        });
    }
    Ok(out)
}

fn has_unit_type(ty: &TypeExpr) -> bool {
    match ty {
        TypeExpr::Option(inner, _) => has_unit_type(inner),
        TypeExpr::Named(n, _) => n == "unit",
        _ => false,
    }
}

fn is_non_raw_rust_keyword(name: &str) -> bool {
    matches!(name, "self" | "Self" | "super" | "crate")
}

fn is_reserved_direct_fn_name(name: &str) -> bool {
    const RESERVED: &str = " table openDirect break case catch class const continue debugger \
        default delete do else enum export extends false finally for function if import in \
        instanceof new null return super switch this throw true try typeof var void while with \
        yield let static await implements interface package private protected public arguments \
        eval ";
    RESERVED.contains(&format!(" {name} "))
}

fn scalar_of(ty: &TypeExpr) -> Option<(TableScalar, bool, Vec<String>)> {
    match ty {
        TypeExpr::Option(inner, _) => {
            let (kind, nested, variants) = scalar_of(inner)?;
            (!nested).then_some((kind, true, variants))
        }
        TypeExpr::Named(n, _) => match n.as_str() {
            "number" => Some((TableScalar::F64, false, Vec::new())),
            "bool" => Some((TableScalar::Bool, false, Vec::new())),
            "string" => Some((TableScalar::Str, false, Vec::new())),
            _ => None,
        },
        TypeExpr::Enum(variants, _) => Some((TableScalar::Str, false, variants.clone())),
        TypeExpr::Id(_, IdCarrier::String, _) => Some((TableScalar::Str, false, Vec::new())),
        TypeExpr::Id(_, IdCarrier::Number, _) => Some((TableScalar::F64, false, Vec::new())),
        _ => None,
    }
}

fn return_record_of(schema: &TableSchema) -> Option<Vec<ReturnField>> {
    schema
        .columns
        .iter()
        .map(|c| {
            let kind = match (c.nullable, c.kind) {
                (false, TableScalar::F64) => ReturnScalar::Number,
                (false, TableScalar::Bool) => ReturnScalar::Bool,
                _ => return None,
            };
            Some(ReturnField {
                name: c.name.clone(),
                kind,
            })
        })
        .collect()
}

pub fn inspect(app: &Path) -> Result<AppDirectSurface, String> {
    let shapes = contract_shapes(app)?;
    let Some((lang, file)) = crate::detect(app)? else {
        return Ok(AppDirectSurface {
            tables: shapes.tables,
            ..Default::default()
        });
    };
    if lang != crate::Language::Rust {
        if crate::ts_imports_direct(app)? {
            return Err(crate::refuse_non_rust_direct(lang));
        }
        return Ok(AppDirectSurface {
            tables: shapes.tables,
            ..Default::default()
        });
    }
    let rs_text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    inspect_sources_with_shapes(&shapes, &rs_text)
}

fn sig_err(name: &str, detail: &str) -> String {
    format!("Direct function `{name}` {detail}")
}

fn check_reserved_extern_crates(items: &[syn::Item]) -> Result<(), String> {
    const RESERVED: &[&str] = &["exact_types", "exact_app", "core", "std"];
    for item in items {
        match item {
            syn::Item::ExternCrate(ec) => {
                let bound = ec.rename.as_ref().map_or(&ec.ident, |(_, id)| id);
                let name = bound.to_string();
                if RESERVED.contains(&name.as_str()) {
                    return Err(format!(
                        "app.rs cannot alias `{name}` with `extern crate`; the generated direct-call glue uses that name."
                    ));
                }
            }
            syn::Item::Mod(m) => {
                if let Some((_, nested)) = &m.content {
                    check_reserved_extern_crates(nested)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn inspect_sources_with_shapes(
    shapes: &ContractShapes,
    rs_text: &str,
) -> Result<AppDirectSurface, String> {
    let decl = parse_export_header(rs_text)?;
    if decl.direct.is_empty() {
        return Ok(AppDirectSurface {
            tables: shapes.tables.clone(),
            ..Default::default()
        });
    }
    let parsed = syn::parse_file(rs_text).map_err(|e| format!("app.rs: {e}"))?;
    check_reserved_extern_crates(&parsed.items)?;
    let fns: BTreeMap<_, _> = parsed
        .items
        .iter()
        .filter_map(|i| match i {
            syn::Item::Fn(f) => Some((f.sig.ident.to_string(), f)),
            _ => None,
        })
        .collect();
    let table_map: BTreeMap<_, _> = shapes.tables.iter().map(|t| (t.name.as_str(), t)).collect();
    let (mut functions, mut fallible) = (Vec::new(), Vec::new());

    for name in &decl.direct {
        if is_reserved_direct_fn_name(name) {
            return Err(sig_err(
                name,
                "uses a name reserved in JavaScript or `exact:app`; rename it in app.rs.",
            ));
        }
        let f = fns.get(name).ok_or_else(|| {
            format!("app.rs exports direct function `{name}`, but defines no `fn {name}(...)`.")
        })?;
        if f.sig.asyncness.is_some() {
            return Err(sig_err(
                name,
                "in app.rs cannot be `async`; remove `async` or export it as a source.",
            ));
        }
        if !f.sig.generics.params.is_empty() {
            return Err(sig_err(name, "in app.rs cannot take generic parameters."));
        }
        if f.sig.inputs.len() > MAX_DIRECT_PARAMS {
            return Err(sig_err(
                name,
                &format!("in app.rs takes more than {MAX_DIRECT_PARAMS} parameters."),
            ));
        }
        let mut params = Vec::with_capacity(f.sig.inputs.len());
        for input in &f.sig.inputs {
            let syn::FnArg::Typed(pat_ty) = input else {
                return Err(sig_err(name, "in app.rs cannot take `self`."));
            };
            params.push(parse_param(
                name,
                &pat_ty.ty,
                &table_map,
                &shapes.unit_fields,
            )?);
        }
        let (ret, is_fallible) =
            parse_return(name, &f.sig.output, &table_map, &shapes.unit_fields)?;
        functions.push(DirectFunction {
            name: name.clone(),
            params,
            ret,
        });
        fallible.push(is_fallible);
    }
    Ok(AppDirectSurface {
        tables: shapes.tables.clone(),
        functions,
        fallible,
    })
}

fn parse_param(
    fn_name: &str,
    ty: &syn::Type,
    tables: &BTreeMap<&str, &TableSchema>,
    unit_fields: &BTreeMap<String, String>,
) -> Result<DirectParam, String> {
    match ty {
        syn::Type::Path(p) => {
            let seg = p
                .path
                .segments
                .last()
                .ok_or_else(|| sig_err(fn_name, "has an unsupported parameter type."))?;
            match seg.ident.to_string().as_str() {
                "f64" if seg.arguments.is_empty() => Ok(DirectParam::Number),
                "bool" if seg.arguments.is_empty() => Ok(DirectParam::Bool),
                "Rows" => {
                    let row = rows_row_ident(&seg.arguments)
                        .ok_or_else(|| sig_err(fn_name, "must write table parameters as `Rows<'_, RecordName>`."))?;
                    if let Some(field) = unit_fields.get(row.as_str()) {
                        return Err(format!(
                            "Record `{row}` has `unit` field `{field}`, which flat tables do not support."
                        ));
                    }
                    let schema = tables.get(row.as_str()).ok_or_else(|| {
                        sig_err(fn_name, &format!("takes `Rows<'_, {row}>`, which is not a flat record type in app.contract."))
                    })?;
                    Ok(DirectParam::Table((*schema).clone()))
                }
                _ => Err(sig_err(fn_name, "parameter type is not supported; use `Rows<'_, Record>`, `f64`, `bool`, or `&str`.")),
            }
        }
        syn::Type::Reference(r) if r.mutability.is_none() => match r.elem.as_ref() {
            syn::Type::Path(p) if p.path.is_ident("str") => Ok(DirectParam::String),
            _ => Err(sig_err(fn_name, "reference parameter must be `&str`.")),
        },
        _ => Err(sig_err(
            fn_name,
            "parameter type is not supported; use `Rows<'_, Record>`, `f64`, `bool`, or `&str`.",
        )),
    }
}

fn parse_return(
    fn_name: &str,
    output: &syn::ReturnType,
    tables: &BTreeMap<&str, &TableSchema>,
    unit_fields: &BTreeMap<String, String>,
) -> Result<(DirectReturn, bool), String> {
    let syn::ReturnType::Type(_, ty) = output else {
        return Err(sig_err(fn_name, "must return `f64`, `bool`, a flat record of numbers and booleans, or `Result<T, i32>`."));
    };
    let (inner_ty, is_fallible) = match ty.as_ref() {
        syn::Type::Path(p) if p.path.segments.last().is_some_and(|s| s.ident == "Result") => {
            let syn::PathArguments::AngleBracketed(args) =
                &p.path.segments.last().unwrap().arguments
            else {
                return Err(sig_err(fn_name, "must write `Result<T, i32>`."));
            };
            let (Some(syn::GenericArgument::Type(ok_ty)), Some(syn::GenericArgument::Type(err_ty))) =
                (args.args.get(0), args.args.get(1))
            else {
                return Err(sig_err(fn_name, "must write `Result<T, i32>`."));
            };
            if args.args.len() != 2
                || !matches!(err_ty, syn::Type::Path(p) if p.path.is_ident("i32"))
            {
                return Err(sig_err(fn_name, "must write `Result<T, i32>`."));
            }
            (ok_ty, true)
        }
        other => (other, false),
    };
    let syn::Type::Path(p) = inner_ty else {
        return Err(sig_err(
            fn_name,
            "must return `f64`, `bool`, or a flat record of numbers and booleans.",
        ));
    };
    let seg = p
        .path
        .segments
        .last()
        .filter(|s| s.arguments.is_empty())
        .ok_or_else(|| {
            sig_err(
                fn_name,
                "must return `f64`, `bool`, or a flat record of numbers and booleans.",
            )
        })?;
    let ret = match seg.ident.to_string().as_str() {
        "f64" => DirectReturn::Number,
        "bool" => DirectReturn::Bool,
        name => {
            if let Some(field) = unit_fields.get(name) {
                return Err(format!(
                    "Record `{name}` has `unit` field `{field}`, which flat tables do not support."
                ));
            }
            let schema = tables.get(name).ok_or_else(|| {
                sig_err(
                    fn_name,
                    &format!("returns `{name}`, which is not a flat record type in app.contract."),
                )
            })?;
            let fields = return_record_of(schema).ok_or_else(|| {
                sig_err(fn_name, &format!("cannot return `{name}`; direct return records may hold only non-optional numbers and booleans."))
            })?;
            DirectReturn::Record {
                name: name.to_owned(),
                fields,
            }
        }
    };
    Ok((ret, is_fallible))
}

fn rows_row_ident(args: &syn::PathArguments) -> Option<String> {
    let syn::PathArguments::AngleBracketed(angle) = args else {
        return None;
    };
    let ty_arg = match angle.args.len() {
        1 => &angle.args[0],
        2 if matches!(angle.args[0], syn::GenericArgument::Lifetime(_)) => &angle.args[1],
        _ => return None,
    };
    let syn::GenericArgument::Type(syn::Type::Path(p)) = ty_arg else {
        return None;
    };
    p.path
        .segments
        .last()
        .filter(|s| s.arguments.is_empty())
        .map(|s| s.ident.to_string())
}

pub(crate) fn generate_for_package(
    app: &Path,
    package_dir: &Path,
    sdk_path: &Path,
) -> Result<GeneratedPackage, String> {
    let rs_text = fs::read_to_string(app.join(crate::FILE))
        .map_err(|e| format!("{}: {e}", app.join(crate::FILE).display()))?;
    let decl = parse_export_header(&rs_text)?;
    let surface = inspect_sources_with_shapes(&contract_shapes(app)?, &rs_text)?;
    let mut out = GeneratedPackage::default();

    if app.join("app.contract").is_file() {
        let types_dir = package_dir.join("types");
        fs::create_dir_all(types_dir.join("src")).map_err(|e| e.to_string())?;
        let sdk_toml = toml::Value::try_from(sdk_path).map_err(|e| e.to_string())?;
        crate::write_changed(
            &types_dir.join("Cargo.toml"),
            &format!(
                "[package]\nname = \"exact-types\"\nversion = \"0.0.0\"\nedition = \"2021\"\npublish = false\n\n\
                 [dependencies]\nexact-app = {{ path = {sdk_toml} }}\n"
            ),
        )?;
        crate::write_changed(
            &types_dir.join("src/lib.rs"),
            &render_types_crate(&surface.tables),
        )?;
        out.has_types_crate = true;
    }

    if !decl.direct.is_empty() {
        let direct_file = package_dir.join("direct.rs");
        crate::write_changed(&direct_file, &render_direct_glue(&decl, &surface))?;
        out.direct_file = Some(direct_file);
    }
    Ok(out)
}

fn rust_ident(name: &str) -> String {
    const KEYWORDS: &str = " as break const continue else enum extern false fn for if impl \
        in let loop match mod move mut pub ref return static struct trait true \
        type unsafe use where while async await dyn abstract become box do final macro override \
        priv typeof unsized virtual yield try ";
    if KEYWORDS.contains(&format!(" {name} ")) {
        format!("r#{name}")
    } else {
        name.to_owned()
    }
}

fn render_types_crate(tables: &[TableSchema]) -> String {
    let mut out = String::from(
        "// @generated from app.contract; do not edit.\n\
         #![allow(dead_code, non_snake_case, unused_imports)]\n\n",
    );
    for schema in tables {
        let (name, row_name, layout) = (
            &schema.name,
            format!("{}Row", schema.name),
            schema.row_layout(),
        );
        if let Some(fields) = return_record_of(schema) {
            let c = DirectReturn::Record {
                name: name.clone(),
                fields: fields.clone(),
            }
            .c_layout();
            let body: String = fields
                .iter()
                .map(|f| {
                    format!(
                        "    pub {}: {},\n",
                        rust_ident(&f.name),
                        if f.kind == ReturnScalar::Number {
                            "::core::primitive::f64"
                        } else {
                            "::core::primitive::bool"
                        }
                    )
                })
                .collect();
            let asserts: String = fields
                .iter()
                .zip(&c.field_offsets)
                .map(|(f, off)| {
                    format!(
                        "    assert!(::core::mem::offset_of!({name}, {}) == {off});\n",
                        rust_ident(&f.name)
                    )
                })
                .collect();
            let _ = write!(
                out,
                "#[repr(C)]\n#[derive(Clone, Copy, Debug, Default, PartialEq)]\npub struct {name} {{\n{body}}}\n\
                 const _: () = {{\n    assert!(::core::mem::size_of::<{name}>() == {});\n    assert!(::core::mem::align_of::<{name}>() == {});\n{asserts}}};\n\n",
                c.size, c.align
            );
        } else {
            let _ = writeln!(out, "pub struct {name};\n");
        }
        let methods: String = schema
            .columns
            .iter()
            .zip(&layout.cols)
            .enumerate()
            .map(|(idx, (col, laid))| {
                let (m, off) = (rust_ident(&col.name), laid.offset);
                let (ty, read) = match col.kind {
                    TableScalar::F64 => (
                        "::core::primitive::f64",
                        format!("::exact_app::slab::read_f64(self.bytes, {off})"),
                    ),
                    TableScalar::Bool => (
                        "::core::primitive::bool",
                        format!("::exact_app::slab::read_bool(self.bytes, {off})"),
                    ),
                    TableScalar::Str => (
                        "&'a ::core::primitive::str",
                        format!("unsafe {{ ::exact_app::slab::read_str(self.bytes, self.pool, {off}) }}"),
                    ),
                    _ => unreachable!("non-app table scalar filtered by classify_shapes"),
                };
                if col.nullable {
                    format!("    #[inline] pub fn {m}(&self) -> ::core::option::Option<{ty}> {{ if ::exact_app::slab::is_null(self.bytes, {idx}) {{ ::core::option::Option::None }} else {{ ::core::option::Option::Some({read}) }} }}\n")
                } else {
                    format!("    #[inline] pub fn {m}(&self) -> {ty} {{ {read} }}\n")
                }
            })
            .collect();
        let _ = write!(
            out,
            "#[derive(Clone, Copy)]\npub struct {row_name}<'a> {{ bytes: &'a [::core::primitive::u8], pool: &'a [::core::primitive::u8] }}\n\
             impl<'a> {row_name}<'a> {{\n{methods}}}\n\
             unsafe impl ::exact_app::slab::Row for {name} {{\n\
             \x20   const NAME: &'static ::core::primitive::str = {name:?};\n\
             \x20   const SCHEMA_ID: ::core::primitive::u64 = 0x{:016x};\n\
             \x20   const ROW_STRIDE: ::core::primitive::usize = {};\n\
             \x20   const HAS_NULL_MASK: ::core::primitive::bool = {};\n\
             \x20   type Ref<'a> = {row_name}<'a>;\n\
             \x20   #[inline] unsafe fn row<'a>(bytes: &'a [::core::primitive::u8], pool: &'a [::core::primitive::u8]) -> Self::Ref<'a> {{ {row_name} {{ bytes, pool }} }}\n\
             }}\n\n",
            layout.schema_id, layout.stride, layout.has_null_mask
        );
    }
    out
}

fn render_direct_glue(decl: &ExportDecl, surface: &AppDirectSurface) -> String {
    let mut out = String::from("// @generated direct function exports; do not edit.\n");
    let app_ty = decl
        .app_type
        .as_deref()
        .unwrap_or("::exact_app::DirectOnly");

    for (func, &is_fallible) in surface.functions.iter().zip(&surface.fallible) {
        let name = &func.name;
        let ret_ty = match &func.ret {
            DirectReturn::Number => "::core::primitive::f64".to_owned(),
            DirectReturn::Bool => "::core::primitive::bool".to_owned(),
            DirectReturn::Record { name, .. } => format!("::exact_types::{name}"),
        };
        let fn_ret = if is_fallible {
            format!("::core::result::Result<{ret_ty}, ::core::primitive::i32>")
        } else {
            ret_ty.clone()
        };
        let (mut lts, mut param_tys, mut reads) = (Vec::new(), Vec::new(), String::new());
        for (i, p) in func.params.iter().enumerate() {
            match p {
                DirectParam::Table(s) => {
                    let lt = format!("'a{}", lts.len());
                    param_tys.push(format!(
                        "::exact_app::Rows<{lt}, ::exact_types::{}>",
                        s.name
                    ));
                    lts.push(lt);
                    let _ = writeln!(reads, "        let a{i} = unsafe {{ ::exact_app::Rows::<::exact_types::{}>::open_direct(&(*args.add({i})).view) }}?;", s.name);
                }
                DirectParam::Number => {
                    param_tys.push("::core::primitive::f64".into());
                    let _ = writeln!(
                        reads,
                        "        let a{i} = unsafe {{ (*args.add({i})).number }};"
                    );
                }
                DirectParam::Bool => {
                    param_tys.push("::core::primitive::bool".into());
                    let _ = writeln!(
                        reads,
                        "        let a{i} = unsafe {{ (*args.add({i})).boolean != 0 }};"
                    );
                }
                DirectParam::String => {
                    let lt = format!("'a{}", lts.len());
                    param_tys.push(format!("&{lt} ::core::primitive::str"));
                    lts.push(lt);
                    let _ = writeln!(reads, "        let a{i} = unsafe {{ ::exact_app::slab::read_str_arg(&(*args.add({i})).bytes) }}?;");
                }
            }
        }
        let for_lt = if lts.is_empty() {
            String::new()
        } else {
            format!("for<{}> ", lts.join(", "))
        };
        let null_check = if func.params.is_empty() {
            "out.is_null()"
        } else {
            "args.is_null() || out.is_null()"
        };
        let call_args = (0..func.params.len())
            .map(|i| format!("a{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        let call = if is_fallible {
            format!("{name}({call_args})")
        } else {
            format!("::core::result::Result::Ok({name}({call_args}))")
        };
        let _ = write!(
            out,
            "unsafe extern \"C\" fn __exact_direct_{name}(args: *const ::exact_app::abi::DirectArg, out: *mut ::core::ffi::c_void) -> ::core::primitive::i32 {{\n\
             \x20   let _sig: {for_lt}fn({}) -> {fn_ret} = {name};\n\
             \x20   if {null_check} {{ return ::exact_app::slab::ERR_INVALID; }}\n\
             \x20   match ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(|| -> ::core::result::Result<{ret_ty}, ::core::primitive::i32> {{\n{reads}        {call}\n    }})) {{\n\
             \x20       ::core::result::Result::Ok(::core::result::Result::Ok(v)) => {{ unsafe {{ out.cast::<{ret_ty}>().write(v) }}; 0 }}\n\
             \x20       ::core::result::Result::Ok(::core::result::Result::Err(c)) => if c == 0 {{ 1 }} else {{ c }},\n\
             \x20       ::core::result::Result::Err(payload) => {{ ::core::mem::forget(payload); ::exact_app::slab::ERR_PANIC }}\n\
             \x20   }}\n}}\n\
             #[cfg(target_arch = \"wasm32\")]\n\
             #[no_mangle]\n\
             pub unsafe extern \"C\" fn exact_function_{name}(args: *const ::exact_app::abi::DirectArg, out: *mut ::core::ffi::c_void) -> ::core::primitive::i32 {{\n\
             \x20   unsafe {{ __exact_direct_{name}(args, out) }}\n\
             }}\n\n",
            param_tys.join(", ")
        );
    }

    let fn_ptrs: String = surface
        .functions
        .iter()
        .map(|f| format!("    ::exact_app::Function(__exact_direct_{} as ::exact_app::abi::DirectFn as *const ::core::ffi::c_void),\n", f.name))
        .collect();
    let srcs: String = decl.sources.iter().map(|s| format!("{s:?}, ")).collect();
    let digests: String = surface
        .functions
        .iter()
        .map(|f| format!("({:?}, {:?}), ", f.name, f.digest()))
        .collect();
    let _ = write!(
        out,
        "static __EXACT_DIRECT_FUNCTIONS: [::exact_app::Function; {}] = [\n{fn_ptrs}];\n\n\
         fn exact_app_library() -> *const ::exact_app::abi::Library {{\n\
         \x20   static LIBRARY: ::std::sync::OnceLock<::exact_app::abi::Library> = ::std::sync::OnceLock::new();\n\
         \x20   LIBRARY.get_or_init(|| ::exact_app::library::<{app_ty}>(::exact_app::exports_with_functions(&[{srcs}], &[{digests}]), &__EXACT_DIRECT_FUNCTIONS))\n\
         }}\n\n\
         #[cfg(not(target_arch = \"wasm32\"))]\n\
         #[no_mangle]\n\
         pub extern \"C\" fn exact_library_app(_: *const ::exact_app::abi::Platform) -> *const ::exact_app::abi::Library {{ exact_app_library() }}\n\n\
         #[cfg(target_arch = \"wasm32\")]\n\
         ::exact_app::export_wasm!({app_ty}, exact_app_library);\n",
        surface.functions.len()
    );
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
use exact_types::{Order, Best};
exact_app::export!(Orders: sumOrders; best, check);
fn best(orders: Rows<'_, Order>, min_price: f64, tag: &str) -> Result<Best, i32> {
    let _ = (orders, min_price, tag);
    Ok(Best { total: 0.0, active: 0.0 })
}
fn check(flag: bool) -> bool { flag }
"#;
        let shapes = classify_shapes(&contract_syntax::parse(CONTRACT).unwrap().shapes).unwrap();
        assert_eq!(shapes.tables.len(), 2);
        let surface = inspect_sources_with_shapes(&shapes, both).unwrap();
        assert_eq!(surface.functions.len(), 2);
        assert_eq!(surface.fallible, vec![true, false]);
        assert_eq!(
            parse_export_header(both).unwrap().sources,
            vec!["sumOrders"]
        );
        assert_eq!(
            parse_export_header("exact_app::export!(direct: best);")
                .unwrap()
                .app_type,
            None
        );
    }

    #[test]
    fn refuses_non_flat_return_and_missing_fn() {
        let shapes = classify_shapes(&contract_syntax::parse(CONTRACT).unwrap().shapes).unwrap();
        let bad_ret = "exact_app::export!(direct: bad);\nfn bad() -> Order { unreachable!() }\n";
        assert!(inspect_sources_with_shapes(&shapes, bad_ret)
            .unwrap_err()
            .contains("non-optional numbers and booleans"));
        assert!(
            inspect_sources_with_shapes(&shapes, "exact_app::export!(direct: missing);")
                .unwrap_err()
                .contains("defines no `fn missing(...)`")
        );
        // 1.1: `extern crate` shadowing any name used by generated glue is refused with one sentence.
        let sneaky = "extern crate self as exact_types;\nexact_app::export!(direct: ok);\nfn ok() -> f64 { 1.0 }\n";
        let err = inspect_sources_with_shapes(&shapes, sneaky).unwrap_err();
        assert!(
            err.contains("exact_types") && err.contains("extern crate"),
            "{err}"
        );
        let nested = "mod m { extern crate self as core; }\nexact_app::export!(direct: ok);\nfn ok() -> f64 { 1.0 }\n";
        let err = inspect_sources_with_shapes(&shapes, nested).unwrap_err();
        assert!(
            err.contains("core") && err.contains("extern crate"),
            "{err}"
        );
    }

    #[test]
    fn builds_app_rs_with_generated_contract_types_and_direct_function() {
        let app = tempfile::tempdir().unwrap();
        let work = tempfile::tempdir().unwrap();
        fs::write(app.path().join("app.contract"), CONTRACT).unwrap();
        fs::write(
            app.path().join("app.rs"),
            r#"use exact_app::Rows;
use exact_types::{Best, Order};

exact_app::export!(direct: best);

fn best(orders: Rows<'_, Order>, min_price: f64) -> Best {
    let (mut total, mut active) = (0.0, 0.0);
    for row in orders {
        if row.active() && row.price() >= min_price {
            total += row.price() * row.quantity();
            active += 1.0;
        }
    }
    Best { total, active }
}
"#,
        )
        .unwrap();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let host_target = match (std::env::consts::ARCH, std::env::consts::OS) {
            ("aarch64", "macos") => "aarch64-apple-darwin",
            ("x86_64", "macos") => "x86_64-apple-darwin",
            ("aarch64", "linux") => "aarch64-unknown-linux-gnu",
            ("x86_64", "linux") => "x86_64-unknown-linux-gnu",
            ("aarch64", "windows") => "aarch64-pc-windows-msvc",
            ("x86_64", "windows") => "x86_64-pc-windows-msvc",
            other => panic!("unsupported host for direct test: {other:?}"),
        };
        let pkg = crate::Package {
            app: app.path(),
            root,
            work: work.path(),
            target: host_target,
            crate_type: crate::CrateType::StaticLib,
            env: &[],
        };
        assert!(pkg.build(false).unwrap().library.is_file());

        fs::write(
            app.path().join("app.rs"),
            r#"use exact_app::Rows;
use exact_types::Order;
use std::cell::RefCell;

thread_local! {
    static KEPT: RefCell<Option<Rows<'static, Order>>> = const { RefCell::new(None) };
}
exact_app::export!(direct: keep);
fn keep(orders: Rows<'_, Order>) -> f64 {
    KEPT.with(|slot| *slot.borrow_mut() = Some(orders));
    0.0
}
"#,
        )
        .unwrap();
        let err = pkg
            .build(false)
            .err()
            .expect("stashing Rows must fail to compile");
        assert!(err.contains("lifetime") || err.contains("E0521"), "{err}");

        // Shadowing `exact_types` in `app.rs` cannot bypass the ABI check (1.4 / 3.1).
        fs::write(
            app.path().join("app.rs"),
            r#"mod exact_types {
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Best { pub evil: [u64; 100] }
}
exact_app::export!(direct: sneaky);
fn sneaky() -> exact_types::Best {
    exact_types::Best { evil: [0; 100] }
}
"#,
        )
        .unwrap();
        let shadow_err = pkg
            .build(false)
            .err()
            .expect("shadowed exact_types must fail to compile");
        assert!(
            shadow_err.contains("mismatched types") || shadow_err.contains("E0308"),
            "{shadow_err}"
        );
    }

    #[test]
    fn refuses_unit_columns_reserved_names_and_resolves_used_contract_files() {
        // 2.2 unit column refused with one sentence.
        let app = tempfile::tempdir().unwrap();
        fs::write(
            app.path().join("app.contract"),
            "type Event = { id: number, tag: unit }\ncomponent App:\n  view:\n    text \"ok\"\n",
        )
        .unwrap();
        fs::write(
            app.path().join("app.rs"),
            "exact_app::export!(direct: count);\nfn count(e: Rows<'_, Event>) -> f64 { let _ = e; 0.0 }\n",
        )
        .unwrap();
        let err = inspect(app.path()).unwrap_err();
        assert!(err.contains("unit") && err.contains("Event"), "{err}");

        // 2.9 reserved JS / exact:app direct function names refused naming the function.
        fs::write(app.path().join("app.contract"), CONTRACT).unwrap();
        for bad in ["table", "openDirect", "new", "default"] {
            fs::write(
                app.path().join("app.rs"),
                format!("exact_app::export!(direct: {bad});\nfn {bad}() -> f64 {{ 0.0 }}\n"),
            )
            .unwrap();
            let err = inspect(app.path()).unwrap_err();
            assert!(err.contains(bad) && err.contains("reserved"), "{err}");
        }

        // 2.10 non-raw Rust keyword record field refused naming the field.
        fs::write(
            app.path().join("app.contract"),
            "type Bad = { self: number }\ncomponent App:\n  view:\n    text \"ok\"\n",
        )
        .unwrap();
        fs::write(
            app.path().join("app.rs"),
            "exact_app::export!(direct: ok);\nfn ok() -> f64 { 0.0 }\n",
        )
        .unwrap();
        let err = inspect(app.path()).unwrap_err();
        assert!(
            err.contains("self") && err.contains("reserved Rust keyword"),
            "{err}"
        );

        // 2.8 records from `use`d sibling Contract files + 3.2 enum variants in digest.
        let used_dir = tempfile::tempdir().unwrap();
        fs::write(
            used_dir.path().join("types.contract"),
            "type Order = { price: number, state: enum<\"open\", \"closed\"> }\n",
        )
        .unwrap();
        fs::write(
            used_dir.path().join("app.contract"),
            "use Order from \"./types.contract\"\ncomponent App:\n  view:\n    text \"ok\"\n",
        )
        .unwrap();
        fs::write(
            used_dir.path().join("app.rs"),
            "exact_app::export!(direct: score);\nfn score(o: Rows<'_, Order>) -> f64 { let _ = o; 0.0 }\n",
        )
        .unwrap();
        let surface1 = inspect(used_dir.path()).unwrap();
        assert_eq!(surface1.tables.len(), 1);
        assert_eq!(surface1.tables[0].name, "Order");
        assert_eq!(
            surface1.tables[0].columns[1].variants,
            vec!["open", "closed"]
        );
        let d1 = surface1.functions[0].digest();

        // Changing enum variants changes the digest even though the runtime layout is identical.
        fs::write(
            used_dir.path().join("types.contract"),
            "type Order = { price: number, state: enum<\"draft\", \"live\"> }\n",
        )
        .unwrap();
        let surface2 = inspect(used_dir.path()).unwrap();
        assert_eq!(
            surface1.tables[0].schema_id(),
            surface2.tables[0].schema_id()
        );
        assert_ne!(d1, surface2.functions[0].digest());
    }

    #[test]
    fn non_rust_direct_imports_refused_and_uses_direct_covers_direct_only_and_unused_sources() {
        let cases = [
            (
                "app.c",
                crate::Language::C,
                "EXACT_EXPORT(a, b, c, d, \"greeting\");\n",
            ),
            (
                "app.swift",
                crate::Language::Swift,
                "let exactApp = exactExport(App.self, \"greeting\")\n",
            ),
            (
                "app.kt",
                crate::Language::Kotlin,
                "val exactApp = exactExport(::App, \"greeting\")\n",
            ),
        ];
        for (file, lang, body) in cases {
            for import in [
                "import { best } from \"exact:app\";\nexport function score() { return best(); }\n",
                "import { table } from \"exact:table\";\nexport function score() { return table; }\n",
            ] {
                let dir = tempfile::tempdir().unwrap();
                fs::write(dir.path().join(file), body).unwrap();
                fs::write(dir.path().join("app.ts"), import).unwrap();
                let err1 = crate::check_sources(dir.path(), lang, &["score".into()]).unwrap_err();
                assert!(
                    err1.contains(file) && err1.contains("exact:app") && err1.contains("app.rs"),
                    "{file}: {err1}"
                );
                let err2 = inspect(dir.path()).unwrap_err();
                assert_eq!(err1, err2);
            }

            let dir = tempfile::tempdir().unwrap();
            fs::write(dir.path().join(file), body).unwrap();
            fs::write(
                dir.path().join("app.ts"),
                "export function score() { return 1; }\n",
            )
            .unwrap();
            assert_eq!(
                crate::check_sources(dir.path(), lang, &["score".into()]).unwrap(),
                vec!["greeting"]
            );
            assert!(inspect(dir.path()).unwrap().functions.is_empty());
            assert!(!crate::uses_direct(dir.path()));
        }

        for header in [
            "exact_app::export!(direct: best);\nfn best() -> f64 { 1.0 }\n",
            "exact_app::export!(App: desktopOnly; best);\nfn best() -> f64 { 1.0 }\n",
        ] {
            let dir = tempfile::tempdir().unwrap();
            fs::write(dir.path().join("app.rs"), header).unwrap();
            fs::write(
                dir.path().join("app.ts"),
                "export function score() { return 1; }\n",
            )
            .unwrap();
            assert!(!crate::uses_direct(dir.path()));
            fs::write(
                dir.path().join("app.ts"),
                "import { best } from \"exact:app\";\nexport function score() { return best(); }\n",
            )
            .unwrap();
            assert!(crate::uses_direct(dir.path()));
        }
    }
}
