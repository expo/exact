//! Each account has persisted values of its own (LLP 1231.000 D4).
use super::*;
use crate::desktop::language::tests::{alone, TABLES};

fn counter() -> fixture::Notebook {
    let source = fixture::NOTES
        .replacen(
            "component Notes:\n",
            "component Notes:\n  state count = 1 persist\n",
            1,
        )
        .replacen(
            "  action typeDraft",
            "  action more:\n    count = count + 1\n  action german:\n    setLocale(\"de\")\n  action typeDraft",
            1,
        )
        .replacen(
            "    column gap=8:\n",
            "    column gap=8:\n      button `Count ${count} ${t(\"greeting\", name=\"Exact\")}` press=more\n      button \"German\" press=german\n",
            1,
        );
    let manifest = include_str!("../../../../../apps/notes/release/app.json");
    fixture::notebook_with(&source, manifest, TABLES).unwrap()
}

/// The count and the greeting that the page shows.
fn count(frame: &Frame) -> Option<&str> {
    let counts = (frame.controls.iter()).filter_map(|c| c.name.strip_prefix("Count "));
    counts.last()
}

/// Press `button` and wait for the page that `ready` accepts.
fn press(
    input: &Sender<Action>,
    pages: &mut Pages,
    shown: &Frame,
    button: &str,
    ready: impl Fn(&Frame) -> bool,
) -> Frame {
    input.send(Action::Presented(shown.receipt.id)).unwrap();
    let button = target(shown, button).unwrap();
    input.send(Action::Press(button)).unwrap();
    wait_for(input, pages, ready)
}

#[test]
fn seeded_an_account_opens_with_its_own_saved_value_and_language() {
    let name =
        "account::tests::saved::seeded_an_account_opens_with_its_own_saved_value_and_language";
    let person = |test: &mut std::process::Command| {
        test.env("LANG", "en_US.UTF-8").env_remove("LANGUAGE");
    };
    alone(name, person, || {
        let fixture = counter();
        let store = Arc::new(SharedStore::new(OAuthMemoryStore::new()));
        let people = Arc::new(Mutex::new(vec!["north", "south", "north"].into_iter()));
        let open = || {
            let people = people.clone();
            let authorize: Authorize =
                Arc::new(move |step, _| granted(step, people.lock().unwrap().next().unwrap()));
            window_of(&fixture, &store, authorize, false, |_| {})
        };
        let outside = |f: &Frame| target(f, "Sign in").is_some();
        let inside = |f: &Frame| target(f, "New note").is_some();
        let shows = |text: &'static str| move |f: &Frame| count(f) == Some(text);

        // What nobody signed in chooses lasts for that page.
        let (input, mut pages, ended) = open();
        let page = wait_for(&input, &mut pages, outside);
        assert_eq!(count(&page), Some("1 Hello, Exact"));
        let page = press(
            &input,
            &mut pages,
            &page,
            "Count 1 Hello, Exact",
            shows("2 Hello, Exact"),
        );
        let page = press(&input, &mut pages, &page, "Sign in", inside);
        assert_eq!(count(&page), Some("1 Hello, Exact"), "north");
        let page = press(
            &input,
            &mut pages,
            &page,
            "Count 1 Hello, Exact",
            shows("2 Hello, Exact"),
        );
        let page = press(&input, &mut pages, &page, "German", shows("2 Hallo, Exact"));
        let page = press(&input, &mut pages, &page, "Sign out", outside);
        assert_eq!(count(&page), Some("1 Hello, Exact"), "nobody after north");
        let page = press(&input, &mut pages, &page, "Sign in", inside);
        assert_eq!(count(&page), Some("1 Hello, Exact"), "south");
        input.send(Action::Presented(page.receipt.id)).unwrap();
        input.send(Action::End).unwrap();
        ended().unwrap();

        let (input, mut pages, ended) = open();
        let page = wait_for(&input, &mut pages, inside);
        let page = press(&input, &mut pages, &page, "Sign out", outside);
        assert_eq!(count(&page), Some("1 Hello, Exact"), "nobody after south");
        let page = press(&input, &mut pages, &page, "Sign in", inside);
        assert_eq!(count(&page), Some("2 Hallo, Exact"), "north again");
        input.send(Action::Presented(page.receipt.id)).unwrap();
        input.send(Action::End).unwrap();
        ended().unwrap();

        // North is still signed in.
        let (input, mut pages, ended) = open();
        let page = wait_for(&input, &mut pages, inside);
        assert_eq!(count(&page), Some("2 Hallo, Exact"), "after a relaunch");
        input.send(Action::End).unwrap();
        ended().unwrap();
    });
}
