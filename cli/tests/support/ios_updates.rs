use super::super::run;
use super::{
    blob, encode_hex, ios_fixture, release_record, selected_build, Pair, Verdict, CHECK, STATE,
};

#[test]
fn ios_update_checks_the_store_required_by_the_bytecode() {
    use exact_js_ibex_compile::{compile_bundle, compile_module, BundleInput};
    let source = r#"import { read } from "exact:secrets"
async function label() { return await read("example") }
export { label };"#;
    let range = source.find("export {").unwrap()..source.len();
    let bindings = [("label".to_string(), "label".to_string())];
    let input = BundleInput::admit(source, range.clone(), &bindings)
        .unwrap()
        .with_secrets();
    let kept = compile_bundle("app.mjs", &input, Some(range))
        .unwrap()
        .with_secret_grants(&["secret.keep example".into()])
        .bytes;
    let plain = compile_module("app.mjs", "export function label() { return 'Today' }")
        .unwrap()
        .bytes;
    let plan = contract::compile(
        "component App:\n  resource title = label() as shape string\n  view:\n    text title\n",
    )
    .unwrap()
    .encode();
    let (mut f, bootstrap) = ios_fixture();
    for (linked, bytes) in [(false, &plain), (false, &kept), (true, &kept)] {
        let mut boot: serde_json::Value = serde_json::from_slice(&bootstrap).unwrap();
        if linked {
            f.envelope
                .linked_capabilities
                .insert("host.ios.v1.exact:secrets".into());
            boot["linked_capabilities"] = serde_json::json!(f.envelope.linked_capabilities);
        }
        let assets = |ibc| {
            [
                ("evolution.json", STATE),
                ("hello.plan", plan.as_slice()),
                ("app.ibc", ibc),
            ]
        };
        let pair = Pair::signed(
            &f,
            f.root.issued_at + 15,
            boot.to_string().into_bytes(),
            [
                (1, &assets(if linked { &kept } else { &plain })),
                (2, &assets(bytes)),
            ],
        );
        let (out, _) = run(CHECK, &pair.inputs());
        if !linked && bytes == &kept {
            assert!(
                out.findings
                    .iter()
                    .any(|d| d.message.contains("exact:secrets")),
                "{out:?}"
            );
        } else {
            assert_eq!(out.verdict, Verdict::Pass, "{out:?}");
        }
    }
}

#[test]
fn ios_update_accepts_controls_in_the_recovery_plan_of_an_older_build() {
    let (f, bootstrap) = ios_fixture();
    let source = include_str!("../../../apple/tool/tests/delivery/search.contract")
        .replace("delete=go", "delete=go toggle=changed")
        .replace(
            "text \"Embedded\"",
            "text:\n          text \"Embedded\" role=\"button\" press=go",
        );
    let installed = contract::compile(&source).unwrap().encode();
    let record = release_record(&installed, &bootstrap, true);
    let mut old = serde_json::to_value(record).unwrap();
    old["links"]
        .as_object_mut()
        .unwrap()
        .remove("native_controls");
    old["links"]["any_expression"]["kinds"]
        .as_array_mut()
        .unwrap()
        .retain(|name| {
            !matches!(
                name.as_str(),
                Some("handlers.swipe-toggle" | "layout.run-control" | "node.TextInput.field")
            )
        });
    let raw = serde_json::to_vec(&old).unwrap();
    let no_swipe = contract::compile(&source.replace("delete=go toggle=changed", "delete=go"))
        .unwrap()
        .encode();
    for prior in [&installed, &no_swipe] {
        let pair = Pair::signed(
            &f,
            f.root.issued_at + 15,
            bootstrap.clone(),
            [
                (1, &[("evolution.json", STATE), ("hello.plan", prior)]),
                (2, &[("evolution.json", STATE), ("hello.plan", &installed)]),
            ],
        );
        let mut files = pair.inputs();
        files.push(("App.app/App", b"release"));
        files.push(("linked-expressions.json", &raw));
        files.push((
            "fleet.json",
            br#"[{"route":"ios","bootstrap":"delivery.json","recovery":"prior/update.json"}]"#,
        ));
        files.push((
            "set.json",
            br#"{"fleet":"fleet.json","changes":[{"route":"ios","candidate":"next/update.json"}],"exclude":[]}"#,
        ));
        for command in [
            CHECK,
            #[cfg(unix)]
            "exact push --set set.json --out origin --check",
        ] {
            let (out, _) = run(&format!("{command} {}", selected_build(&raw)), &files);
            if prior == &installed {
                assert_eq!(out.verdict, Verdict::Pass, "{out:?}");
                assert_eq!(out.result["ios_kinds"]["status"], "checked");
            } else {
                assert_eq!(out.verdict, Verdict::Findings, "{out:?}");
                assert!(out.findings[0].message.contains("not checked"), "{out:?}");
                assert_eq!(out.result["ios_kinds"]["status"], "not checked");
            }
        }
    }
}

#[test]
fn ios_preparation_requires_the_staged_plans_exports() {
    let plan = contract::compile(
        "component App:
  resource title = heading() as shape string else empty()
  view:
    text title",
    )
    .unwrap()
    .encode();
    let module = |function| {
        let source = format!("export function {function}() {{return 'Today'}}");
        exact_js_ibex_compile::compile_module("app.ts", &source)
            .unwrap()
            .bytes
    };
    let (f, bootstrap) = ios_fixture();
    let record = serde_json::to_vec(&release_record(&plan, &bootstrap, false)).unwrap();
    let good = module("heading");
    let other = module("label");
    let prior = [
        ("evolution.json", STATE),
        ("hello.plan", &plan),
        ("app.ibc", &good),
    ];
    for bytes in [Some(&good), Some(&other), None] {
        let mut next = prior[..2].to_vec();
        if let Some(bytes) = bytes {
            next.push(("app.ibc", bytes));
        }
        let pair = Pair::signed(
            &f,
            f.root.issued_at + 15,
            bootstrap.clone(),
            [(1, &prior), (2, &next)],
        );
        let mut files = pair.inputs();
        files.push(("App.app/App", b"release"));
        files.push(("linked-expressions.json", &record));
        for command in [
            CHECK.to_owned(),
            format!("{CHECK} {}", selected_build(&record)),
        ] {
            let (out, _) = run(&command, &files);
            if bytes == Some(&good) {
                assert_eq!(out.verdict, Verdict::Pass, "{out:?}");
            } else {
                assert_eq!(out.verdict, Verdict::Findings, "{out:?}");
                let why = &out.findings[0].message;
                assert!(why.contains("app.ibc") && why.contains("heading"), "{why}");
            }
        }
    }
}

/// The record that a build wrote before its linker named these readers.
fn record_without_reader_names(plan: &[u8], bootstrap: &[u8], any: bool) -> Vec<u8> {
    let mut old = serde_json::to_value(release_record(plan, bootstrap, any)).unwrap();
    let links = old["links"].as_object_mut().unwrap();
    links.remove("readers");
    let later = [
        "block choices",
        "display scope",
        "display toggle",
        "optional display",
        "style guard calls",
    ]
    .map(|name| encode_hex(blob(name.as_bytes()).sha256));
    let styles = links["styles"].as_array_mut().unwrap();
    styles.retain(|key| !later.iter().any(|name| key == name));
    serde_json::to_vec(&old).unwrap()
}

#[test]
fn an_older_record_cannot_refuse_a_reader_that_it_could_not_name() {
    let (f, bootstrap) = ios_fixture();
    let panel = r#"component App:
  state shown = true
  view:
    view display=(shown ? "block" : "none"):
      text "Today"
"#;
    let moved = r#"component App:
  state shown = true
  view:
    view:
      text "Today" display=(shown ? "block" : "none")
"#;
    let wider = panel.replace(
        "view display",
        "view padding-top=\"calc(33.333% + 8px)\" display",
    );
    let compile = |source: &str| contract::compile(source).unwrap().encode();
    let installed = compile(panel);
    let other = compile(&wider);
    let damaged = b"broken".to_vec();
    let location = "Text element 1, display at offset 11";
    for any in [true, false] {
        let record = record_without_reader_names(&installed, &bootstrap, any);
        // A display on a text evaluates a body that the fixed evaluator does not have.
        let bodies = (!any).then_some("evaluator.body-unlinked");
        for (source, archived, unrecorded, refusal) in [
            (panel, Some(&installed), None, None),
            (moved, Some(&installed), Some(location), bodies),
            (panel, None, Some("View element 0, display"), None),
            (panel, Some(&damaged), Some("View element 0, display"), None),
            // A plan with values that the record lacks is not the plan of this build.
            (panel, Some(&other), Some("View element 0, display"), None),
            (&wider, Some(&installed), None, Some("padding-top")),
        ] {
            let next = compile(source);
            let pair = Pair::signed(
                &f,
                f.root.issued_at + 15,
                bootstrap.clone(),
                [
                    (1, &[("evolution.json", STATE), ("hello.plan", &installed)]),
                    (2, &[("evolution.json", STATE), ("hello.plan", &next)]),
                ],
            );
            let mut files = pair.inputs();
            files.push(("App.app/App", b"release"));
            files.push(("App.app/delivery.json", &bootstrap));
            files.push(("app.contract", source.as_bytes()));
            files.push(("linked-expressions.json", &record));
            files.extend(archived.map(|plan| ("App.app/hello.plan", plan.as_slice())));
            let build = selected_build(&record);
            let against = build.replace("--ios-build", "exact push ios --check --against");
            for command in [format!("{CHECK} {build}"), against] {
                let (out, _) = run(&command, &files);
                if let Some(property) = refusal {
                    assert_eq!(out.verdict, Verdict::Findings, "{out:?}");
                    let why = &out.findings[0].message;
                    assert!(why.contains(property), "{out:?}");
                    assert!(!why.contains("display at offset"), "{out:?}");
                    if unrecorded.is_some() {
                        assert!(!out.text.contains("The update can go on"), "{}", out.text);
                        assert!(out.text.contains("unknown reader alone"), "{}", out.text);
                    }
                    continue;
                }
                assert_eq!(out.verdict, Verdict::Pass, "{out:?}");
                assert_eq!(out.result["ios_styles"]["status"], "partial");
                if archived == Some(&damaged) {
                    assert!(
                        out.text.contains("Cannot decode archived hello.plan"),
                        "{}",
                        out.text
                    );
                    assert!(out.result["ios_styles"]["archive_error"].is_string());
                }
                let noted = out.text.contains("too old to tell");
                assert_eq!(noted, unrecorded.is_some(), "{}", out.text);
                if let Some(location) = unrecorded {
                    assert!(out.text.contains("The update can go on"), "{}", out.text);
                    assert!(out.text.contains(location), "{}", out.text);
                    let names = &out.result["ios_styles"]["unrecorded"];
                    assert!(names[0].as_str().unwrap().contains(location), "{names}");
                }
            }
        }
    }
}

fn titled(call: &str) -> Vec<u8> {
    let source = format!(
        "component App:\n  resource title = {call}() as shape string else empty()\n  view:\n    text title"
    );
    contract::compile(&source).unwrap().encode()
}

fn module(functions: &[&str]) -> Vec<u8> {
    let source: String = functions
        .iter()
        .map(|name| format!("export function {name}() {{return 'Today'}}\n"))
        .collect();
    exact_js_ibex_compile::compile_module("app.ts", &source)
        .unwrap()
        .bytes
}

#[test]
fn ios_preparation_checks_every_plan_of_the_update() {
    let (f, bootstrap) = ios_fixture();
    let (view, account) = (titled("label"), titled("heading"));
    let record = serde_json::to_vec(&release_record(&view, &bootstrap, false)).unwrap();
    let (label, both) = (module(&["label"]), module(&["label", "heading"]));
    let base = [("evolution.json", STATE), ("hello.plan", &view[..])];
    for (name, plan, code, pinned, refusal) in [
        ("origin.plan", &account[..], &label, false, Some("heading")),
        ("origin.plan", &account, &both, false, None),
        ("origin.plan", &account, &both, true, Some("origin.plan")),
        ("origin.plan", b"damaged", &both, false, Some("origin.plan")),
        ("extra.plan", &account, &both, false, Some("extra.plan")),
    ] {
        let mut prior = base.to_vec();
        prior.push(("app.ibc", &label));
        let mut next = base.to_vec();
        next.extend([("app.ibc", &code[..]), (name, plan)]);
        let pair = Pair::signed(
            &f,
            f.root.issued_at + 15,
            bootstrap.clone(),
            [(1, &prior), (2, &next)],
        );
        let mut files = pair.inputs();
        files.push(("App.app/App", b"release"));
        files.push(("linked-expressions.json", &record));
        let mut command = CHECK.to_owned();
        if pinned {
            command = format!("{command} {}", selected_build(&record));
        }
        let (out, _) = run(&command, &files);
        match refusal {
            Some(reason) => {
                assert_eq!(out.verdict, Verdict::Findings, "{name}: {out:?}");
                let why = &out.findings[0].message;
                assert!(why.contains(name) && why.contains(reason), "{why}");
            }
            None => assert_eq!(out.verdict, Verdict::Pass, "{name}: {out:?}"),
        }
    }
}

#[test]
fn a_build_that_reads_app_ibc_needs_it_after_the_last_call_is_gone() {
    let (f, bootstrap) = ios_fixture();
    let prior = titled("label");
    let plain = contract::compile("component App:\n  view:\n    text \"Today\"\n")
        .unwrap()
        .encode();
    let code = module(&["label"]);
    let mut record = release_record(&prior, &bootstrap, true);
    for (reads, brings) in [(true, false), (true, true), (false, false)] {
        record.reads_script = reads;
        let raw = serde_json::to_vec(&record).unwrap();
        let mut next = vec![("evolution.json", STATE), ("hello.plan", &plain[..])];
        if brings {
            next.push(("app.ibc", &code));
        }
        let first = [
            ("evolution.json", STATE),
            ("hello.plan", &prior[..]),
            ("app.ibc", &code),
        ];
        let pair = Pair::signed(
            &f,
            f.root.issued_at + 15,
            bootstrap.clone(),
            [(1, &first), (2, &next)],
        );
        let mut files = pair.inputs();
        files.push(("App.app/App", b"release"));
        files.push(("linked-expressions.json", &raw));
        let (out, _) = run(&format!("{CHECK} {}", selected_build(&raw)), &files);
        if reads && !brings {
            assert_eq!(out.verdict, Verdict::Findings, "{out:?}");
            assert!(out.findings[0].message.contains("app.ibc"), "{out:?}");
        } else {
            assert_eq!(out.verdict, Verdict::Pass, "{out:?}");
        }
    }
}

#[test]
fn a_prepared_http_update_needs_the_installed_transport() {
    use exact_js_ibex_compile::{compile_bundle, BundleInput};
    let source = r#"import { fetch } from "exact:http"
async function label() { return (await fetch("https://api.example.test", {})).text() }
export { label };"#;
    let range = source.find("export {").unwrap()..source.len();
    let bindings = [("label".to_string(), "label".to_string())];
    let input = BundleInput::admit(source, range.clone(), &bindings)
        .unwrap()
        .with_http();
    let http = compile_bundle("app.mjs", &input, Some(range))
        .unwrap()
        .with_fetch_grants(&["net.fetch https://api.example.test".into()])
        .bytes;
    let (f, bootstrap) = ios_fixture();
    let plan = titled("label");
    let plain = module(&["label"]);
    let assets = |code| {
        [
            ("evolution.json", STATE),
            ("hello.plan", &plan[..]),
            ("app.ibc", code),
        ]
    };
    let pair = Pair::signed(
        &f,
        f.root.issued_at + 15,
        bootstrap.clone(),
        [(1, &assets(&plain)), (2, &assets(&http))],
    );
    let mut record = release_record(&plan, &bootstrap, true);
    record.reads_script = true;
    for linked in [Some(false), Some(true), None] {
        record.app_http = linked;
        let raw = serde_json::to_vec(&record).unwrap();
        let mut files = pair.inputs();
        files.push(("App.app/App", b"release"));
        files.push(("linked-expressions.json", &raw));
        let (out, _) = run(&format!("{CHECK} {}", selected_build(&raw)), &files);
        if linked == Some(false) {
            assert_eq!(out.verdict, Verdict::Findings, "{out:?}");
            assert!(out.findings[0].message.contains("exact:http"), "{out:?}");
        } else {
            assert_eq!(out.verdict, Verdict::Pass, "{out:?}");
            assert_eq!(
                out.text.contains("exact:http"),
                linked.is_none(),
                "{}",
                out.text
            );
            if linked.is_none() {
                assert_eq!(out.result["ios_http"]["status"], "not checked");
            }
        }
    }
}

#[cfg(unix)]
#[test]
fn an_archived_plan_must_be_regular_and_bounded_only_when_needed() {
    use super::super::Scratch;
    use std::{fs, os::unix::fs::symlink, process::Command, sync::mpsc, time::Duration};
    let (_, bootstrap) = ios_fixture();
    let source = r#"component App:
  state shown = true
  view:
    view display=(shown ? "block" : "none"):
      text "Today"
"#;
    let plan = contract::compile(source).unwrap().encode();
    let old = record_without_reader_names(&plan, &bootstrap, true);
    let current = serde_json::to_vec(&release_record(&plan, &bootstrap, true)).unwrap();
    let dir = Scratch::new(&[
        ("App.app/App", b"release"),
        ("App.app/delivery.json", &bootstrap),
        ("app.contract", source.as_bytes()),
        ("saved", &plan),
    ]);
    let path = dir.0.join("App.app/hello.plan");
    let root = dir.0.clone();
    let check = move |record: &[u8]| {
        fs::write(root.join("linked-expressions.json"), record).unwrap();
        let selected = selected_build(record);
        let build = selected.strip_prefix("--ios-build ").unwrap();
        let args = ["push", "ios", "--check", "--against", build].map(String::from);
        exact_cli::run(&args, &root)
    };
    symlink(dir.0.join("saved"), &path).unwrap();
    assert_eq!(check(&current).verdict, Verdict::Pass);
    let link = check(&old);
    fs::remove_file(&path).unwrap();
    fs::File::create(&path)
        .unwrap()
        .set_len(exact_delivery::host::BUNDLE_JSON_LIMIT as u64 + 1)
        .unwrap();
    let large = check(&old);
    fs::remove_file(&path).unwrap();
    assert!(Command::new("mkfifo")
        .arg(&path)
        .status()
        .unwrap()
        .success());
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || send.send(check(&old)).unwrap());
    let pipe = receive.recv_timeout(Duration::from_secs(5));
    assert_eq!(link.verdict, Verdict::Findings, "{}", link.text);
    assert!(link.findings[0].message.contains("hello.plan"));
    assert!(large.findings[0].message.contains("exceeds"));
    assert!(pipe.unwrap().findings[0].message.contains("regular"));
}
