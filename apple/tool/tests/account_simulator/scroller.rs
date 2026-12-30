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
            "  action look:\n    long = {}\n    short = {}\n  action sized(width: number, height: number):\n    look()\n  action seen(e: IntersectionObserverEntry):\n    end = `${{e.isIntersecting}}`\n",
            below("feed"),
            below("one")
        );
        let mut text = text.to_owned();
        for (at, more) in [
            ("type Clock = {", "type Screen = { safeAreaTop: number }\n"),
            (
                "  state draftText",
                "  state long = \"unread\"\n  state short = \"unread\"\n  state end = \"unread\"\n",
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
      text `End ${end}`
      text `Top ${screen.safeAreaTop}`
      scroll id="feed" height=300 resize=sized scrollend=look:
        for i in range(40) key=i:
          text `Row ${i}`
        text "Last row" intersect=seen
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
            // The host lays the page out inside the safe area.
            "wait Top 0",
            "wait Long true",
            "wait Short false",
            "wait End false",
            "tap Sign in",
            "sheet required",
            "wait Signed in as acct-a",
            // Signing in shows a new view, which measures its elements itself.
            "wait Long true",
            "swipe One row",
            "swipe One row",
            "swipe One row",
            "wait Long false",
            "wait End true",
            "wait Short false",
        ],
    );
}

#[test]
#[ignore = "presses a button in a local collection on an owned simulator"]
fn a_press_scrolls_the_page_in_a_collection() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(
        root().join("apps/notes/fixtures/local/app.json"),
        dir.path().join("app.json"),
    )
    .unwrap();
    let source = dir.path().join("app.contract");
    std::fs::write(
        &source,
        r#"type Note = { id: string }
collection notes: Note key id origin:
  order (id)
component App:
  state offset = 0
  action down:
    scrollBy(0, 120)
  action report(x: number, y: number):
    offset = y
  view:
    column:
      text `Offset ${offset}`
      button "Down" press=down
      scroll document height=300 scroll=report:
        for i in range(10) key=i:
          text `Row ${i}` height=100 flex-shrink=0
      list virtualized=true height=100 estimated-item-height=48:
        for note in notes:
          row height=48:
            text note.id
"#,
    )
    .unwrap();
    let app = build::build_path(OPTIONS, "collection-scroll", &source, true).unwrap();
    let device = simulator::Simulator::fresh_named("f3-apple-collection-page-scroll").unwrap();
    device.install(&app).unwrap();
    Driver::build().drive(
        &device,
        &app.identifier,
        &["launch", "wait Offset 0", "tap Down", "wait Offset 120"],
    );
}
