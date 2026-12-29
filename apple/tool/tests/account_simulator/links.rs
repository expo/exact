//! A link belongs to the scene that received it, including while sign-in replaces its page.
use super::*;

fn linked(port: u16, windows: bool) -> build::Product {
    let app = notebook_at(port, |source| {
        let mut text = source
            .replace(
                "    column gap=8:",
                r#"    column gap=8 padding=60:
      if top(nav).name == "note":
        text `Route ${top(nav).params.id}`
      else:
        text "Home"
      button "Mark" press=mark buttonStyle="bordered-prominent" width=200
      if marked:
        text "Marked""#,
            )
            .replace(
                "  state draftText",
                "  state marked = false\n  action mark:\n    marked = true\n  state draftText",
            );
        if windows {
            text = text
                .replace(
                    "  action home:",
                    r#"  action another:
    openWindow(path("note", "second"))
  action done:
    close()
  action home:"#,
                )
                .replace(
                    "      if marked:",
                    r#"      button "Another" press=another
      button "Close" press=done
      button "Leave" press=home
      if marked:"#,
                );
        }
        text
    });
    std::fs::write(
        app.path().join("app.forma"),
        "forma links\n\ntheme\n  AccentColor = #c8102e\n",
    )
    .unwrap();
    build::build_app_from(OPTIONS, "account-links", &app.path().join("app.contract")).unwrap()
}

#[test]
#[ignore = "opens links on fresh iPhone and iPad Simulators"]
fn account_links_open_in_the_receiving_scene() {
    let idp = provider(0, "acct-a");
    let driver = Driver::build();
    for windows in [false, true] {
        let app = linked(port(&idp), windows);
        let device = if windows {
            simulator::Simulator::pad("x-ios-account-links")
        } else {
            simulator::Simulator::fresh_named("x-ios-account-links")
        }
        .unwrap();
        device.install(&app).unwrap();
        let mut script = vec![
            "open exact3:///notes/out",
            "wait Sign in",
            "see out",
            "ink accent=Mark",
        ];
        if windows {
            // The second window leaves its linked page before signing in. The first stays.
            script.extend([
                "tap Another",
                "wait Route second",
                "open exact3:///notes/left",
                "wait Route left",
                "tap Leave",
                "wait Home",
            ]);
        }
        script.extend([
            "tap Sign in",
            "sheet required",
            "wait Signed in as acct-a",
            "see signed",
        ]);
        if windows {
            script.extend([
                "tap Close",
                "away",
                "activate",
                "wait Route out",
                "see returned",
            ]);
        }
        script.extend([
            "terminate",
            "open exact3:///notes/cold",
            "wait Signed in as acct-a",
            "see cold",
            "tap Mark",
            "wait Marked",
        ]);
        if windows {
            script.extend(["tap Another", "wait Route second", "ink second=Mark"]);
        }
        script.extend(["open exact3:///notes/warm", "wait Route warm", "see warm"]);
        if windows {
            script.extend(["tap Close", "away", "activate", "wait Marked", "see first"]);
        }
        script.extend(["tap Sign out", "wait Sign in", "see left"]);
        let seen = driver.drive(&device, &app.identifier, &script);
        let shows = |name: &str, label: &str| seen[name].last().unwrap().iter().any(|l| l == label);
        for (step, place) in [
            ("out", "out"),
            (if windows { "returned" } else { "signed" }, "out"),
            ("cold", "cold"),
            ("warm", "warm"),
        ] {
            assert!(shows(step, &format!("Route {place}")), "{step} {seen:?}");
        }
        if windows {
            assert!(
                shows("signed", "Home") && !shows("signed", "Route left"),
                "{seen:?}"
            );
            assert_eq!(seen["second"][0], ["#C8102E"]);
            assert!(
                !shows("warm", "Route second")
                    && shows("first", "Marked")
                    && shows("first", "Route cold")
                    && !shows("first", "Route warm"),
                "{seen:?}"
            );
        } else {
            assert!(shows("warm", "Marked"), "{seen:?}");
        }
        assert!(shows("left", "Home"), "{seen:?}");
        assert_eq!(seen["accent"][0], ["#C8102E"]);
    }
}
