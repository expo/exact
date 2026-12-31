//! Marked lists in the answers of `app.ts` (LLP 1016.005 D6).
use exact_js_api::{CallSignature, EngineConfig, JsEngine};
use exact_js_ibex::{signatures_from_plan, IbexEngine};
use exact_js_ibex_compile::compile_module;
use exact_plan::builder::PlanBuilder;
use exact_plan::{Plan, TypeKind, Value};
use serde_json::Value as Json;
use std::num::NonZeroU32;

/// The plan of the table's Contract, whose sources `app.ts` answers here.
fn plan() -> Plan {
    let mut b = PlanBuilder::new(0, 0);
    let string = b.primitive(TypeKind::String);
    let number = b.primitive(TypeKind::Number);
    let kind = b.string_enum(&["text".into(), "image".into()]);
    let image = b.record("Image", &[("uri", string)]);
    let embed = b.option(image);
    let tags = b.list_with_maximum(string, NonZeroU32::new(3));
    let labels = b.list_with_maximum(string, NonZeroU32::new(3));
    let post = b.record(
        "Post",
        &[
            ("id", string),
            ("kind", kind),
            ("score", number),
            ("embed", embed),
            ("tags", tags),
            ("labels", labels),
        ],
    );
    let feed = b.list_with_maximum(post, NonZeroU32::new(4));
    let cursor = b.option(string);
    let page = b.record("Page", &[("cursor", cursor), ("feed", feed)]);
    for (record, at) in [(post, 4), (page, 1)] {
        let field = b.plan().type_(record).fields.iter().nth(at).unwrap();
        b.skip_invalid(Some(field), None);
    }
    b.source("page", &[string], page);
    let posts = b.source("posts", &[string], feed);
    b.skip_invalid(None, Some(posts));
    b.finish().unwrap()
}

#[test]
fn a_marked_list_leaves_out_the_items_that_do_not_match() {
    let table: Json =
        serde_json::from_str(include_str!("../../../plan/tests/skipped_lists.json")).unwrap();
    let plan = plan();
    let signatures = signatures_from_plan(&plan).unwrap();
    let source = "export function page(text) { return JSON.parse(text); }
        export function posts(text) { return JSON.parse(text); }";
    let module = compile_module("skipped.ts", source).unwrap();
    let mut engine = IbexEngine::new(EngineConfig::default()).unwrap();
    for case in table["cases"].as_array().unwrap() {
        let source = case["source"].as_str().unwrap();
        let signature: &CallSignature = &signatures[source];
        let ty = plan.sources.iter().find(|s| plan.str(s.name) == source);
        let ty = ty.unwrap().ty;
        let mut read = |body: &str| {
            let args = [Value::str(body)];
            let outcome = engine
                .call_stateless(&module, source, &args, Some(signature))
                .ok()?;
            let value = Value::from_bytes(&outcome.value_bytes).unwrap();
            // The host refuses a list over its maximum after the call.
            value
                .conforms(&plan, ty)
                .then_some((value, outcome.console_lines))
        };
        let answer = read(case["answer"].as_str().unwrap());
        let Some(kept) = case["kept"].as_str() else {
            assert!(answer.is_none(), "{}: {answer:?}", case["name"]);
            continue;
        };
        let (value, lines) = answer.unwrap_or_else(|| panic!("refused {}", case["name"]));
        assert_eq!(value, read(kept).unwrap().0, "{}", case["name"]);
        let warnings = case["warnings"].as_array().unwrap();
        assert_eq!(lines.len(), warnings.len(), "{lines:?}");
        for (line, warning) in lines.iter().zip(warnings) {
            let start = format!(
                "[warn] {} left out {} of {} items. The first was item {}: ",
                warning["list"].as_str().unwrap(),
                warning["left_out"],
                warning["of"],
                warning["first"]
            );
            assert!(line.starts_with(&start), "{line}\n{start}");
            let wrong = line.ends_with(" The declared type is probably wrong.");
            assert_eq!(wrong, warning["every"] == true, "{line}");
            assert!(!line.contains("hunter2"), "{line}");
        }
    }
}

/// An exception is the app's own failure, wherever it is thrown.
#[test]
fn an_exception_inside_an_item_fails_the_answer() {
    let plan = plan();
    let signatures = signatures_from_plan(&plan).unwrap();
    let source = "export function posts(text) {
        return [{ get id() { throw new Error(text); } }];
    }";
    let module = compile_module("skipped.ts", source).unwrap();
    let mut engine = IbexEngine::new(EngineConfig::default()).unwrap();
    let args = [Value::str("broken")];
    let outcome = engine.call_stateless(&module, "posts", &args, Some(&signatures["posts"]));
    assert!(outcome.unwrap_err().to_string().contains("broken"));
}
