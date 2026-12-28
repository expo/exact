use super::*;
use exact_module_schema::local::{linux_providers, Release};
use gtk4::prelude::*;
use sha2::{Digest, Sha256};
use std::{path::Path, time::Duration, time::Instant};

const NOTE: &str = r#"font "Square" = "assets/Square.ttf"
component App:
  action copy:
    copyText("Two teas")
  view:
    column:
      text "HOME" font-family="Square, monospace"
      button "Copy" press=copy
"#;

/// The application in `root`, as the build of a program that embeds it packs it.
fn pack(root: &Path) -> (Vec<u8>, Release) {
    let manifest =
        r#"{"app":{"id":"org.example.note","name":"Note"},"grants":["clipboard.write"]}"#;
    let font = include_bytes!("../../../../layout/corpus/data/flow-square.ttf");
    std::fs::create_dir(root.join("assets")).unwrap();
    std::fs::write(root.join("assets/Square.ttf"), font).unwrap();
    std::fs::write(root.join("app.json"), manifest).unwrap();
    std::fs::write(root.join("app.contract"), NOTE).unwrap();
    let plan = contract::compile_path(&root.join("app.contract")).unwrap();
    let (release, _) = linux_providers(root, &plan, b"", |_| None).unwrap();
    let app = api::providers::describe(root, &plan, false, [7; 32]).unwrap();
    (api::encode(&app, &plan).unwrap(), release)
}

fn embedded<'a>(bundle: &'a [u8], release: &'a [u8], folder: &'a Path) -> Embedded<'a> {
    Embedded {
        bundle,
        identity: Sha256::digest(bundle).into(),
        release,
        packages: vec![],
        factories: &[],
        entry: LaunchUrl::default(),
        folder,
        size: Some((700, 420)),
    }
}

#[test]
fn seeded_an_embedded_app_passes_the_checks_of_a_packaged_one() {
    let root = tempfile::tempdir().unwrap();
    let (bundle, release) = pack(root.path());
    let good = serde_json::to_vec(&release).unwrap();
    let refused = |release: &[u8], change: &dyn Fn(&mut Embedded)| {
        let mut app = embedded(&bundle, release, root.path());
        change(&mut app);
        present_providers(app).unwrap_err()
    };
    let same = |_: &mut Embedded| {};
    assert_eq!(
        refused(&good, &|app| app.identity[0] ^= 1),
        "Linux executable and application come from different builds"
    );
    let mut other = release.clone();
    other.surface.artifact_id = "org.example.other".into();
    assert_eq!(
        refused(&serde_json::to_vec(&other).unwrap(), &same),
        "Linux module application identity changed"
    );
    let mut other = release;
    other
        .implementations
        .insert("local/meter".into(), "0".repeat(64));
    assert_eq!(
        refused(&serde_json::to_vec(&other).unwrap(), &same),
        "Linux module registry and release disagree"
    );
    let missing = ["--url", "/missing"].map(std::ffi::OsString::from);
    assert_eq!(
        refused(&good, &|app| app.entry =
            LaunchUrl::split(&missing).unwrap().0),
        "Use / for an application without routes."
    );
    assert_eq!(
        refused(&good, &|app| app.size = Some((700, 0))),
        "Use a window size of at least 1 by 1."
    );
}

async fn until<T>(what: &str, find: impl Fn() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(found) = find() {
            return found;
        }
        if Instant::now() > end {
            // The window would keep this program running after a panic in GTK's loop.
            eprintln!("no {what}");
            std::process::exit(1);
        }
        glib::timeout_future(Duration::from_millis(20)).await;
    }
}

/// The button that shows `Copy`.
fn button(root: &gtk4::Widget) -> Option<gtk4::Button> {
    let label = root.downcast_ref::<gtk4::Label>();
    if label.is_some_and(|label| label.text() == "Copy" && label.is_mapped()) {
        return root.ancestor(gtk4::Button::static_type())?.downcast().ok();
    }
    std::iter::successors(root.first_child(), WidgetExt::next_sibling).find_map(|w| button(&w))
}

#[test]
#[ignore = "requires a GTK display with xdotool"]
fn seeded_a_program_opens_an_embedded_app_with_its_size_fonts_and_clipboard() {
    // Fonts and GTK's thread belong to a process, and this program has an argument of its own.
    if std::env::var_os("EXACT_TEST_EMBEDDED").is_none() {
        let name = "a_program_opens_an_embedded_app_with_its_size_fonts_and_clipboard";
        let data = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .arg(format!("desktop::start::tests::seeded_{name}"))
            .args(["--exact", "--ignored", "--nocapture"])
            .env("EXACT_TEST_EMBEDDED", "1")
            .env("XDG_DATA_HOME", data.path())
            .status()
            .unwrap();
        assert!(status.success(), "{status}");
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let (bundle, release) = pack(root.path());
    let release = serde_json::to_vec(&release).unwrap();
    gtk4::init().unwrap();
    let plain = fonts::width("Square");
    let seen = Rc::new(Cell::new(None));
    let found = seen.clone();
    glib::MainContext::default().spawn_local(async move {
        let (window, button) = until("button", || {
            let mut windows = Window::list_toplevels().into_iter();
            windows.find_map(|w| Some((w.clone().downcast::<Window>().ok()?, button(&w)?)))
        })
        .await;
        // The window's own size leaves out the border that GTK draws without a compositor.
        let surface = window.surface().unwrap();
        let size = (surface.width(), surface.height());
        let loaded = fonts::width("Square") != plain;
        let title = window.title().unwrap();
        let mut focus = std::process::Command::new("xdotool")
            .args([
                "search",
                "--sync",
                "--onlyvisible",
                "--name",
                &title,
                "windowfocus",
            ])
            .spawn()
            .unwrap();
        until("focus", || window.is_active().then_some(())).await;
        focus.wait().unwrap();
        button.emit_clicked();
        let clipboard = window.clipboard();
        until("copy", || clipboard.is_local().then_some(())).await;
        let text = clipboard.read_text_future().await.unwrap();
        found.set(Some((size, loaded, text.map(String::from))));
        window.close();
    });
    present_providers(embedded(&bundle, &release, root.path())).unwrap();
    let copied = Some("Two teas".to_owned());
    assert_eq!(seen.take(), Some(((700, 420), true, copied)));
}
