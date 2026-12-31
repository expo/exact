//! Where a client shell publishes the derives that share a factory. The browser test of the same
//! app is `web/tests/route-loading/derived-counts.mjs`.
use super::*;

const COUNTS: &str = "web/tests/route-loading/derived-counts";

/// The counts that the first script and each page's view name, after `edits` to the app.
fn counts(edits: &[(&str, &str)]) -> (BTreeSet<String>, BTreeMap<String, BTreeSet<String>>) {
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(COUNTS);
    let app = tempfile::tempdir().unwrap();
    std::fs::copy(from.join("app.json"), app.path().join("app.json")).unwrap();
    let mut source = std::fs::read_to_string(from.join("app.contract")).unwrap();
    for (text, by) in edits {
        assert_eq!(source.matches(text).count(), 1, "{text}");
        source = source.replace(text, by);
    }
    std::fs::write(app.path().join("app.contract"), source).unwrap();
    let (regions, files) = published(app.path(), Default::default());
    let named = |url: &Value| -> BTreeSet<String> {
        let path = &url.as_str().unwrap()[1..];
        let script = std::str::from_utf8(&files[Path::new(path)]).unwrap();
        let named = script.split("\"count_").skip(1);
        named
            .map(|rest| rest.split('"').next().unwrap().to_owned())
            .collect()
    };
    let views = regions["templates"].as_object().unwrap().iter();
    let views = views
        .filter(|(route, _)| *route != "home")
        .map(|(route, url)| (route.clone(), named(url)));
    (named(&regions["continuation"]), views.collect())
}

fn set(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn a_count_that_one_view_reads_travels_with_the_view() {
    let (first, views) = counts(&[]);
    assert_eq!(first, set(&[]));
    assert_eq!(views.len(), 7);
    for (i, named) in (1..).zip(views.values()) {
        let own = [1, 2, 3].map(|panel| format!("r{i}p{panel}"));
        assert_eq!(*named, own.into(), "page{i}");
    }
}

#[test]
fn a_count_that_something_else_reads_stays_in_the_first_script() {
    let bump = "  action bump:";
    let action = format!("  state noted = 0\n  action note:\n    noted = count_r1p1\n{bump}");
    let page = "      if page == \"home\":";
    let button = format!("      button `Noted ${{noted}}` press=note\n{page}");
    let third = "          text `Page 3 panel 1:";
    let other = format!("          text `Also ${{count_r2p1}}`\n{third}");
    let (first, views) = counts(&[(bump, &action), (page, &button), (third, &other)]);
    assert_eq!(first, set(&["r1p1", "r2p1"]));
    assert_eq!(views["page1"], set(&["r1p2", "r1p3"]));
    assert_eq!(views["page2"], set(&["r2p2", "r2p3"]));
    assert_eq!(views["page3"], set(&["r3p1", "r3p2", "r3p3"]));
}

/// Every turn checks that the products are finite, so they stay, and with them the counts that
/// they read by number.
#[test]
fn a_count_that_a_kept_derive_reads_by_number_stays_with_it() {
    let bump = "  action bump:";
    let mut derives = String::new();
    let mut read = String::new();
    let ids: Vec<_> = (1..8)
        .flat_map(|page| [1, 2].map(|panel| format!("r{page}p{panel}")))
        .collect();
    for id in &ids {
        derives.push_str(&format!("  derive twice_{id} = count_{id} * 2\n"));
        read.push_str(&format!("${{twice_{id}}} "));
    }
    derives.push_str(bump);
    let text = "        text \"Home\"";
    let (first, views) = counts(&[(bump, &derives), (text, &format!("        text `{read}`"))]);
    assert_eq!(first, ids.into_iter().collect());
    for (i, named) in (1..).zip(views.values()) {
        assert_eq!(*named, BTreeSet::from([format!("r{i}p3")]), "page{i}");
    }
}

/// A factory that differs between documents stays in them, and then so do the entries.
#[test]
fn entries_stay_together_when_a_factory_stays_in_its_document() {
    let module = |factory: &str| {
        format!(
            "export default function(r){{const $D={{}};function $dt0_1(f,r){{const o=[];for(let i=0;i<r.length;i+=2){{const x0=r[i],x1=r[i+1];o.push($D[x0]=k=>f(x0,k,x1));}}return o;}}function d1(k){{return k}}function $df0($id,k,$c0){{return {factory}}}var [d2,d3]=$dt0_1($df0,[2,d1,3,d1]);r(d2,d3);}}"
        )
    };
    let library = |second: &str| {
        let modules = BTreeMap::from([("a", module("$c0(k)")), ("b", module(second))]);
        let shared = super::super::super::data_library::share(&modules, &[], true);
        shared.unwrap().unwrap().0
    };
    let apart = library("$c0(k)");
    assert!(apart.contains("var [d2]=$dt0_1($df0,[2,d1]);var [d3]=$dt0_1($df0,[3,d1]);"));
    let kept = library("$c0(k)+1");
    assert!(kept.contains("function $dt0_1") && !kept.contains("var ["));
}
