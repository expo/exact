#[test]
fn compiled_package_calls_keep_their_full_records_without_contract_calls() {
    use exact_module_schema::local;
    let app = crate::diagnostics::App::new();
    app.write("app.json", r#"{"app":{"id":"test.notify","name":"Reminders"},"packages":["@exact/notifications","@exact/clipboard"],"grants":["notifications.deliver","clipboard.write"]}"#);
    app.write(
        "app.rs",
        "use exact_packages::notifications::schedule_local;
use exact_packages::clipboard::write_text;
",
    );
    let entry = app.write(
        "app.contract",
        "component App:
  resource val = remind() as shape string
  view:
    text val
",
    );
    let plan = contract::compile_path(&entry).unwrap();
    for (op, width) in [("scheduleLocal", 11), ("writeText", 4)] {
        let row = plan
            .modules
            .iter()
            .find(|m| plan.str(m.declared) == op)
            .unwrap();
        let param = plan.source(row.source).params.iter().next().unwrap();
        let ty = plan.source_params[param.0 as usize].ty;
        assert_eq!(plan.types[ty.0 as usize].fields.len, width, "{op}");
    }
    assert!(local::routed_reminders(&plan));
    assert!(local::timed_reminders(&plan));
}

#[test]
fn a_compiled_module_uses_the_library_source_and_keeps_its_declared_types() {
    let app = crate::diagnostics::App::new();
    app.write(
        "app.json",
        r#"{"app":{"id":"test.cards","name":"Cards"},"packages":["local/cards"]}"#,
    );
    app.write(
        "modules/cards/module.contract",
        "type Card = { title: string }\nmodule:\n  read lookup(query: string) -> Card\n",
    );
    app.write(
        "modules/cards/app.rs",
        "exact_app::export!(Cards: lookup);\n",
    );
    let entry = app.write("app.contract", "use lookup, Card from \"local/cards\"\ntype CardRow = { id: number }\ncomponent App:\n  resource card = lookup(query=\"abc\") as shape Card\n  view:\n    text card.title\n");
    let plan = contract::compile_path(&entry).unwrap();
    assert!(
        plan.modules.is_empty(),
        "a library call must not open a platform provider"
    );
    for host in ["ios", "android", "web"] {
        contract::compile_path_for_build(&entry, Default::default(), Some(host)).unwrap();
    }
    let plans = contract::app_code_plans(&app.0, Some(&plan), None).unwrap();
    let generated = exact_library_build::codegen::types_source(&app.0, &plans).unwrap();
    assert!(!generated.contains("pub id: f64"));
    assert!(generated.contains("struct LookupOptions"));
    assert!(generated.contains("struct Card"));
    assert_eq!(exact_library_build::sources(&app.0).unwrap(), ["lookup"]);
}

#[test]
fn two_rust_providers_link_beside_the_apps_own_library() {
    let app = crate::diagnostics::App::new();
    app.write(
        "app.json",
        r#"{"app":{"id":"test.cards","name":"Cards"},"packages":["local/deck","local/score"]}"#,
    );
    app.write("app.rs", "exact_app::export!(App: player);\n");
    for (name, fun) in [("deck", "deal"), ("score", "points"), ("unused", "unused")] {
        app.write(
            &format!("modules/{name}/module.contract"),
            &format!("module:\n  read {fun}() -> number\n"),
        );
        app.write(
            &format!("modules/{name}/app.rs"),
            &format!("exact_app::export!(Provider: {fun});\n"),
        );
    }
    assert_eq!(
        exact_library_build::sources(&app.0).unwrap(),
        ["player", "deal", "points"]
    );
}

#[test]
fn a_provider_keeps_the_declared_stream_capacity() {
    let app = crate::diagnostics::App::new();
    app.write(
        "app.json",
        r#"{"app":{"id":"test.counter","name":"Counter"},"packages":["local/counter"]}"#,
    );
    app.write(
        "modules/counter/module.contract",
        "module:\n  stream ticks: number lossless(3)\n",
    );
    app.write("modules/counter/app.rs", "exact_app::export!(Counter: ticks);\nimpl Counter { async fn ticks(&self, out: EveryStream<f64>) {} }");
    let entry = app.write("app.contract", "use ticks from \"local/counter\"\ncomponent App:\n  resource tick = ticks() as shape number\n  view:\n    text `${tick}`\n");
    let plan = contract::compile_path(&entry).unwrap();
    let plans = contract::app_code_plans(&app.0, Some(&plan), None).unwrap();
    let generated = exact_library_build::codegen::types_source(&app.0, &plans).unwrap();
    assert!(generated.contains("open_with_capacity(3)"));

    app.write("modules/counter/app.rs", "exact_app::export!(Counter: ticks);\nimpl Counter { async fn ticks(&self, out: Stream<f64>) {} }");
    let why = exact_library_build::codegen::types_source(&app.0, &plans).unwrap_err();
    assert!(
        why.contains("ticks") && why.contains("EveryStream"),
        "{why}"
    );
}

#[test]
fn a_module_must_answer_its_own_operations() {
    let app = crate::diagnostics::App::new();
    app.write(
        "app.json",
        r#"{"app":{"id":"test.cards","name":"Cards"},"packages":["local/deck","local/score"]}"#,
    );
    for (name, operation, wrong) in [("deck", "deal", "points"), ("score", "points", "deal")] {
        app.write(
            &format!("modules/{name}/module.contract"),
            &format!("module:\n  read {operation}() -> number\n"),
        );
        app.write(
            &format!("modules/{name}/app.rs"),
            &format!("exact_app::export!(Provider: {wrong});\n"),
        );
    }
    app.write(
        "app.contract",
        "use deal from \"local/deck\"\ncomponent App:\n  resource card = deal() as shape number\n  view:\n    text card\n",
    );
    let why = contract::app_code_plans(&app.0, None, None)
        .err()
        .expect("providers exchanged");
    assert!(why.contains("local/deck") && why.contains("deal"), "{why}");
}
