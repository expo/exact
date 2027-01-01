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
