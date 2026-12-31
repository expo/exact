use exact_plan::{builder::PlanBuilder, Plan, TypeKind, TypesId};
use serde_json::Value as Json;

pub fn cases() -> Vec<Json> {
    serde_json::from_str(include_str!("../persist.json")).unwrap()
}

pub fn plan(spec: &Json) -> (Plan, TypesId) {
    fn ty(b: &mut PlanBuilder, spec: &Json) -> TypesId {
        if let Some(kind) = spec.as_str() {
            return b.primitive(match kind {
                "n" => TypeKind::Number,
                "s" => TypeKind::String,
                "b" => TypeKind::Bool,
                _ => panic!("unknown scalar"),
            });
        }
        if let Some(fields) = spec.get("record").and_then(Json::as_array) {
            let fields: Vec<_> = fields
                .iter()
                .map(|f| (f[0].as_str().unwrap(), ty(b, &f[1])))
                .collect();
            let id = b.record("Cart", &fields);
            let ids = b.plan().type_(id).fields;
            for (id, field) in ids.iter().zip(spec["record"].as_array().unwrap()) {
                if let Some(value) = field.get(2) {
                    let (kind, text) = match value {
                        Json::Null => (TypeKind::Option, String::new()),
                        Json::Bool(v) => (TypeKind::Bool, v.to_string()),
                        Json::Number(v) => (TypeKind::Number, v.to_string()),
                        Json::String(v) => (TypeKind::String, v.clone()),
                        Json::Array(v) if v.is_empty() => (TypeKind::List, String::new()),
                        _ => panic!("unknown default"),
                    };
                    b.field_default(id, kind, &text);
                }
            }
            return id;
        }
        if let Some(inner) = spec.get("option") {
            let inner = ty(b, inner);
            return b.option(inner);
        }
        if let Some(inner) = spec.get("list") {
            let inner = ty(b, inner);
            return b.list_with_maximum(
                inner,
                spec["max"]
                    .as_u64()
                    .and_then(|n| std::num::NonZeroU32::new(n as u32)),
            );
        }
        let variants = spec["enum"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        b.string_enum(&variants)
    }
    let mut builder = PlanBuilder::new(1, 1);
    let id = ty(&mut builder, spec);
    let init = builder.constant(&exact_plan::Value::Unit);
    let slot = builder.slot(spec["name"].as_str().unwrap_or("cart"), id, init);
    builder.set_slot_persist(slot, spec["persist"].as_bool().unwrap_or(true));
    (builder.finish().unwrap(), id)
}

pub fn publications() -> Vec<(&'static str, Json, Json, bool)> {
    let spec = |fields| serde_json::json!({"record":fields});
    let id = serde_json::json!(["id", "n"]);
    let required = serde_json::json!(["rating", "n"]);
    let default = serde_json::json!(["rating", "n", 4]);
    vec![
        (
            "default added",
            spec(vec![id.clone()]),
            spec(vec![id.clone(), default.clone()]),
            true,
        ),
        (
            "default removed",
            spec(vec![id.clone(), default.clone()]),
            spec(vec![id.clone()]),
            true,
        ),
        (
            "required added",
            spec(vec![id.clone()]),
            spec(vec![id.clone(), required.clone()]),
            false,
        ),
        (
            "required removed",
            spec(vec![id.clone(), required]),
            spec(vec![id.clone()]),
            false,
        ),
        (
            "reorder",
            spec(vec![id.clone(), default.clone()]),
            spec(vec![default, id.clone()]),
            true,
        ),
        (
            "kind",
            spec(vec![id.clone()]),
            spec(vec![serde_json::json!(["id", "s"])]),
            false,
        ),
        (
            "enum grows",
            spec(vec![serde_json::json!(["id",{"enum":["a"]}])]),
            spec(vec![serde_json::json!(["id",{"enum":["a","b"]}])]),
            false,
        ),
        (
            "choice grows",
            serde_json::json!({"enum":["a"]}),
            serde_json::json!({"enum":["a","b"]}),
            true,
        ),
        (
            "list maximum",
            spec(vec![serde_json::json!(["id",{"list":"n","max":2}])]),
            spec(vec![serde_json::json!(["id",{"list":"n","max":3}])]),
            false,
        ),
        (
            "option added",
            spec(vec![id.clone()]),
            spec(vec![id.clone(), serde_json::json!(["note",{"option":"s"}])]),
            true,
        ),
        (
            "list added",
            spec(vec![id.clone()]),
            spec(vec![id.clone(), serde_json::json!(["tags",{"list":"s"}])]),
            true,
        ),
        (
            "plain choice grows",
            serde_json::json!({"enum":["a"]}),
            serde_json::json!({"enum":["a","b"]}),
            true,
        ),
        (
            "plain choice shrinks",
            serde_json::json!({"enum":["a","b"]}),
            serde_json::json!({"enum":["a"]}),
            false,
        ),
        (
            "optional choice grows",
            serde_json::json!({"option":{"enum":["a"]}}),
            serde_json::json!({"option":{"enum":["a","b"]}}),
            false,
        ),
        (
            "state removed",
            spec(vec![id.clone()]),
            serde_json::json!({"record":[["id","s"]],"persist":false}),
            true,
        ),
        (
            "state added",
            serde_json::json!({"record":[["id","s"]],"persist":false}),
            spec(vec![id.clone()]),
            true,
        ),
        (
            "new state name",
            spec(vec![id.clone()]),
            serde_json::json!({"record":[["id","s"]],"name":"basket"}),
            true,
        ),
        (
            "nested default",
            spec(vec![
                serde_json::json!(["items",{"list":{"record":[["id","n"]]}}]),
            ]),
            spec(vec![
                serde_json::json!(["items",{"list":{"record":[["id","n"],["rating","n",4]]}}]),
            ]),
            true,
        ),
        (
            "nested required",
            spec(vec![
                serde_json::json!(["items",{"list":{"record":[["id","n"]]}}]),
            ]),
            spec(vec![
                serde_json::json!(["items",{"list":{"record":[["id","n"],["rating","n"]]}}]),
            ]),
            false,
        ),
    ]
}

pub fn saved(case: &Json) -> String {
    let mut value = vec![case["shape"].clone(), case["value"].clone()];
    if let Some(extra) = case.get("extra") {
        value.push(extra.clone());
    }
    serde_json::to_string(&value).unwrap()
}
