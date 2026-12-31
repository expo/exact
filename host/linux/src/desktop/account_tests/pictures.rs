//! The pictures of declared sources in the window of an account (LLP 1162.003 D3).
use super::*;

const SHOWN: usize = 6;
/// The pictures of the grid and one at a public address.
const READY: usize = SHOWN + 1;

/// Notes with a grid of pictures behind its header.
fn source() -> String {
    fixture::NOTES
        .replacen(
            "collection notes",
            r#"source thumb(id: string) -> Image:
  url "http://127.0.0.1:8787/api/pictures/{id}"
  header "Authorization" "Bearer {secret:auth.access_token}"

collection notes"#,
            1,
        )
        .replacen(
            "  resource wall",
            r#"  state page = "a"
  derive all = ["1", "2", "3", "4", "5", "6"].map(n => page + n)
  derive shown = account.state == "signed-in" ? all : []
  resource pictures = thumb(id) for id in shown
  action turn:
    page = "b"
  resource wall"#,
            1,
        )
        .replacen(
            "        button \"Sign out\"",
            r#"        button `First ${page}1` press=turn
        row gap=4:
          for id, i in shown key=id:
            image (pictures.at(i)?.src ?? "") alt=id width=16 height=16
          image "http://127.0.0.1:1/public" alt="Public" width=16 height=16
        button "Sign out""#,
            1,
        )
}

fn manifest(settings: serde_json::Value) -> String {
    let notes = include_str!("../../../../../apps/notes/release/app.json");
    let mut manifest: serde_json::Value = serde_json::from_str(notes).unwrap();
    manifest["host"]["linux"]["pictureCache"] = settings;
    manifest.to_string()
}

fn described(fixture: &fixture::Notebook) -> Result<(api::App, exact_plan::Plan), api::Refusals> {
    let config = &fixture.config;
    let (envelope, auth) = (config.envelope.clone(), config.auth.clone());
    api::account::describe(fixture.data.path(), envelope, auth, false)
}

fn ready(frame: &Frame) -> usize {
    let shown = |c: &&_| {
        let c: &worker::Control = c;
        c.photo.as_ref().is_some_and(raster::Photo::ready)
    };
    frame.controls.iter().filter(shown).count()
}

#[test]
fn an_account_keeps_its_pictures_until_it_signs_out() {
    let settings = serde_json::json!({ "sources": ["thumb"] });
    let public = crate::reads::pictures::tests::serve();
    let source = source().replace("http://127.0.0.1:1/", &format!("{public}/"));
    let fixture = fixture::notebook_with(&source, &manifest(settings), &[]).unwrap();
    let (app, plan) = described(&fixture).unwrap();
    let packed = api::encode(&app, &plan).unwrap();
    let app = api::account::decode(&packed).unwrap();
    let folder = fixture.data.path().join("pictures");
    let store = Arc::new(SharedStore::new(OAuthMemoryStore::new()));
    let open = |authorize: Authorize| {
        let (root, policy) = (folder.clone(), *app.images.cache.clone().unwrap());
        let answers = Answers {
            images: app.images.clone(),
            pictures: Some(Box::new(move || reads::Reads::cached(root, policy))),
            ..Default::default()
        };
        answering(&fixture, &store, authorize, false, |_| {}, answers)
    };
    let asked = |status: u16| {
        let served = fixture.provider.served();
        let of = |r: &&exact_auth_test_idp::Served| {
            r.path.starts_with("/api/pictures/") && r.status == status
        };
        served.iter().filter(of).count()
    };
    let saved = || {
        let files = std::fs::read_dir(&folder).unwrap().map(Result::unwrap);
        files.filter(|f| f.file_name().len() == 64).count()
    };
    let accounts = Mutex::new(vec!["south", "north"]);
    let (input, mut pages, ended) = open(Arc::new(move |step, _| {
        let account = accounts.lock().unwrap().pop().unwrap();
        granted(step, account)
    }));
    let send = |action| input.send(action).unwrap();
    let press = |frame: &Frame, name: &str| {
        send(Action::Presented(frame.receipt.id));
        send(Action::Press(target(frame, name).unwrap()));
    };
    let outside = page(&mut pages);
    press(&outside, "Sign in");
    let first = wait_for(&input, &mut pages, |f| ready(f) == READY);
    assert_eq!((asked(200), saved()), (SHOWN, SHOWN));

    // The provider ends the token: each request is sent again after one refresh.
    fixture.provider.expire_access();
    press(&first, "First a1");
    wait_for(&input, &mut pages, |f| {
        target(f, "First b1").is_some() && ready(f) == READY
    });
    assert_eq!((asked(200), saved()), (2 * SHOWN, 2 * SHOWN));
    assert_eq!(fixture.provider.refreshes(), 1);
    send(Action::End);
    ended().unwrap();

    let accounts = Mutex::new(vec!["south"]);
    let (input, mut pages, ended) = open(Arc::new(move |step, _| {
        let account = accounts.lock().unwrap().pop();
        granted(step, account.expect("the first launch signed in"))
    }));
    let send = |action| input.send(action).unwrap();
    let press = |frame: &Frame, name: &str| {
        send(Action::Presented(frame.receipt.id));
        send(Action::Press(target(frame, name).unwrap()));
    };
    let again = wait_for(&input, &mut pages, |f| ready(f) == READY);
    assert_eq!(asked(200), 2 * SHOWN, "a restart asked for a kept picture");
    press(&again, "Sign out");
    let outside = wait_for(&input, &mut pages, |f| target(f, "Sign in").is_some());
    assert_eq!((ready(&outside), saved()), (0, 0));
    press(&outside, "Sign in");
    wait_for(&input, &mut pages, |f| ready(f) == READY);
    assert_eq!(asked(200), 3 * SHOWN, "a picture of the first account");
    send(Action::End);
    ended().unwrap();
}

/// The collection opens without a server, and so do the pictures.
#[test]
fn an_expired_token_and_no_server_leave_the_kept_pictures() {
    const LASTS: Duration = Duration::from_secs(1);
    let public = crate::reads::pictures::tests::serve();
    let source = source().replace("http://127.0.0.1:1/", &format!("{public}/"));
    let settings = manifest(serde_json::json!({ "sources": ["thumb"] }));
    let fixture = fixture::notebook_lasting(LASTS, &source, &settings).unwrap();
    let (app, _) = described(&fixture).unwrap();
    let folder = fixture.data.path().join("pictures");
    let store = Arc::new(SharedStore::new(OAuthMemoryStore::new()));
    let open = |authorize: Authorize| {
        let (root, policy) = (folder.clone(), *app.images.cache.clone().unwrap());
        let answers = Answers {
            images: app.images.clone(),
            pictures: Some(Box::new(move || reads::Reads::cached(root, policy))),
            ..Default::default()
        };
        answering(&fixture, &store, authorize, false, |_| {}, answers)
    };
    let (input, mut pages, ended) = open(Arc::new(|step, _| north(step)));
    let outside = page(&mut pages);
    input.send(Action::Presented(outside.receipt.id)).unwrap();
    let sign_in = target(&outside, "Sign in").unwrap();
    input.send(Action::Press(sign_in)).unwrap();
    wait_for(&input, &mut pages, |f| ready(f) == READY);
    input.send(Action::End).unwrap();
    ended().unwrap();

    fixture
        .provider
        .set_faults(exact_auth_test_idp::FaultConfig {
            reject_bearer: true,
            http_500_token: true,
            ..Default::default()
        });
    // Every token was issued before now.
    std::thread::sleep(LASTS);
    let (input, mut pages, ended) = open(Arc::new(|_, _| panic!("the account is signed in")));
    wait_for(&input, &mut pages, |f| ready(f) == READY);
    input.send(Action::End).unwrap();
    ended().unwrap();
}

/// The size of a picture needs its file, also when no `image` shows it.
#[test]
fn an_account_window_reads_the_size_of_a_picture_it_does_not_show() {
    let shown = "            image (pictures.at(i)?.src ?? \"\") alt=id width=16 height=16\n          image \"http://127.0.0.1:1/public\" alt=\"Public\" width=16 height=16";
    let size = "            text `${id} is ${pictures.at(i)?.width ?? 0} wide`";
    let source = source();
    assert!(source.contains(shown));
    let source = source.replace(shown, size);
    let settings = manifest(serde_json::json!({ "sources": ["thumb"] }));
    let fixture = fixture::notebook_with(&source, &settings, &[]).unwrap();
    let (app, plan) = described(&fixture).unwrap();
    assert!(super::super::pictures::fetches(&app, &plan));
}

/// Signing out of one copy must not take the pictures of another.
#[test]
fn each_copy_of_an_app_has_its_own_pictures() {
    let settings = manifest(serde_json::json!({ "sources": ["thumb"] }));
    let fixture = fixture::notebook_with(&source(), &settings, &[]).unwrap();
    let (app, _) = described(&fixture).unwrap();
    let account = api::account::get(&app).unwrap();
    let cache = fixture.data.path().join("cache");
    let copies = ["/one/app", "/two/app"].map(|path| {
        let path = std::path::Path::new(path);
        let namespace = account.namespace(&app.id, false, path).unwrap();
        crate::desktop::account_reads(&app, &namespace, || Ok(cache.clone())).unwrap()
    });
    let folders = std::fs::read_dir(cache.join("accounts")).unwrap();
    assert_eq!(folders.count(), copies.len());
}

#[test]
fn an_account_window_names_the_picture_that_it_cannot_ask_for() {
    let keep = || serde_json::json!({ "sources": ["thumb"] });
    let shape = "a source that answers `Image` is a GET";
    let elsewhere = source().replacen(
        "url \"http://127.0.0.1:8787/api/pictures",
        "url \"https://pictures.example/api",
        1,
    );
    let open = elsewhere.replacen(
        "/{id}\"\n  header \"Authorization\" \"Bearer {secret:auth.access_token}\"",
        "/{id}\"",
        1,
    );
    let header = source().replacen(
        "/{id}\"\n",
        "/{id}\"\n  header \"X-Token\" \"{secret:auth.access_token}\"\n",
        1,
    );
    let owned = serde_json::json!({ "account": "draftText", "sources": ["thumb"] });
    for (source, settings, cause) in [
        (elsewhere, keep(), shape),
        (header, keep(), shape),
        (open, keep(), "send auth.secret in `Authorization`"),
        (source(), owned, "Remove pictureCache.account"),
    ] {
        let fixture = fixture::notebook_with(&source, &manifest(settings), &[]).unwrap();
        let refusal = described(&fixture).unwrap_err().to_string();
        assert!(refusal.contains(cause), "{refusal}");
    }
}
