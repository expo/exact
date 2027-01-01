//! The client of `dataActor` in a window whose app has more features (LLP 1192 D1).
use super::*;
use crate::data_actor::tests::{module, TALK, TOOK_V1};
use crate::event_streams::socket::tests::{accept, accept_secure, listen, Peer, AUTHORITY};
use layers::tests::{alone, alone_in, labelled, Hand};
use std::io::{Read, Write};

const GOODBYE: (u8, &[u8]) = (8, b"\x03\xe8");

/// Talk with the client of each of two sessions, until each ends its socket.
fn serve<S: Read + Write>(
    accept: impl Fn() -> Peer<S> + Send + 'static,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        for greeting in ["Ada", "Bea"] {
            let mut peer = accept();
            peer.accept(TOOK_V1);
            peer.send(0x81, greeting.as_bytes());
            assert_eq!(peer.receive(), (1, greeting.into()));
            assert_eq!(peer.receive(), (GOODBYE.0, GOODBYE.1.into()));
            peer.ends();
        }
    })
}

/// The app's client of the server at `origin`, whose `live` says what the server sends.
fn client(origin: &str) -> Vec<u8> {
    let script = TALK.replace("ws://ADDRESS", origin);
    module(&script, &[format!("net.websocket {origin}")], &[])
}

/// Describe the app of `source`, whose app.ts is the client of the server at `origin`.
fn described(id: &str, name: &str, source: &str, origin: &str, dev: bool) -> (api::App, Plan) {
    let root = tempfile::tempdir().unwrap();
    described_in(root.path(), (id, name), None, source, origin, dev)
}

/// As [`described`], with the `store` of `host.linux` in app.json.
fn described_in(
    root: &std::path::Path,
    (id, name): (&str, &str),
    store: Option<serde_json::Value>,
    source: &str,
    origin: &str,
    dev: bool,
) -> (api::App, Plan) {
    let write = |name: &str, text: &str| std::fs::write(root.join(name), text).unwrap();
    let mut manifest = serde_json::json!({
        "app": { "id": id, "name": name },
        "dataActor": { "scope": "session-reset", "sources": ["live", "reply", "more", "hold"] }
    });
    if let Some(store) = store {
        manifest["host"] = serde_json::json!({ "linux": { "store": store } });
    }
    write("app.json", &manifest.to_string());
    write("app.ts", "export {};");
    write("app.contract", source);
    let plan = contract::compile_path(&root.join("app.contract")).unwrap();
    let app = api::script::describe(root, &plan, dev, client(origin));
    (app.map_err(String::from).unwrap(), plan)
}

const DRAGS: &str = r##"routes nav:
  home "/"
component App:
  state basket = "empty"
  state phase = "still"
  resource line = live() as shape string else empty()
  mutation told as shape string
  mutation other as shape string
  mutation more as shape string
  mutation held as shape string
  action enter:
    send told = reply()
  action rest:
    send other = plain()
    send more = more()
    send held = hold()
  action leave:
    nav = reset(nav, path("home"))
  action mark(now: string):
    phase = now
  action take(e: DragEvent):
    basket = e.items.map((it) => it.data).join("")
  view:
    column width="100%" gap=12:
      link href="/" draggable=true dataTransfer=DataTransfer(type="x-exact/card", data="milk", effectAllowed="move") dragstart=mark("lifted") width=220 height=70:
        text "Milk"
      view width=280 height=90 background-color="#dfeefe" dropAccept="x-exact/card" dragenter=mark("over") drop=take:
        text `Basket ${basket}`
      button "Sign in" press=enter
      button "Sign out" press=leave
      button "Rest" press=rest
      text phase
      text `Live ${line}.`
"##;

/// Drag the card to what says `to`.
async fn drag(hand: &Hand, to: &str) {
    let over = |text: &'static str, then: &'static [&'static str]| {
        let place = labelled(hand.0.upcast_ref(), text).unwrap();
        async move { hand.over(&place, 0.5, then).await }
    };
    over("Milk", &["mousedown", "1"]).await;
    for text in ["Sign in", "Milk"].into_iter().cycle().take(40) {
        over(text, &[]).await;
        if labelled(hand.0.upcast_ref(), "lifted").is_some() {
            break;
        }
    }
    hand.shows("lifted").await;
    // The target answers before a release can drop. GTK can lose a motion while the drag starts.
    let to = labelled(hand.0.upcast_ref(), to).unwrap();
    for at in [0.4, 0.6].into_iter().cycle().take(40) {
        hand.over(&to, at, &[]).await;
        if labelled(hand.0.upcast_ref(), "over").is_some() {
            break;
        }
    }
    hand.shows("over").await;
    hand.run(&["mouseup", "1"]).await;
}

/// Sign in, drag a card, sign out, and sign in as the next person.
async fn sessions() {
    let hand = Hand::opened("Milk").await;
    hand.click("1", "Sign in").await;
    hand.shows("Live open v1|Ada|.").await;
    drag(&hand, "Basket empty").await;
    hand.shows("Basket milk").await;
    hand.shows("Live open v1|Ada|.").await;
    hand.click("1", "Sign out").await;
    hand.shows("Live .").await;
    // Nothing of the first session reaches the second one.
    hand.click("1", "Sign in").await;
    hand.shows("Live open v1|Bea|.").await;
    hand.0.close();
}

const LOST: &str = "The server missed the end of a socket";

#[test]
#[ignore = "requires Xvfb with xdotool and no window manager"]
fn a_client_signs_in_and_out_beside_drag_and_drop() {
    let name = "script::actor::tests::a_client_signs_in_and_out_beside_drag_and_drop";
    alone(name, sessions(), |name| {
        let (server, address) = listen();
        let served = serve(move || accept(&server));
        let origin = format!("ws://{address}");
        let (app, plan) = described("org.example.basket", &name, DRAGS, &origin, true);
        let (app, plan) = api::script::decode_actor(&api::encode(&app, &plan)?)?;
        present(app, plan, LaunchUrl::default(), false, None)?;
        served.join().map_err(|_| LOST.into())
    });
}

/// The installed release says "Log in", and the update that the next launch opens "Sign in".
#[test]
#[cfg(feature = "signed-updates")]
#[ignore = "requires Xvfb with xdotool and no window manager"]
fn a_client_signs_in_and_out_in_a_signed_update() {
    use updates::tests::{app, renew};
    let name = "script::actor::tests::a_client_signs_in_and_out_in_a_signed_update";
    alone_in(&[("SSL_CERT_FILE", AUTHORITY)], name, sessions(), |_| {
        let (server, address) = listen();
        let served = serve(move || accept_secure(&server));
        let origin = format!("wss://{address}");
        let release = |source: &str| {
            let (app, plan) = described("test.app", "Basket", source, &origin, false);
            api::encode_update(&app, &plan)
        };
        let installed = release(&DRAGS.replace("Sign in", "Log in"))?;
        let (files, install) = app(api::Provider::ScriptActor, installed);
        renew(&files, &install, &release(DRAGS)?);
        install.run()?;
        served.join().map_err(|_| LOST.into())
    });
}

const NOTES: &str = r#"routes nav:
  home "/"
type Note = {
  id: number,
  revision: number,
  title: string,
  body: string,
  folder: string,
  tags: string,
  pinned: bool,
  done: bool,
}
type Library = {
  rows: Note[],
  detail: Note,
  total: number,
  page: number,
  lastPage: number,
  counts: number[],
  generation: number,
}
type SavedNote = {
  id: number,
  revision: number,
}
component App:
  resource line = live() as shape string else empty()
  resource library = listNotes("all", "", 0, 0) as shape Library else empty()
  mutation told as shape string
  mutation other as shape string
  mutation more as shape string
  mutation held as shape string
  mutation saved as shape SavedNote then reread
  mutation checkpoint as shape bool
  mutation discarded as shape bool
  mutation observed as shape number
  mutation deleted as shape number
  derive note = Note(id=0, revision=0, title="Weekly", body="Milk", folder="work", tags="", pinned=false, done=false)
  action enter:
    send told = reply()
  action save:
    send saved = saveNote(note)
  action reread:
    refresh library
  action rest:
    send other = plain()
    send more = more()
    send held = hold()
    send checkpoint = checkpointDraft(note)
    send discarded = discardDraft()
    send observed = libraryVersion()
    send deleted = removeNote(1, 1)
  action leave:
    nav = reset(nav, path("home"))
  view:
    column width="100%" gap=12:
      button "Save" press=save
      button "Sign in" press=enter
      button "Sign out" press=leave
      button "Rest" press=rest
      text `Notes ${library.total}`
      text `Live ${line}.`
"#;

#[test]
#[cfg(feature = "documents")]
#[ignore = "requires Xvfb with xdotool and no window manager"]
fn a_client_signs_in_and_out_beside_a_document_store() {
    let name = "script::actor::tests::a_client_signs_in_and_out_beside_a_document_store";
    let hand = async {
        let hand = Hand::opened("Notes 0").await;
        hand.click("1", "Sign in").await;
        hand.shows("Live open v1|Ada|.").await;
        hand.click("1", "Save").await;
        hand.shows("Notes 1").await;
        hand.shows("Live open v1|Ada|.").await;
        hand.click("1", "Sign out").await;
        hand.shows("Live .").await;
        // The library belongs to the folder, and the client to the session.
        hand.shows("Notes 1").await;
        hand.click("1", "Sign in").await;
        hand.shows("Live open v1|Bea|.").await;
        hand.0.close();
    };
    alone(name, hand, |name| {
        let (server, address) = listen();
        let served = serve(move || accept(&server));
        let root = tempfile::tempdir().unwrap();
        let fieldbook =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/fieldbook");
        std::fs::copy(fieldbook.join("store.rs"), root.path().join("store.rs")).unwrap();
        let manifest = std::fs::read(fieldbook.join("app.json")).unwrap();
        let manifest: serde_json::Value = serde_json::from_slice(&manifest).unwrap();
        let store = Some(manifest["host"]["linux"]["store"].clone());
        let (id, origin) = ("org.example.fieldbook", format!("ws://{address}"));
        let (app, plan) = described_in(root.path(), (id, &name), store, NOTES, &origin, true);
        let provider = api::Provider::Documents;
        let bytes = api::encode(&app, &plan)?;
        let (app, plan) = api::script::decode_window::<false>(&bytes, provider)?;
        let library = root.path().join("library");
        documents::present::<false>(app, plan, LaunchUrl::default(), false, library)?;
        served.join().map_err(|_| LOST.into())
    });
}
