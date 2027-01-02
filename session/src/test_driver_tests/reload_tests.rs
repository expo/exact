use super::*;

#[test]
fn seeded_stored_settings_precede_initializers_and_reload_keeps_edits() {
    let out = run_inline(
        r#"component App:
  state draft = "" persist
  state tags: string[1] = [] persist
  state initial = draft
  state edits = 0
  action edit(value: string):
    draft = value
    edits = edits + 1
  view:
    column testId="root":
      input value=draft input=edit aria-label="Note" testId="note"

test "previous account":
  stored draft "old note"
  stored tags ["work"]
  expect state initial == "old note"
  expect state tags == ["work"]
test "restore before initialization":
  stored draft "unfinished"
  expect state initial == "unfinished"
  expect state tags == []
  type "note" "tea"
  expect state edits == 1
  resize 320x500
  reload
  expect layout "root" width == 320
  expect state initial == "tea"
  expect state edits == 0
  type "note" "coffee"
  reload
  expect state draft == "coffee"
test "fresh install":
  expect state draft == ""
  reload
  expect state draft == ""
"#,
    );
    assert_eq!(out.text, "3 tests, 0 failed", "{:?}", out.findings);
}

#[test]
fn a_record_survives_reload_and_can_be_stored_before_a_test() {
    let out = run_inline(
        r#"type Game = { title: string, by: option<string> }
component App:
  state games: Game[4] = [] persist
  derive told = games.map(g => `${g.title} ${g.by ?? "nobody"}`).join(",")
  action add:
    games = games.concat([Game(title="new", by=none)]).slice(0, 4)
  view:
    button "Add" press=add testId="add"

test "records":
  stored games [["old", "me"]]
  expect state told == "old me"
  tap "add"
  reload
  expect state told == "old me,new nobody"
"#,
    );
    assert_eq!(out.text, "1 tests, 0 failed", "{:?}", out.findings);
}

#[test]
fn seeded_invalid_settings_fail_before_open_instead_of_taking_the_default() {
    let dir = Dir::fresh().unwrap();
    let limit = 256 * 1024;
    let full = "ø".repeat((limit - 2) / 2);
    let source = format!(
        r#"component App:
  state draft = "" persist
  state tags: string[1] = [] persist
  state edits = 0
  view:
    text draft

test "unknown":
  stored typo "hello"
test "transient":
  stored edits 1
test "wrong type":
  stored draft false
test "too many":
  stored tags ["a", "b"]
test "one byte over":
  stored draft "{full}x"
test "at the limit":
  stored draft "{full}"
  expect state draft == "{full}"
"#
    );
    std::fs::write(dir.0.join("app.contract"), &source).unwrap();
    let out = exact_test(&dir.0, "app.contract");
    assert_eq!(out.text, "6 tests, 5 failed", "{:?}", out.findings);
    let rows = failures(&out);
    let bound = format!("{limit} bytes");
    for (i, reason) in ["persist", "persist", "string", "maximum 1", &bound]
        .iter()
        .enumerate()
    {
        let error = &rows[i].1[0];
        let at = out.findings[i].range.as_ref().unwrap();
        assert_eq!(&source[at.start..at.end], "stored", "{error}");
        assert_eq!(at.line, 9 + 2 * i);
        assert!(
            error.contains("stored") && error.contains(reason),
            "{error}"
        );
        assert!(out.result["tests"][i]["checkpoint"].is_null());
    }
}

pub(super) fn single_test_reload(app: &Path, items: &str, build: crate::cli::AppBuilder) {
    let mode = CompileMode::Authored;
    std::fs::write(app.join("items.ts"), items).unwrap();
    let reload = r#"test "reload reuses bytecode with fresh state"
  clock settle
  expect text "status" == "Hill 1"
  reload
  clock settle
  expect text "status" == "Hill 1"
"#;
    std::fs::write(app.join("app.test.contract"), reload).unwrap();
    let tests = parse(app, reload, mode).unwrap();
    let plan = crate::startup::suite_source(app, mode).unwrap();
    let mut uncached = SuitePlan::new(plan, true, Some(build));
    uncached.build.cache = None;
    let (at, error) = TestApp {
        suite: Some(&uncached),
        ..TestApp::new(app, &crate::built_carrier())
    }
    .run(&tests[0], mode, |_, _| Ok(()))
    .unwrap_err();
    assert_eq!(at.line, 4);
    assert!(error.contains("missing items.ts"), "{error}");

    std::fs::write(app.join("items.ts"), items).unwrap();
    let out = crate::cli::test_with_builder(&request(app, "app.test.contract"), build);
    assert_eq!(out.text, "1 tests, 0 failed", "{:?}", out.findings);
}

#[test]
fn seeded_launch_time_survives_reload_and_resolves_each_tests_zone_at_its_instant() {
    let out = run_inline(
        r#"type Clock = { epochAtZero: number, utcOffset: number, timeZone: string }
component App:
  resource wall = exactTime() as shape Clock
  view:
    column:
      text `${wall.epochAtZero} ${wall.utcOffset} ${wall.timeZone}` testId="clock"
      text `${utcOffsetAt(1772944200000, wall.timeZone) ?? 0} ${utcOffsetAt(1772955000000, wall.timeZone) ?? 0}` testId="history"
      text formatDate(1772944200000, utcOffsetAt(1772944200000, wall.timeZone) ?? 0, "iso") testId="day"

test "winter":
  epoch "2026-12-06T15:00:00Z"
  time-zone "America/St_Johns"
  expect text "clock" == "1796569200000 -210 America/St_Johns"
  reload
  expect text "clock" == "1796569200000 -210 America/St_Johns"
  clock +30000
  reload
  expect text "clock" == "1796569230000 -210 America/St_Johns"
  clock +2.5
  reload
  expect text "clock" == "1796569230002.5 -210 America/St_Johns"
test "cross the spring transition":
  epoch "2026-03-08T06:59:59Z"
  time-zone "America/New_York"
  expect text "clock" == "1772953199000 -300 America/New_York"
  expect text "history" == "-300 -240"
  expect text "day" == "2026-03-07"
  clock +1000
  reload
  expect text "clock" == "1772953200000 -240 America/New_York"
  expect text "history" == "-300 -240"
  expect text "day" == "2026-03-07"
test "summer":
  time-zone "America/St_Johns"
  epoch 1782864000000
  expect text "clock" == "1782864000000 -150 America/St_Johns"
test "default zone":
  epoch "2026-07-01"
  expect text "clock" == "1782864000000 0 UTC"
test "default instant":
  time-zone "Asia/Kolkata"
  expect text "clock" == "0 330 Asia/Kolkata"
test "unconfigured":
  expect text "clock" == "0 0 UTC"
  clock +10
  reload
  expect text "clock" == "10 0 UTC"
"#,
    );
    assert_eq!(out.text, "6 tests, 0 failed", "{:?}", out.findings);
}

#[test]
fn seeded_collection_launch_checks_the_clock_and_the_stored_settings() {
    let dir = Dir::fresh().unwrap();
    std::fs::write(
        dir.0.join("app.json"),
        r#"{"app":{"id":"dev.exact.clock","name":"Clock"}}"#,
    )
    .unwrap();
    std::fs::write(
        dir.0.join("app.contract"),
        r#"type Note = { id: string }
collection notes: Note key id origin:
  order (id)
type Clock = { epochAtZero: number, utcOffset: number, timeZone: string }
type Media = { prefersReducedMotion: bool }
component App:
  state draft = "" persist
  resource media = exactViewport() as shape Media
  resource wall = exactTime() as shape Clock
  view:
    column:
      text `${wall.epochAtZero} ${wall.utcOffset} ${wall.timeZone}` testId="clock"
      text (media.prefersReducedMotion ? "Still" : "Moving") testId="motion"
      list virtualized=true height=200 estimated-item-height=40:
        for note in notes:
          text note.id
"#,
    )
    .unwrap();
    std::fs::write(
        dir.0.join("app.test.contract"),
        r#"test "unknown zone":
  time-zone "Invalid/City"
test "invalid date":
  epoch "2026-02-30"
test "fixed offset":
  epoch "1970-01-01T01:00:01+01:00"
  time-zone "Asia/Tokyo"
  prefer prefers-reduced-motion reduce
  expect text "motion" == "Still"
  prefer prefers-reduced-motion no-preference
  expect text "motion" == "Moving"
  expect text "clock" == "1000 540 Asia/Tokyo"
  clock +30000
  reload
  expect text "clock" == "31000 540 Asia/Tokyo"
test "collection setting":
  stored draft 1
"#,
    )
    .unwrap();
    let out = exact_test(&dir.0, "app.test.contract");
    assert_eq!(out.text, "4 tests, 3 failed", "{:?}", out.findings);
    let rows = failures(&out);
    assert!(rows[0].1[0].contains("unknown time zone"));
    assert!(rows[1].1[0].contains("invalid test epoch"));
    assert!(rows[2].1.is_empty());
    let error = &rows[3].1[0];
    assert!(
        error.contains("stored") && error.contains("string"),
        "{error}"
    );
}

#[test]
fn seeded_preferences_reach_the_first_view_and_follow_the_test_through_reload() {
    let out = run_fixture(
        r#"type Media = { prefersReducedMotion: bool, prefersColorScheme: string, width: number, keyboardHeight: number }
type Page = { visibilityState: string, hasFocus: bool, persisted: bool, restores: number }
component App:
  resource media = exactViewport() as shape Media
  resource page = exactPage() as shape Page
  view:
    column:
      text `${media.prefersReducedMotion} ${media.prefersColorScheme} ${media.width} ${media.keyboardHeight}` testId="media"
      text `${page.visibilityState} ${page.hasFocus} ${page.persisted} ${page.restores}` testId="page"
      view width="1rem" testId="unit"
      AtLaunch(reduced=media.prefersReducedMotion)
component AtLaunch(reduced: bool):
  state initial = reduced
  view:
    text (initial ? "Still" : "Moving") testId="launch"
"#,
        r#"prefer prefers-color-scheme dark

test "motion and text size":
  prefer prefers-reduced-motion reduce
  prefer root-font-size "53px"
  size 320x500
  expect text "launch" == "Still"
  expect text "media" == "true dark 320 0"
  expect layout "unit" width == 53
  reload
  expect text "media" == "true dark 320 0"
  resize 480x600
  expect layout "unit" width == 53
  keyboard height 110
  prefer prefers-reduced-motion no-preference
  prefer root-font-size "24"
  expect text "launch" == "Still"
  expect text "media" == "false dark 480 110"
  expect layout "unit" width == 24
  reload
  expect text "launch" == "Moving"
  expect text "media" == "false dark 480 0"
  expect layout "unit" width == 24

test "hidden at launch":
  prefer visibility-state hidden
  prefer prefers-color-scheme light
  expect text "media" == "false light 390 0"
  expect layout "unit" width == 17
  expect text "page" == "hidden false false 0"
  prefer visibility-state visible
  expect text "page" == "visible true false 0"
  prefer visibility-state hidden
  reload
  expect text "page" == "hidden false false 0"

test "fresh page":
  expect text "page" == "visible true false 0"
test "invalid value":
  prefer prefers-reduced-motion sometimes
test "invalid unit":
  prefer root-font-size "12pxpx"
test "invalid font":
  prefer root-font-size "NaN"
test "unknown name":
  expect layout "unit" width == 17
  prefer unknown banana
"#,
    );
    assert_eq!(out.text, "7 tests, 4 failed", "{:?}", out.findings);
    let rows = failures(&out);
    for (row, word) in rows[3..]
        .iter()
        .zip(["sometimes", "12pxpx", "NaN", "unknown"])
    {
        assert!(row.1[0].contains(word), "{row:?}");
    }
    let launch = &out.findings[0];
    assert_eq!(launch.lost.as_deref(), Some("Nothing ran."));
    assert!(launch.actual.is_none());
    assert_eq!(out.findings[3].lost.as_deref(), Some("The test failed."));
}

fn notes_app() -> Dir {
    let dir = Dir::fresh().unwrap();
    std::fs::write(
        dir.0.join("app.json"),
        r#"{"app":{"id":"dev.exact.notes","name":"Notes"}}"#,
    )
    .unwrap();
    std::fs::write(
        dir.0.join("app.contract"),
        r#"type Note = { id: string, title: string }
collection notes: Note key id origin:
  order (id)
component Notes:
  action add:
    write added = notes.add(Note(title="Saved"))
  derive ready = current(notes) && !pending(added)
  view:
    column:
      text "Notes" user-select="text" testId="heading"
      button "Add" press=add testId="add"
      list virtualized=true height=200 estimated-item-height=40:
        for n in notes:
          text n.title testId=n.title
"#,
    )
    .unwrap();
    dir
}

#[test]
fn collection_tests_mount_selectable_text() {
    let dir = notes_app();
    std::fs::write(
        dir.0.join("app.test.contract"),
        r#"test "read the heading":
  expect text "heading" == "Notes"
"#,
    )
    .unwrap();
    let outcome = exact_test(&dir.0, "app.test.contract");
    assert_eq!(outcome.text, "1 tests, 0 failed", "{:?}", outcome.findings);
}

#[test]
fn collection_cases_and_reloads_share_the_compilation() {
    let dir = notes_app();
    let tests = contract::tests(
        r#"test "a reload keeps the note":
  clock until state ready == true within 10000
  tap "add"
  clock until state ready == true within 10000
  expect text "Saved" == "Saved"
  reload
  clock until state ready == true within 10000
  expect text "Saved" == "Saved"
test "a new case starts empty":
  clock until state ready == true within 10000
  expect tree missing "Saved"
"#,
    )
    .unwrap();
    let plan = crate::startup::suite_source(&dir.0, CompileMode::Authored).unwrap();
    std::fs::write(dir.0.join("app.contract"), "invalid").unwrap();
    let suite = SuitePlan::new(plan, true, None);
    let carrier = crate::built_carrier();
    let app = TestApp {
        suite: Some(&suite),
        ..TestApp::new(&dir.0, &carrier)
    };
    for test in tests {
        let (run, _) = app.authored(&test).unwrap();
        assert!(
            run.failures.is_empty() && run.assertions.is_empty() && run.unknown.is_none(),
            "{run:?}"
        );
    }
}

#[test]
fn seeded_secret_signs_the_first_request_and_stays_out_of_reports() {
    let dir = Dir::fresh().unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../apps/notes/release");
    for name in ["app.contract", "app.json"] {
        std::fs::copy(fixture.join(name), dir.0.join(name)).unwrap();
    }
    let seed = r#"stored secret "auth.access_token" "fixture-canary""#;
    let suite = format!(
        r#"test "signed in":
  {seed}
  answer fetch "http://127.0.0.1:8787/api/me" with 200 {{"subject":"fixture"}}
  open "/"
  expect tree has "sign-out"
  expect fetch "http://127.0.0.1:8787/api/me" has header "Authorization"
  expect request GET "http://127.0.0.1:8787/api/me"
  reload
  expect fetch "http://127.0.0.1:8787/api/me" times == 2
  tap "sign-out"
  expect stored secret "auth.access_token" none
  reload
  expect tree has "sign-in"
test "fresh":
  expect tree has "sign-in"
  expect no requests
"#
    );
    let run = |source: &str| {
        std::fs::write(dir.0.join("app.test.contract"), source).unwrap();
        let out = exact_test(&dir.0, "app.test.contract");
        let report = format!("{} {} {:?}", out.text, out.result, out.findings);
        assert!(!report.contains("fixture-canary"));
        report
    };
    let report = run(&suite);
    assert!(report.contains("2 tests, 0 failed"), "{report}");
    let missing = run(&suite.replace(seed, ""));
    assert!(missing.contains("no HTTP requests"), "{missing}");
    let wrong = run(&suite
        .replace("request GET", "request POST")
        .replace("tap \"sign-out\"", ""));
    assert!(
        wrong.contains("Authorization") && wrong.contains("<secret auth.access_token>"),
        "{wrong}"
    );
    assert!(wrong.contains("still stored"), "{wrong}");
    let undeclared = run(&suite.replace("auth.access_token", "missing.token"));
    assert!(
        undeclared.contains("missing.token") && undeclared.contains("secret.keep"),
        "{undeclared}"
    );
    let cases = contract::tests(&suite).unwrap();
    let json = contract::tests_json(&cases);
    assert!(!format!("{cases:?}{json}").contains("fixture-canary"));
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(json[0]["steps"][0]["name"], "auth.access_token");
}

#[test]
fn seeded_secret_grants_fill_headers_without_an_account() {
    let dir = Dir::fresh().unwrap();
    let write = |path, text| std::fs::write(dir.0.join(path), text).unwrap();
    write(
        "app.ts",
        r#"export const grants = "secret.keep app.session";"#,
    );
    write(
        "app.contract",
        r#"type Item = { title: string }
source load(id: number) -> Item:
  url "https://fixture.example/item"
  header "Authorization" "Bearer {secret:app.session}"
component App:
  state id = 0
  resource item = load(id) as shape Item else empty(title="Loading")
  action next:
    id = id + 1
  view:
    column:
      text (failed(item) ? "Sign in" : item.title) testId="status"
      button "Next" press=next testId="next"
"#,
    );
    write(
        "app.test.contract",
        r#"open "/"
test "signed":
  stored secret "app.session" "fixture-canary"
  answer fetch "https://fixture.example/" with 200 {"title":"Soup"}
  expect request GET "https://fixture.example/item"
  expect text "status" == "Soup"
test "absent":
  expect no requests
  expect text "status" == "Sign in"
  expect no failures
test "absent in a burst":
  burst
    tap "next"
    tap "next"
  expect text "status" == "Sign in"
  expect no failures
test "invalid header":
  stored secret "app.session" "fixture-canary\n"
  expect no requests
  expect text "status" == "Sign in"
"#,
    );
    let out = exact_test(&dir.0, "app.test.contract");
    assert_eq!(out.text, "4 tests, 0 failed", "{:?}", out.findings);
    assert!(!out.result.to_string().contains("fixture-canary"));
}

#[test]
fn the_initial_test_window_is_main() {
    let dir = Dir::fresh().unwrap();
    std::fs::write(
        dir.0.join("app.contract"),
        r#"type Page = { name: string }
component App:
  resource page = exactPage() as shape Page
  view:
    text page.name testId="name"
test "first window":
  expect text "name" == "main"
"#,
    )
    .unwrap();
    let out = exact_test(&dir.0, "app.contract");
    assert_eq!(out.text, "1 tests, 0 failed", "{:?}", out.findings);
}

#[test]
fn the_test_locale_reaches_initializers_and_survives_reload() {
    let dir = Dir::fresh().unwrap();
    let write = |path: &str, body: &str| std::fs::write(dir.0.join(path), body).unwrap();
    std::fs::create_dir(dir.0.join("strings")).unwrap();
    write(
        "app.json",
        r#"{"app":{"id":"org.example.locale","name":"Locale"},"strings":{"base":"en"}}"#,
    );
    write("strings/en.json", r#"{"title":"Total"}"#);
    write("strings/fr.json", r#"{"title":"Total"}"#);
    write(
        "app.contract",
        r#"type Place = { locale: string, resolvedLocale: string }
component App:
  resource place = exactTime() as shape Place
  state n = formatNumber(1.5, "decimal")
  view:
    column:
      text n testId="number"
      text `${place.locale} ${place.resolvedLocale}` testId="place"
"#,
    );
    write(
        "app.test.contract",
        r#"test "French":
  locale "fr"
  expect text "number" == "1,5"
  reload
  expect text "number" == "1,5"
test "regional locale":
  locale "fr-CA"
  expect text "number" == "1,5"
  expect text "place" == "fr-CA fr"
test "locale without a table":
  locale "de"
  expect text "number" == "1.5"
  expect text "place" == "de en"
test "default":
  expect text "number" == "1.5"
"#,
    );
    let out = exact_test(&dir.0, "app.test.contract");
    assert_eq!(out.text, "4 tests, 0 failed", "{:?}", out.findings);
    for tag in ["f", "fr_FR", "fr--CA", "not a tag"] {
        write(
            "app.test.contract",
            &format!(
                "test \"invalid\":\n  locale \"{tag}\"\n  expect text \"number\" == \"1.5\"\n"
            ),
        );
        let out = exact_test(&dir.0, "app.test.contract");
        let expected = format!("invalid locale {tag:?}");
        assert!(
            out.findings.iter().any(|f| f.message.contains(&expected)),
            "{tag:?}: {:?}",
            out.findings
        );
    }
}

const TABS: &str = r#"routes nav:
  home "/" Home
  other "/other" Other
type Account = { state: string, subject: string, error: string }
component App:
  state tab = "" restore
  state marks = [1, 2] restore
  state units = "C" persist
  action pick:
    tab = "A"
    marks = [3]
    units = "F"
    nav = go(nav, "/other")
  action leave:
    nav = reset(nav, "/")
  view:
    column:
      text tab
      button "Pick" press=pick testId="pick"
      button "Leave" press=leave testId="leave"
      outlet
component Home:
  view:
    text "Home"
component Other:
  view:
    text "Other" testId="other"
"#;

#[test]
fn a_reload_keeps_the_restore_states_of_the_hosts_that_do() {
    let dir = Dir::fresh().unwrap();
    std::fs::write(dir.0.join("app.contract"), TABS).unwrap();
    let test = |targets: &[&str], tab: &str, marks: &str| {
        let steps = format!(
            r#"test "a returning window":
  tap "pick"
  expect tree has "other"
  reload
  expect tree missing "other"
  expect state tab == "{tab}"
  expect state marks == {marks}
  expect state units == "F"
  reload
  expect state tab == "{tab}"
  tap "pick"
  tap "leave"
  expect state tab == ""
  tap "pick"
  reload
  expect state tab == "{tab}"
"#
        );
        std::fs::write(dir.0.join("app.test.contract"), steps).unwrap();
        let names = targets.iter().map(ToString::to_string).collect();
        let mut request = request(&dir.0, "app.test.contract");
        if !targets.is_empty() {
            request.args = [("target", Some(exact_op::Arg::Strings(names)))].into();
        }
        let out = crate::cli::authored_test(&request);
        assert!(out.findings.is_empty(), "{targets:?} {:?}", out.findings);
        assert!(out.text.contains("1 tests, 0 failed"), "{}", out.text);
    };
    test(&[], "A", "[3]");
    test(&["web", "android"], "A", "[3]");
    test(&["macos", "ios", "linux"], "", "[1, 2]");
}

#[test]
fn a_stored_restore_state_opens_with_its_value() {
    let limit = 16 * 1024;
    let over = "x".repeat(limit - 1);
    let source = TABS.to_owned()
        + &format!(
            r#"
test "stored":
  stored tab "B"
  expect state tab == "B"
  expect state marks == [1, 2]
  reload
  expect state tab == "B"
  tap "leave"
  expect state tab == ""
test "another type":
  stored tab 1
test "too long":
  stored tab "{over}"
"#
        );
    let out = run_inline(&source);
    assert_eq!(out.text, "3 tests, 2 failed", "{:?}", out.findings);
    let rows = failures(&out);
    assert!(rows[1].1[0].contains("type string"), "{rows:?}");
    assert!(rows[2].1[0].contains("exceeds 16384 bytes"), "{rows:?}");
}

/// A browser tab limits each state. An Android activity saves all of them or none.
#[test]
fn a_reload_keeps_the_restore_states_that_the_host_has_room_for() {
    let fits = "x".repeat(16 * 1024 - 2);
    let source = format!(
        r#"component App:
  state first = "" restore
  state second = "" restore
  state short = "" restore
  action small:
    second = "B"
  action fill:
    first = "{fits}"
    second = "{fits}"
    short = "A"
  action over:
    second = "{fits}x"
    short = "C"
  action clear:
    forget second
  view:
    column:
      button "Small" press=small testId="small"
      button "Fill" press=fill testId="fill"
      button "Lengthen" press=over testId="over"
      button "Clear" press=clear testId="clear"
"#
    );
    let steps = |first: &str, short: &str, second: &str, small: &str| {
        format!(
            r#"test "both fit":
  tap "fill"
  reload
  expect state first == "{first}"
  expect state second == "{first}"
  expect state short == "{short}"
test "the last one that fitted":
  tap "small"
  tap "over"
  reload
  expect state second == "{second}"
  expect state short == "{small}"
test "forgotten before it was too long":
  tap "small"
  tap "clear"
  tap "over"
  reload
  expect state second == ""
  expect state short == "{small}"
"#
        )
    };
    let tab = steps(&fits, "A", "B", "C");
    restore_test(&source, &[], &tab, "3 tests, 0 failed");
    restore_test(&source, &["web"], &tab, "3 tests, 0 failed");
    let activity = steps("", "", "", "");
    restore_test(&source, &["android"], &activity, "3 tests, 0 failed");
}

/// Run `steps` for `targets` and return the messages of the tests that fail.
fn restore_test(source: &str, targets: &[&str], steps: &str, count: &str) -> Vec<String> {
    let dir = Dir::fresh().unwrap();
    std::fs::write(dir.0.join("app.contract"), source).unwrap();
    std::fs::write(dir.0.join("app.test.contract"), steps).unwrap();
    let mut request = request(&dir.0, "app.test.contract");
    if !targets.is_empty() {
        let names = targets.iter().map(ToString::to_string).collect();
        request.args = [("target", Some(exact_op::Arg::Strings(names)))].into();
    }
    let out = crate::cli::authored_test(&request);
    assert!(out.text.ends_with(count), "{} {:?}", out.text, out.findings);
    failures(&out).into_iter().flat_map(|row| row.1).collect()
}

/// The `stored` that takes the record of an Android activity over the limit is refused, and the
/// longest one that is not refused comes back after a reload.
#[test]
fn stored_counts_the_whole_record_of_an_android_activity() {
    let source = |clear: &str| {
        format!(
            r#"component App:
  state first = "" restore
  state second = "" restore
  state other = "declared" restore
  action act:
    {clear}
  view:
    button "Act" press=act
"#
        )
    };
    for (clear, unchosen) in [
        ("forget other", ""),
        ("other = \"x\"", "other=\"declared\""),
    ] {
        let source = source(clear);
        let plan = contract::compile(&source).unwrap();
        let schema = exact_plan_observe::state_schema(&plan).unwrap();
        let digest = exact_core_engine::app::NavSnapshot::route_table_digest(&plan);
        let record = |first: usize| {
            let first = "x".repeat(first);
            format!("EXWS1 0 {digest} {schema} -\nfirst=\"{first}\"\nsecond=\"B\"\n{unchosen}\n")
        };
        let room = 16 * 1024 - record(0).len();
        let steps = |length: usize| {
            let first = "x".repeat(length);
            format!(
                r#"test "stored":
  stored second "B"
  stored first "{first}"
  expect state second == "B"
  reload
  expect state first == "{first}"
  expect state second == "B"
"#
            )
        };
        restore_test(&source, &["android"], &steps(room), "1 tests, 0 failed");
        let over = steps(room + 1);
        let why = restore_test(&source, &["android"], &over, "1 tests, 1 failed");
        assert!(why[0].contains("stored first takes"), "{why:?}");
        restore_test(&source, &["web"], &over, "1 tests, 0 failed");
    }
}

#[test]
fn a_restore_state_belongs_to_the_account_that_chose_it() {
    let source = TABS.replacen(
        "  view:\n    column:\n",
        r#"  resource account = exactAccount() as shape Account
  mutation attempt as shape Attempt
  action sign_out:
    send attempt = exactSignOut()
  view:
    column:
      button "Sign out" press=sign_out testId="sign-out"
"#,
        1,
    );
    let answer = |state, subject| {
        format!(
            r#"  answer call "exactAccount" with {{ "state": "{state}", "subject": "{subject}", "error": "" }}
"#
        )
    };
    let (signed_in, signed_out) = (answer("signed-in", "ann"), answer("signed-out", ""));
    let other = answer("signed-in", "bob");
    let source = "type Attempt = { ok: bool, code: string, message: string, retryable: bool }\n"
        .to_owned()
        + &source
        + &format!(
            r#"
test "the same account":
{signed_in}  tap "pick"
  expect state tab == "A"
  reload
  expect state tab == "A"
test "nobody":
{signed_out}  tap "pick"
  reload
  expect state tab == ""
test "another account":
{signed_in}  tap "pick"
{other}  reload
  expect state tab == ""
{signed_in}  reload
  expect state tab == ""
test "signed out before the reload":
{signed_in}  tap "pick"
{signed_out}  reload
  expect state tab == ""
{signed_in}  reload
  expect state tab == "A"
test "signed out in the open window":
{signed_in}  tap "pick"
{signed_out}  tap "sign-out"
  expect state tab == ""
{signed_in}  reload
  expect state tab == ""
test "stored":
  stored tab "B"
{signed_in}"#
        );
    let dir = Dir::fresh().unwrap();
    let manifest = r#"{
  "app": { "id": "com.example.reader", "name": "Reader" },
  "auth": {
    "kind": "oauth2-pkce",
    "issuer": "https://id.example",
    "clientId": "android",
    "authorizationEndpoint": "https://id.example/authorize",
    "tokenEndpoint": "https://id.example/token",
    "userInfoEndpoint": "https://id.example/me",
    "resource": "https://example.org/books",
    "scopes": ["openid"],
    "callback": "com.example.reader:/oauth",
    "secret": "auth.access_token"
  }
}"#;
    std::fs::write(dir.0.join("app.json"), manifest).unwrap();
    std::fs::write(dir.0.join("app.contract"), source).unwrap();
    let out = exact_test(&dir.0, "app.contract");
    assert_eq!(out.text, "6 tests, 1 failed", "{:?}", out.findings);
    let rows = failures(&out);
    assert!(rows[5].1[0].contains("signed-in account"), "{rows:?}");
}

/// Three versions of one app: a root state, a store that holds it, and the store under another
/// alias. Each test names the state as the source of its version does.
#[test]
fn a_keyed_state_keeps_its_value_in_a_store_and_under_another_alias() {
    let root = include_str!("../../../engine/core-plan/tests/fixtures/scheme-root.contract");
    let store = include_str!("../../../engine/core-plan/tests/fixtures/scheme-store.contract");
    let renamed = store.replace("appearance", "look");
    for (app, name) in [
        (root, "scheme"),
        (store, "appearance.scheme"),
        (&renamed, "look.scheme"),
    ] {
        // The value is the one that the first version saved.
        let test = format!(
            r#"
test "upgrade":
  stored scheme "dark"
  expect state {name} == "dark"
  tap "light"
  clock until state {name} == "light" within 1000
  reload
  expect state {name} == "light"
  expect state {name} == state {name}

test "the source's name":
  stored {name} "dark"
  expect text "shown" == "dark"

test "fresh install":
  expect state {name} == "system"
"#
        );
        let out = run_inline(&format!("{app}{test}"));
        assert_eq!(out.text, "3 tests, 0 failed", "{name}: {:?}", out.findings);
    }
    // Without the key the store starts from its declared value.
    let plain = store.replace(" key=\"scheme\"", "");
    let test =
        "\ntest \"upgrade\":\n  stored scheme \"dark\"\n  expect text \"shown\" == \"dark\"\n";
    assert_ne!(
        run_inline(&format!("{plain}{test}")).text,
        "1 tests, 0 failed"
    );
}

/// `forget` removes the value under the state's `key`, and not the one of a state with that name.
#[test]
fn forget_finds_a_keyed_state_in_a_store_and_beside_its_namesake() {
    let store = include_str!("../../../engine/core-plan/tests/fixtures/scheme-store.contract");
    let store = store.replace(
        "    column:\n",
        "    column:\n      button \"Forget\" press=appearance.clear() testId=\"forget\"\n",
    );
    let store = store.replace(
        "\ncomponent App",
        "  action clear:\n    forget scheme\n\ncomponent App",
    );
    let steps = r#"
test "forgotten":
  tap "light"
  tap "forget"
  reload
  expect state appearance.scheme == "system"
"#;
    let out = run_inline(&format!("{store}{steps}"));
    assert_eq!(out.text, "1 tests, 0 failed", "{:?}", out.findings);
    let traded = r#"component App:
  state a = "declared" persist key="b"
  state b = "declared" persist key="a"
  action both:
    a = "kept"
    b = "kept"
    forget a
  view:
    button "Both" press=both testId="both"

test "traded":
  tap "both"
  reload
  expect state a == "declared"
  expect state b == "kept"
"#;
    let out = run_inline(traded);
    assert_eq!(out.text, "1 tests, 0 failed", "{:?}", out.findings);
}

/// Each target reads the keys of its own file of a store.
#[test]
fn a_test_finds_the_key_in_the_file_of_its_platform() {
    let fixture = include_str!("../../../engine/core-plan/tests/fixtures/scheme-store.contract");
    let (store, app) = fixture.split_once("\n\n").unwrap();
    let dir = Dir::fresh().unwrap();
    for (name, text) in [
        ("app.contract", format!("use Appearance from \"./look.contract\" by platform\n\n{app}")),
        ("look.contract", store.replace(" key=\"scheme\"", "")),
        ("look.ios.contract", store.into()),
        ("look.web.contract", store.replace("key=\"scheme\"", "key=\"theme\"")),
        (
            "app.test.contract",
            "test \"kept\":\n  stored appearance.scheme \"dark\"\n  expect state appearance.scheme == \"dark\"\n".into(),
        ),
    ] {
        std::fs::write(dir.0.join(name), text).unwrap();
    }
    for target in [None, Some("ios"), Some("web"), Some("android")] {
        let mut request = request(&dir.0, "app.test.contract");
        let names = target.map(|name: &str| exact_op::Arg::Strings(vec![name.into()]));
        request.args = [("target", names)].into();
        let out = crate::cli::authored_test(&request);
        assert!(
            out.text.ends_with("1 tests, 0 failed"),
            "{target:?}: {} {:?}",
            out.text,
            out.findings
        );
    }
}
