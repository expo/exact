//! Unified generator for the `exact_types` crate compiled beside `app.rs` (LLP 1279 D1, D4;
//! LLP 1279.000 D2). Emits every Contract record, string enum, and tagged variant enum reachable
//! on any host, plus `__exact_export!` dispatch for this host's active sources and direct
//! functions.

#[path = "codegen_export.rs"]
mod export;

use crate::direct::{AppDirectSurface, ExportDecl};
use crate::rust_naming::{
    binding_name, check_fields, check_source_methods, check_variants, field_name, reach, type_name,
    variant_name,
};
use exact_js_api::direct::{DirectReturn, ReturnField, ReturnScalar, MAX_FIELDS};
use exact_plan::{FieldsId, Plan, TypeKind, TypesId};
use exact_slab::{flat_record_layout, ColKind};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::PathBuf;

/// A declared string-vocabulary enum (`enum Sort = *"featured" | "price-asc"`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StringEnumDecl {
    pub name: String,
    pub values: Vec<String>,
    pub default: Option<String>,
}

/// One variant of a declared payload-bearing tagged enum (`enum Draft = ...`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaggedVariantDecl {
    pub name: String,
    pub fields: Vec<String>,
}

/// A declared payload-bearing tagged enum (`enum Draft = Clean | Editing(...)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaggedEnumDecl {
    pub name: String,
    pub variants: Vec<TaggedVariantDecl>,
}

/// Whole-Contract and per-host plans passed to `Package` so `exact_types` holds every type
/// reachable on any host while dispatching only this host's active sources.
#[derive(Clone, Debug)]
pub struct ContractPlans {
    /// Whole Contract compiled without host pruning.
    pub whole: Plan,
    /// Host-specific plan when platform conditions prune sources; `None` means `whole`.
    pub host: Option<Plan>,
    /// Declared string-vocabulary enums from the whole Contract.
    pub string_enums: Vec<StringEnumDecl>,
    /// Declared tagged variant enums from the whole Contract.
    pub tagged_enums: Vec<TaggedEnumDecl>,
    /// Native-module call record names excluded from authored shapes.
    pub call_records: BTreeSet<String>,
    /// Every `.contract` file loaded to produce `whole`.
    pub contract_files: Vec<PathBuf>,
}

impl ContractPlans {
    /// Minimal `ContractPlans` around a single `Plan` (no extra enums or host split).
    pub fn from_plan(plan: Plan) -> Self {
        Self {
            whole: plan,
            host: None,
            string_enums: Vec::new(),
            tagged_enums: Vec::new(),
            call_records: BTreeSet::new(),
            contract_files: Vec::new(),
        }
    }

    pub fn dispatch_plan(&self) -> &Plan {
        self.host.as_ref().unwrap_or(&self.whole)
    }
}

struct EnumIndex<'a> {
    /// Canonical Rust enum name keyed by its ordered string value list.
    by_values: BTreeMap<Vec<String>, String>,
    /// Declared string enums to emit as `pub enum Name` (canonical) or `pub type Alias = Canon;`.
    string_decls: Vec<StringEnumItem<'a>>,
    /// Declared tagged enums keyed by Contract name.
    tagged_by_name: BTreeMap<String, &'a TaggedEnumDecl>,
}

enum StringEnumItem<'a> {
    Canonical {
        rust_name: String,
        decl: &'a StringEnumDecl,
    },
    Alias {
        rust_name: String,
        target: String,
    },
}

fn is_app_source(plan: &Plan, name: &str) -> bool {
    !exact_plan::runner_owned_source(name)
        && plan.module_named(name).is_none()
        && plan.fetch_named(name).is_none()
}

/// Renders `exact_types/src/lib.rs` for `app` and `plans` without running Cargo, used both by
/// `Package` and by cache-key calculation on the web host.
pub fn types_source(app: &std::path::Path, plans: &ContractPlans) -> Result<String, String> {
    let rs_text = std::fs::read_to_string(app.join(crate::FILE))
        .map_err(|e| format!("{}: {e}", app.join(crate::FILE).display()))?;
    let decl = crate::direct::parse_export_header(&rs_text)?;
    let direct_surface = crate::direct::inspect_for_build(app, &rs_text)?;
    render_types_crate(plans, &decl, &direct_surface)
}

/// Generates the full source of `exact_types/src/lib.rs`.
pub(crate) fn render_types_crate(
    plans: &ContractPlans,
    decl: &ExportDecl,
    direct: &AppDirectSurface,
) -> Result<String, String> {
    plans
        .whole
        .redecode()
        .map_err(|e| format!("invalid contract plan: {e:?}"))?;
    if let Some(host) = &plans.host {
        host.redecode()
            .map_err(|e| format!("invalid host plan: {e:?}"))?;
    }
    check_source_methods(decl.sources.iter().map(String::as_str))?;

    let whole = &plans.whole;
    let dispatch = plans.dispatch_plan();

    // 1. Collect every record & tagged enum reachable from authored shapes and any source.
    let mut named: BTreeMap<String, TypesId> = BTreeMap::new();
    for (i, row) in whole.types.iter().enumerate() {
        let name = whole.str(row.name);
        if row.kind == TypeKind::Record && binding_name(name) && !plans.call_records.contains(name)
        {
            reach(whole, TypesId(i as u32), &mut named)?;
        }
    }
    for row in &whole.sources {
        let name = whole.str(row.name);
        if !is_app_source(whole, name) {
            continue;
        }
        reach(whole, row.ty, &mut named)?;
        for param in row.params.iter() {
            reach(whole, whole.source_params[param.0 as usize].ty, &mut named)?;
        }
    }

    // 2. Index declared string enums and tagged enums, checking all name/variant collisions.
    let enums = build_enum_index(plans, &named)?;

    // Check that no record/enum collides with a generated `{Record}Row` type name.
    let all_type_names: BTreeSet<String> = named
        .keys()
        .cloned()
        .chain(enums.string_decls.iter().map(|d| match d {
            StringEnumItem::Canonical { rust_name, .. }
            | StringEnumItem::Alias { rust_name, .. } => rust_name.clone(),
        }))
        .collect();

    let mut out = String::from(
        "// @generated from app.contract; do not edit.\n\
         #![allow(dead_code, unused_imports, unused_variables, clippy::all)]\n\n",
    );

    // 3. Emit declared string enums and aliases.
    for item in &enums.string_decls {
        match item {
            StringEnumItem::Canonical { rust_name, decl } => {
                emit_string_enum(&mut out, rust_name, decl)?;
            }
            StringEnumItem::Alias { rust_name, target } => {
                writeln!(out, "pub type {rust_name} = {target};\n").unwrap();
            }
        }
    }

    // 4. Emit declared tagged enums and records.
    for (rust_name, &ty_id) in &named {
        let contract_name = whole.str(whole.type_(ty_id).name);
        if let Some(tagged) = enums.tagged_by_name.get(contract_name) {
            emit_tagged_enum(&mut out, whole, &enums, rust_name, ty_id, tagged)?;
        } else {
            emit_record(&mut out, whole, &enums, rust_name, ty_id, &all_type_names)?;
        }
    }

    // 5. Emit `__exact_try_source!` and `__exact_export!` macros.
    export::emit_export_macros(&mut out, whole, dispatch, &enums, decl, direct)?;

    Ok(out)
}

fn build_enum_index<'a>(
    plans: &'a ContractPlans,
    named: &BTreeMap<String, TypesId>,
) -> Result<EnumIndex<'a>, String> {
    let mut by_values: BTreeMap<Vec<String>, String> = BTreeMap::new();
    let mut string_decls = Vec::new();
    let mut seen_names: BTreeMap<String, String> = named
        .iter()
        .map(|(rust, &id)| {
            (
                rust.clone(),
                plans.whole.str(plans.whole.type_(id).name).to_owned(),
            )
        })
        .collect();

    for decl in &plans.string_enums {
        if !binding_name(&decl.name) || decl.values.is_empty() {
            continue;
        }
        let rust_name = type_name(&decl.name);
        if let Some(prev) = seen_names.insert(rust_name.clone(), decl.name.clone()) {
            if prev != decl.name {
                return Err(format!(
                    "types `{prev}` and `{}` both become Rust `{rust_name}`",
                    decl.name
                ));
            }
            continue;
        }
        check_variants(&decl.name, decl.values.iter().map(String::as_str))?;
        if let Some(existing) = by_values.get(&decl.values) {
            string_decls.push(StringEnumItem::Alias {
                rust_name,
                target: existing.clone(),
            });
        } else {
            by_values.insert(decl.values.clone(), rust_name.clone());
            string_decls.push(StringEnumItem::Canonical { rust_name, decl });
        }
    }

    let mut tagged_by_name = BTreeMap::new();
    for decl in &plans.tagged_enums {
        if binding_name(&decl.name) {
            tagged_by_name.insert(decl.name.clone(), decl);
        }
    }

    Ok(EnumIndex {
        by_values,
        string_decls,
        tagged_by_name,
    })
}

fn string_enum_values<'a>(plan: &'a Plan, ty: TypesId) -> Option<Vec<&'a str>> {
    let row = plan.type_(ty);
    if row.kind != TypeKind::String || row.fields.is_empty() {
        return None;
    }
    Some(
        row.fields
            .iter()
            .map(|id| plan.str(plan.field(id).name))
            .collect(),
    )
}

fn resolve_string_enum<'a>(plan: &Plan, enums: &'a EnumIndex<'_>, ty: TypesId) -> Option<&'a str> {
    let vals: Vec<String> = string_enum_values(plan, ty)?
        .into_iter()
        .map(str::to_owned)
        .collect();
    enums.by_values.get(&vals).map(String::as_str)
}

fn rust_type_expr(
    plan: &Plan,
    enums: &EnumIndex<'_>,
    ty: TypesId,
    prefix: &str,
) -> Result<String, String> {
    let row = plan
        .types
        .get(ty.0 as usize)
        .ok_or_else(|| format!("type {} out of range", ty.0))?;
    let elem = || {
        row.elem
            .ok_or_else(|| format!("type {} has no element", ty.0))
    };
    Ok(match row.kind {
        TypeKind::Number => "::core::primitive::f64".into(),
        TypeKind::Bool => "::core::primitive::bool".into(),
        TypeKind::Unit => "()".into(),
        TypeKind::String => match resolve_string_enum(plan, enums, ty) {
            Some(en) => format!("{prefix}{en}"),
            None => "::std::string::String".into(),
        },
        TypeKind::Option => format!(
            "::core::option::Option<{}>",
            rust_type_expr(plan, enums, elem()?, prefix)?
        ),
        TypeKind::List => format!(
            "::std::vec::Vec<{}>",
            rust_type_expr(plan, enums, elem()?, prefix)?
        ),
        TypeKind::Record => {
            let name = plan.str(row.name);
            if name.is_empty() {
                return Err(format!("type {} is a record with no shape name", ty.0));
            }
            format!("{prefix}{}", type_name(name))
        }
    })
}

fn emit_string_enum(
    out: &mut String,
    rust_name: &str,
    decl: &StringEnumDecl,
) -> Result<(), String> {
    let variants: Vec<(String, &str)> = decl
        .values
        .iter()
        .map(|v| (variant_name(v), v.as_str()))
        .collect();
    let default_variant = decl
        .default
        .as_deref()
        .and_then(|d| variants.iter().find(|(_, raw)| *raw == d))
        .unwrap_or(&variants[0])
        .0
        .as_str();

    writeln!(
        out,
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]\npub enum {rust_name} {{"
    )
    .unwrap();
    for (v, _) in &variants {
        writeln!(out, "    {v},").unwrap();
    }
    writeln!(out, "}}").unwrap();
    writeln!(
        out,
        "impl ::core::default::Default for {rust_name} {{\n    fn default() -> Self {{ Self::{default_variant} }}\n}}"
    )
    .unwrap();
    writeln!(out, "impl {rust_name} {{\n    pub const fn as_str(self) -> &'static ::core::primitive::str {{\n        match self {{").unwrap();
    for (v, raw) in &variants {
        writeln!(out, "            Self::{v} => {raw:?},").unwrap();
    }
    writeln!(out, "        }}\n    }}\n    pub fn from_str(s: &::core::primitive::str) -> ::core::option::Option<Self> {{\n        match s {{").unwrap();
    for (v, raw) in &variants {
        writeln!(
            out,
            "            {raw:?} => ::core::option::Option::Some(Self::{v}),"
        )
        .unwrap();
    }
    writeln!(
        out,
        "            _ => ::core::option::Option::None,\n        }}\n    }}\n}}"
    )
    .unwrap();
    writeln!(
        out,
        "impl ::exact_app::__private::ContractValue for {rust_name} {{\n    \
             fn to_value(&self) -> ::exact_app::__private::Value {{ ::exact_app::__private::Value::from(self.as_str()) }}\n    \
             fn from_value(value: &::exact_app::__private::Value) -> ::core::option::Option<Self> {{ value.text().and_then(Self::from_str) }}\n\
         }}\n\
         impl ::exact_app::json::Encode for {rust_name} {{\n    \
             fn encode(&self, out: &mut ::exact_app::json::Writer) -> ::core::result::Result<(), ::exact_app::json::Error> {{\n        \
                 out.write_str(self.as_str());\n        \
                 ::core::result::Result::Ok(())\n    \
             }}\n\
         }}\n\
         impl ::exact_app::json::Decode for {rust_name} {{\n    \
             fn decode(reader: &mut ::exact_app::json::Reader<'_>, path: &mut ::exact_app::json::Path) -> ::core::result::Result<Self, ::exact_app::json::Error> {{\n        \
                 let s = reader.read_string(path)?;\n        \
                 Self::from_str(&s).ok_or_else(|| path.error(::std::format!(\"unexpected value {{s:?}} for `{rust_name}`\")))\n    \
             }}\n\
         }}\n"
    )
    .unwrap();
    Ok(())
}

fn zero_value_expr(plan: &Plan, enums: &EnumIndex<'_>, ty: TypesId) -> Result<String, String> {
    let row = plan.type_(ty);
    Ok(match row.kind {
        TypeKind::Number => "::exact_app::__private::Value::Number(0.0)".into(),
        TypeKind::Bool => "::exact_app::__private::Value::Bool(false)".into(),
        TypeKind::Unit => "::exact_app::__private::Value::Unit".into(),
        TypeKind::Option => {
            "::exact_app::__private::Value::Option(::core::option::Option::None)".into()
        }
        TypeKind::List => "::exact_app::__private::Value::List(::std::vec::Vec::new())".into(),
        TypeKind::String => {
            let first = string_enum_values(plan, ty)
                .and_then(|vals| vals.into_iter().next())
                .unwrap_or("");
            format!("::exact_app::__private::Value::from({first:?})")
        }
        TypeKind::Record => {
            let rty = rust_type_expr(plan, enums, ty, "")?;
            format!("::exact_app::__private::ContractValue::to_value(&<{rty} as ::core::default::Default>::default())")
        }
    })
}

fn emit_tagged_enum(
    out: &mut String,
    plan: &Plan,
    enums: &EnumIndex<'_>,
    rust_name: &str,
    ty_id: TypesId,
    decl: &TaggedEnumDecl,
) -> Result<(), String> {
    check_variants(&decl.name, decl.variants.iter().map(|v| v.name.as_str()))?;
    let row = plan.type_(ty_id);
    let plan_fields: Vec<(&str, FieldsId, TypesId)> = row
        .fields
        .iter()
        .map(|fid| {
            let f = plan.field(fid);
            (plan.str(f.name), fid, f.ty)
        })
        .collect();
    let field_index: BTreeMap<&str, (usize, TypesId)> = plan_fields
        .iter()
        .enumerate()
        .map(|(idx, &(name, _, ty))| (name, (idx, ty)))
        .collect();

    struct VariantInfo<'a> {
        raw_name: &'a str,
        rust_variant: String,
        fields: Vec<(&'a str, String, usize, TypesId, String)>,
    }

    let mut variants = Vec::with_capacity(decl.variants.len());
    for v in &decl.variants {
        check_fields(
            &format!("{}.{}", decl.name, v.name),
            v.fields.iter().map(String::as_str),
        )?;
        let mut vfields = Vec::with_capacity(v.fields.len());
        for fname in &v.fields {
            let flat_key = format!("{}__{fname}", v.name);
            let &(idx, fty) = field_index.get(flat_key.as_str()).ok_or_else(|| {
                format!(
                    "enum `{}` variant `{}` field `{fname}` missing from plan",
                    decl.name, v.name
                )
            })?;
            let rty = rust_type_expr(plan, enums, fty, "")?;
            vfields.push((fname.as_str(), field_name(fname), idx, fty, rty));
        }
        variants.push(VariantInfo {
            raw_name: v.name.as_str(),
            rust_variant: variant_name(&v.name),
            fields: vfields,
        });
    }

    // Enum definition.
    writeln!(
        out,
        "#[derive(Debug, Clone, PartialEq)]\npub enum {rust_name} {{"
    )
    .unwrap();
    for v in &variants {
        if v.fields.is_empty() {
            writeln!(out, "    {},", v.rust_variant).unwrap();
        } else {
            writeln!(out, "    {} {{", v.rust_variant).unwrap();
            for (_, rfield, _, _, rty) in &v.fields {
                writeln!(out, "        {rfield}: {rty},").unwrap();
            }
            writeln!(out, "    }},").unwrap();
        }
    }
    writeln!(out, "}}").unwrap();

    // Default: first variant with defaulted payload fields.
    if let Some(first) = variants.first() {
        write!(
            out,
            "impl ::core::default::Default for {rust_name} {{\n    fn default() -> Self {{ Self::{}",
            first.rust_variant
        )
        .unwrap();
        if !first.fields.is_empty() {
            out.push_str(" { ");
            for (_, rfield, _, _, _) in &first.fields {
                write!(out, "{rfield}: ::core::default::Default::default(), ").unwrap();
            }
            out.push('}');
        }
        writeln!(out, " }}\n}}").unwrap();
    }

    // ContractValue: matches flattened zero-padded wire record `["$", Variant__field, ...]`.
    let total_fields = plan_fields.len();
    writeln!(
        out,
        "impl ::exact_app::__private::ContractValue for {rust_name} {{\n    fn to_value(&self) -> ::exact_app::__private::Value {{\n        match self {{"
    )
    .unwrap();
    for v in &variants {
        let mut pat = format!("Self::{}", v.rust_variant);
        if !v.fields.is_empty() {
            pat.push_str(" { ");
            for (_, rfield, _, _, _) in &v.fields {
                write!(pat, "{rfield}, ").unwrap();
            }
            pat.push('}');
        }
        let active_by_idx: BTreeMap<usize, &str> = v
            .fields
            .iter()
            .map(|(_, rfield, idx, _, _)| (*idx, rfield.as_str()))
            .collect();
        writeln!(
            out,
            "            {pat} => ::exact_app::__private::Value::Record(::std::vec!["
        )
        .unwrap();
        writeln!(
            out,
            "                ::exact_app::__private::Value::from({:?}),",
            v.raw_name
        )
        .unwrap();
        for (idx, &(_, _, fty)) in plan_fields.iter().enumerate().skip(1) {
            if let Some(rfield) = active_by_idx.get(&idx) {
                writeln!(
                    out,
                    "                ::exact_app::__private::ContractValue::to_value({rfield}),"
                )
                .unwrap();
            } else {
                writeln!(
                    out,
                    "                {},",
                    zero_value_expr(plan, enums, fty)?
                )
                .unwrap();
            }
        }
        writeln!(out, "            ]),").unwrap();
    }
    writeln!(
        out,
        "        }}\n    }}\n    fn from_value(value: &::exact_app::__private::Value) -> ::core::option::Option<Self> {{\n        \
             let ::exact_app::__private::Value::Record(fields) = value else {{ return ::core::option::Option::None; }};\n        \
             if fields.len() != {total_fields} {{ return ::core::option::Option::None; }}\n        \
             match fields[0].text()? {{"
    )
    .unwrap();
    for v in &variants {
        if v.fields.is_empty() {
            writeln!(
                out,
                "            {:?} => ::core::option::Option::Some(Self::{}),",
                v.raw_name, v.rust_variant
            )
            .unwrap();
        } else {
            writeln!(
                out,
                "            {:?} => ::core::option::Option::Some(Self::{} {{",
                v.raw_name, v.rust_variant
            )
            .unwrap();
            for (_, rfield, idx, fty, _) in &v.fields {
                emit_value_extract(out, plan, enums, rfield, *idx, *fty, "                ")?;
            }
            writeln!(out, "            }}),").unwrap();
        }
    }
    writeln!(
        out,
        "            _ => ::core::option::Option::None,\n        }}\n    }}\n}}"
    )
    .unwrap();

    // JSON Encode: `{"$":"Variant",...}`.
    writeln!(
        out,
        "impl ::exact_app::json::Encode for {rust_name} {{\n    fn encode(&self, out: &mut ::exact_app::json::Writer) -> ::core::result::Result<(), ::exact_app::json::Error> {{\n        match self {{"
    )
    .unwrap();
    for v in &variants {
        let tag_lit = serde_json::to_string(v.raw_name).unwrap();
        if v.fields.is_empty() {
            writeln!(
                out,
                "            Self::{} => {{ out.push_raw({:?}); ::core::result::Result::Ok(()) }}",
                v.rust_variant,
                format!("{{\"$\":{tag_lit}}}")
            )
            .unwrap();
        } else {
            let mut pat = format!("Self::{} {{ ", v.rust_variant);
            for (_, rfield, _, _, _) in &v.fields {
                write!(pat, "{rfield}, ").unwrap();
            }
            pat.push('}');
            writeln!(out, "            {pat} => {{").unwrap();
            writeln!(
                out,
                "                out.push_raw({:?});",
                format!("{{\"$\":{tag_lit}")
            )
            .unwrap();
            for (raw_field, rfield, _, _, _) in &v.fields {
                let key_lit = serde_json::to_string(raw_field).unwrap();
                writeln!(
                    out,
                    "                out.push_raw({:?});\n                ::exact_app::json::Encode::encode({rfield}, out)?;",
                    format!(",{key_lit}:")
                )
                .unwrap();
            }
            writeln!(
                out,
                "                out.push_byte(b'}}');\n                ::core::result::Result::Ok(())\n            }}"
            )
            .unwrap();
        }
    }
    writeln!(out, "        }}\n    }}\n}}").unwrap();

    // JSON Decode: string `"Unit"` or object `{"$":"Variant",...}` (tag in any key order).
    writeln!(
        out,
        "impl ::exact_app::json::Decode for {rust_name} {{\n    \
             fn decode(reader: &mut ::exact_app::json::Reader<'_>, path: &mut ::exact_app::json::Path) -> ::core::result::Result<Self, ::exact_app::json::Error> {{\n        \
                 if reader.peek() == ::core::option::Option::Some(b'\"') {{\n            \
                     let tag = reader.read_string(path)?;\n            \
                     return match tag.as_str() {{"
    )
    .unwrap();
    for v in &variants {
        if v.fields.is_empty() {
            writeln!(
                out,
                "                {:?} => ::core::result::Result::Ok(Self::{}),",
                v.raw_name, v.rust_variant
            )
            .unwrap();
        }
    }
    writeln!(
        out,
        "                _ => ::core::result::Result::Err(path.error(::std::format!(\"unexpected variant {{tag:?}} for `{rust_name}`\"))),\n            \
                     }};\n        \
                 }}\n        \
                 let tag = reader.peek_variant_tag(path)?;\n        \
                 match tag.as_str() {{"
    )
    .unwrap();
    for v in &variants {
        if v.fields.is_empty() {
            writeln!(
                out,
                "            {:?} => {{\n                reader.object(path, |_, r, p| r.skip(p))?;\n                ::core::result::Result::Ok(Self::{})\n            }}",
                v.raw_name, v.rust_variant
            )
            .unwrap();
        } else {
            writeln!(out, "            {:?} => {{", v.raw_name).unwrap();
            for (_, rfield, _, _, _) in &v.fields {
                writeln!(
                    out,
                    "                let mut {rfield} = ::core::option::Option::None;"
                )
                .unwrap();
            }
            writeln!(
                out,
                "                reader.object(path, |key, r, p| match key {{"
            )
            .unwrap();
            writeln!(out, "                    \"$\" => r.skip(p),").unwrap();
            for (raw_field, rfield, _, fty, rty) in &v.fields {
                emit_json_field_arm(
                    out,
                    plan,
                    enums,
                    raw_field,
                    rfield,
                    *fty,
                    rty,
                    "                    ",
                )?;
            }
            writeln!(
                out,
                "                    _ => r.skip(p),\n                }})?;"
            )
            .unwrap();
            writeln!(
                out,
                "                ::core::result::Result::Ok(Self::{} {{",
                v.rust_variant
            )
            .unwrap();
            for (raw_field, rfield, _, fty, _) in &v.fields {
                let finish = if plan.type_(*fty).kind == TypeKind::Option {
                    format!("{rfield}.unwrap_or(::core::option::Option::None)")
                } else {
                    format!("{rfield}.ok_or_else(|| path.missing({raw_field:?}))?")
                };
                writeln!(out, "                    {rfield}: {finish},").unwrap();
            }
            writeln!(out, "                }})\n            }}").unwrap();
        }
    }
    writeln!(
        out,
        "            _ => {{\n                path.push_static(\"$\");\n                let err = path.error(::std::format!(\"unexpected variant {{tag:?}} for `{rust_name}`\"));\n                path.pop();\n                ::core::result::Result::Err(err)\n            }}\n        }}\n    }}\n}}\n"
    )
    .unwrap();
    Ok(())
}

fn direct_return_fields(plan: &Plan, ty_id: TypesId) -> Option<Vec<ReturnField>> {
    let row = plan.type_(ty_id);
    if row.kind != TypeKind::Record || row.fields.is_empty() || row.fields.len as usize > MAX_FIELDS
    {
        return None;
    }
    let mut fields = Vec::with_capacity(row.fields.len as usize);
    for fid in row.fields.iter() {
        let f = plan.field(fid);
        let kind = match plan.type_(f.ty).kind {
            TypeKind::Number => ReturnScalar::Number,
            TypeKind::Bool => ReturnScalar::Bool,
            _ => return None,
        };
        fields.push(ReturnField {
            name: plan.str(f.name).to_owned(),
            kind,
        });
    }
    Some(fields)
}

fn emit_record(
    out: &mut String,
    plan: &Plan,
    enums: &EnumIndex<'_>,
    rust_name: &str,
    ty_id: TypesId,
    all_type_names: &BTreeSet<String>,
) -> Result<(), String> {
    let row = plan.type_(ty_id);
    let shape = plan.str(row.name);
    let fields: Vec<(FieldsId, &str, String, TypesId, String)> = row
        .fields
        .iter()
        .map(|fid| {
            let f = plan.field(fid);
            let raw = plan.str(f.name);
            let rty = rust_type_expr(plan, enums, f.ty, "")?;
            Ok((fid, raw, field_name(raw), f.ty, rty))
        })
        .collect::<Result<_, String>>()?;
    check_fields(shape, fields.iter().map(|(_, raw, _, _, _)| *raw))?;

    let direct_fields = direct_return_fields(plan, ty_id);
    if let Some(ref dfields) = direct_fields {
        let c = DirectReturn::Record {
            name: rust_name.to_owned(),
            fields: dfields.clone(),
        }
        .c_layout();
        writeln!(
            out,
            "#[repr(C)]\n#[derive(Debug, Clone, Copy, PartialEq, Default)]\npub struct {rust_name} {{"
        )
        .unwrap();
        for (_, _, rfield, _, rty) in &fields {
            writeln!(out, "    pub {rfield}: {rty},").unwrap();
        }
        writeln!(out, "}}").unwrap();
        writeln!(
            out,
            "const _: () = {{\n    assert!(::core::mem::size_of::<{rust_name}>() == {});\n    assert!(::core::mem::align_of::<{rust_name}>() == {});",
            c.size, c.align
        )
        .unwrap();
        for ((_, _, rfield, _, _), off) in fields.iter().zip(&c.field_offsets) {
            writeln!(
                out,
                "    assert!(::core::mem::offset_of!({rust_name}, {rfield}) == {off});"
            )
            .unwrap();
        }
        writeln!(out, "}};").unwrap();
    } else {
        writeln!(
            out,
            "#[derive(Debug, Clone, PartialEq, Default)]\npub struct {rust_name} {{"
        )
        .unwrap();
        for (_, _, rfield, _, rty) in &fields {
            writeln!(out, "    pub {rfield}: {rty},").unwrap();
        }
        writeln!(out, "}}").unwrap();
    }

    // Flat-record table support: `{Name}Row<'a>` + `unsafe impl Row for {Name}`.
    if let Some(layout) = flat_record_layout(plan, ty_id) {
        let row_name = format!("{rust_name}Row");
        if all_type_names.contains(&row_name) {
            return Err(format!(
                "shape `{row_name}` collides with generated table row type `{row_name}` for `{shape}`; rename one in app.contract."
            ));
        }
        writeln!(
            out,
            "#[derive(Clone, Copy)]\npub struct {row_name}<'a> {{ bytes: &'a [::core::primitive::u8], pool: &'a [::core::primitive::u8] }}\nimpl<'a> {row_name}<'a> {{"
        )
        .unwrap();
        for (idx, ((_, _, rfield, fty, _), laid)) in fields.iter().zip(&layout.cols).enumerate() {
            let off = laid.offset;
            let inner_ty = if laid.nullable {
                plan.type_(*fty).elem.unwrap()
            } else {
                *fty
            };
            let (ret_ty, read_expr) = match laid.kind {
                ColKind::F64 => (
                    "::core::primitive::f64".to_owned(),
                    format!("::exact_app::slab::read_f64(self.bytes, {off})"),
                ),
                ColKind::Bool => (
                    "::core::primitive::bool".to_owned(),
                    format!("::exact_app::slab::read_bool(self.bytes, {off})"),
                ),
                ColKind::Str => match resolve_string_enum(plan, enums, inner_ty) {
                    Some(en) => (
                        en.to_owned(),
                        format!(
                            "{en}::from_str(unsafe {{ ::exact_app::slab::read_str(self.bytes, self.pool, {off}) }}).unwrap_or_default()"
                        ),
                    ),
                    None => (
                        "&'a ::core::primitive::str".to_owned(),
                        format!(
                            "unsafe {{ ::exact_app::slab::read_str(self.bytes, self.pool, {off}) }}"
                        ),
                    ),
                },
                ColKind::I64 | ColKind::U32 | ColKind::Unit => {
                    unreachable!("non-app flat column kind filtered by flat_record_layout")
                }
            };
            if laid.nullable {
                writeln!(
                    out,
                    "    #[inline] pub fn {rfield}(&self) -> ::core::option::Option<{ret_ty}> {{ if ::exact_app::slab::is_null(self.bytes, {idx}) {{ ::core::option::Option::None }} else {{ ::core::option::Option::Some({read_expr}) }} }}"
                )
                .unwrap();
            } else {
                writeln!(
                    out,
                    "    #[inline] pub fn {rfield}(&self) -> {ret_ty} {{ {read_expr} }}"
                )
                .unwrap();
            }
        }
        writeln!(out, "}}").unwrap();
        writeln!(
            out,
            "unsafe impl ::exact_app::slab::Row for {rust_name} {{\n    \
                 const NAME: &'static ::core::primitive::str = {shape:?};\n    \
                 const SCHEMA_ID: ::core::primitive::u64 = 0x{:016x};\n    \
                 const ROW_STRIDE: ::core::primitive::usize = {};\n    \
                 const HAS_NULL_MASK: ::core::primitive::bool = {};\n    \
                 type Ref<'a> = {row_name}<'a>;\n    \
                 #[inline] unsafe fn row<'a>(bytes: &'a [::core::primitive::u8], pool: &'a [::core::primitive::u8]) -> Self::Ref<'a> {{ {row_name} {{ bytes, pool }} }}\n    \
                 fn to_owned(row: Self::Ref<'_>) -> Self {{\n        Self {{",
            layout.schema_id, layout.stride, layout.has_null_mask
        )
        .unwrap();
        for ((_, _, rfield, fty, _), laid) in fields.iter().zip(&layout.cols) {
            let inner_ty = if laid.nullable {
                plan.type_(*fty).elem.unwrap()
            } else {
                *fty
            };
            let owned_expr = match (
                laid.kind,
                laid.nullable,
                resolve_string_enum(plan, enums, inner_ty),
            ) {
                (ColKind::Str, false, None) => {
                    format!("::std::borrow::ToOwned::to_owned(row.{rfield}())")
                }
                (ColKind::Str, true, None) => {
                    format!("row.{rfield}().map(::std::borrow::ToOwned::to_owned)")
                }
                _ => format!("row.{rfield}()"),
            };
            writeln!(out, "            {rfield}: {owned_expr},").unwrap();
        }
        writeln!(out, "        }}\n    }}").unwrap();
        writeln!(
            out,
            "    fn str_bytes(&self) -> ::core::primitive::usize {{"
        )
        .unwrap();
        let mut str_terms = Vec::new();
        for ((_, _, rfield, fty, _), laid) in fields.iter().zip(&layout.cols) {
            if laid.kind != ColKind::Str {
                continue;
            }
            let inner_ty = if laid.nullable {
                plan.type_(*fty).elem.unwrap()
            } else {
                *fty
            };
            let is_enum = resolve_string_enum(plan, enums, inner_ty).is_some();
            let term = match (laid.nullable, is_enum) {
                (false, false) => format!("self.{rfield}.len()"),
                (false, true) => format!("self.{rfield}.as_str().len()"),
                (true, false) => format!("self.{rfield}.as_deref().map_or(0, str::len)"),
                (true, true) => format!("self.{rfield}.map_or(0, |v| v.as_str().len())"),
            };
            str_terms.push(term);
        }
        if str_terms.is_empty() {
            writeln!(out, "        0").unwrap();
        } else {
            writeln!(out, "        {}", str_terms.join(" + ")).unwrap();
        }
        writeln!(
            out,
            "    }}\n    fn write_row<S: ::exact_app::slab::RowSink>(&self, sink: &mut S) -> ::core::result::Result<(), &'static ::core::primitive::str> {{"
        )
        .unwrap();
        for (idx, ((_, _, rfield, fty, _), laid)) in fields.iter().zip(&layout.cols).enumerate() {
            let off = laid.offset;
            let inner_ty = if laid.nullable {
                plan.type_(*fty).elem.unwrap()
            } else {
                *fty
            };
            match (laid.kind, laid.nullable) {
                (ColKind::F64, false) => {
                    writeln!(out, "        sink.write_f64({off}, self.{rfield})?;").unwrap();
                }
                (ColKind::F64, true) => {
                    writeln!(
                        out,
                        "        match self.{rfield} {{ ::core::option::Option::Some(v) => sink.write_f64({off}, v)?, ::core::option::Option::None => sink.write_null({idx}) }}"
                    )
                    .unwrap();
                }
                (ColKind::Bool, false) => {
                    writeln!(out, "        sink.write_bool({off}, self.{rfield});").unwrap();
                }
                (ColKind::Bool, true) => {
                    writeln!(
                        out,
                        "        match self.{rfield} {{ ::core::option::Option::Some(v) => sink.write_bool({off}, v), ::core::option::Option::None => sink.write_null({idx}) }}"
                    )
                    .unwrap();
                }
                (ColKind::Str, false) => {
                    if resolve_string_enum(plan, enums, inner_ty).is_some() {
                        writeln!(
                            out,
                            "        sink.write_str({off}, self.{rfield}.as_str())?;"
                        )
                        .unwrap();
                    } else {
                        writeln!(
                            out,
                            "        sink.write_str({off}, self.{rfield}.as_str())?;"
                        )
                        .unwrap();
                    }
                }
                (ColKind::Str, true) => {
                    if resolve_string_enum(plan, enums, inner_ty).is_some() {
                        writeln!(
                            out,
                            "        match self.{rfield} {{ ::core::option::Option::Some(v) => sink.write_str({off}, v.as_str())?, ::core::option::Option::None => sink.write_null({idx}) }}"
                        )
                        .unwrap();
                    } else {
                        writeln!(
                            out,
                            "        match self.{rfield}.as_deref() {{ ::core::option::Option::Some(v) => sink.write_str({off}, v)?, ::core::option::Option::None => sink.write_null({idx}) }}"
                        )
                        .unwrap();
                    }
                }
                (ColKind::I64 | ColKind::U32 | ColKind::Unit, _) => {
                    unreachable!("non-app flat column kind filtered by flat_record_layout")
                }
            }
        }
        writeln!(out, "        ::core::result::Result::Ok(())\n    }}\n}}").unwrap();
    }

    // ContractValue impl.
    writeln!(
        out,
        "impl ::exact_app::__private::ContractValue for {rust_name} {{\n    fn to_value(&self) -> ::exact_app::__private::Value {{\n        ::exact_app::__private::Value::Record(::std::vec!["
    )
    .unwrap();
    for (_, _, rfield, _, _) in &fields {
        writeln!(
            out,
            "            ::exact_app::__private::ContractValue::to_value(&self.{rfield}),"
        )
        .unwrap();
    }
    writeln!(
        out,
        "        ])\n    }}\n    fn from_value(value: &::exact_app::__private::Value) -> ::core::option::Option<Self> {{\n        \
             let ::exact_app::__private::Value::Record(fields) = value else {{ return ::core::option::Option::None; }};\n        \
             if fields.len() != {} {{ return ::core::option::Option::None; }}\n        \
             ::core::option::Option::Some(Self {{",
        fields.len()
    )
    .unwrap();
    for (idx, (_, _, rfield, fty, _)) in fields.iter().enumerate() {
        emit_value_extract(out, plan, enums, rfield, idx, *fty, "            ")?;
    }
    writeln!(out, "        }})\n    }}\n}}").unwrap();

    // JSON Encode impl.
    writeln!(
        out,
        "impl ::exact_app::json::Encode for {rust_name} {{\n    fn encode(&self, out: &mut ::exact_app::json::Writer) -> ::core::result::Result<(), ::exact_app::json::Error> {{\n        out.push_byte(b'{{');"
    )
    .unwrap();
    for (idx, (_, raw, rfield, _, _)) in fields.iter().enumerate() {
        let escaped = serde_json::to_string(raw).unwrap();
        let sep = if idx == 0 { "" } else { "," };
        writeln!(
            out,
            "        out.push_raw({:?});\n        ::exact_app::json::Encode::encode(&self.{rfield}, out)?;",
            format!("{sep}{escaped}:")
        )
        .unwrap();
    }
    writeln!(
        out,
        "        out.push_byte(b'}}');\n        ::core::result::Result::Ok(())\n    }}\n}}"
    )
    .unwrap();

    // JSON Decode impl.
    writeln!(
        out,
        "impl ::exact_app::json::Decode for {rust_name} {{\n    fn decode(reader: &mut ::exact_app::json::Reader<'_>, path: &mut ::exact_app::json::Path) -> ::core::result::Result<Self, ::exact_app::json::Error> {{"
    )
    .unwrap();
    for (_, _, rfield, _, _) in &fields {
        writeln!(
            out,
            "        let mut {rfield} = ::core::option::Option::None;"
        )
        .unwrap();
    }
    writeln!(out, "        reader.object(path, |key, r, p| match key {{").unwrap();
    for (_, raw, rfield, fty, rty) in &fields {
        emit_json_field_arm(out, plan, enums, raw, rfield, *fty, rty, "            ")?;
    }
    writeln!(out, "            _ => r.skip(p),\n        }})?;").unwrap();
    writeln!(out, "        ::core::result::Result::Ok(Self {{").unwrap();
    for (fid, raw, rfield, fty, _) in &fields {
        let finish = if let Some(default_expr) = field_default_expr(plan, enums, *fid, *fty)? {
            format!("{rfield}.unwrap_or_else(|| {default_expr})")
        } else if plan.type_(*fty).kind == TypeKind::Option {
            format!("{rfield}.unwrap_or(::core::option::Option::None)")
        } else {
            format!("{rfield}.ok_or_else(|| path.missing({raw:?}))?")
        };
        writeln!(out, "            {rfield}: {finish},").unwrap();
    }
    writeln!(out, "        }})\n    }}\n}}\n").unwrap();
    Ok(())
}

fn emit_value_extract(
    out: &mut String,
    plan: &Plan,
    enums: &EnumIndex<'_>,
    rfield: &str,
    idx: usize,
    fty: TypesId,
    indent: &str,
) -> Result<(), String> {
    if let Some((allowed, optional)) = inline_enum_values(plan, enums, fty) {
        if optional {
            writeln!(
                out,
                "{indent}{rfield}: {{ let v: ::core::option::Option<::std::string::String> = ::exact_app::__private::ContractValue::from_value(&fields[{idx}])?; if let ::core::option::Option::Some(ref s) = v {{ if !{allowed:?}.contains(&s.as_str()) {{ return ::core::option::Option::None; }} }} v }},"
            )
            .unwrap();
        } else {
            writeln!(
                out,
                "{indent}{rfield}: {{ let s: ::std::string::String = ::exact_app::__private::ContractValue::from_value(&fields[{idx}])?; if !{allowed:?}.contains(&s.as_str()) {{ return ::core::option::Option::None; }} s }},"
            )
            .unwrap();
        }
    } else {
        writeln!(
            out,
            "{indent}{rfield}: ::exact_app::__private::ContractValue::from_value(&fields[{idx}])?,"
        )
        .unwrap();
    }
    Ok(())
}

fn inline_enum_values<'a>(
    plan: &'a Plan,
    enums: &EnumIndex<'_>,
    fty: TypesId,
) -> Option<(Vec<&'a str>, bool)> {
    let row = plan.type_(fty);
    let (inner, optional) = if row.kind == TypeKind::Option {
        (row.elem?, true)
    } else {
        (fty, false)
    };
    if resolve_string_enum(plan, enums, inner).is_some() {
        return None;
    }
    let vals = string_enum_values(plan, inner)?;
    Some((vals, optional))
}

#[allow(clippy::too_many_arguments)]
fn emit_json_field_arm(
    out: &mut String,
    plan: &Plan,
    enums: &EnumIndex<'_>,
    raw_key: &str,
    rfield: &str,
    fty: TypesId,
    rty: &str,
    indent: &str,
) -> Result<(), String> {
    if let Some((allowed, optional)) = inline_enum_values(plan, enums, fty) {
        if optional {
            writeln!(
                out,
                "{indent}{raw_key:?} => {{ p.push_static({raw_key:?}); let v = <::core::option::Option<::std::string::String> as ::exact_app::json::Decode>::decode(r, p); let v = match v {{ ::core::result::Result::Ok(::core::option::Option::Some(s)) => match p.check_member(&s, &{allowed:?}) {{ ::core::result::Result::Ok(()) => ::core::result::Result::Ok(::core::option::Option::Some(s)), ::core::result::Result::Err(e) => ::core::result::Result::Err(e) }}, other => other }}; p.pop(); {rfield} = ::core::option::Option::Some(v?); ::core::result::Result::Ok(()) }}"
            )
            .unwrap();
        } else {
            writeln!(
                out,
                "{indent}{raw_key:?} => {{ p.push_static({raw_key:?}); let v = <::std::string::String as ::exact_app::json::Decode>::decode(r, p); let v = match v {{ ::core::result::Result::Ok(s) => match p.check_member(&s, &{allowed:?}) {{ ::core::result::Result::Ok(()) => ::core::result::Result::Ok(s), ::core::result::Result::Err(e) => ::core::result::Result::Err(e) }}, err => err }}; p.pop(); {rfield} = ::core::option::Option::Some(v?); ::core::result::Result::Ok(()) }}"
            )
            .unwrap();
        }
    } else {
        writeln!(
            out,
            "{indent}{raw_key:?} => {{ {rfield} = ::core::option::Option::Some(r.field::<{rty}>(p, {raw_key:?})?); ::core::result::Result::Ok(()) }}"
        )
        .unwrap();
    }
    Ok(())
}

fn field_default_expr(
    plan: &Plan,
    enums: &EnumIndex<'_>,
    fid: FieldsId,
    fty: TypesId,
) -> Result<Option<String>, String> {
    let Some(def) = plan.default_for(fid) else {
        return Ok(None);
    };
    let text = plan.str(def.literal);
    let optional = plan.type_(fty).kind == TypeKind::Option;
    if def.kind == TypeKind::Option {
        return Ok(Some("::core::option::Option::None".into()));
    }
    let inner_ty = if optional {
        plan.type_(fty).elem.ok_or("option default with no elem")?
    } else {
        fty
    };
    let inner = match def.kind {
        TypeKind::Bool => text.to_owned(),
        TypeKind::Number => {
            let n: f64 = text
                .parse()
                .map_err(|_| format!("invalid number default `{text}`"))?;
            format!("{n:?}_f64")
        }
        TypeKind::String => match resolve_string_enum(plan, enums, inner_ty) {
            Some(en) => format!("{en}::{}", variant_name(text)),
            None => format!("::std::string::String::from({text:?})"),
        },
        TypeKind::List => "::std::vec::Vec::new()".into(),
        _ => return Ok(None),
    };
    Ok(Some(if optional {
        format!("::core::option::Option::Some({inner})")
    } else {
        inner
    }))
}
