//! An app with an account keeps one scene on an iPad.
use super::*;

/// The signed-in Notes with a button that asks for another window.
fn windowed(port: u16) -> build::Product {
    product_of(port, OPTIONS, |text| {
        let mut text = text.to_owned();
        for (from, to) in [
            (
                "  action home:\n",
                "  action another:\n    openWindow(path(\"note\", \"other\"))\n  action home:\n",
            ),
            (
                "        button \"Sign out\" press=signOut testId=\"sign-out\"\n",
                "        button \"Sign out\" press=signOut testId=\"sign-out\"\n        button \"Open another\" press=another\n",
            ),
        ] {
            assert_eq!(text.matches(from).count(), 1, "{from}");
            text = text.replacen(from, to, 1);
        }
        text
    })
}

#[test]
#[ignore = "drives Notebook signed in on an iPad Simulator the test creates"]
fn an_app_with_an_account_has_one_window_on_an_ipad() {
    let idp = provider(0, "acct-a");
    let app = windowed(port(&idp));
    let device = simulator::Simulator::pad("account-one-scene").unwrap();
    device.install(&app).unwrap();
    let script = [
        "launch",
        "tap Sign in",
        "sheet required",
        "wait Signed in as acct-a",
        "type New note=alpha-note",
        "tap Add note",
        "wait alpha-note",
        "tap Open another",
        "wait Choose a note from this account to edit it.",
        "see opened",
        "menu Notes",
    ];
    let seen = Driver::build().drive(&device, &app.identifier, &script);
    let count = |name: &str, label: &str| {
        let labels = seen[name].last().unwrap();
        labels.iter().filter(|shown| *shown == label).count()
    };
    assert_eq!(count("opened", &signed_in_as("acct-a")), 1, "{seen:?}");
    assert_eq!(count("menu", "New Window"), 0, "{seen:?}");
}
