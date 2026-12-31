//! `EXACT_FRAMING_CENSUS=progress` reports a compile while it runs (LLP 1243.002 D4).

use crate::folder::Folder;
use serde_json::Value;
use std::process::{Command, Output};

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

fn check(source: &str, census: Option<&str>) -> Output {
    let app = Folder::app(&[("app.contract", source)]);
    let mut command = Command::new(env!("CARGO_BIN_EXE_contract"));
    command
        .current_dir(app.parent().unwrap())
        .args(["check", "app.contract", "--json"])
        .env_remove("EXACT_FRAMING_CENSUS");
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
    let first = &records[0];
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
    assert_eq!(phases[..2], ["check", "admit"], "{phases:?}");
    assert_eq!(phases.last(), Some(&"lower"), "{phases:?}");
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
    assert_eq!(records[0]["site_product"], 65_536);
    let sites: Vec<u64> = records
        .iter()
        .take_while(|r| r["expanded"].is_null())
        .filter_map(|r| r["sites"].as_u64())
        .collect();
    assert!(sites.len() > 1, "{records:?}");
    assert!(sites.windows(2).all(|w| w[1] >= 2 * w[0]), "{sites:?}");
    let last = records.last().unwrap();
    assert_eq!(last["expanded"], "App");
    assert_eq!(last["components"][0]["name"], "Wrap");
    let leaf = source.lines().position(|l| l.contains("text(")).unwrap() + 1;
    assert_eq!(last["fills"][0]["line"], leaf);
    assert_eq!(last["fills"][0]["copies"], 4_096);
    assert!(last["fills"].as_array().unwrap().len() <= 5);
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
