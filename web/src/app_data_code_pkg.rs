//! Declared `bytes` field trees for compiled-code package argument decoding on Web (LLP 1279).

use std::collections::BTreeMap;
use std::path::Path;

pub(super) enum BytesShape {
    Bytes,
    Option(Box<BytesShape>),
    List(Box<BytesShape>),
    Record(BTreeMap<String, BytesShape>),
    Other,
}

fn from_schema_ty(
    schema: &exact_module_schema::ModuleSchema,
    ty: &exact_module_schema::TypeRef,
    depth: usize,
) -> BytesShape {
    use exact_module_schema::TypeRef;
    if depth > 16 {
        return BytesShape::Other;
    }
    match ty {
        TypeRef::Bytes { .. } => BytesShape::Bytes,
        TypeRef::Option { inner } => {
            BytesShape::Option(Box::new(from_schema_ty(schema, inner, depth + 1)))
        }
        TypeRef::List { item, .. } => {
            BytesShape::List(Box::new(from_schema_ty(schema, item, depth + 1)))
        }
        TypeRef::Named { name } => schema
            .shapes
            .iter()
            .find(|s| s.name == *name)
            .map(|s| {
                BytesShape::Record(
                    s.fields
                        .iter()
                        .map(|f| {
                            let inner = from_schema_ty(schema, &f.ty, depth + 1);
                            let shape = if f.optional && !matches!(inner, BytesShape::Option(_)) {
                                BytesShape::Option(Box::new(inner))
                            } else {
                                inner
                            };
                            (f.name.clone(), shape)
                        })
                        .collect(),
                )
            })
            .unwrap_or(BytesShape::Other),
        _ => BytesShape::Other,
    }
}

fn from_json_wire(
    shapes: Option<&serde_json::Map<String, serde_json::Value>>,
    wire: &serde_json::Value,
    depth: usize,
) -> BytesShape {
    if depth > 16 {
        return BytesShape::Other;
    }
    match wire.get("kind").and_then(|v| v.as_str()) {
        Some("bytes") => BytesShape::Bytes,
        Some("option") => wire
            .get("inner")
            .map(|w| BytesShape::Option(Box::new(from_json_wire(shapes, w, depth + 1))))
            .unwrap_or(BytesShape::Other),
        Some("list") => wire
            .get("item")
            .map(|w| BytesShape::List(Box::new(from_json_wire(shapes, w, depth + 1))))
            .unwrap_or(BytesShape::Other),
        Some("named") => wire
            .get("name")
            .and_then(|v| v.as_str())
            .and_then(|name| shapes?.get(name)?.as_object())
            .map(|fields| from_json_fields(shapes, fields, depth + 1))
            .unwrap_or(BytesShape::Other),
        _ => BytesShape::Other,
    }
}

fn from_json_fields(
    shapes: Option<&serde_json::Map<String, serde_json::Value>>,
    fields: &serde_json::Map<String, serde_json::Value>,
    depth: usize,
) -> BytesShape {
    let mut map = BTreeMap::new();
    for (name, spec) in fields {
        let Some(wire) = spec.get("wire") else {
            continue;
        };
        let inner = from_json_wire(shapes, wire, depth);
        let opt = spec
            .get("optional")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let shape = if opt && !matches!(inner, BytesShape::Option(_)) {
            BytesShape::Option(Box::new(inner))
        } else {
            inner
        };
        map.insert(name.clone(), shape);
    }
    BytesShape::Record(map)
}

pub(super) fn pkg_args_bytes_shape(
    app: Option<&Path>,
    pkg: &str,
    decl: &str,
) -> Option<BytesShape> {
    if let Some(text) = exact_library_build::codegen_packages::declaration_json(pkg) {
        let json: serde_json::Value = serde_json::from_str(text).ok()?;
        let shapes = json.get("shapes").and_then(|v| v.as_object());
        let opts = json
            .get("operations")
            .and_then(|v| v.as_array())
            .and_then(|ops| {
                ops.iter()
                    .find(|o| o.get("name").and_then(|n| n.as_str()) == Some(decl))
            })
            .and_then(|o| o.get("options"))
            .or_else(|| json.get("streams")?.get(decl)?.get("options"))
            .and_then(|v| v.as_object())?;
        return Some(from_json_fields(shapes, opts, 0));
    }
    let schema = exact_module_schema::local::interface(app?, pkg).ok()?;
    let args = schema
        .operations
        .iter()
        .find(|o| o.name == decl)
        .map(|o| &o.args)
        .or_else(|| {
            schema
                .streams
                .iter()
                .find(|s| s.name == decl)
                .map(|s| &s.args)
        })?;
    let mut map = BTreeMap::new();
    for f in args {
        let inner = from_schema_ty(&schema, &f.ty, 0);
        let shape = if f.optional && !matches!(inner, BytesShape::Option(_)) {
            BytesShape::Option(Box::new(inner))
        } else {
            inner
        };
        map.insert(f.name.clone(), shape);
    }
    Some(BytesShape::Record(map))
}

/// Whether `pkg.decl` requires browser transient user activation on the web.
pub(super) fn pkg_op_requires_activation(app: Option<&Path>, pkg: &str, decl: &str) -> bool {
    if let Some(text) = exact_library_build::codegen_packages::declaration_json(pkg) {
        let Ok(json) = serde_json::from_str::<serde_json::Value>(text) else {
            return false;
        };
        return json
            .get("operations")
            .and_then(|v| v.as_array())
            .and_then(|ops| {
                ops.iter()
                    .find(|o| o.get("name").and_then(|n| n.as_str()) == Some(decl))
            })
            .and_then(|o| o.get("activation"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
    }
    let Some(app) = app else {
        return false;
    };
    let Ok(schema) = exact_module_schema::local::interface(app, pkg) else {
        return false;
    };
    schema
        .operations
        .iter()
        .find(|o| o.name == decl)
        .is_some_and(|o| o.requires_user_activation)
}
