//! `EXACT_FRAMING_CENSUS=progress` reports a compile while it runs (LLP 1243.002 D4).

use crate::folder::Folder;
use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::process::{Command, Output, Stdio};

/// `depth` nested calls that each draw their `children` at four places.
fn page(depth: usize) -> String {
    let calls: String = (0..depth)
        .map(|i| format!("{}Wrap(a=a):\n", "  ".repeat(3 + i)))
        .collect();
    let leaf = "  ".repeat(3 + depth);
    format!(
        "component App:
  state a = false
  view:
    column:
      Badge(label=\"one\")
      Badge(label=\"two\")
{calls}{leaf}text(\"secret words\")
component Badge(label: string):
  view:
    column:
      text(label)
component Wrap(a: bool):
  slot
  view:
    column(role=\"group\", aria-label=\"wrap\"):
      if a:
        children
        children
      else:
        children
        children
"
    )
}

/// `routes` addresses that all open one screen, beside a home tab and an address without a screen.
fn site(routes: usize) -> String {
    let rows: String = (0..routes)
        .map(|i| format!("  r{i} \"/r{i}/:slug\" Screen\n"))
        .collect();
    format!(
        "routes nav:
  home \"/\" Home
  bare \"/bare\"
{rows}
source load(slug: string) -> string:
  url \"https://example.invalid/{{slug}}\"
component App:
  view:
    main:
      outlet
component Home:
  view:
    text \"Home\"
component Screen(slug: string):
  resource item = load(slug) as shape string else empty()
  view:
    column:
      text item
"
    )
}

fn contract(folder: &Folder, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_contract"));
    command
        .current_dir(folder.parent().unwrap())
        .args(args)
        .env_remove("EXACT_FRAMING_CENSUS");
    command
}

fn check(source: &str, census: Option<&str>) -> Output {
    let app = Folder::app(&[("app.contract", source)]);
    let mut command = contract(&app, &["check", "app.contract", "--json"]);
    if let Some(value) = census {
        command.env("EXACT_FRAMING_CENSUS", value);
    }
    command.output().unwrap()
}

/// The progress records, and the other lines of standard error.
fn split(output: &Output) -> (Vec<Value>, Vec<String>) {
    let mut records = Vec::new();
    let mut others = Vec::new();
    for line in String::from_utf8(output.stderr.clone()).unwrap().lines() {
        match line.strip_prefix("EXACT_FRAMING_PROGRESS ") {
            Some(json) => records.push(serde_json::from_str(json).unwrap()),
            None => others.push(line.to_owned()),
        }
    }
    (records, others)
}

/// The record of the calls that multiply, which follows the loading of the files.
fn at_calls(records: &[Value]) -> &Value {
    assert_eq!(records[1]["ended"], "load", "{records:?}");
    &records[2]
}

#[test]
fn progress_names_each_phase_and_changes_no_other_output() {
    let source = page(5);
    let plain = check(&source, None);
    assert!(plain.status.success(), "{plain:?}");
    assert!(plain.stderr.is_empty(), "{plain:?}");
    let census = check(&source, Some("1"));
    let (none, final_census) = split(&census);
    assert!(none.is_empty(), "{none:?}");
    assert!(!final_census.is_empty());

    let progress = check(&source, Some("progress"));
    let (records, others) = split(&progress);
    assert_eq!(progress.stdout, plain.stdout);
    assert_eq!(census.stdout, plain.stdout);
    assert_eq!(others, final_census);
    assert!(records.iter().all(|r| r["provisional"] == true));
    // The calls that multiply are known before the first expansion.
    let first = at_calls(&records);
    assert_eq!(first["site_product"], 1024);
    let calls = first["calls"].as_array().unwrap();
    assert_eq!(calls.len(), 5);
    for (index, call) in calls.iter().enumerate() {
        assert_eq!(call["name"], "Wrap");
        assert_eq!(call["line"], index + 7);
        let sites = call["sites"].as_array().unwrap();
        assert_eq!(sites.len(), 4);
        for site in sites {
            let line = site["line"].as_u64().unwrap() as usize;
            assert_eq!(source.lines().nth(line - 1).unwrap().trim(), "children");
        }
    }
    let phases: Vec<&str> = records.iter().filter_map(|r| r["phase"].as_str()).collect();
    let before = ["load", "check", "analyze", "evaluate", "admit"];
    assert_eq!(phases[..5], before, "{phases:?}");
    let after = ["lower", "warnings", "finish"];
    assert_eq!(phases[phases.len() - 3..], after, "{phases:?}");
    // Each selective expansion follows the record of its pass.
    let selected = records.iter().position(|r| r["phase"] == "select").unwrap();
    assert_eq!(records[selected]["pass"], 1);
    assert_eq!(records[selected]["retained"], 1);
    assert_eq!(records[selected + 1]["expand"], "App");
    assert!(!String::from_utf8_lossy(&progress.stderr).contains("secret words"));
}

#[test]
fn progress_names_what_multiplies_in_a_page_that_is_refused() {
    let source = page(8);
    let refused = check(&source, Some("progress"));
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stdout).contains("syntax-inline-copies"));
    let (records, others) = split(&refused);
    assert!(
        !others.iter().any(|l| l.contains("EXACT_FRAMING_CENSUS")),
        "{others:?}"
    );
    assert_eq!(at_calls(&records)["site_product"], 65_536);
    let sites: Vec<u64> = records
        .iter()
        .take_while(|r| r["expanded"].is_null())
        .filter_map(|r| r["sites"].as_u64())
        .collect();
    assert!(sites.len() > 1, "{records:?}");
    assert!(sites.windows(2).all(|w| w[1] >= 2 * w[0]), "{sites:?}");
    let last = records.iter().rfind(|r| !r["expanded"].is_null()).unwrap();
    assert_eq!(last["expanded"], "App");
    assert_eq!(last["components"][0]["name"], "Wrap");
    let leaf = source.lines().position(|l| l.contains("text(")).unwrap() + 1;
    assert_eq!(last["fills"][0]["line"], leaf);
    assert_eq!(last["fills"][0]["copies"], 4_096);
    assert!(last["fills"].as_array().unwrap().len() <= 5);
}

/// The one record that has `key` with the value `name`.
fn only<'a>(records: &'a [Value], key: &str, name: &str) -> &'a Value {
    let mut found = records.iter().filter(|r| r[key] == name);
    let first = found.next().unwrap_or_else(|| panic!("no {key} {name}"));
    assert!(found.next().is_none(), "two of {key} {name}: {records:?}");
    first
}

#[test]
fn progress_gives_each_phase_its_time_memory_and_counts() {
    let app = Folder::app(&[("app.contract", &site(8))]);
    let build = ["build", "app.contract", "--target", "web", "--dev"];
    let output = ["--json", "-o", "app.plan"];
    let plan = app.parent().unwrap().join("app.plan");
    for args in [
        vec!["check", "app.contract", "--json"],
        [&build[..], &output[..]].concat(),
    ] {
        let plain = contract(&app, &args).output().unwrap();
        assert!(plain.status.success(), "{plain:?}");
        assert!(plain.stderr.is_empty(), "{plain:?}");
        let built = std::fs::read(&plan).ok();

        let progress = contract(&app, &args).arg("--progress").output().unwrap();
        assert_eq!(progress.status, plain.status, "{progress:?}");
        assert_eq!(progress.stdout, plain.stdout);
        assert_eq!(std::fs::read(&plan).ok(), built);
        let (records, others) = split(&progress);

        // Every phase that begins ends, and inner phases end first.
        let mut open = Vec::new();
        for record in &records {
            if let Some(phase) = record["phase"].as_str() {
                open.push(phase);
            } else if let Some(ended) = record["ended"].as_str() {
                assert_eq!(open.pop(), Some(ended), "{records:?}");
                assert!(record["ms"].is_u64(), "{record}");
            } else {
                continue;
            }
            if cfg!(unix) {
                assert!(record["rss_mib"].as_u64().unwrap() > 0, "{record}");
            }
        }
        assert!(open.is_empty(), "{open:?}");

        let check = only(&records, "phase", "check");
        assert_eq!(check["routes"], 10);
        assert_eq!(check["screens"], 9);
        assert_eq!(check["arms"], 2);
        let checked = only(&records, "ended", "check");
        assert_eq!(checked["resources"], 1);
        let lowered = only(&records, "ended", "lower");
        assert_eq!(lowered["resources"], 1);
        let census = others[0].strip_prefix("EXACT_FRAMING_CENSUS ").unwrap();
        let census: Value = serde_json::from_str(census).unwrap();
        assert_eq!(lowered["nodes"], census["plan_nodes"]);
        only(&records, "ended", "load");
        assert_eq!(
            records.iter().any(|r| r["ended"] == "encode"),
            built.is_some()
        );
    }
}

#[test]
fn a_stopped_compile_keeps_the_records_before_it() {
    // This page is refused only after it has expanded far more sites than the first count.
    let app = Folder::app(&[("app.contract", &page(8))]);
    let mut child = contract(&app, &["check", "app.contract", "--progress"])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stderr.take().unwrap()).lines();
    let mut kept = Vec::new();
    while !kept.iter().any(|l: &String| l.contains("\"expanding\"")) {
        kept.push(lines.next().expect("a count of the expansion").unwrap());
    }
    child.kill().unwrap();
    let status = child.wait().unwrap();
    assert_eq!(status.code(), if cfg!(unix) { None } else { Some(1) });
    let kept = kept.join("\n");
    assert!(kept.contains("\"ended\":\"load\""), "{kept}");
    assert!(kept.contains("\"phase\":\"check\""), "{kept}");
    assert!(!kept.contains("\"ended\":\"check\""), "{kept}");
}

/// The refusal needs neither the copies past the look ahead nor the checks after it. One of
/// these walks each fill again without a limit, so it would not end at this depth. An error
/// found before the limit is still reported.
#[test]
fn a_page_far_past_the_copy_limit_is_refused_after_one_expansion() {
    let leaf = "text(\"secret words\")";
    let pad = "  ".repeat(3 + 14);
    let wide = format!("column:\n{}", format!("{pad}  {leaf}\n").repeat(8));
    let source = page(14).replace(leaf, wide.trim_end()).replacen(
        "    column:\n",
        "    column:\n      Missing()\n",
        1,
    );
    let refused = check(&source, Some("progress"));
    assert!(!refused.status.success());
    let answer: Value = serde_json::from_slice(&refused.stdout).unwrap();
    let errors = answer["diagnostics"].as_array().unwrap();
    let ids: Vec<_> = errors.iter().map(|e| e["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["syntax-unknown-component", "syntax-inline-copies"]);
    let line = source.lines().position(|l| l == format!("{pad}column:"));
    assert_eq!(errors[1]["line"], line.unwrap() + 1);
    let message = errors[1]["message"].as_str().unwrap();
    assert!(message.contains("several places: `Wrap`."), "{message}");

    let (records, _) = split(&refused);
    let expansions: Vec<&Value> = records.iter().filter(|r| r["sites"].is_u64()).collect();
    let ended = expansions.iter().filter(|r| !r["expanded"].is_null());
    assert_eq!(ended.count(), 1, "{records:?}");
    assert!(expansions
        .iter()
        .all(|r| r["sites"].as_u64() <= Some(8_192)));
}
