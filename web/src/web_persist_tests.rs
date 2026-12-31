use super::*;
use std::io::Write;
use std::process::{Command, Stdio};
#[path = "../../plan/observe/tests/support/cases.rs"]
#[allow(dead_code)]
mod shared;

#[test]
fn persisted_records_match_native_cases() {
    let mut code = include_str!("web-persist-record.js").to_owned();
    code.push_str("\nconst cases=[];\n");
    for case in shared::cases() {
        let (raw, ty) = shared::plan(&case["type"]);
        let plan = Plan::new(&raw);
        let shape = exact_plan_observe::record_shape(&raw, ty);
        let decoder = slot_decoder(&plan, ty, shape.as_deref()).unwrap();
        let text = shared::saved(&case);
        let native = exact_plan_observe::restore(&raw, ty, text.as_bytes());
        let expected = case
            .get("expected_value")
            .or_else(|| case.get("expected").filter(|v| !v.is_null()));
        let expected_js = expected
            .map(|v| v.to_string())
            .unwrap_or_else(|| "undefined".into());
        let native_text = native
            .map(|v| {
                let mut text = String::new();
                exact_plan_observe::encode(&v, &mut text);
                text
            })
            .unwrap_or_else(|| "undefined".into());
        assert_eq!(native_text, expected_js, "{}", case["name"]);
        code.push_str(&format!(
            "cases.push([{},()=>({decoder})({text}),{expected_js}]);\n",
            case["name"]
        ));
    }
    code.push_str("for(const [name,read,want] of cases) { const got=read(); if(JSON.stringify(got)!==JSON.stringify(want)) throw Error(name+': '+JSON.stringify(got)); }\n");
    run(&code, true);
    let positional = code.replace(
        "const i=saved[1].findIndex(f=>f[0]===name);",
        "const i=current[1].findIndex(f=>f[0]===name);",
    );
    assert_ne!(positional, code);
    run(&positional, false);
    let missing = code
        .replace("else if(fallback===undefined) throw 0;", "")
        .replace("return i<0?fallback:", "return i<0?(fallback??0):");
    assert_ne!(missing, code);
    run(&missing, false);
}

fn run(code: &str, passes: bool) {
    let mut child = Command::new("bun")
        .args(["run", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(code.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success() == passes,
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn pages_without_persisted_records_keep_the_scalar_reader() {
    let (raw, ty) = shared::plan(&serde_json::json!("n"));
    let plan = Plan::new(&raw);
    assert_eq!(
        slot_decoder(&plan, ty, None).unwrap(),
        "(v=>Number.isFinite(v)?v:undefined)"
    );
    let script = runtime(&plan, &[(0, 0)], &Census::default()).unwrap();
    assert!(!script.contains("persistRecord"));
    assert!(!script.contains("function shape"));
}
