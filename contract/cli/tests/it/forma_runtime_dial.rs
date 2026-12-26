//! A design with a dial that changes while the app runs (LLP 1172.020 E3):
//! every build refuses it by the dial's name, `contract forma` takes it, and the
//! design server edits its default as any dial's. The server runs on macOS and Linux only.
#![cfg(unix)]

use super::forma_cli::contract as run;
use super::forma_serve::{app, digest, Serve};
use serde_json::json;

const DESIGN: &str = "forma t\n\ndials\n  hue: number = 295  in 0..360  step=1  runtime persist\n\ntheme\n  ui.fill = oklch(0.5 0.1 hue)\n";

#[test]
fn a_build_refuses_the_dial_at_its_line_and_the_design_server_edits_it() {
    let dir = app("runtime-dial", DESIGN);
    std::fs::write(
        dir.join("app.contract"),
        "component App\n  view\n    text \"a\" color=\"ui.fill\"\n",
    )
    .unwrap();
    let error = contract::compile_path(&dir.join("app.contract")).unwrap_err();
    let why = "`hue` changes while the app runs, which no host shows yet. Remove `runtime`";
    assert_eq!(
        (error.id.as_str(), error.span.line, error.message.as_str()),
        ("forma-dial-runtime", 4, why)
    );

    let design = dir.join("app.forma");
    let mut serve = Serve::start(&dir, &[]);
    let files = json!({"app.forma": digest(&design)});
    let ops = |value: &str| json!([{"op": "set-dial", "name": "hue", "value": value}]);
    let (frame, _) = serve.ask(
        json!({"method": "scrub-fold", "open": true, "ops": ops("200"), "files": files, "verify": true}),
    );
    let text = DESIGN.replace("295", "200");
    assert_eq!(frame["ok"]["texts"]["app.forma"], text, "{frame}");
    let write = |value: &str| json!({"method": "transaction", "client": "one", "files": files, "ops": ops(value)});
    let (refused, _) = serve.ask(write("200.5"));
    assert!(refused["ok"].is_null(), "{refused}");
    let (written, _) = serve.ask(write("200"));
    assert!(written["ok"].is_object(), "{written}");
    assert_eq!(std::fs::read_to_string(&design).unwrap(), text);

    // The same design with an ordinary dial builds.
    std::fs::write(&design, text.replace("  runtime persist", "")).unwrap();
    contract::compile_path(&dir.join("app.contract")).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}

/// Admission builds the design, and an app with a component's `params` whole.
#[test]
fn the_check_and_the_intermediate_form_take_the_dial_that_a_build_refuses() {
    let card = "component Card\n  params\n    inset: length = \"4px\"\n  view\n    column padding=\"param.inset\"\n      text \"a\"\n";
    let plain = "component App\n  view\n    text \"a\" color=\"ui.fill\"\n";
    for contract in [plain.to_owned(), format!("{plain}\n{card}")] {
        let dir = app("runtime-dial-check", DESIGN);
        std::fs::write(dir.join("app.contract"), &contract).unwrap();
        let at = dir.to_str().unwrap();
        let (ok, out, err) = run(&["forma", "check", at]);
        assert!(ok && out.contains(": checked"), "{contract}\n{out}{err}");
        let (ok, out, err) = run(&["forma", "ir", at]);
        assert!(ok && out.contains("var(--exact-dial-hue)"), "{out}{err}");

        // What else a build refuses of the design is still refused.
        let design = format!("{DESIGN}  red = #ff0000\n");
        std::fs::write(dir.join("app.forma"), design).unwrap();
        let (ok, _, err) = run(&["forma", "check", at]);
        assert!(!ok && !err.contains("forma-dial-runtime"), "{err}");
        assert!(err.contains("app.forma:8:"), "{err}");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
