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
    world_with_control(false)
}

fn world_with_control(switch: bool) -> World {
    let mut world = World::local();
    let mut calls = part("  resource login", "  action add:").replace("saved", "setting");
    calls.push_str(
        r#"  state later = false
  mutation settings as shape bool
  action schedule:
    later = true
  task timer when later:
    after(60000, review)
  action review:
    later = false
    send settings = openLoginItemSettings()
"#,
    );
    if switch {
        calls.push_str(
            "  action set(enabled: bool):\n    send setting = setLoginItem(enabled=enabled)\n",
        );
    }
    let mut shown = part("      if current(login):", "      button \"Add a note\"")
        .replace("press=toggle", "press=toggle testId=\"toggle\"");
    if switch {
        shown.push_str(r#"        input type="checkbox" switch checked=login.enabled input=set aria-label="Open at login" testId="switch"
"#);
    }
    let shown = shown + "      button \"Later\" press=schedule testId=\"later\"\n";
    let mut source = support::source(world.port, true);
    for (at, added) in [
        ("  action typeDraft(v: string):", calls),
        ("      if failed(account):", shown),
    ] {
        assert_eq!(source.matches(at).count(), 1, "{at}");
        source = source.replacen(at, &format!("{added}{at}"), 1);
    }
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("app.contract");
    std::fs::write(
        &entry,
        part("use loginItem", "type Note").replace("use ", "use openLoginItemSettings, ") + &source,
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
    fn show_login_setting(&mut self) -> u64 {
        let stream = self.begun(A, "loginItem", false);
        assert!(self
            .origin
            .perform(stream, Operation::Sample(&setting("notRegistered"))));
        self.settle();
        stream
    }

    fn started(&mut self, id: u64, activated: bool) -> Vec<Started> {
        let mut tickets = exact_apple_session::app_modules::InputTickets::default();
        tickets.record(self.engine(id).engine());
        let taken = self
            .origin
            .take(self.views[&id], &tickets.take(activated, false));
        taken
            .into_iter()
            .filter_map(|notice| match notice {
                Notice::Start {
                    id,
                    target,
                    gesture,
                    ..
                } => Some((id, target.rsplit('.').next().unwrap().into(), gesture)),
                Notice::Cancel(_) | Notice::Pull(_) => None,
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
    app.show_login_setting();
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

#[test]
fn a_press_does_not_authorize_an_earlier_timer_in_the_same_window() {
    let world = world();
    let mut app = App::launch(&world);
    app.show_login_setting();
    app.press(A, "later");
    let at = app.engine(A).timer_deadline().unwrap().0;
    app.engine(A).clock_to(at);
    post(app.engine(A), "toggle", None);
    assert!(app.started(A, true).is_empty());
    app.settle();
    let calls = app.started(A, false);
    let calls: Vec<_> = calls
        .into_iter()
        .map(|(_, name, active)| (name, active))
        .collect();
    assert_eq!(
        calls,
        [
            ("openLoginItemSettings".into(), false),
            ("setLoginItem".into(), true)
        ]
    );
}

#[test]
fn closing_a_window_drops_its_module_notices() {
    let world = world();
    let mut app = App::launch(&world);
    let stream = app.show_login_setting();
    post(app.engine(A), "toggle", None);
    app.started(A, true);
    app.settle();
    app.close(A);
    app.begun(B, "loginItem", false);
    assert!(!app.origin.perform(stream, Operation::Live));
    assert!(app.origin.providers.no_pending_notices());
}

#[test]
fn only_appkit_passes_the_press_through_the_account_view() {
    check_view_control("toggle", |view, target| unsafe {
        assert!(crate::exact_account_view_press(view, target));
        assert!(exact_account_view_run(view));
    });
}

#[cfg(all(exact_native, exact_host_appkit))]
#[test]
fn a_switch_input_keeps_its_login_call_through_change() {
    use exact_scene::NativeEvent;
    check_view_control("switch", |view, target| unsafe {
        let value = b"true";
        for kind in [NativeEvent::ControlInput, NativeEvent::ControlChange] {
            assert!(crate::exact_account_view_native(
                view,
                target,
                kind as u32,
                0,
                value.as_ptr(),
                value.len()
            ));
            assert!(exact_account_view_run(view));
        }
    });
}

fn check_view_control(test_id: &str, send: impl FnOnce(*mut c_void, &exact_scene::Target)) {
    use crate::view::modules::{
        exact_origin_modules_live, exact_origin_modules_reply, exact_origin_modules_take,
    };
    use exact_engine_api::{Answered, Question, Verdict};
    use exact_scene::{Acknowledgement, Target};
    use std::ptr::NonNull;

    unsafe extern "C" fn receive(
        context: *mut c_void,
        id: u64,
        _: u64,
        _: u64,
        _: u64,
        gesture: bool,
        _: u32,
        _: u32,
        name: *const u8,
        len: usize,
        _: *const u8,
        _: usize,
    ) {
        let name = std::str::from_utf8(std::slice::from_raw_parts(name, len)).unwrap();
        (*context.cast::<Vec<Started>>()).push((
            id,
            name.rsplit('.').next().unwrap().into(),
            gesture,
        ));
    }
    extern "C" fn cancel(_: *mut c_void, _: u64) {}

    let world = world_with_control(test_id == "switch");
    let mut host = world.launch(Startup::Active);
    let mount = host.origin.mount();
    let notices = host.origin.take(mount, &[]);
    let [Notice::Start { id, .. }, Notice::Pull(_)] = notices.as_slice() else {
        panic!("expected the login setting");
    };
    assert!(host.origin.perform(*id, Operation::Live));
    // Keep the frame for the host press even when the sample waits for the store.
    host.presents = |_| false;
    assert!(host
        .origin
        .perform(*id, Operation::Sample(&setting("notRegistered"))));
    host.settle();
    assert!(matches!(host.origin.take(mount, &[]).as_slice(), [Notice::Pull(p)] if p == id));
    let engine = host.engine();
    let shown = engine.take_revision().unwrap().unwrap().header;
    let ack = Acknowledgement::new(shown.session, shown.revision, shown.generation);
    assert_eq!(engine.acknowledge(ack), Verdict::Accepted);
    let Ok(Answered::Node(Some(node))) = engine.sync(Question::Find {
        test_id: test_id.into(),
    }) else {
        panic!("the setting is missing");
    };
    let target = Target {
        node,
        revision: shown.revision,
        generation: engine.engine().node_generation(node).unwrap(),
    };
    let mut started = Vec::<Started>::new();
    let context = std::ptr::from_mut(&mut started).cast();
    // Each view borrows the origin only until the host frees it.
    unsafe {
        let view = AccountOrigin::view(NonNull::from(&mut host.origin));
        send(view, &target);
        exact_origin_modules_take(view, context, true, receive, cancel);
        exact_account_view_free(view);
        host.settle();
        let view = AccountOrigin::view(NonNull::from(&mut host.origin));
        exact_origin_modules_take(view, context, false, receive, cancel);
        let [(id, name, gesture)] = started.as_slice() else {
            panic!("expected one call, got {started:?}");
        };
        assert_eq!(name, "setLoginItem");
        assert_eq!(*gesture, cfg!(exact_host_appkit));
        assert!(exact_origin_modules_live(view, *id));
        let reply = setting("enabled");
        let answer = || exact_origin_modules_reply(view, *id, true, reply.as_ptr(), reply.len());
        assert!(answer());
        assert!(!answer());
        exact_origin_modules_take(view, context, false, receive, cancel);
        exact_account_view_free(view);
    }
    assert_eq!(started.len(), 1);
}

fn stream_world(target: &str) -> World {
    let mut world = World::local();
    let dir = tempfile::tempdir().unwrap();
    let package = dir.path().join("modules/recorder");
    std::fs::create_dir_all(package.join(target)).unwrap();
    std::fs::write(package.join(target).join("Recorder.swift"), "").unwrap();
    std::fs::write(
        package.join("module.contract"),
        "module:\n  stream titles: string lossless(2)\n",
    )
    .unwrap();
    let entry = dir.path().join("app.contract");
    let source = support::source(world.port, true)
        .replace(
            "  action typeDraft(v: string):",
            r#"  state reading = true
  resource caption = titles() when reading as shape string else empty()
  state heard = ""
  task collect when current(caption) key=caption:
    change(remember)
  action remember:
    heard = `${heard}/${caption}`
  action stop:
    reading = false
  action typeDraft(v: string):"#,
        )
        .replace(
            "      if failed(account):",
            r#"      text caption
      button "Stop" press=stop testId="stop"
      if failed(account):"#,
        );
    std::fs::write(
        &entry,
        format!("use titles from \"local/recorder\"\n{source}"),
    )
    .unwrap();
    let manifest = std::fs::read_to_string(support::root().join("apps/notes/release/app.json"))
        .unwrap()
        .replace(":8787", &format!(":{}", world.port));
    let mut manifest: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    manifest["packages"] = serde_json::json!(["local/recorder"]);
    std::fs::write(dir.path().join("app.json"), manifest.to_string()).unwrap();
    let contract::PortCompiled::Collection(app) =
        contract::compile_path_ported_for_target(&entry, target).unwrap()
    else {
        panic!("the notes are a collection")
    };
    world.app = app;
    world
}

fn sample(app: &mut App, window: u64, ticket: u64, value: &str) -> bool {
    use crate::view::modules::exact_origin_modules_publish;
    let body = serde_json::to_vec(value).unwrap();
    let view = app.view(window);
    let mut taken = false;
    // The view borrows the live origin for this call only.
    unsafe {
        let accepted =
            exact_origin_modules_publish(view, ticket, body.as_ptr(), body.len(), &mut taken);
        exact_account_view_free(view);
        assert_eq!(accepted, taken);
    }
    taken
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fault {
    None,
    WaitForBoth,
    IgnoreStop,
    ReuseTicket,
}

fn read_titles(world: &World, fault: Fault) -> Result<(), Fault> {
    let mut app = App::launch(world);
    let mut former = None;
    for subject in ["acct-a", "acct-b"] {
        app.carrier.pick(subject);
        app.press(A, "sign-in");
        let slow = app.begun(A, "titles", false);
        let fast = app.begun(B, "titles", false);

        if let Some(old) = former {
            let ticket = if fault == Fault::ReuseTicket {
                fast
            } else {
                old
            };
            if sample(&mut app, B, ticket, "previous login") {
                return Err(Fault::ReuseTicket);
            }
        }
        // The other provider has yet to produce its first sample.
        for value in ["first", "second", subject] {
            if fault != Fault::WaitForBoth {
                assert!(sample(&mut app, B, fast, value));
            }
            app.settle();
            if app.engine(B).resource("caption").unwrap().as_str() != Some(value) {
                return Err(Fault::WaitForBoth);
            }
        }
        assert!(!app.engine(A).engine().resource_is_current("caption"));
        if fault != Fault::IgnoreStop {
            app.press(A, "stop");
        }
        if !matches!(app.origin.take(app.views[&A], &[]).as_slice(), [Notice::Cancel(id)] if *id == slow)
        {
            return Err(Fault::IgnoreStop);
        }
        assert!(!sample(&mut app, A, slow, "late"));
        app.close(A);
        assert!(sample(&mut app, B, fast, "still reading"));
        app.open(A);
        app.settle();
        let reopened = app.begun(A, "titles", false);
        app.close(A);
        assert!(!app.origin.perform(reopened, Operation::Live));
        app.press(B, "sign-out");
        assert!(!sample(&mut app, B, fast, "late"));
        former = Some(fast);
        app.open(A);
        app.settle();
    }
    Ok(())
}

#[test]
fn package_streams_follow_the_window_reader_and_login() {
    for target in ["ios", "macos"] {
        let world = stream_world(target);
        read_titles(&world, Fault::None).unwrap();
        for fault in [Fault::WaitForBoth, Fault::IgnoreStop, Fault::ReuseTicket] {
            assert_eq!(read_titles(&stream_world(target), fault), Err(fault));
        }
    }
}

#[test]
fn only_the_readers_window_can_use_its_ticket() {
    use crate::view::modules::*;
    for target in ["ios", "macos"] {
        let world = stream_world(target);
        let mut app = App::signed_in(&world, Seed::None);
        let ticket = app.begun(B, "titles", false);
        let body = br#""finished""#;
        assert!(!sample(&mut app, A, ticket, "wrong window"));
        // Each view borrows the origin until the matching free.
        unsafe {
            let other = app.view(A);
            assert!(!exact_origin_modules_live(other, ticket));
            let mut len = usize::MAX;
            assert!(exact_origin_modules_issuer(other, ticket, &mut len).is_null());
            assert_eq!(len, 0);
            assert!(!exact_origin_modules_reply(
                other,
                ticket,
                true,
                body.as_ptr(),
                body.len()
            ));
            #[cfg(not(exact_host_appkit))]
            assert!(!exact_origin_modules_retire(other, ticket));
            exact_account_view_free(other);
            assert!(sample(&mut app, B, ticket, "still open"));
            let owner = app.view(B);
            assert!(exact_origin_modules_live(owner, ticket));
            assert!(!exact_origin_modules_issuer(owner, ticket, &mut len).is_null());
            assert!(exact_origin_modules_reply(
                owner,
                ticket,
                true,
                body.as_ptr(),
                body.len()
            ));
            assert!(!exact_origin_modules_live(owner, ticket));
            exact_account_view_free(owner);
        }
        app.settle();
        assert_eq!(
            app.engine(B).resource("caption").unwrap().as_str(),
            Some("finished")
        );
    }
}

#[test]
fn a_reader_opened_signed_out_starts_at_sign_in() {
    for target in ["ios", "macos"] {
        let world = stream_world(target);
        let mut app = App::launch(&world);
        assert_eq!(app.states(), ["signed-out"; 2]);
        assert!(app.started(A, false).is_empty());
        assert!(!app.engine(A).engine().resource_is_current("caption"));
        assert_eq!(
            app.engine(A).resource("caption").unwrap().as_str(),
            Some("")
        );
        app.carrier.pick("acct-a");
        app.press(A, "sign-in");
        let ticket = app.begun(A, "titles", false);
        assert!(sample(&mut app, A, ticket, "Reading"));
        app.settle();
        assert_eq!(
            app.engine(A).resource("caption").unwrap().as_str(),
            Some("Reading")
        );
    }
}

#[test]
fn a_busy_login_bounds_lossless_samples_per_reader() {
    for target in ["ios", "macos"] {
        let world = stream_world(target);
        let mut app = App::signed_in(&world, Seed::None);
        let [a, b] = [A, B].map(|window| {
            let notices = app.origin.take(app.views[&window], &[]);
            let [Notice::Start { id, .. }, Notice::Pull(first)] = notices.as_slice() else {
                panic!("no initial demand")
            };
            assert_eq!(id, first);
            assert!(app.origin.perform(*id, Operation::Live));
            *id
        });
        let pulled = |app: &mut App, window, ticket| {
            let notices = app.origin.take(app.views[&window], &[]);
            matches!(notices.as_slice(), [Notice::Pull(id)] if *id == ticket)
        };
        let backend = world.backend();
        let lease = exact_secrets::LeasedBackend::lease(&backend).unwrap();
        // Try one sample past the last pull to check the bridge's bound independently.
        let mut sent = 0;
        while sent < 100 && sample(&mut app, A, a, &sent.to_string()) {
            sent += 1;
            assert_eq!(pulled(&mut app, A, a), sent < 2);
        }
        assert_eq!(sent, 2);
        assert!(sample(&mut app, B, b, "independent"));
        assert!(pulled(&mut app, B, b));
        assert_eq!(app.engine(A).slot("heard").unwrap().as_str(), Some(""));
        drop(lease);
        app.settle();
        for i in sent..100 {
            assert!(pulled(&mut app, A, a));
            assert!(sample(&mut app, A, a, &i.to_string()));
        }
        app.settle();
        let expected = (0..100).map(|i| format!("/{i}")).collect::<String>();
        assert_eq!(
            app.engine(A).slot("heard").unwrap().as_str(),
            Some(expected.as_str())
        );
        assert_eq!(
            app.engine(B).slot("heard").unwrap().as_str(),
            Some("/independent")
        );
    }
}
