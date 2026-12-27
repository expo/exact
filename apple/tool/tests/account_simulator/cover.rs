//! An app with an account places its page like any other app: in the safe area or, with
//! `viewport-fit="cover"`, on the whole screen, above the keyboard, and with the page's colour
//! behind the bars.
use super::*;

/// Each page says what the safe area covers and where it stands itself.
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

/// The labels with a number, on the page, on a page pushed over it and on a sheet over both,
/// then on the page above the keyboard, and the colour behind the clock.
fn placed(seen: &BTreeMap<String, Vec<Vec<String>>>) -> Vec<(&'static str, Vec<String>)> {
    let names = ["home", "next", "sheet", "keys", "clock"];
    let numbers = names.map(|name| {
        let labels = seen[name].last().unwrap().iter();
        let kept = ["Safe ", "Placed ", "#"];
        let numbers = labels.filter(|label| kept.iter().any(|start| label.starts_with(start)));
        (name, numbers.cloned().collect())
    });
    numbers.to_vec()
}

#[test]
#[ignore = "drives four small apps on a Simulator the test creates"]
fn an_app_with_an_account_places_its_page_like_any_other() {
    let idp = provider(0, "acct-a");
    let device = simulator::Simulator::fresh_named("account-cover").unwrap();
    let driver = Driver::build();
    for (fit, covers) in [(r#"viewport-fit="cover""#, true), ("", false)] {
        let account = product_of(port(&idp), OPTIONS, |_| pages(fit, ACCOUNT));
        let plain = tempfile::tempdir().unwrap();
        let source = plain.path().join("app.contract");
        std::fs::write(&source, pages(fit, [""; 3])).unwrap();
        let manifest = r#"{"app":{"name":"Placing","id":"org.example.placing"}}"#;
        std::fs::write(plain.path().join("app.json"), manifest).unwrap();
        let plain = build::build_app_from(OPTIONS, "account-cover-plain", &source).unwrap();
        // `enter` signs in, and `shown` waits for the signed-in page of the second launch.
        let drive = |app: &build::Product, enter: &[&str], shown: &[&str]| {
            device.install(app).unwrap();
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
        let expected = drive(&plain, &[], &[]);
        let (home, keys) = (&expected[0].1, &expected[3].1);
        assert_eq!(home[0].starts_with("Safe 0 "), !covers, "{home:?}");
        assert_eq!(
            home[1].starts_with("Placed home from 0 for "),
            covers,
            "{home:?}"
        );
        assert_ne!(home[1], keys[1], "the page ends at the keyboard");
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
