//! `web_routes.separate` and the report beside it (LLP 1177.022.000). The fixtures put a
//! marker in each route's view, and the checks look for it in the published files.
use crate::census::{Census, PublicationWork};
use crate::{build_for, drawing, Build, ColdEntries, Envelope};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn paragraphs(marker: &str, count: usize) -> String {
    (0..count)
        .map(|i| format!("        text \"{marker} paragraph {i}\"\n"))
        .collect()
}

/// Two routes, a shared counter and `count` paragraphs on each. `admin` opens the second
/// route's conditional and `extra` adds a button to the shared part.
fn app(admin: &str, extra: &str, count: usize) -> String {
    format!(
        "routes nav:\n  home \"/\" render=build:\n    admin \"/admin\" render=build\n\
         component App:\n  state n = 0\n  action inc:\n    n = n + 1\n  action go:\n    {}\n  view:\n    column:\n\
         \x20     link href=path(\"admin\"):\n        text \"Admin\"\n\
         \x20     button press=inc:\n        text `count ${{n}}`\n{extra}\
         \x20     if top(nav).name == \"home\":\n{}        text `home ${{n}}`\n\
         \x20     {admin}:\n{}        text `admin ${{n}}`\n",
        if extra.is_empty() { "n = 0" } else { extra_action(extra) },
        paragraphs("HOME-VIEW", count),
        paragraphs("ADMIN-VIEW", count),
    )
}

const OWN: &str = "if top(nav).name == \"admin\"";
const PUSHES: &str = "      button press=go title=\"push\":\n        text \"Go\"\n";
const OPENS: &str = "      button press=go title=\"open\":\n        text \"Go\"\n";

fn extra_action(extra: &str) -> &'static str {
    match extra {
        PUSHES => "nav = push(nav, path(\"admin\"))",
        _ => "openURL(\"https://example.com/\")",
    }
}

fn publish(
    source: &str,
    separate: Option<Value>,
    work: PublicationWork,
) -> (Envelope, tempfile::TempDir) {
    let temp = tempfile::tempdir().unwrap();
    let mut manifest = json!({"app": {"id": "test.loading", "name": "Loading"}});
    if let Some(routes) = separate {
        manifest["web_routes"] = json!({ "separate": routes });
    }
    std::fs::write(temp.path().join("app.json"), manifest.to_string()).unwrap();
    std::fs::write(temp.path().join("app.contract"), source).unwrap();
    let result = build(temp.path(), &temp.path().join("site"), work);
    (result, temp)
}

fn build(app: &Path, out: &Path, work: PublicationWork) -> Envelope {
    let mut census = Census::default();
    census.publication_work = std::rc::Rc::new(work);
    build_for(
        &Build {
            app: app.into(),
            out: out.into(),
            development: false,
            fragment: None,
        },
        None,
        ColdEntries::Automatic,
        drawing::Transport::Worker,
        crate::Measure::RawOnly,
        &mut census,
    )
}

fn read(temp: &tempfile::TempDir, file: &str) -> String {
    std::fs::read_to_string(temp.path().join("site").join(file)).unwrap()
}

/// The document and every module its first load names, read without the builder's own reader.
fn first_load(temp: &tempfile::TempDir, file: &str) -> String {
    let mut text = read(temp, file);
    let regions = temp.path().join("site/regions");
    let modules: Vec<PathBuf> = std::fs::read_dir(regions)
        .map(|dir| dir.map(|e| e.unwrap().path()).collect())
        .unwrap_or_default();
    let mut added = true;
    let mut seen = std::collections::BTreeSet::new();
    while std::mem::take(&mut added) {
        for path in &modules {
            let name = path.file_name().unwrap().to_str().unwrap();
            let named = text.contains(&format!("import(\"regions/{name}\")"))
                || text.contains(&format!("verifiedRegion(\"regions/{name}\""))
                || text.contains(&format!("src=\"/regions/{name}\""));
            if named && seen.insert(name.to_owned()) {
                text.push_str(&std::fs::read_to_string(path).unwrap());
                added = true;
            }
        }
    }
    text
}

fn refusal(result: &Envelope) -> &str {
    assert_eq!(result.exit_code, 1, "{:?}", result.findings);
    let [finding] = result.findings.as_slice() else {
        panic!("one finding: {:?}", result.findings);
    };
    &finding.message
}

#[test]
fn a_required_route_leaves_the_page_that_carried_it() {
    let source = app(OWN, "", 14);
    let (plain, temp) = publish(&source, None, Default::default());
    assert_eq!(plain.exit_code, 0, "{:?}", plain.findings);
    assert!(first_load(&temp, "index.html").contains("ADMIN-VIEW"));
    let loading = &plain.result["route_loading"];
    assert_eq!(loading["not_separate"]["admin"]["kind"], "carried");
    assert_eq!(loading["blocked_by"], json!([super::WEIGHT]));
    assert!(plain.text.contains("Other pages carry the views of: admin"));

    let (listed, temp) = publish(&source, Some(json!(["admin"])), Default::default());
    assert_eq!(listed.exit_code, 0, "{:?}", listed.findings);
    let home = first_load(&temp, "index.html");
    assert!(home.contains("HOME-VIEW") && !home.contains("ADMIN-VIEW"));
    assert!(first_load(&temp, "admin/index.html").contains("ADMIN-VIEW"));
    assert_eq!(
        listed.result["route_loading"]["separate"],
        json!(["admin"]),
        "{}",
        listed.result["route_loading"]
    );
    // The module that follows the link names the one root its visits share.
    let navigation = std::fs::read_dir(temp.path().join("site/regions"))
        .unwrap()
        .map(|file| std::fs::read_to_string(file.unwrap().path()).unwrap())
        .find(|module| module.contains("handleLink"))
        .unwrap();
    assert!(navigation.contains("const routeRoot=routeRows[0];"));
    // The page nobody listed still answers a press without a fetch.
    let index = read(&temp, "index.html");
    assert!(index.contains("addEventListener") && !index.contains("import(\"regions/"));
}

/// Waiving the weight must not also move a large page's own script behind a fetch.
#[test]
fn a_waived_weight_keeps_a_large_page_inline() {
    let mut source = app(OWN, OPENS, 14);
    let shell: String = (0..120)
        .map(|i| format!("      text `SHELL line {i} of the frame every route shares ${{n}}`\n"))
        .collect();
    source = source.replacen("      link href=", &format!("{shell}      link href="), 1);
    let (result, temp) = publish(&source, Some(json!(["admin"])), Default::default());
    assert_eq!(result.exit_code, 0, "{:?}", result.findings);
    let index = read(&temp, "index.html");
    let script = index.rfind("<script").unwrap();
    assert!(index.len() - script > 16_000, "{}", index.len() - script);
    assert!(index[script..].contains("SHELL line 119"));
    assert!(index[script..].contains("https://example.com/"));
    assert!(!first_load(&temp, "index.html").contains("ADMIN-VIEW"));
}

#[test]
fn a_blocked_route_names_what_blocks_it_and_publishes_nothing() {
    for (source, why) in [
        (
            app(OWN, PUSHES, 14),
            "An action other than a link changes the route",
        ),
        (
            "routes nav:\n  home \"/\" render=build:\n    admin \"/admin\" render=build\n\
             component App:\n  state n = 0\n  action inc:\n    n = n + 1\n  view:\n    column:\n\
             \x20     link href=path(\"admin\"):\n        text \"Admin\"\n\
             \x20     button press=inc:\n        text `count ${n}`\n"
                .to_owned(),
            "No part of the view is drawn for this route alone",
        ),
    ] {
        let (result, temp) = publish(&source, Some(json!(["admin"])), Default::default());
        assert!(refusal(&result).contains(why), "{}", refusal(&result));
        assert_eq!(result.findings[0].id, "web.route-not-separate");
        assert!(!temp.path().join("site").exists());
    }
}

/// An `else` leaves the view where every page loads it.
#[test]
fn an_else_view_is_refused_and_shown_its_source() {
    let (result, _temp) = publish(
        &app("else", "", 14),
        Some(json!(["admin"])),
        Default::default(),
    );
    assert!(
        refusal(&result).contains("index.html"),
        "{}",
        refusal(&result)
    );
    assert!(result.findings[0].range.is_some());
}

#[test]
fn names_are_checked_before_anything_is_built() {
    for (names, why) in [
        (json!(["settings"]), "does not declare"),
        (json!(["admin", "admin"]), "duplicate"),
        (json!("admin"), "array"),
    ] {
        let (result, _temp) = publish(&app(OWN, "", 2), Some(names), Default::default());
        assert!(
            result.findings.iter().any(|f| f.message.contains(why)),
            "{:?}",
            result.findings
        );
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        match entry.file_type().unwrap().is_dir() {
            true => copy(&entry.path(), &target),
            false => drop(std::fs::copy(entry.path(), target).unwrap()),
        }
    }
}

/// `read-routes` with the given routes listed, on the data split it already uses.
fn listed_read_routes(names: Value, work: PublicationWork) -> Envelope {
    let temp = tempfile::tempdir().unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/route-loading/read-routes");
    copy(&from, temp.path());
    let path = temp.path().join("app.json");
    let mut manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    manifest["web_routes"]["separate"] = names;
    std::fs::write(&path, manifest.to_string()).unwrap();
    build(temp.path(), &temp.path().join("site"), work)
}

/// The data split leaves a small view in the runtime unless the route is listed, and stays
/// the app's splitter.
#[test]
fn a_required_small_view_moves_within_the_data_split() {
    let plain = listed_read_routes(json!([]), Default::default());
    assert_eq!(plain.exit_code, 0, "{:?}", plain.findings);
    let kept = &plain.result["route_loading"]["not_separate"];
    assert_eq!(kept["about"]["kind"], "carried");
    assert_eq!(kept["person"]["kind"], "carried");

    let listed = listed_read_routes(json!(["about"]), Default::default());
    assert_eq!(listed.exit_code, 0, "{:?}", listed.findings);
    assert_eq!(listed.result["regions"]["data"], json!(true));
    let loading = &listed.result["route_loading"];
    assert_eq!(loading["separate"], json!(["about", "item"]));
    assert_eq!(loading["not_separate"]["person"]["kind"], "carried");
}

/// Seeds: a splitter that leaves a listed route's view in the runtime, or moves only one of
/// its arms, is refused by the build.
#[test]
fn seeded_views_left_in_the_runtime_are_refused() {
    for work in [
        PublicationWork {
            keep_data_views: true,
            ..Default::default()
        },
        PublicationWork {
            one_data_arm: true,
            ..Default::default()
        },
    ] {
        let result = listed_read_routes(json!(["item"]), work);
        assert!(
            refusal(&result).contains("regions/"),
            "{}",
            refusal(&result)
        );
    }
}

#[test]
fn keys_read_the_views_a_script_draws_and_nothing_else() {
    let script = "[{tag:'div',key:'n12'+k},(0,$a.kept)('n7',k),kept('n8',k),['n9'],\"key 'n10'\",\
                  {key:$prior?.key??'n11'+k}]";
    let read: Vec<usize> = super::keys(script).into_iter().collect();
    assert_eq!(read, [7, 8, 11, 12]);
}

/// A route's second view, behind a test the build cannot settle for the other route, is not
/// certified by moving the first.
#[test]
fn an_unsettled_test_is_not_proof() {
    let late = "      if n > 0 && top(nav).name == \"admin\":\n        text \"ADMIN-VIEW late\"\n";
    let source = app(OWN, "", 14) + late;
    let (result, _temp) = publish(&source, Some(json!(["admin"])), Default::default());
    assert!(
        refusal(&result).contains("cannot tie"),
        "{}",
        refusal(&result)
    );
    let (settled, temp) = publish(
        &(app(OWN, "", 14) + "        if n > 0:\n          text \"ADMIN-VIEW late\"\n"),
        Some(json!(["admin"])),
        Default::default(),
    );
    assert_eq!(settled.exit_code, 0, "{:?}", settled.findings);
    assert!(!first_load(&temp, "index.html").contains("ADMIN-VIEW"));
}

#[test]
fn a_first_load_follows_every_form_that_fetches_as_the_page_opens() {
    let html = "<p>src=\"no.js\"</p><script defer src=\"/a.js\"></script>\
                <script>import(\"regions/b.js\");verifiedRegion(\"regions/c.js\",\"s\");\
                const later={x:\"regions/d.js\"};loadRegion(later.x);\
                const regionPress=\"regions/e.js\";import(regionPress)</script>";
    let mut read: Vec<&str> = super::loads(html, true).collect();
    read.sort_unstable();
    assert_eq!(
        read,
        ["a.js", "regions/b.js", "regions/c.js", "regions/e.js"]
    );
}
