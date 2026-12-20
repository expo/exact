use super::*;
use serde_json::json;

const APP: &str = r#"routes nav:
  home "/"
component App:
  resource a = count() as shape number else empty()
  view:
    text `${a}`
"#;

fn findings(dir: &Path, args: &[&str]) -> Vec<String> {
    let args = args.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    exact_cli::run(&args, dir)
        .findings
        .into_iter()
        .map(|d| d.message)
        .collect()
}

fn refused(dir: &Path, host: &str, reason: &str) {
    let check = findings(dir, &["check", host]);
    let build = findings(dir, &["build", host, "--plan"]);
    assert!(
        check
            .iter()
            .any(|s| s.contains(reason) && build.contains(s)),
        "{host} expected {reason:?}, check {check:?}, build {build:?}"
    );
}

#[test]
fn seeded_data_actor_admission() {
    let root = TempDir::new().unwrap();
    let dir = root.path();
    let write = |path: &str, text: &str| fs::write(dir.join(path), text).unwrap();
    let manifest = |actor: serde_json::Value| {
        write(
            "app.json",
            &json!({
                "name": "Counter", "app":{"id":"com.example.counter","name":"Counter"},
                "dataActor": actor
            })
            .to_string(),
        )
    };
    write("app.contract", APP);
    write("app.ts", "export function count() { return 1 }");
    let actor = json!({"scope":"session-login","sources":["count"]});
    for bad in [
        json!({"scope":"session","sources":["count"]}),
        json!({"scope":"session-login","sources":[]}),
        json!({"scope":"session-login","sources":["count","other"]}),
        json!({"scope":"session-login","sources":["count","count"]}),
        json!({"scope":"session-login","sources":["missing"]}),
    ] {
        manifest(bad);
        refused(dir, "ios", "dataActor");
    }
    manifest(actor.clone());
    for host in ["android", "web"] {
        refused(dir, host, "standalone");
    }
    write(
        "app.contract",
        &APP.replace("home \"/\"", "home \"/\" render=build"),
    );
    refused(dir, "ios", "render=build");
    write(
        "app.contract",
        &APP.replace(
            "component App:",
            "source count() -> number:\n  url \"https://example.org/\"\ncomponent App:",
        ),
    );
    refused(dir, "ios", "app source");
    fs::create_dir_all(dir.join("modules/localdata")).unwrap();
    write(
        "modules/localdata/module.contract",
        "module:\n  stream count: number latest-value\n",
    );
    write(
        "app.json",
        &json!({
            "name":"Counter", "app":{"id":"com.example.counter","name":"Counter"},
            "packages":["local/localdata"],"dataActor":actor
        })
        .to_string(),
    );
    write(
        "app.contract",
        &format!("use count from \"local/localdata\"\n{APP}"),
    );
    refused(dir, "ios", "app source");
    manifest(actor.clone());
    write("app.contract", APP);
    fs::remove_file(dir.join("app.ts")).unwrap();
    write("app.ibc", "stale");
    refused(dir, "ios", "app.ts");
    write("app.ts", "export function count() { return 1 }");
    let resident =
        exact_apple_tool::build::resident::Resident::preflight("actor", dir).unwrap_err();
    assert!(resident.outcome().findings[0]
        .message
        .contains("standalone"));
    write("app.json", &json!({
        "name":"Counter", "app":{"id":"com.example.counter","name":"Counter"},
        "dataActor":actor, "background_tasks":[{"id":"counter","kind":"refresh","handler":"count"}]
    }).to_string());
    write("app.contract", &APP.replace("shape number", "shape string"));
    write("app.ts", "export function count() { return 'ready' }");
    refused(dir, "ios", "separate background handler");
    write("app.ts", "export function count() { return 1 }");
    let account = include_str!("../../../contract/tests/fixtures/account/app.contract");
    let mut config: serde_json::Value = serde_json::from_str(include_str!(
        "../../../contract/tests/fixtures/account/app.json"
    ))
    .unwrap();
    config["dataActor"] = actor.clone();
    write("app.json", &config.to_string());
    write(
        "app.contract",
        &account.replace(
            "  resource account",
            "  resource a = count() as shape number else empty()\n  resource account",
        ),
    );
    refused(dir, "ios", "standalone");
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    manifest(actor);
    write("app.contract", APP);
    for host in ["ios", "macos"] {
        assert_eq!(findings(dir, &["check", host]), Vec::<String>::new());
        let release = findings(dir, &["build", host, "--release", "--plan"]);
        assert!(
            release.iter().any(|s| s.contains("development build")),
            "{release:?}"
        );
    }
    let stamped = findings(dir, &["build", "ios", "--plan"]);
    assert!(
        stamped.iter().any(|s| s.contains("standalone")),
        "{stamped:?}"
    );
    write("app.ts", "export function other() { return 1 }");
    refused(dir, "ios", "count");
    assert!(findings(dir, &["check"])
        .iter()
        .any(|s| s.contains("count")));
    for expr in [
        "fetch('/')",
        "new WebSocket('/')",
        "new EventSource('/')",
        "setTimeout(()=>1,0)",
        "setInterval(()=>1,0)",
        "clearTimeout(0)",
        "clearInterval(0)",
    ] {
        write(
            "app.ts",
            &format!("export function count() {{ {expr}; return 1 }}"),
        );
        refused(
            dir,
            "ios",
            expr.trim_start_matches("new ").split('(').next().unwrap(),
        );
    }
}
