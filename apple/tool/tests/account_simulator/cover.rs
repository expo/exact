//! An app with an account places its page like any other app: in the safe area or, with
//! `viewport-fit="cover"`, on the whole screen, above the keyboard, and with the page's colour
//! behind the bars.
use super::*;

/// Read the document insets and the frame of the visible page or sheet.
const PAGES: &str = r#"routes nav:
  home "/"
  next "/next"

type Screen = { safeAreaTop: number, safeAreaBottom: number }

DATA
component App:
  state place = ""
  state draft = ""
  resource screen = exactViewport() as shape Screen
STATE
  action look(id: string):
    let box = frame(id)
    place = `${id} from ${box.y} for ${box.height}`
  action type(text: string):
    draft = text
  action push:
    nav = push(nav, path("next"))
  action sheet:
    showModal("sheet")
  view:
    main FIT navigationKey=`${top(nav).id}` width="100%" height="100%" background-color="navy" color="white":
      for e in stack(nav) key=e.id:
        column id=e.name navigationKey=`${e.id}` position="absolute" inset=0 padding-top=160 gap=12:
          text `Safe ${screen.safeAreaTop} ${screen.safeAreaBottom}`
          text `Placed ${place}`
          button `Place ${e.name}` press=look(e.name)
          button "Open next" press=push
          button "Open sheet" press=sheet
          input value=draft input=type aria-label="Draft"
SIGN
      dialog id="sheet" aria-label="Sheet":
        column id="box" gap=12 padding=20:
          text `Safe ${screen.safeAreaTop} ${screen.safeAreaBottom}`
          text `Placed ${place}`
          button "Place box" press=look("box")
"#;

/// What `PAGES` needs to be an app with an account: data, state and buttons.
const ACCOUNT: [&str; 3] = [
    r#"type Note = { id: string, title: string }
type Account = { state: string, subject: string }
type AuthOutcome = { ok: bool, message: string }

collection notes: Note key id origin:
  order (id asc)
  partition account keep-sealed
"#,
    r#"  resource account = exactAccount() as shape Account
  mutation entry as shape AuthOutcome
  action enter:
    send entry = exactSignIn()
"#,
    r#"          if account.state == "signed-in":
            text `Signed in as ${account.subject}`
          else:
            button "Sign in" press=enter
      list virtualized=true height=48 estimated-item-height=48:
        for n in notes:
          row height=48:
            text n.title
"#,
];

fn pages(fit: &str, parts: [&str; 3]) -> String {
    let mut text = PAGES.replace("FIT", fit);
    for (at, part) in ["DATA\n", "STATE\n", "SIGN\n"].into_iter().zip(parts) {
        assert_eq!(text.matches(at).count(), 1, "{at}");
        text = text.replace(at, part);
    }
    text
}

/// Keep only the measurements, since the account app also shows sign-in controls.
fn placed(seen: &BTreeMap<String, Vec<Vec<String>>>) -> BTreeMap<&'static str, Vec<String>> {
    ["home", "next", "sheet", "keys", "clock"]
        .into_iter()
        .map(|name| {
            let labels = seen[name].last().unwrap();
            let measurements = labels
                .iter()
                .filter(|label| {
                    label.starts_with("Safe ")
                        || label.starts_with("Placed ")
                        || label.starts_with('#')
                })
                .cloned()
                .collect();
            (name, measurements)
        })
        .collect()
}

#[test]
#[ignore = "drives four small apps on fresh Simulators"]
fn an_app_with_an_account_places_its_page_like_any_other() {
    let idp = provider(0, "acct-a");
    let driver = Driver::build();
    for (fit, covers) in [(r#"viewport-fit="cover""#, true), ("", false)] {
        let account = product_of(port(&idp), OPTIONS, |_| pages(fit, ACCOUNT));
        let plain = tempfile::tempdir().unwrap();
        let source = plain.path().join("app.contract");
        std::fs::write(&source, pages(fit, [""; 3])).unwrap();
        let manifest = r#"{"app":{"name":"Placing","id":"org.example.placing"}}"#;
        std::fs::write(plain.path().join("app.json"), manifest).unwrap();
        let plain = build::build_path(OPTIONS, "account-cover-plain", &source, true).unwrap();
        // Each variant needs an empty Keychain and a fresh sign-in prompt.
        let device = simulator::Simulator::fresh_named("x-ios-account-cover").unwrap();
        // `enter` signs in, and `shown` waits for the signed-in page of the second launch.
        let drive = |app: &build::Product, enter: &[&str], shown: &[&str]| {
            let script = [
                &["launch"],
                enter,
                &["tap Place home", "see home", "ink clock"],
                &["tap Open next", "tap Place next", "see next"],
                &["tap Open sheet", "tap Place box", "see sheet"],
                &["launch"],
                shown,
                &["type Draft=a", "tap Place home", "see keys"],
            ];
            placed(&driver.drive(&device, &app.identifier, &script.concat()))
        };
        device.install(&plain).unwrap();
        let expected = drive(&plain, &[], &[]);
        let home = &expected["home"];
        let keys = &expected["keys"];
        for (page, id) in [
            ("home", "home"),
            ("next", "next"),
            ("sheet", "box"),
            ("keys", "home"),
        ] {
            let labels = &expected[page];
            assert!(labels[0].starts_with("Safe "), "{labels:?}");
            assert!(
                labels[1].starts_with(&format!("Placed {id} from ")),
                "{labels:?}"
            );
        }
        let top: f32 = home[0].split_whitespace().nth(1).unwrap().parse().unwrap();
        if covers {
            assert!(top > 0., "{home:?}");
        } else {
            assert_eq!(top, 0., "{home:?}");
        }
        assert_eq!(expected["clock"][0] == "#000080", covers, "{expected:?}");
        assert_ne!(home[1], keys[1], "the page ends at the keyboard");
        device.install(&account).unwrap();
        assert_eq!(drive(&account, &[], &[]), expected, "signed out, {fit}");
        let signed_in = "wait Signed in as acct-a";
        let enter = ["tap Sign in", "sheet required", signed_in];
        assert_eq!(
            drive(&account, &enter, &[signed_in]),
            expected,
            "signed in, {fit}"
        );
    }
}
