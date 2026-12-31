use crate::{run, Envelope, Verdict};
use exact_diag::{Diagnostic, Severity};

const LOCAL: &str = include_str!("../../../apps/notes/fixtures/local/app.contract");
const LOCAL_MANIFEST: &[u8] = include_bytes!("../../../apps/notes/fixtures/local/app.json");
const ACCOUNT: &str = include_str!("../../../apps/notes/release/app.contract");
const ACCOUNT_MANIFEST: &[u8] = include_bytes!("../../../apps/notes/release/app.json");

fn refusal_at<'a>(out: &'a Envelope, source: &str, token: &str) -> &'a Diagnostic {
    assert_eq!(out.verdict, Verdict::Findings, "{out:?}");
    let mut errors = out
        .findings
        .iter()
        .filter(|d| d.severity == Severity::Error);
    let (Some(error), None) = (errors.next(), errors.next()) else {
        panic!("expected one error at {token}: {:?}", out.findings);
    };
    let range = error.range.as_ref().expect("missing source range");
    assert_eq!(range.file, "app.contract");
    assert_eq!(&source[range.start..range.end], token, "{error:?}");
    error
}

#[test]
fn ios_sign_in_requires_an_account_partition() {
    let check = |source: &str, manifest: &[u8]| {
        run(
            "exact check ios --json",
            &[("app.contract", source.as_bytes()), ("app.json", manifest)],
        )
        .0
    };
    let local = check(LOCAL, LOCAL_MANIFEST);
    assert_eq!(local.verdict, Verdict::Pass, "{:?}", local.findings);

    let out = check(LOCAL, ACCOUNT_MANIFEST);
    let error = refusal_at(&out, LOCAL, "collection");
    let repair = error.expected.as_deref().expect("missing account repair");
    for part in [
        "same id, fields and order",
        "`auth` block of `app.json`",
        "partition account keep-sealed",
        "exactAccount()",
        "oauth2-pkce",
    ] {
        assert!(repair.contains(part), "{repair}");
    }
    assert!(error.message.contains(repair));
    // Isolate the repair from the local fixture's invisible-field warning.
    let visible = LOCAL.replace(
        r#"aria-label="New note""#,
        r#"placeholder="New note" aria-label="New note""#,
    );
    let isolated = check(&visible, ACCOUNT_MANIFEST);
    refusal_at(&isolated, &visible, "collection");
    assert!(isolated.next.is_empty());
    let text = exact_cli::render::envelope(&out);
    assert_eq!(text.matches(repair).count(), 1, "{text}");

    let repaired = LOCAL
        .replace(
            "  order (updatedAt desc)",
            "  order (updatedAt desc)\n  partition account keep-sealed",
        )
        .replace(
            "component Notebook:",
            "type Account = { state: string, subject: string, error: string }
component Notebook:
  resource account = exactAccount() as shape Account",
        );
    let fixed = check(&repaired, ACCOUNT_MANIFEST);
    assert_eq!(fixed.verdict, Verdict::Pass, "{:?}", fixed.findings);
}

#[test]
fn an_unavailable_secret_points_to_the_header_and_names_the_fix() {
    for (source, fix) in [
        (
            ACCOUNT.replace("secret:auth.access_token", "secret:other.token"),
            "secret.keep other.token",
        ),
        (
            ACCOUNT.replace("  partition account keep-sealed\n", ""),
            "partition account keep-sealed",
        ),
    ] {
        let files = [
            ("app.contract", source.as_bytes()),
            ("app.json", ACCOUNT_MANIFEST),
        ];
        for command in ["exact check ios", "exact check macos"] {
            let (out, _) = run(command, &files);
            let error = refusal_at(&out, &source, "header");
            assert!(error.message.contains(fix), "{command}: {error:?}");
        }
    }
}

#[test]
fn loose_bytecode_is_refused_at_the_account_collection() {
    let files = [
        ("app.contract", ACCOUNT.as_bytes()),
        ("app.json", ACCOUNT_MANIFEST),
        ("app.ibc", b"fixture"),
    ];
    for (command, reason) in [
        ("exact check ios", "loose `app.ibc`"),
        ("exact check macos", "bundled `app.ibc`"),
    ] {
        let (valid, _) = run(command, &files[..2]);
        assert_eq!(
            valid.verdict,
            Verdict::Pass,
            "{command}: {:?}",
            valid.findings
        );
        assert!(valid.findings.is_empty(), "{command}: {valid:?}");
        let (out, dir) = run(command, &files);
        let error = refusal_at(&out, ACCOUNT, "collection");
        assert!(error.message.contains(reason), "{command}: {error:?}");
        if command == "exact check macos" {
            let build = exact_macos::build::compile_app_or_origin(&dir.0).unwrap_err();
            assert_eq!(build, error.message);
        }
    }
}

#[test]
fn ios_allows_multiple_account_windows() {
    let notes = ACCOUNT;
    // The app can open several windows.
    let asks = "column:\n      link href=\"/\" target=\"_blank\":\n        text \"One\"\n      link href=\"/\" target=\"_blank\":\n        text \"Two\"";
    let windows = notes.replace("column gap=8:", asks);
    assert_ne!(windows, notes);
    let files = [
        ("app.contract", windows.as_bytes()),
        ("app.json", ACCOUNT_MANIFEST),
    ];
    let (out, _) = run("exact check ios", &files);
    assert_eq!(out.verdict, Verdict::Pass, "{out:?}");
    assert!(out.findings.is_empty(), "{:?}", out.findings);
}

#[test]
fn macos_check_agrees_with_the_build_on_collection_windows_and_input() {
    let notes = ACCOUNT;
    let manifest = ACCOUNT_MANIFEST;
    let account = [("app.contract", notes.as_bytes()), ("app.json", manifest)];
    let local_app = [
        ("app.contract", LOCAL.as_bytes()),
        ("app.json", LOCAL_MANIFEST),
    ];
    let (supported, local_scratch) = run("exact check macos", &local_app);
    assert_eq!(supported.verdict, Verdict::Pass, "{supported:?}");
    let (_, _, envelope) = exact_macos::build::compile_app_or_origin(&local_scratch.0).unwrap();
    let compiled =
        contract::compile_path_collection_mapped(&local_scratch.0.join("app.contract")).unwrap();
    assert_eq!(envelope.as_ref(), Some(&compiled.envelope));

    let (supported, scratch) = run("exact check macos", &account);
    assert_eq!(supported.verdict, Verdict::Pass, "{supported:?}");
    let (_, _, envelope) = exact_macos::build::compile_app_or_origin(&scratch.0).unwrap();
    assert!(envelope.is_some());

    // Selectable text takes the header out of the page, so its button needs the title bar.
    let header = notes.replace(
        "    column gap=8:\n",
        "    column gap=8 navigationKey=`${top(nav).id}`:\n      header:\n        h1 \"Notes\"\n        button \"Sign out\" press=signOut\n      text \"Yours alone\" user-select=\"text\"\n",
    );
    assert_ne!(header, notes);
    let (titled, _) = run(
        "exact check macos",
        &[("app.contract", header.as_bytes()), account[1]],
    );
    assert_eq!(titled.verdict, Verdict::Pass, "{titled:?}");

    // The parser rejects a served account before either host selects an archive.
    let served = br#"type Note = { id: string }
source rows() -> Note[]:
  url "https://example.org/notes"
collection notes: Note key id from rows():
  order (id)
  partition account keep-sealed
component Notes:
  view:
    text "Notes"
"#;
    let (out, _) = run("exact check macos", &[("app.contract", served), account[1]]);
    let error = &out.findings[0];
    assert!(
        error.message.contains("only an `origin` collection"),
        "{error:?}"
    );
    let start = error.range.as_ref().unwrap().start;
    assert!(served[start..].starts_with(b"partition account"));

    let refuse = |files: crate::Files<'_>, reason: &str| {
        let (refused, scratch) = run("exact check macos", files);
        let source = std::str::from_utf8(files[0].1).unwrap();
        let finding = refusal_at(&refused, source, "collection");
        assert!(finding.message.contains(reason), "{reason}: {finding:?}");
        let build = exact_macos::build::compile_app_or_origin(&scratch.0).unwrap_err();
        assert_eq!(build, finding.message);
    };
    let window = "supports plain windows";
    let inputs =
        "Remove delivery.json, worlds, surfaces, shader canvases and host.macos.store from";
    refuse(&[account[0], account[1], ("delivery.json", b"")], inputs);
    refuse(
        &[account[0], account[1], ("app.ts", b"")],
        "Declare dataActor",
    );
    use serde_json::json;
    for (path, value, reason) in [
        ("/host/macos/window/keepRunning", json!(true), window),
        ("/host/macos/activationPolicy", json!("accessory"), window),
        (
            "/host/macos/workspace",
            json!({
                "panes":["a","b"], "dividers":["c"], "rows":"d",
                "documentField":"e", "documentTitle":"f"
            }),
            window,
        ),
        (
            "/launch_handler",
            json!({"client_mode":"navigate-new"}),
            window,
        ),
        ("/worlds", json!({"game":"game"}), inputs),
        ("/surfaces", json!({"meter":"meter_view::Meter"}), inputs),
        ("/host/macos/store", json!(true), inputs),
    ] {
        let mut config: serde_json::Value = serde_json::from_slice(manifest).unwrap();
        let (parent, key) = path.rsplit_once('/').unwrap();
        config.pointer_mut(parent).unwrap()[key] = value;
        refuse(
            &[
                account[0],
                ("app.json", &serde_json::to_vec(&config).unwrap()),
            ],
            reason,
        );
    }
    let viewport = r#"type Viewport = { prefersColorScheme: string }
component Notes:
  resource vp = exactViewport() as shape Viewport
  derive scheme = vp.prefersColorScheme"#;
    let change = |from: &str, to: &str, reason| {
        let changed = notes.replace(from, to);
        refuse(&[("app.contract", changed.as_bytes()), account[1]], reason);
    };
    change(
        "input=typeDraft",
        "input=typeDraft submit=add",
        "a field's `submit` handler",
    );
    let column = "column gap=8:";
    // A link opens a new window there; one that would move the page is refused.
    let linked = |target: &str| {
        column.replace(
            " gap=8:",
            &format!(":\n      link href=\"/\"{target}:\n        text \"Open\""),
        )
    };
    let opens = notes.replace(column, &linked(" target=\"_blank\""));
    let (out, dir) = run(
        "exact check macos",
        &[("app.contract", opens.as_bytes()), account[1]],
    );
    assert_eq!(out.verdict, Verdict::Pass, "{out:?}");
    let (_, _, envelope) = exact_macos::build::compile_app_or_origin(&dir.0).unwrap();
    let compiled = contract::compile_path_collection_mapped(&dir.0.join("app.contract")).unwrap();
    assert_eq!(envelope.as_ref(), Some(&compiled.envelope));
    change("whoAmI() when", "readProfile() when", "Declare dataActor");
    change(
        column,
        &linked(""),
        "use an internal link with target=\"_blank\"",
    );
    for (from, to, part) in [
        (
            "action signIn:",
            "action signIn:\n    openURL(\"https://example.org/\")",
            "host commands other than scrolling",
        ),
        ("font-weight=500", "font-family=\"Menlo\"", "custom fonts"),
        (
            column,
            "main navigationKey=`${top(nav).id}` navigate=typeDraft:",
            "navigation bars",
        ),
        (
            column,
            "column:\n      iframe \"data:text/html,Hello\" sandbox=\"\"",
            "embedded pages",
        ),
        (
            column,
            "column:\n      video src=\"https://example.org/a.mp4\"",
            "video",
        ),
        (
            "press=signIn",
            "press=signIn aria-keyshortcuts=\"Meta+S\"",
            "menus and keyboard shortcuts",
        ),
        ("component Notes:", viewport, "viewport reads other than"),
    ] {
        change(from, to, part);
    }
}
