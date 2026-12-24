//! Sources of the covered membership pages, and the reader each page must select.

use super::*;
use std::collections::BTreeSet;

/// A shared visit template reads one membership version per route arm. A deeper test, an ordinary
/// record collection and a single arm keep the ordinary reader.
pub fn member_reader_failure(name: &str, root: &Path) -> Option<String> {
    let ordinary = [
        "member-deep-",
        "member-ordinary-panels-",
        "member-gates-",
        // Release moves the deeper test of these pages into a route module.
        "member-request-dev",
        "member-request-distinct-dev",
    ]
    .iter()
    .any(|kind| name.starts_with(kind));
    let mut page = std::fs::read_to_string(root.join("index.html")).unwrap();
    for module in std::fs::read_dir(root.join("regions"))
        .into_iter()
        .flatten()
    {
        page += &std::fs::read_to_string(module.unwrap().path()).unwrap();
    }
    let panes = covered_panes(&page);
    // A pane keeps its members while its version stays equal, so the version holds what they read.
    let holds = |[version, members]: &[&str; 2]| {
        let lists = members.contains("=>[") || members.contains("return [");
        lists && inputs(version).is_superset(&inputs(members))
    };
    if let Some(pane) = panes.iter().find(|pane| !holds(pane)) {
        return Some(format!(
            "{name}: the version and members of a pane are {pane:?}"
        ));
    }
    if panes.is_empty() {
        return Some(format!("{name}: no covered pane"));
    }
    // Only an arm's own version tests the visit before it tests `m`.
    let per_arm = page.contains("?m?");
    (per_arm == ordinary).then(|| {
        format!(
            "{name}: selects a membership version per arm: {per_arm}, expected {}",
            !ordinary
        )
    })
}

/// The states and resources that a piece of a page's script reads.
fn inputs(code: &str) -> BTreeSet<String> {
    let mut words = code.split(|c: char| !c.is_ascii_alphanumeric() && !"_$.".contains(c));
    let mut found = BTreeSet::new();
    while let Some(word) = words.next() {
        if word == "resources" {
            found.insert(format!("resources[{}]", words.next().unwrap()));
        } else if word
            .strip_prefix('s')
            .is_some_and(|id| id.parse::<u32>().is_ok())
        {
            found.insert(word.to_owned());
        }
    }
    found
}

/// The version and the members callback of each covered pane, the second and fourth arguments
/// after its key. A shared callback stands for its body.
fn covered_panes(page: &str) -> Vec<[&str; 2]> {
    let pane = |(at, _)| {
        let args = &page[at + ",k,".len()..];
        let (mut depth, mut quote, mut start, mut found) = (0, None, 0, Vec::new());
        for (i, c) in args.char_indices() {
            match c {
                _ if quote.is_some() => quote = quote.filter(|&open| open != c),
                '"' | '\'' | '`' => quote = Some(c),
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' if depth > 0 => depth -= 1,
                ',' | ')' if depth == 0 && found.len() < 4 => {
                    found.push(&args[start..i]);
                    start = i + 1;
                }
                _ if found.len() == 4 => break,
                _ => {}
            }
        }
        [found[1], found[3]].map(|callback| {
            let declared = page.split_once(&format!("function {callback}("));
            declared.map_or(callback, |(_, rest)| {
                rest.split("}function ").next().unwrap()
            })
        })
    };
    page.match_indices(",k,!(").map(pane).collect()
}

#[test]
fn seeded_member_readers_on_the_wrong_page_are_refused() {
    let shared = include_str!("../fixtures/covered-shared.contract");
    for (source, own, other) in [
        (shared, "member-shared-release", "member-gates-1-release"),
        (
            &gated_members(1),
            "member-gates-1-release",
            "member-shared-release",
        ),
    ] {
        publish_with(&format!("seeded-{own}"), source, false, |out| {
            assert_eq!(member_reader_failure(own, out), None);
            assert!(member_reader_failure(other, out)
                .unwrap()
                .starts_with(other));
            let page = out.join("index.html");
            let html = std::fs::read_to_string(&page).unwrap();
            // The arguments of the pane: its version, its rows and its members.
            let pane = html.find(",k,!(").unwrap();
            let (head, rest) = html[pane..].split_once("),j").unwrap();
            let (names, tail) = rest.split_once(",items)").unwrap();
            let [version, rows, members] = names.split(',').collect::<Vec<_>>()[..] else {
                panic!("{names}");
            };
            for (seed, refused) in [
                (format!("j{version},{rows},null"), "null"),
                (format!("()=>[],{rows},{members}"), "()=>[]"),
            ] {
                std::fs::write(
                    &page,
                    format!("{}{head}),{seed},items){tail}", &html[..pane]),
                )
                .unwrap();
                assert!(member_reader_failure(own, out).unwrap().contains(refused));
            }
        });
    }
}

pub fn member_selector(arms: usize, distinct: bool) -> String {
    use std::fmt::Write;
    let mut source = String::from("routes nav:\n  tab zhome \"/\"");
    source.push_str(if arms > 1 { ":\n" } else { "\n" });
    for arm in 1..arms {
        writeln!(source, "    arm{arm:02} \"/arm{arm:02}\"").unwrap();
    }
    source.push_str(
        r#"  tab away "/away"
  notfound

component App:
  state count = 0
  state enabled = true
"#,
    );
    if distinct {
        for gate in 1..arms {
            writeln!(source, "  state enabled{gate} = true").unwrap();
        }
    }
    source.push_str(
        r#"  action visit(path: string):
    nav = push(nav, path)
  action cover:
    nav = select(nav, "away")
  action increment:
    count = count + 1
  action toggle:
    enabled = !enabled
"#,
    );
    if distinct {
        for gate in 1..arms {
            writeln!(
                source,
                "  action toggle{gate}:\n    enabled{gate} = !enabled{gate}"
            )
            .unwrap();
        }
    }
    source.push_str(
        r#"  view:
    main navigationKey=`${top(nav).id}`:
      button press=cover testId="away":
        text "Cover"
      button press=increment testId="increment":
        text "Increment"
      button press=toggle testId="toggle":
        text "Toggle"
      text `${count}` testId="count"
"#,
    );
    for arm in 1..arms {
        writeln!(
            source,
            "      button press=visit(\"/arm{arm:02}\") testId=\"go-{arm}\":\n        text \"Open\""
        )
        .unwrap();
        if distinct {
            writeln!(
                source,
                "      button press=toggle{arm} testId=\"toggle-{arm}\":\n        text \"Toggle {arm}\""
            )
            .unwrap();
        }
    }
    source.push_str("      for tab in nav.tabs key=tab.name:\n        for visit in tab.stack key=visit.id:\n          column navigationKey=`${visit.id}`:\n");
    for arm in (1..arms).chain([0]) {
        let name = if arm == 0 {
            "zhome".into()
        } else {
            format!("arm{arm:02}")
        };
        let gate = if distinct && arm != 0 {
            format!("enabled{arm}")
        } else {
            "enabled".into()
        };
        writeln!(
            source,
            r#"            if visit.name == "{name}":
              text `${{count}}`
              if {gate}:
                for row in [0] key=row:
                  text "{name}" testId=`visit-${{visit.id}}`"#
        )
        .unwrap();
    }
    source
}

pub fn stack_members(source: &str) -> String {
    let stack = replace_fixture(
        source,
        "  tab home \"/\"\n  tab search \"/search\"",
        "  home \"/\" render=build:\n    search \"/search\" render=build",
    );
    let stack = replace_fixture(
        &stack,
        "    nav = select(nav, name)",
        "    nav = name == \"home\" ? back(nav) : push(nav, \"/search\")",
    );
    stack_visit_loop(&stack)
}

pub fn stack_visit_loop(source: &str) -> String {
    let tabs =
        "      for tab in nav.tabs key=tab.name:\n        for visit in tab.stack key=visit.id:\n";
    assert_eq!(source.matches(tabs).count(), 1);
    let (root, views) = source.split_once(tabs).unwrap();
    let end = views
        .lines()
        .take_while(|line| line.starts_with("          "))
        .map(|line| line.len() + 1)
        .sum();
    let (visits, rest) = views.split_at(end);
    let visits = visits
        .lines()
        .map(|line| &line[2..])
        .collect::<Vec<_>>()
        .join("\n");
    format!("{root}      for visit in stack(nav) key=visit.id:\n{visits}\n{rest}")
}

pub fn window_members(source: &str) -> String {
    let viewport = replace_fixture(
        source,
        "component App:\n",
        "type Window = {\n  height: number,\n}\n\ncomponent App:\n  resource window = exactViewport() as shape Window\n",
    );
    let viewport = replace_fixture(
        &viewport,
        "for row in members key=",
        "for row in members.slice(0, window.height >= 600 ? 8 : 1) key=",
    );
    replace_fixture(
        &viewport,
        "      text `${rows.length}` testId=\"loaded\"",
        "      text `${rows.length}` testId=\"loaded\"\n      text (window.height >= 600 ? \"tall\" : \"short\") testId=\"height\"",
    )
}

pub fn gated_members(gates: usize) -> String {
    let mut source = include_str!("../fixtures/covered-gates.contract").to_owned();
    for i in 0..gates {
        source = replace_fixture(
            &source,
            "  state count = 0",
            &format!("  state gate{i} = true\n  state count = 0"),
        );
        source.push_str(&format!(
            "                if gate{i}:\n                  for id in [0] key=id:\n                    button press=increment testId=`row-${{id + {i}}}`:\n                      text `${{id}}`\n"
        ));
    }
    source
}
