//! The cost file describes only the plan chosen for publication (LLP 1243.002 D4).
use super::diagnostics::{diagnostics, App};
use serde_json::Value;
use std::{fs, process::Command};

fn rows(app: &App) -> Vec<Value> {
    let text = fs::read_to_string(app.0.join("costs.jsonl")).unwrap();
    let rows: Vec<Value> = text
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(rows[0]["version"], 1);
    assert_eq!(rows.last().unwrap()["kind"], "total");
    rows
}

fn row<'a>(rows: &'a [Value], kind: &str, name: &str) -> &'a Value {
    let mut matches = rows
        .iter()
        .filter(|r| r["kind"] == kind && r["name"] == name);
    let first = matches
        .next()
        .unwrap_or_else(|| panic!("missing {kind} {name} in {rows:?}"));
    assert_eq!(matches.next(), None);
    first
}

#[test]
fn costs_follow_the_chosen_plan_and_the_blocking_child() {
    let app = App::new();
    let source = r#"component App:
  provide:
    accent = "blue"
  view:
    column:
      Wrap(active=true):
        Box(pad="8px")
        Box(pad="12px")
        Scope(tag="x")
        Scope(tag="y")
component Wrap(active: bool):
  slot
  view:
    if active:
      column padding=4:
        children
    else:
      column padding=8:
        children
component Box(pad: string):
  view:
    column padding=pad:
      text "ok"
component Scope(tag: string):
  provide:
    accent = tag
  view:
    Mid()
component Mid:
  view:
    Leaf()
component Leaf:
  inject:
    accent: string
  view:
    text accent
"#;
    for (provider, reason) in [
        ("accent", "local-provider"),
        ("other", "provider-not-state"),
    ] {
        app.write(
            "app.contract",
            &source.replace("accent = tag", &format!("{provider} = tag")),
        );
        let mut args = vec![
            "app.contract",
            "--target",
            "web",
            "--json",
            "--map",
            "-o",
            "a.plan",
        ];
        let plain = app.run(&args);
        assert!(diagnostics(&plain, 0).is_empty());
        let plan = fs::read(app.0.join("a.plan")).unwrap();
        args.extend(["--costs", "costs.jsonl"]);
        let built = app.run(&args);
        assert!(diagnostics(&built, 0).is_empty());
        assert_eq!(fs::read(app.0.join("a.plan")).unwrap(), plan);
        let rows = rows(&app);
        let mid = row(&rows, "component", "Mid");
        assert_eq!(mid["copied"], 2);
        assert_eq!(mid["reason"], "nested-dag-pruned");
        assert_eq!(row(&rows, "size", "Mid")["bytes"], 0);
        let child = &mid["blocker"];
        assert_eq!(child["name"], "Leaf");
        assert_eq!(child["line"], 31);
        assert_eq!(child["reason"], reason);
        assert_eq!(child["input"]["name"], "accent");
        assert_eq!(child["input"]["line"], 34);
        assert_eq!(row(&rows, "call", "Mid")["copied"], 2);
        let style = &row(&rows, "component", "Box")["blocker"];
        assert_eq!(style["name"], "padding");
        assert_eq!(style["argument"], "pad");
        assert_eq!(style["line"], 22);
        let first = rows
            .iter()
            .find(|r| r["kind"] == "call" && r["line"] == 7)
            .unwrap();
        assert_eq!(first["argument"]["name"], "pad");
        assert_eq!(first["argument"]["line"], 7);
        let scope = &row(&rows, "component", "Scope")["blocker"];
        assert_eq!(scope["name"], provider);
        assert_eq!(scope["line"], 26);
        assert_eq!(row(&rows, "component", "Leaf")["shared"], 2);
        let leaf = row(&rows, "size", "Leaf");
        assert_eq!(leaf["body"], "shared");
        assert_eq!(leaf["nodes"], 1);
        assert!(leaf["bytes"].as_u64().unwrap() > 0);
        assert_eq!(row(&rows, "size", "Box")["nodes"], 4);
        let total = rows.last().unwrap();
        assert_eq!(total["bytes"], plan.len());
        assert_eq!(
            total["nodes"],
            exact_plan::Plan::decode(&plan).unwrap().nodes.len()
        );
        for field in ["nodes", "bytes"] {
            let sum: u64 = rows[..rows.len() - 1]
                .iter()
                .filter_map(|r| r[field].as_u64())
                .sum();
            assert_eq!(sum, total[field]);
        }
    }
}

#[test]
fn check_costs_locate_an_import_and_keep_json_separate() {
    let app = App::new();
    app.write(
        "app.contract",
        "use Card from \"./card.contract\"\ncomponent App:\n  view:\n    Card()\n",
    );
    app.write(
        "card.contract",
        "component Card:\n  view:\n    text \"ok\"\n",
    );
    let check = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_contract"))
            .current_dir(&app.0)
            .args(["check", "app.contract", "--json"])
            .args(args)
            .output()
            .unwrap()
    };
    let plain = check(&[]);
    assert!(plain.status.success(), "{plain:?}");
    let with = check(&["--costs", "costs.jsonl"]);
    assert!(with.status.success(), "{with:?}");
    assert_eq!(plain.stdout, with.stdout);
    assert!(with.stderr.is_empty());
    let rows = rows(&app);
    let card = row(&rows, "component", "Card");
    assert_eq!(card["file"], "card.contract");
    assert_eq!(card["line"], 1);
    let call = row(&rows, "call", "Card");
    assert_eq!(call["file"], "app.contract");
    assert_eq!(call["line"], 4);
    assert_eq!(call["decision"], "copied");
    assert!(!check(&["--costs", "--json"]).status.success());
    assert!(!check(&["--costs", "app.contract"]).status.success());
    assert!(check(&[]).status.success());
}

#[test]
fn a_lowering_refusal_leaves_only_the_new_admission() {
    let app = App::new();
    let source = "component App:\n  view:\n    column:\n      Card()\n      Card()\ncomponent Card:\n  view:\n    text \"Hi\" width=8\n";
    let run = || {
        app.run(&[
            "app.contract",
            "--target",
            "web",
            "--json",
            "--errors-only",
            "--costs",
            "costs.jsonl",
        ])
    };
    app.write("app.contract", source);
    assert!(diagnostics(&run(), 0).is_empty());
    rows(&app);
    app.write(
        "app.contract",
        &source.replace("8", "\"oops\"").replace("Card", "Broken"),
    );
    assert_eq!(diagnostics(&run(), 1)[0]["id"], "lower-attr-value");
    let text = fs::read_to_string(app.0.join("costs.jsonl")).unwrap();
    let partial: Vec<Value> = text
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(partial[0]["version"], 1);
    assert_eq!(row(&partial, "component", "Broken")["shared"], 2);
    assert_eq!(partial.last().unwrap()["kind"], "call");
    assert_eq!(partial.len(), 5);
    app.write("app.contract", "bad\n");
    assert_eq!(
        diagnostics(&run(), 1)[0]["id"],
        "syntax-expected-declaration"
    );
    let header = fs::read_to_string(app.0.join("costs.jsonl")).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&header).unwrap(), partial[0]);
}

#[test]
fn a_call_in_another_placement_can_be_the_only_copy() {
    let app = App::new();
    app.write(
        "app.contract",
        r#"component App:
  view:
    column:
      Card()
      Card()
      column id="test" popover="manual":
        Card()
component Card:
  view:
    text "Hi"
"#,
    );
    let out = app.run(&[
        "app.contract",
        "--target",
        "web",
        "--json",
        "--costs",
        "costs.jsonl",
    ]);
    assert!(diagnostics(&out, 0).is_empty());
    let rows = rows(&app);
    let card = row(&rows, "component", "Card");
    assert_eq!(card["decision"], "mixed");
    assert_eq!(card["shared"], 2);
    assert_eq!(card["copied"], 1);
    let copy = rows
        .iter()
        .find(|r| r["kind"] == "call" && r["copied"] == 1)
        .unwrap();
    assert_eq!(copy["line"], 7);
    assert_eq!(copy["reason"], "insufficient-context-uses");
    for body in ["copied", "shared"] {
        let size = rows
            .iter()
            .find(|r| r["kind"] == "size" && r["body"] == body)
            .unwrap();
        assert_eq!(size["nodes"], 1);
    }
}
