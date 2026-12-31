//! The setting that opens an app at login belongs to the Mac, so an account does not own it.
use super::*;
use crate::modules::{Modules, Operation};
use exact_apple_session::app_modules::Notice;
use exact_plan::Value;

const NOTES: &str = include_str!("../../../modules/packages/login-item/tests/notes/app.contract");

fn part(from: &str, to: &str) -> &'static str {
    let rest = &NOTES[NOTES.find(from).unwrap()..];
    &rest[..rest.find(to).unwrap()]
}

/// The release editor with the setting above its sign-in.
fn world() -> World {
    let mut world = World::local();
    let calls = part("  resource login", "  action add:").replace("saved", "setting");
    let shown = part("      if current(login):", "      button \"Add a note\"")
        .replace("press=toggle", "press=toggle testId=\"toggle\"");
    let mut source = support::source(world.port, true);
    for (at, added) in [
        ("  action typeDraft(v: string):", calls),
        ("      if !signedIn && !pending(signInAttempt):", shown),
    ] {
        assert_eq!(source.matches(at).count(), 1, "{at}");
        source = source.replacen(at, &format!("{added}{at}"), 1);
    }
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("app.contract");
    std::fs::write(
        &entry,
        part("use loginItem", "type Note").to_owned() + &source,
    )
    .unwrap();
    let manifest = support::root().join("apps/notes/release/app.json");
    let manifest = std::fs::read_to_string(manifest)
        .unwrap()
        .replace(":8787", &format!(":{}", world.port));
    let mut manifest: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    manifest["packages"] = serde_json::json!([exact_module_schema::local::login_item::PACKAGE_ID]);
    std::fs::write(dir.path().join("app.json"), manifest.to_string()).unwrap();
    let contract::PortCompiled::Collection(app) =
        contract::compile_path_ported_for_target(&entry, "macos").unwrap()
    else {
        panic!("the notes are a collection")
    };
    world.app = app;
    world
}

/// A call that a window starts: its ticket, its operation, and whether a press made it.
type Started = (u64, String, bool);

impl App {
    fn started(&mut self, id: u64, activated: bool) -> Vec<Started> {
        let taken = self.origin.take(self.views[&id], activated);
        taken
            .into_iter()
            .filter_map(|notice| match notice {
                Notice::Start {
                    id,
                    target,
                    gesture,
                    ..
                } => Some((id, target.rsplit('.').next().unwrap().into(), gesture)),
                Notice::Cancel(_) => None,
            })
            .collect()
    }

    /// The one call that window `id` starts, which its provider begins at once.
    fn begun(&mut self, id: u64, operation: &str, gesture: bool) -> u64 {
        let started = self.started(id, false);
        let [(ticket, name, pressed)] = started.as_slice() else {
            panic!("window {id} starts {started:?}, not {operation}")
        };
        assert_eq!((name.as_str(), *pressed), (operation, gesture));
        assert!(self.origin.perform(*ticket, Operation::Live));
        *ticket
    }

    /// Empty until the first sample.
    fn status(&mut self, id: u64) -> Option<String> {
        let Some(Value::Record(fields)) = self.engine(id).resource("login") else {
            return None;
        };
        fields.iter().find_map(|v| v.as_str().map(str::to_owned))
    }
}

fn setting(status: &str) -> Vec<u8> {
    let enabled = status == "enabled";
    serde_json::to_vec(&serde_json::json!({
        "enabled": enabled, "status": status, "launchedAtLogin": true,
    }))
    .unwrap()
}

#[test]
fn each_window_has_the_login_setting_before_during_and_after_an_account() {
    let world = world();
    let mut app = App::launch(&world);
    app.carrier.pick("acct-a");
    let mut before = Vec::new();
    for (login, states) in [
        (None, "signed-out"),
        (Some("sign-in"), "signed-in"),
        (Some("sign-out"), "signed-out"),
    ] {
        if let Some(button) = login {
            app.press(A, button);
            // A change of login takes the page of every window out, with its provider.
            for ticket in std::mem::take(&mut before) {
                assert!(!app.origin.perform(ticket, Operation::Live), "{button}");
            }
        }
        assert_eq!(app.states(), [states; 2]);
        let streams = [A, B].map(|id| app.begun(id, "loginItem", false));
        assert!(app
            .origin
            .perform(streams[0], Operation::Sample(&setting("notRegistered"))));
        app.settle();
        assert_eq!(app.status(A).as_deref(), Some("notRegistered"));
        assert_eq!(app.status(B).as_deref(), Some(""), "B has the value of A");
        assert!(app
            .origin
            .perform(streams[1], Operation::Sample(&setting("notRegistered"))));
        app.settle();
        before.extend(streams);

        // The host reports the press before the door hands its call out.
        post(app.engine(A), "toggle", None);
        assert_eq!(app.started(A, true), []);
        // No person pressed in the other window.
        post(app.engine(B), "toggle", None);
        app.settle();
        let call = app.begun(A, "setLoginItem", true);
        app.begun(B, "setLoginItem", false);
        assert!(app
            .origin
            .perform(call, Operation::Reply(true, &setting("enabled"))));
        assert!(app
            .origin
            .perform(streams[0], Operation::Sample(&setting("enabled"))));
        app.settle();
        assert_eq!(app.status(A).as_deref(), Some("enabled"), "{states}");
    }
}

#[test]
fn a_press_keeps_its_call_while_another_process_holds_the_login() {
    let world = world();
    let mut app = App::launch(&world);
    let stream = app.begun(A, "loginItem", false);
    let sample = setting("notRegistered");
    assert!(app.origin.perform(stream, Operation::Sample(&sample)));
    app.settle();
    let backend = world.backend();
    let lease = exact_secrets::LeasedBackend::lease(&backend).unwrap();
    post(app.engine(A), "toggle", None);
    app.started(A, true);
    app.origin.pump();
    assert_eq!(app.started(A, false), []);
    drop(lease);
    app.settle();
    app.begun(A, "setLoginItem", true);
}
