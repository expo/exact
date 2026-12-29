//! The clipboard in the window of an account (LLP 1231.000 D23, D29).
use super::*;
use crate::desktop::origin::tests::clipboard::{share, Sent};
use crate::providers::{tests::clipboard_provider, Package, Services};
use exact_module_schema::local::clipboard::{CHANGES, READ_TEXT, WRITE_HTML};
use serde_json::json;

/// The package's own app, which declares what this one calls.
macro_rules! declared {
    ($file:literal) => {
        include_str!(concat!(
            "../../../../../modules/packages/clipboard/tests/notes/",
            $file
        ))
    };
}

/// Notes, whose window copies a message, pastes, and follows what the clipboard holds.
fn source(copy: &str) -> String {
    let calls = format!(
        r#"  resource kinds = clipboardKinds() as shape ClipboardKinds
  mutation copied as shape string
  mutation pasted as shape ClipboardText
  action message:
    writeText(text="replaced by the HTML")
    send copied = {copy}
  action paste:
    send pasted = readText()
  action typeDraft(v: string):
    writeText(text="without a press")
    send pasted = readText()"#
    );
    let shown = r#"    column gap=8:
      button "Copy a message" press=message
      button "Paste" press=paste
      button (kinds.text ? "Holds text" : "Holds nothing")
      button (match copied { case some(html) => html, case none => "" })
      button (match pasted { case some(held) => held.text ?? "No text", case none => "" })
      button (failed(pasted) ? "Refused" : "")
"#;
    let notes = fixture::NOTES
        .replacen("  action typeDraft(v: string):", &calls, 1)
        .replacen("    column gap=8:\n", shown, 1);
    let calls = declared!("app.contract").lines().next().unwrap();
    let calls = calls.replacen("writeUrl, ", "", 1);
    let calls = match copy.starts_with("writeHtml") {
        true => calls,
        false => calls.replacen("writeHtml, ", "", 1),
    };
    format!("{calls}\n{notes}")
}

/// Opens the app as `exact build linux` packs it, and signs in to north, then to south.
fn opened(
    source: &str,
    app_ts: Option<(String, String)>,
    check: impl FnOnce(&Sender<Action>, &mut Pages, &Sent),
) {
    let mut manifest: serde_json::Value =
        serde_json::from_str(include_str!("../../../../../apps/notes/release/app.json")).unwrap();
    let clipboard: serde_json::Value = serde_json::from_str(declared!("app.json")).unwrap();
    for key in ["packages", "grants"] {
        manifest[key] = clipboard[key].clone();
    }
    let files = app_ts.as_ref().map(|(text, _)| ("app.ts", &**text));
    let mut fixture =
        fixture::notebook_with(source, &manifest.to_string(), files.as_slice()).unwrap();
    let root = fixture.data.path();
    let contract::PortCompiled::Collection(compiled) =
        contract::compile_path_ported_for_target(&root.join("app.contract"), "linux").unwrap()
    else {
        panic!("expected a collection")
    };
    let module = app_ts.map(|(_, bundle)| {
        let compiled = exact_js_ibex_compile::compile_module("app.ts", &bundle);
        compiled.unwrap().bytes
    });
    let auth = fixture.config.auth.clone();
    let linked = Some([7; 32]);
    let (app, plan) =
        api::account::prepare(root, compiled.envelope, auth, false, module, linked, "").unwrap();
    assert_eq!(app.provider(&plan), api::Provider::Providers);
    let bytes = api::encode(&app, &plan).unwrap();
    let (app, plan) = api::account::decode_with_plan(&bytes).unwrap();
    let account = api::account::get(&app).unwrap();
    fixture.config.envelope = account.envelope.clone();

    let (schema, grants) = clipboard_provider(root, &plan);
    let package = Package::clipboard_reader(&schema).unwrap();
    let target = exact_module_schema::Target::Linux;
    let mut services = Services::start(&plan, vec![package], grants, None, target).unwrap();
    let sent = Sent::connect(&mut services);
    let answers = Answers {
        script: account.module.clone().map(|module| (plan, module)),
        services: Some(services),
    };
    let accounts = Mutex::new(vec!["south", "north"]);
    let authorize: Authorize =
        Arc::new(move |step, _| granted(step, accounts.lock().unwrap().pop().unwrap()));
    let store = Arc::new(SharedStore::new(OAuthMemoryStore::new()));
    let (input, mut pages, ended) = answering(&fixture, &store, authorize, false, |_| {}, answers);
    check(&input, &mut pages, &sent);
    input.send(Action::End).unwrap();
    ended().unwrap();
}

/// Presses `button` on the page that shows it, and waits for `next`.
#[track_caller]
fn press(input: &Sender<Action>, pages: &mut Pages, shown: &mut Frame, button: &str, next: &str) {
    input
        .send(Action::Press(target(shown, button).unwrap()))
        .unwrap();
    show(input, pages, shown, next);
}

#[track_caller]
fn show(input: &Sender<Action>, pages: &mut Pages, shown: &mut Frame, next: &str) {
    if target(shown, next).is_none() {
        *shown = wait_for(input, pages, |f| target(f, next).is_some());
        input.send(Action::Presented(shown.receipt.id)).unwrap();
    }
}

fn first(input: &Sender<Action>, pages: &mut Pages) -> Frame {
    let shown = page(pages);
    input.send(Action::Presented(shown.receipt.id)).unwrap();
    shown
}

#[test]
fn an_account_uses_the_clipboard_and_a_read_ends_with_its_login() {
    let call = r#"writeHtml(html="<b>Tea</b>", text="*Tea*")"#;
    opened(&source(call), None, |input, pages, sent| {
        let holds = |text| json!({"text": text, "url": false, "html": false, "image": false});
        let mut shown = first(input, pages);
        let outside = sent.call(CHANGES);
        press(input, pages, &mut shown, "Sign in", "Profile north");
        assert!(!outside.live(), "the page before sign-in still follows");
        let mut follows = sent.call(CHANGES);
        let values = follows.sender().unwrap();
        let _ = values.send(holds(true));
        show(input, pages, &mut shown, "Holds text");

        input
            .send(Action::Press(target(&shown, "Copy a message").unwrap()))
            .unwrap();
        assert_eq!(sent.text(), "replaced by the HTML");
        sent.call(WRITE_HTML).finish(Ok(json!("<b>Tea</b>")));
        show(input, pages, &mut shown, "<b>Tea</b>");

        let field = target(&shown, "New note").unwrap();
        input.send(Action::Edit(field, 1, "Tea".into())).unwrap();
        show(input, pages, &mut shown, "Refused");
        assert!(sent.none());

        input
            .send(Action::Press(target(&shown, "Paste").unwrap()))
            .unwrap();
        let late = sent.call(READ_TEXT);
        press(input, pages, &mut shown, "Sign out", "Sign in");
        assert!(!late.live() && !follows.live());
        late.finish(Ok(json!({"text": "of north"})));
        let _ = values.send(holds(true));
        sent.call(CHANGES);
        press(input, pages, &mut shown, "Sign in", "Profile south");
        sent.call(CHANGES);
        assert!(target(&shown, "of north").is_none());
        assert!(target(&shown, "Holds nothing").is_some());

        input
            .send(Action::Press(target(&shown, "Paste").unwrap()))
            .unwrap();
        sent.call(READ_TEXT).finish(Ok(json!({"text": "of south"})));
        show(input, pages, &mut shown, "of south");
    });
}

#[test]
fn app_ts_copies_for_each_login() {
    opened(
        &source(r#"share("Tea")"#),
        Some(share()),
        |input, pages, sent| {
            let mut shown = first(input, pages);
            for account in ["Profile north", "Profile south"] {
                press(input, pages, &mut shown, "Sign in", account);
                // The page before sign-in and the account's page follow the clipboard.
                sent.call(CHANGES);
                sent.call(CHANGES);
                input
                    .send(Action::Press(target(&shown, "Copy a message").unwrap()))
                    .unwrap();
                assert_eq!(sent.text(), "replaced by the HTML");
                let request = sent.call(WRITE_HTML);
                assert_eq!(request.arguments["html"], "<b>Tea</b>");
                request.finish(Ok(json!("<b>Tea</b>")));
                show(input, pages, &mut shown, "<b>Tea</b>");
                press(input, pages, &mut shown, "Sign out", "Sign in");
            }
        },
    );
}
