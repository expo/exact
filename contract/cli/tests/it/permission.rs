//! `send answer = requestPermission("accelerometer", "world")` (LLP 1183.000 F5).
use std::path::Path;

const APP: &str = r#"type Page = { platform: string }
component App:
  resource page = exactPage() as shape Page
  mutation answer as shape string
  action ask:
    send answer = requestPermission("accelerometer", "world")
  view:
    column:
      canvas surface=world() width=80 height=48
      button "Shake" press=ask
      text answer ?? page.platform
"#;
const ASK: &str = r#"requestPermission("accelerometer", "world")"#;

fn sources(plan: &exact_plan::Plan) -> Vec<&str> {
    plan.sources.iter().map(|s| plan.str(s.name)).collect()
}

#[test]
fn a_mutation_asks_for_the_motion_of_a_canvas_by_literals() {
    let plan = contract::compile(APP).unwrap();
    assert!(sources(&plan).contains(&exact_plan::PERMISSION_SEND));
    for (old, new, part) in [
        (r#", "world")"#, ")", "as literals"),
        (r#""world")"#, "page.platform)", "as literals"),
        (r#", "world")"#, r#", "world", "read")"#, "as literals"),
        (
            "answer as shape string",
            "answer as shape bool",
            "`\"unavailable\"`",
        ),
    ] {
        let error = contract::compile(&APP.replace(old, new)).unwrap_err();
        assert_eq!(error.id, "type-permission-argument", "{new}: {error}");
        assert!(error.message.contains(part), "{new}: {error}");
    }
    let error = contract::compile(&APP.replace(r#""world")"#, r#""moon")"#)).unwrap_err();
    assert!(error.message.contains("moon"), "{error}");
}

/// The command for a picked file, and an app's own function, share the name.
#[test]
fn the_other_calls_of_that_name_keep_their_meaning() {
    let file = r#"requestPermission("asked", "doc:/1/notes.md", "read")"#;
    let statement = APP.replace(&format!("send answer = {ASK}"), file);
    let statement = statement.replace("text answer", "text id=\"asked\" answer");
    let plan = contract::compile(&statement).unwrap();
    assert!(!sources(&plan).contains(&exact_plan::PERMISSION_SEND));

    let own = APP.replace(ASK, r#"requestPermission("camera")"#);
    assert!(sources(&contract::compile(&own).unwrap()).contains(&"requestPermission"));
    let declared = format!(
        "source requestPermission(what: string, name: string) -> string:\n  url \"https://api.example.com/{{what}}/{{name}}\"\n{APP}"
    );
    let plan = contract::compile(&declared).unwrap();
    assert!(!sources(&plan).contains(&exact_plan::PERMISSION_SEND));
}

#[test]
fn a_host_that_does_not_ask_refuses_the_send_where_it_can_run() {
    let path = Path::new("app.contract");
    let refused = |source: &str, host: &str| {
        let (plan, map) = contract::compile_path_source_mapped(path, source).unwrap();
        let errors = contract::check_plan_target(&plan, host, Some(&map), path);
        let mut errors = errors.err().unwrap_or_default();
        errors.retain(|e| e.id == "permission-target");
        errors
    };
    let send = format!("    send answer = {ASK}");
    let guarded = format!("    if page.platform == \"web\":\n  {send}");
    let guarded = APP.replace(&send, &guarded);
    assert!(refused(APP, "web").is_empty());
    for host in ["ios", "macos", "android", "linux", "windows"] {
        let errors = refused(APP, host);
        let [error] = &errors[..] else {
            panic!("{host}: {errors:?}");
        };
        assert_eq!(error.span.line, 6);
        assert!(error.message.contains(host) && error.message.contains("`platform`"));
        assert!(refused(&guarded, host).is_empty(), "{host}");
    }
}
