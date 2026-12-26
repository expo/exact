//! A signed-in app reads its safe area and its scrollers through the account's own view.
use super::*;

/// The signed-in Notes with the geometry guide's example above it, over forty rows and over one.
fn measured(port: u16) -> build::Product {
    product_of(port, OPTIONS, |text| {
        let below = |id: &str| {
            format!(
                "(match scrollMetrics(\"{id}\") {{ case some(m) => `${{m.scrollTop + m.clientHeight < m.scrollHeight}}`, case none => \"none\" }})"
            )
        };
        let look = format!(
            "  action look:\n    long = {}\n    short = {}\n  action sized(width: number, height: number):\n    look()\n",
            below("feed"),
            below("one")
        );
        // An iPhone page reads its safe area only if it covers the screen.
        let root = "    column gap=8:\n";
        assert_eq!(text.matches(root).count(), 1);
        let covering =
            "    column gap=8 viewport-fit=\"cover\" padding-top=\"env(safe-area-inset-top)\":\n";
        let mut text = text.replacen(root, covering, 1);
        for (at, more) in [
            ("type Clock = {", "type Screen = { safeAreaTop: number }\n"),
            (
                "  state draftText",
                "  state long = \"unread\"\n  state short = \"unread\"\n",
            ),
            (
                "  resource wall",
                "  resource screen = exactViewport() as shape Screen\n",
            ),
            ("  action home:\n", &look),
            (
                "      if !signedIn && !pending(signInAttempt):\n",
                r#"      text `Long ${long}`
      text `Short ${short}`
      text `Inset ${screen.safeAreaTop > 0}`
      scroll id="feed" height=300 resize=sized scrollend=look:
        for i in range(40) key=i:
          text `Row ${i}`
      scroll id="one" height=60 resize=sized:
        text "One row"
"#,
            ),
        ] {
            assert_eq!(text.matches(at).count(), 1, "{at}");
            text = text.replacen(at, &format!("{more}{at}"), 1);
        }
        text
    })
}

#[test]
#[ignore = "drives Notebook signed in on a Simulator the test creates"]
fn a_scroller_answers_in_a_signed_in_app() {
    let idp = provider(0, "acct-a");
    let app = measured(port(&idp));
    let device = simulator::Simulator::fresh_named("account-scroller").unwrap();
    device.install(&app).unwrap();
    Driver::build().drive(
        &device,
        &app.identifier,
        &[
            "launch",
            "wait Long true",
            "wait Short false",
            "wait Inset true",
            "tap Sign in",
            "sheet required",
            "wait Signed in as acct-a",
            "wait Long true",
            "swipe",
            "swipe",
            "swipe",
            "wait Long false",
            "wait Short false",
        ],
    );
}
