//! Documents with the same script hold it once until they are written.
use super::*;
use crate::census::Census;
use crate::regressions_tests::fixture;
use std::collections::BTreeSet;
use std::path::Path;

/// Routes under one large shell. With `reads`, a resource keeps the script of each page awake.
/// A press can change the route if `moves`. If not, each page's script starts with its own address.
fn app(routes: usize, panels: usize, reads: bool, menu: bool, moves: bool) -> String {
    use std::fmt::Write;
    let mut source = String::new();
    if reads {
        source.push_str("source items() -> string[]:\n  url \"https://api.example/items\"\n");
    }
    source.push_str("routes nav:\n  p0 \"/\" render=build\n");
    for i in 1..routes {
        writeln!(source, "  p{i} \"/p{i}\" render=build").unwrap();
    }
    source.push_str("component App:\n");
    if reads {
        source.push_str("  resource latest = items() as shape string[] else empty()\n");
    }
    for i in 0..panels {
        write!(
            source,
            "  state n{i} = 0\n  action add{i}:\n    n{i} = n{i} + 1\n"
        )
        .unwrap();
    }
    if moves {
        source.push_str("  action move:\n    nav = push(nav, \"/p1\")\n");
    }
    source.push_str("  view:\n    main:\n");
    if moves {
        source.push_str("      button \"Move\" press=move\n");
    }
    if menu {
        source.push_str("      button \"Open\" popovertarget=\"menu\"\n      column id=\"menu\" role=\"menu\" popover=\"auto\":\n        button \"One\" role=\"menuitem\" press=add0\n");
    }
    if reads {
        source.push_str("      for item in latest key=item:\n        text item\n");
    }
    for i in 0..panels {
        write!(
            source,
            "      column padding=(n{i} > 1 ? 12 : 4) background-color=\"rgb(10, 20, 30)\" border-radius=6:\n        button `Panel {i} ${{n{i}}}` press=add{i}\n        if n{i} > 2:\n          text `Panel {i} has ${{n{i}}}` background-color=\"rgb(10, 20, 30)\" border-radius=6\n"
        )
        .unwrap();
    }
    source.push_str("      h1 `Page ${top(nav).name}`\n");
    source
}

fn read(folder: &Path, under: &str, files: &mut Files) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = format!("{under}{}", path.file_name().unwrap().to_str().unwrap());
        if path.is_dir() {
            read(&path, &format!("{name}/"), files);
        } else {
            files.insert(name, std::fs::read(path).unwrap());
        }
    }
}

/// What a build writes, with the scripts of its pages apart or in them.
fn published(source: &str, whole_scripts: bool) -> Files {
    let (_temp, mut request) = fixture(source);
    request.development = false;
    let mut census = Census::default();
    let work = std::rc::Rc::get_mut(&mut census.publication_work).unwrap();
    work.whole_scripts = whole_scripts;
    let built = crate::build_for(
        &request,
        None,
        crate::ColdEntries::Automatic,
        crate::drawing::Transport::Worker,
        crate::Measure::RawOnly,
        &mut census,
    );
    assert_eq!(built.exit_code, 0, "{:?}", built.findings);
    let mut files = Files::new();
    read(&request.out, "", &mut files);
    files
}

#[test]
fn pages_are_written_the_same_with_their_script_apart() {
    for (name, source, door, external) in [
        ("awake", app(3, 6, true, false, true), false, false),
        ("menu", app(3, 6, true, true, true), false, false),
        ("door", app(3, 80, false, true, true), true, false),
        ("still", app(3, 6, true, false, false), false, false),
        ("still door", app(3, 80, false, false, false), true, false),
        ("file", app(5, 160, false, true, true), false, true),
    ] {
        let files = published(&source, false);
        let pages = files.iter().filter(|(name, _)| name.ends_with(".html"));
        let pages: Vec<_> = pages
            .map(|(_, page)| std::str::from_utf8(page).unwrap())
            .filter(|page| page.contains("Page "))
            .collect();
        let has = |text: &str| pages.iter().all(|page| page.contains(text));
        assert_eq!(has("function _boot("), door, "{name}");
        assert_eq!(has("<script defer src=\"/regions/"), external, "{name}");
        assert!(files == published(&source, true), "{name}");
    }
}

#[test]
fn documents_hold_a_shared_script_once() {
    for (panels, reads, moves) in [
        (6, true, true),
        (80, false, true),
        (6, true, false),
        (80, false, false),
    ] {
        let (_temp, mut request) = fixture(&app(3, panels, reads, false, moves));
        request.development = false;
        let mut census = Census::default();
        census.check_only = true;
        let site =
            crate::build_prepare::prepare_mapped(&request, &mut census, None, &mut None).unwrap();
        let places: Vec<_> = ["index.html", "p1/index.html", "p2/index.html"]
            .iter()
            .filter_map(|file| site.inline.get(*file))
            .collect();
        let copies: BTreeSet<_> = places.iter().map(|place| place.script.as_ptr()).collect();
        assert_eq!(
            (places.len(), copies.len()),
            (3, 1),
            "{:?}",
            site.files.keys()
        );
        let script = places[0].script.len();
        let sum = |bytes: &Files| bytes.values().map(Vec::len).sum::<usize>();
        let own = places.iter().flat_map(|place| &place.own);
        let own: usize = own.map(|(_, text)| text.len()).sum();
        assert_eq!(own == 0, moves);
        let held = held(&site.files, &site.inline, &Modules::new());
        assert_eq!(held, sum(&site.files) + own + script);
    }
}

#[test]
fn a_page_keeps_its_own_lines_apart_from_the_shared_script() {
    let pool = Pool::default();
    let page = |name: &str| {
        let own = [format!("const at={name};"), format!("go({name});")];
        let script = format!("<script>{}let a;{}b()</script>", own[0], own[1]);
        let place = Place::new(6, Arc::new(script.clone()), &own, &pool);
        (script, place)
    };
    let (script, place) = page("1");
    let (_, other) = page("22");
    assert!(Arc::ptr_eq(&place.script, &other.script));
    let whole = format!("<body>{script}</body>");
    for at in 0..=whole.len() {
        let mut files = Files::from([("a".into(), b"<body></body>".to_vec())]);
        let mut inline = Inline::from([("a".into(), page("1").1)]);
        insert(&mut files, &mut inline, "a", at, "+");
        let site = Site::new(&files, &inline);
        let mut expected = whole.clone();
        expected.insert(at, '+');
        assert_eq!(site.text("a").unwrap(), expected, "at {at}");
        assert!(Arc::ptr_eq(&inline["a"].script, &place.script), "at {at}");
    }
}
