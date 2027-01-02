//! A component whose root is a `text` keeps one body for its calls inside a paragraph.

use super::bare_actions::shares_alike;
use super::{assert_both_refused, compile_both_source};

/// A page with a call of `Chip` before and after a paragraph's own run.
fn page(paragraph: &str, chip: &str) -> String {
    format!("component App:\n  state n = 1\n  action add:\n    n = n + 1\n  view:\n    column:\n{paragraph}{chip}")
}

const TWO: &str = "      text testId=\"p\":\n        Chip(name=\"a\")\n        text \" and \"\n        Chip(name=`b${n}`)\n";
const CHIP: &str = "component Chip(name: string):\n  view:\n    text name font-weight=700\n";

#[test]
fn runs_share_one_body() {
    shares_alike("runs", &page(TWO, CHIP), &[("Chip$text", 2)]);
    let p = TWO.replace("text testId", "p testId");
    shares_alike("p", &page(&p, CHIP), &[("Chip$text", 2)]);
    let calls = "        if n > 0:\n          Chip(name=\"c\")\n        for item in [\"d\", \"e\"] key=item:\n          Chip(name=item)\n";
    let press = "      button \"Add\" press=add\n";
    let regions = format!("{press}{TWO}{calls}");
    shares_alike("regions", &page(&regions, CHIP), &[("Chip$text", 4)]);
    let nested = "component Chip(name: string):\n  view:\n    text font-weight=700:\n      Mark(name=name)\n      text \"!\"\n      Mark(name=\"m\")\ncomponent Mark(name: string):\n  view:\n    text name color=\"red\"\n";
    shares_alike(
        "nested",
        &page(TWO, nested),
        &[("Chip$text", 2), ("Mark$text", 2)],
    );
    let boxed = "      row:\n        Chip(name=\"r\")\n        Chip(name=\"s\")\n";
    shares_alike(
        "both",
        &page(&format!("{TWO}{boxed}"), CHIP),
        &[("Chip", 2), ("Chip$text", 2)],
    );
    let styled = "      with style(font-size=20):\n        text:\n          Chip(name=\"a\")\n          Chip(name=\"b\")\n";
    shares_alike("styled", &page(styled, CHIP), &[]);
    let merge = |rows: &str| {
        format!(
            "      row a11y-merge=true:\n{}",
            rows.replace("      ", "        ")
        )
    };
    shares_alike("merged", &page(&merge(TWO), CHIP), &[("Chip$a11y$text", 2)]);
    let pair = format!("{CHIP}    text `(${{name}})` font-size=16\n");
    let labels = page(&format!("{regions}{boxed}{boxed}"), &pair);
    shares_alike("sibling labels", &labels, &[("Chip", 4), ("Chip$text", 4)]);
    let (solo, _) = super::framed_bodies::lowered_for(&labels, true);
    assert!(solo.component_defs.is_empty());
    let other = boxed.replace("Chip", "Mark");
    let both = page(&format!("{other}{boxed}{boxed}"), &pair) + &CHIP.replace("Chip", "Mark");
    let (web, _) = super::framed_bodies::lowered_for(&both, true);
    assert!(super::bare_actions::uses(&web).contains(&("Chip", 4)));
    let merged = merge(&boxed.repeat(2));
    shares_alike("merged labels", &page(&merged, &pair), &[("Chip$a11y", 4)]);
    for (around, pad) in [
        ("ul:\n        li", 4),
        ("table:\n        tr:\n          td", 6),
    ] {
        let inside = TWO.lines().map(|line| format!("{:pad$}{line}\n", ""));
        let rows = format!("      {around}:\n{}", inside.collect::<String>());
        shares_alike(around, &page(&rows, CHIP), &[("Chip$text", 2)]);
    }
    let link = "component Chip(name: string):\n  state seen = 0\n  view:\n    text `${name}${seen}` href=`https://example.com/${name}`\n";
    shares_alike("link", &page(TWO, link), &[("Chip$text", 2)]);
    let four = format!("{TWO}      text:\n        Chip(name=\"c\")\n        Chip(name=\"b1\")\n");
    let arm = "component Chip(name: string):\n  view:\n    if name != \"b2\":\n      text name\n    else:\n      text \"none\"\n";
    shares_alike("if", &page(&four, arm), &[("Chip$text", 4)]);
    let bold = "component Bold():\n  slot\n  view:\n    text font-weight=700:\n      children\n";
    for around in ["text", "column"] {
        let calls = format!("      {around}:\n        Bold():\n          text \"a\"\n        Bold():\n          text `${{n}}`\n");
        shares_alike(around, &page(&calls, bold), &[]);
    }
}

#[test]
fn one_call_site_in_a_paragraph_and_in_a_box_expands() {
    let source = "component App:\n  view:\n    column:\n      text:\n        Pair()\n        Pair()\n      Pair()\n      Pair()\ncomponent Pair:\n  view:\n    if true:\n      Chip(name=\"a\")\ncomponent Chip(name: string):\n  view:\n    text name\n";
    let outcomes = compile_both_source(source).unwrap();
    super::compare("one site", outcomes, &[]).unwrap();
}

#[test]
fn a_paragraph_refuses_what_it_refuses_in_an_expanded_call() {
    let refused = |source: &str, id| assert_both_refused(compile_both_source(source).unwrap(), id);
    let boxed = "component Chip(name: string):\n  view:\n    row:\n      text name\n";
    refused(&page(TWO, boxed), "lower-leaf-children");
    let columns = TWO.replace("text testId", "text column-count=2 testId");
    let image = "component Chip(name: string):\n  view:\n    text:\n      text name\n      image \"/a.png\" alt=\"\" width=10 height=10\n";
    refused(&page(&columns, image), "lower-attr-tag");
}

/// Without a host pack, an Android app takes only the runs that stand in their paragraph.
#[test]
fn android_expands_the_runs() {
    let source = "component App:\n  view:\n    text:\n      Chip(name=\"a\")\n      text \" and \"\n      Chip(name=\"b\")\n".to_owned() + CHIP;
    let file = contract_syntax::parse(&source).unwrap();
    let checked = contract_types::check(&file, contract_lower::tags::style).unwrap();
    let analysis = contract_analyze::check(&checked).unwrap();
    let lower = |android_target| {
        let options = contract_lower::LowerOptions {
            android_target,
            ..Default::default()
        };
        contract_lower::lower_all_with_options(
            &checked,
            &analysis,
            None,
            false,
            contract_lower::Profile::Web,
            None,
            contract_lower::ComponentTier::Frames,
            options,
            None,
        )
        .unwrap()
        .0
    };
    let admit = |android| exact_core_link::check_android_source_plan(&lower(android), "");
    assert_eq!(admit(true), Ok(()));
    assert!(admit(false).is_err());
}
