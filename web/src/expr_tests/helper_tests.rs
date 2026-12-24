pub(super) fn helper_rows() -> [(&'static str, String); 16] {
    use crate::expr::Helper::*;
    [
        ("equal", Equal),
        ("$slice", Slice),
        ("$num", Number),
        ("$parsed", Parsed),
        ("$trig", Trig),
        ("$sin", Sin),
        ("$cos", Cos),
        ("$fixed", Fixed),
        ("$decimal", Decimal),
        ("$styled", Styled),
        ("$range", Range),
        ("$time", Time),
        ("$date", Date),
        ("$day", Day),
        ("$sort", Sort),
        ("$escapeHtml", EscapeHtml),
    ]
    .map(|(name, helper)| {
        let source = match helper {
            Trig => crate::events::compact_script(helper.source()),
            _ => helper.source().to_owned(),
        };
        (name, source)
    })
}

/// The helpers a page defines and never calls outside their definitions.
pub(super) fn unused(html: &str) -> Vec<&'static str> {
    let uses = |script: &str, name: &str| match name {
        "$trig" => script.contains(name),
        _ => script.contains(&format!("{name}(")),
    };
    let helpers = helper_rows();
    let bare = helpers
        .iter()
        .fold(html.to_owned(), |h, (_, s)| h.replace(s, ""));
    let mut read = helpers
        .iter()
        .filter(|(name, _)| uses(&bare, name))
        .map(|(name, _)| *name)
        .collect::<std::collections::BTreeSet<_>>();
    loop {
        let before = read.len();
        for (name, source) in &helpers {
            if read.contains(name) {
                for (child, _) in &helpers {
                    if uses(source, child) {
                        read.insert(child);
                    }
                }
            }
        }
        if read.len() == before {
            break;
        }
    }
    helpers
        .iter()
        .filter(|(name, source)| html.contains(source) && !read.contains(name))
        .map(|(name, _)| *name)
        .collect()
}

#[test]
fn helper_uses_include_reachable_helper_dependencies_only() {
    use crate::expr::{Helper::Parsed, Helpers};
    let page = Helpers::default()
        .with(Parsed)
        .definitions(false, false)
        .unwrap();
    assert!(unused(&format!("{page}$parsed([],0)")).is_empty());
    assert_eq!(unused(&page), vec!["$num", "$parsed"]);
}

#[test]
fn unused_trig_helpers_are_refused() {
    use crate::expr::{Helper::*, Helpers};
    let all = Helpers::default()
        .with(Sin)
        .with(Cos)
        .definitions(false, false)
        .unwrap();
    assert_eq!(unused(&all), ["$trig", "$sin", "$cos"]);
    assert_eq!(unused(&format!("{all}$sin(0)")), ["$cos"]);
    assert_eq!(unused(&format!("{all}$cos(0)")), ["$sin"]);
}
