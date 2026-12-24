use super::recorded::byte_failures;
use super::{generate, json, recorded, routes, Value};
pub fn observations() -> Vec<Value> {
    [generate::NOTES, generate::FIXTURE, generate::GATES].into_iter().map(|subject| {
        let dir = tempfile::tempdir().unwrap();
        let r = exact_static_web::build(&exact_static_web::Build {
            app: generate::root().join(subject), out: dir.path().join("site"),
            development: false, fragment: None,
        });
        if subject==generate::NOTES && r.exit_code==0 {
            let limits:Vec<Value>=serde_json::from_value(recorded::json("notes-bytes")).unwrap();
            let growth=byte_failures(&without_digest(&dir.path().join("site"),&r.result["files"]),&limits);assert!(growth.is_empty(),"{}",growth.join("\n"));
        }
        if subject == generate::FIXTURE && r.exit_code == 0 {
            let limits: Vec<Value> = serde_json::from_value(recorded::json("routes-bytes")).unwrap();
            let growth=byte_failures(r.result["files"].as_array().unwrap(),&limits);assert!(growth.is_empty(),"{}",growth.join("\n"));
            let probes: Vec<Value> = serde_json::from_value(recorded::json("routes-awaited")).unwrap();
            let mut findings=vec![];
            for probe in probes.iter().find(|p|p["check"]==format!("routes-behaviour/{subject}")).unwrap()["awaits"].as_array().unwrap() {
                let op=probe["op"].as_str().unwrap();
                let p=routes::trace(&generate::case("awaited",subject,"/items/a",json!([{"op":op}]),&[]));
                if p["unavailable"] == format!("unimplemented product operation {op}") {
                    findings.push(json!({"id":"web.routes-awaited","message":if op=="click" {"link awaits an engine navigation input".to_owned()} else {format!("page lifecycle {op} awaits comparison")}}));
                } else { assert!(p["unavailable"].is_null(),"unexpected reference failure: {}",p["unavailable"]); }
            }
            json!({"check":format!("routes-behaviour/{subject}"),"exit":i32::from(!findings.is_empty()),"findings":findings})
        } else {
            json!({"check":format!("routes-publication/{subject}"),"exit":r.exit_code,"findings":r.findings})
        }
    }).collect()
}
/// Leaves out the plan digest in the key of saved replies, and calls the module that holds it
/// `kept`. Both change with every plan format, and move the Brotli size of an equal page.
fn without_digest(site: &std::path::Path, files: &Value) -> Vec<Value> {
    let rows = files.as_array().unwrap().iter();
    let name = |row: &Value| row["file"].as_str().unwrap().to_owned();
    let read = |row| std::fs::read_to_string(site.join(name(row))).unwrap();
    let key = "KEPT_PRE='exact:kept:v1:";
    let module = name(rows.clone().find(|row| read(row).contains(key)).unwrap());
    let module = &module["regions/".len()..module.len() - ".js".len()];
    rows.map(|row| {
        let mut text = read(row).replace(module, "kept");
        if let Some(at) = text.find(key) {
            text.replace_range(at + key.len()..at + key.len() + 12, "");
        }
        let brotli = super::script_brotli(&text);
        json!({"file":name(row).replace(module, "kept"),"raw":text.len(),"brotli":brotli})
    })
    .collect()
}
pub fn validate(rows: &[Value], results: &[Value]) -> Vec<String> {
    let mut failures = vec![];
    for r in results {
        let matches: Vec<_> = rows.iter().filter(|w| w["check"] == r["check"]).collect();
        let ds = r["findings"].as_array().unwrap();
        if matches.is_empty() {
            if r["exit"] != 0 {
                failures.push(format!("{}: unlisted refusal {ds:?}", r["check"]));
            }
        } else if matches[0]["awaits"].is_array() {
            let expected = matches[0]["awaits"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| json!({"id":"web.routes-awaited","message":p["reason"]}))
                .collect::<Vec<_>>();
            if matches.len() != 1 || ds != &expected {
                failures.push(format!(
                    "{}: awaited dimension changed or passed: {ds:?}",
                    r["check"]
                ));
            }
        } else if matches.len() != 1
            || r["exit"] == 0
            || ds.len() != 1
            || ds[0]["id"] != matches[0]["id"]
            || ds[0]["message"] != matches[0]["reason"]
        {
            failures.push(format!(
                "{}: awaited refusal changed or passed: {ds:?}",
                r["check"]
            ));
        }
    }
    for w in rows {
        if !results.iter().any(|r| r["check"] == w["check"]) {
            failures.push(format!("{}: stale awaited check", w["check"]));
        }
    }
    failures
}
#[test]
fn seeded_routes_awaited_stale_missing_and_wrong_reason() {
    let rows: Vec<Value> = serde_json::from_value(recorded::json("routes-awaited")).unwrap();
    let results = observations();
    assert!(validate(&rows, &results).is_empty());
    for seed in [
        "partial passing",
        "stale",
        "missing",
        "wrong reason",
        "passing",
    ] {
        let mut mutant = rows.clone();
        let mut actual = results.clone();
        match seed {
            "partial passing" => {
                actual[1]["findings"].as_array_mut().unwrap().remove(0);
            }
            "stale" => mutant.push(
                json!({"check":"removed-check","id":"web.static-required","reason":"removed"}),
            ),
            "missing" => {
                mutant.remove(0);
            }
            "wrong reason" => mutant[0]["awaits"][0]["reason"] = json!("another refusal"),
            _ => {
                actual[1]["exit"] = json!(0);
                actual[1]["findings"] = json!([]);
            }
        }
        assert!(!validate(&mutant, &actual).is_empty(), "{seed}");
        println!("awaited seed refused: {seed}");
    }
}
#[test]
fn seeded_routes_growth_shows_without_the_digest() {
    let site = tempfile::tempdir().unwrap();
    std::fs::create_dir(site.path().join("regions")).unwrap();
    let measure = |module: &str, digest: &str, more: &str| {
        let file = format!("regions/{module}.js");
        let script = format!("const KEPT_PRE='exact:kept:v1:{digest}:';{more}");
        std::fs::write(site.path().join(&file), script).unwrap();
        std::fs::write(site.path().join("index.html"), &file).unwrap();
        without_digest(site.path(), &json!([{"file":file},{"file":"index.html"}]))
    };
    let limits = measure("Qx7", "0123456789ab", "");
    assert_eq!(measure("fJ2", "ba9876543210", ""), limits);
    assert!(!byte_failures(&measure("fJ2", "ba9876543210", ";"), &limits).is_empty());
}
#[test]
fn seeded_routes_document_byte_growth_is_refused() {
    for name in ["routes-bytes", "notes-bytes"] {
        let limits: Vec<Value> = serde_json::from_value(recorded::json(name)).unwrap();
        assert!(byte_failures(&limits, &limits).is_empty());
        let mut shrink = limits.clone();
        shrink[0]["raw"] = json!(0);
        assert!(byte_failures(&shrink, &limits).is_empty());
        for i in 0..limits.len() {
            let mut files = limits.clone();
            for k in ["raw", "brotli"] {
                files[i][k] = json!(files[i][k].as_u64().unwrap() + 1);
            }
            assert_eq!(byte_failures(&files, &limits).len(), 2);
        }
    }
}
