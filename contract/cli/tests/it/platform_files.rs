//! `by platform` on `use` and `members` lines, with files for one target and for a group of targets
//! (LLP 1091).

use crate::folder::Folder;
use contract::{CompileError, CompileSession, MODULE_TARGETS};
use std::path::Path;

fn write(dir: &Path, name: &str, source: &str) {
    std::fs::write(dir.join(name), source).unwrap();
}

/// The text that the app's plan for `target` holds, or its refusals.
fn compiled(dir: &Path, target: Option<&str>) -> Result<Vec<u8>, Vec<CompileError>> {
    let entry = dir.join("app.contract");
    let mut session = CompileSession::new();
    match session.check_target(&entry, target, &mut Default::default())? {
        contract::PortCompiled::Ordinary(plan, _) => Ok(plan.encode()),
        _ => panic!("expected an ordinary plan"),
    }
}

fn holds(plan: &[u8], text: &str) -> bool {
    plan.windows(text.len()).any(|at| at == text.as_bytes())
}

/// Each target's file, when the `words` have one: the target's own, its group's, then the named.
fn reads(words: &[&str], target: &str) -> String {
    let order: &[&str] = match target {
        "ios" => &["ios", "apple", "native"],
        "macos" => &["macos", "apple", "native"],
        "tvos" => &["tvos", "native"],
        "android" => &["android", "native"],
        "linux" => &["linux", "native"],
        "windows" => &["windows", "native"],
        "web" => &["web"],
        other => panic!("{other}"),
    };
    let found = order.iter().find(|word| words.contains(word));
    format!("from-{}", found.unwrap_or(&"shared"))
}

const VERSIONS: [&[&str]; 5] = [
    &["native"],
    &["native", "apple"],
    &["native", "apple", "ios"],
    &["apple", "web", "android"],
    &[],
];

fn each_target_reads_its_file(app: &str, part: fn(&str) -> String) {
    for words in VERSIONS {
        let dir = Folder::new();
        write(&dir, "app.contract", app);
        write(&dir, "part.contract", &part("from-shared"));
        for word in words {
            let name = format!("part.{word}.contract");
            write(&dir, &name, &part(&format!("from-{word}")));
        }
        for target in MODULE_TARGETS {
            let plan = compiled(&dir, Some(target)).unwrap();
            let wanted = reads(words, target);
            assert!(holds(&plan, &wanted), "{target} of {words:?}: {wanted}");
            let plain = app.replace(" by platform", "");
            write(&dir, "app.contract", &plain);
            let plan = compiled(&dir, Some(target)).unwrap();
            assert!(holds(&plan, "from-shared"), "{target} without the clause");
            write(&dir, "app.contract", app);
        }
        assert!(holds(&compiled(&dir, None).unwrap(), "from-shared"));
    }
}

#[test]
fn a_use_line_reads_the_targets_file_then_its_groups() {
    each_target_reads_its_file(
        "use Part from \"./part.contract\" by platform\ncomponent App:\n  view:\n    column:\n      Part()\n",
        |text| format!("component Part:\n  view:\n    text \"{text}\"\n"),
    );
}

#[test]
fn a_members_line_reads_the_targets_file_then_its_groups() {
    each_target_reads_its_file(
        "component App:\n  members \"./part.contract\" by platform\n  view:\n    column:\n      text title\n",
        |text| format!("members App:\n  state title = \"{text}\"\n"),
    );
}

#[test]
fn a_store_takes_its_members_by_platform() {
    each_target_reads_its_file(
        "store Desk:\n  members \"./part.contract\" by platform\ncomponent App:\n  store desk = Desk()\n  view:\n    column:\n      text desk.title\n",
        |text| format!("members Desk:\n  state title = \"{text}\"\n"),
    );
}

const APP: &str = "component App:
  members \"./surface.contract\" by platform
  view:
    column:
      text label
      button \"Go\" press=go
";
const SHARED: &str = "members App:
  state label = \"Web\"
  action go:
    label = \"Gone\"
";

fn app(files: &[(&str, &str)]) -> Folder {
    let dir = Folder::new();
    write(&dir, "app.contract", APP);
    for (name, source) in files {
        write(&dir, name, source);
    }
    dir
}

#[test]
fn a_group_file_that_differs_from_the_named_one_is_refused() {
    let dir = Folder::new();
    let part = "component Part:\n  props:\n    name: string\n  view:\n    text name\n";
    write(&dir, "app.contract", "use Part from \"./part.contract\" by platform\ncomponent App:\n  view:\n    Part(name=\"a\")\n");
    write(&dir, "part.contract", part);
    write(
        &dir,
        "part.apple.contract",
        &part
            .replace("name: string", "name: number")
            .replace("text name", "text `${name}`"),
    );
    for target in ["ios", "macos"] {
        let errors = compiled(&dir, Some(target)).unwrap_err();
        assert_eq!(errors[0].id, "contract-use-interface", "{errors:?}");
        assert!(
            errors[0].message.contains("part.apple.contract"),
            "{errors:?}"
        );
    }
    compiled(&dir, Some("android")).unwrap();
}

#[test]
fn a_member_that_only_other_targets_have_names_the_target_and_the_file() {
    let without_label = "members App:\n  action go:\n    let was = 1\n";
    let without_go = "members App:\n  state label = \"Apple\"\n";
    for (source, name) in [(without_label, "label"), (without_go, "go")] {
        let dir = app(&[
            ("surface.contract", SHARED),
            ("surface.apple.contract", source),
        ]);
        for target in ["ios", "macos"] {
            let errors = compiled(&dir, Some(target)).unwrap_err();
            let message = &errors[0].message;
            let wanted = format!(
                "`surface.apple.contract`, which {target} reads, does not declare it, and `surface.contract` does. Declare it in `surface.apple.contract` too"
            );
            assert!(
                message.contains(&format!("`{name}`")) && message.contains(&wanted),
                "{message}"
            );
        }
        compiled(&dir, Some("web")).unwrap();
        compiled(&dir, None).unwrap();
    }
    // The other way round, the targets that read the named file lack the member.
    let dir = app(&[
        ("surface.contract", without_go),
        ("surface.apple.contract", SHARED),
    ]);
    compiled(&dir, Some("ios")).unwrap();
    for (target, reader) in [
        (Some("web"), "web reads"),
        (None, "a check without a host reads"),
    ] {
        let errors = compiled(&dir, target).unwrap_err();
        let wanted = format!("`surface.contract`, which {reader}, does not declare it, and `surface.apple.contract` does");
        assert!(errors[0].message.contains(&wanted), "{errors:?}");
    }
}

#[test]
fn the_same_name_elsewhere_gets_no_word_about_the_platforms() {
    let child = "component Child:\n  view:\n    text label\n";
    let dir = app(&[
        ("surface.contract", SHARED),
        (
            "surface.ios.contract",
            "members App:\n  action go:\n    let was = 1\n",
        ),
    ]);
    let source = APP.replace("      text label\n", "      Child()\n") + child;
    write(&dir, "app.contract", &source);
    let errors = compiled(&dir, Some("ios")).unwrap_err();
    assert!(!errors[0].message.contains("surface"), "{errors:?}");
}

#[test]
fn a_provided_name_that_only_other_targets_have_names_the_file() {
    let dir = Folder::new();
    write(&dir, "app.contract", "component App:\n  members \"./domain.contract\" by platform\n  view:\n    Child()\ncomponent Child:\n  inject:\n    x: number\n  view:\n    text `${x}`\n");
    write(
        &dir,
        "domain.contract",
        "members App:\n  state x = 1\n  provide:\n    x\n",
    );
    write(
        &dir,
        "domain.native.contract",
        "members App:\n  state x = 1\n",
    );
    compiled(&dir, Some("web")).unwrap();
    let errors = compiled(&dir, Some("linux")).unwrap_err();
    assert!(
        errors[0].message.contains("`domain.native.contract`, which linux reads, does not provide it, and `domain.contract` does"),
        "{errors:?}"
    );
}

#[test]
fn members_files_declare_a_shared_name_alike() {
    for (other, have) in [
        (
            "members App:\n  state label = \"A\"\n  action go(at: number):\n    label = `${at}`\n",
            "the action `go(number)`",
        ),
        (
            "members App:\n  state label = \"A\"\n  state go = 1\n",
            "the value `go`",
        ),
    ] {
        let dir = app(&[
            ("surface.contract", SHARED),
            ("surface.native.contract", other),
        ]);
        let errors = compiled(&dir, Some("windows")).unwrap_err();
        assert_eq!(errors[0].id, "contract-members-interface", "{errors:?}");
        let message = &errors[0].message;
        for part in ["surface.native.contract", have, "the action `go()`"] {
            assert!(message.contains(part), "{message}");
        }
    }
}

#[test]
fn each_members_file_needs_the_components_block() {
    let dir = app(&[
        ("surface.contract", SHARED),
        ("surface.ios.contract", "members Other:\n  state a = 1\n"),
    ]);
    let errors = compiled(&dir, Some("ios")).unwrap_err();
    assert_eq!(errors[0].id, "contract-members-owner", "{errors:?}");
    std::fs::remove_file(dir.join("surface.contract")).unwrap();
    let errors = compiled(&dir, Some("ios")).unwrap_err();
    assert_eq!(errors[0].id, "contract-use-unreadable", "{errors:?}");
}

/// Only Apple hosts answer `exactSurface()`, so the other targets read a file without it.
#[test]
fn a_target_without_the_resource_has_an_empty_block() {
    let dir = Folder::new();
    write(&dir, "app.contract", "type Page = { platform: string }\ncomponent App:\n  resource page = exactPage() as shape Page\n  members \"./surface.contract\" by platform\n  view:\n    text page.platform\n");
    for empty in [
        "members App:\n",
        "members App\n\n// Only Apple has a surface.\n",
        "members App:\nfn one() -> number = 1\n",
    ] {
        write(&dir, "surface.contract", empty);
        write(&dir, "surface.apple.contract", "type Surface = { widthClass: string }\nmembers App:\n  resource surface = exactSurface() as shape Surface\n  derive split = surface.widthClass == \"regular\"\n");
        for target in MODULE_TARGETS {
            compiled(&dir, Some(target)).unwrap();
        }
    }
}

#[test]
fn a_use_of_a_members_file_chooses_by_platform_too() {
    let file = |text: &str| format!("{SHARED}component Badge:\n  view:\n    text \"{text}\"\n");
    let dir = app(&[
        ("surface.contract", &file("plain")),
        ("surface.apple.contract", &file("from-apple")),
    ]);
    let using = |line: &str| {
        let body = APP.replace("      text label\n", "      text label\n      Badge()\n");
        write(&dir, "app.contract", &format!("{line}\n{body}"));
    };
    using("use Badge from \"./surface.contract\" by platform");
    assert!(holds(&compiled(&dir, Some("macos")).unwrap(), "from-apple"));
    using("use Badge from \"./surface.contract\"");
    compiled(&dir, Some("web")).unwrap();
    let errors = compiled(&dir, Some("macos")).unwrap_err();
    assert_eq!(errors[0].id, "contract-members-unlisted", "{errors:?}");
    assert!(
        errors[0]
            .message
            .contains("end the `use` line with `by platform` too"),
        "{errors:?}"
    );
}

/// A file for a target is formatted and migrated in the app of that target, whose names it reads.
#[test]
fn a_targets_members_file_formats_and_migrates_in_its_app() {
    let dir = Folder::new();
    let root = "store Desk:\n  state draft = \"\"\n  action edit(value: string):\n    draft = value\ncomponent App:\n  store desk = Desk()\n  members \"./part.contract\" by platform\n  view:\n    button desk.draft press=reset\n";
    write(&dir, "app.contract", root);
    write(
        &dir,
        "part.contract",
        "members App:\n  action reset:\n    desk.edit(\"a\")\n",
    );
    let source =
        "members App:\n  state names: string[] = []\n  action reset:\n    desk.edit(\"b\")  \n";
    for word in ["ios", "apple", "native", "web"] {
        let part = dir.join(format!("part.{word}.contract"));
        std::fs::write(&part, source).unwrap();
        for canonical in [false, true] {
            let text = contract::format_source_at(&part, source, canonical, |_| Ok(())).unwrap();
            assert!(text.contains("desk.edit(\"b\")\n"), "{word}: {text}");
        }
        let legacy = source.replace("string[]", "list<string>");
        let after = CompileSession::new()
            .migrate_path_source(&part, &legacy)
            .unwrap();
        assert!(after.contains("names: string[]"), "{word}: {after}");
    }
    let root = root.replace("by platform", " by   platform");
    let text =
        contract::format_source_at(&dir.join("app.contract"), &root, false, |_| Ok(())).unwrap();
    assert!(
        text.contains("  members \"./part.contract\" by platform\n"),
        "{text}"
    );
}

#[test]
fn a_file_is_reached_if_some_target_reads_it() {
    let dir = app(&[
        ("surface.contract", SHARED),
        ("surface.apple.contract", SHARED),
        ("surface.native.contract", SHARED),
        ("other.contract", "fn one() -> number = 1\n"),
        ("other.ios.contract", "fn one() -> number = 1\n"),
    ]);
    let source = format!(
        "use one from \"./other.contract\"\n{}",
        APP.replace("text label", "text `${one()}`")
    );
    write(&dir, "app.contract", &source);
    let unreached = || -> Vec<String> {
        let files = contract::unreached(&dir.join("app.contract"));
        let names = files
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned());
        names.collect()
    };
    // The line of `other.contract` does not choose by platform.
    assert_eq!(unreached(), ["other.ios.contract"]);
    // Each native target has a file of its own or of a narrower group.
    for target in ["tvos", "android", "linux", "windows"] {
        write(&dir, &format!("surface.{target}.contract"), SHARED);
    }
    assert_eq!(
        unreached(),
        ["other.ios.contract", "surface.native.contract"]
    );
}

/// The names that only a target's file declares are no candidates for a `use` line.
#[test]
fn fmt_uses_adds_no_line_for_a_targets_file() {
    let badge = "component Badge:\n  view:\n    text \"all\"\n";
    let part = "component Part:\n  view:\n    text \"part\"\n";
    let view = "  view:\n    column:\n      Badge()\n";
    for (app, named) in [
        (format!("use Part from \"./part.contract\" by platform\ncomponent App:\n{view}      Part()\n"), part),
        (format!("component App:\n  members \"./part.contract\" by platform\n{view}      text label\n"), "members App:\n  state label = \"a\"\n"),
    ] {
        let dir = Folder::new();
        write(&dir, "app.contract", &app);
        write(&dir, "part.contract", named);
        write(&dir, "part.apple.contract", &format!("{named}{badge}"));
        write(&dir, "badge.contract", badge);
        let (written, refused) = contract::fix_uses(&dir.join("app.contract")).unwrap();
        assert!(refused.is_empty(), "{refused:?}");
        assert_eq!(written[0].1, ["use Badge from \"./badge.contract\""]);
        compiled(&dir, Some("ios")).unwrap();
    }
}

/// A session finds a file that is added or removed for a narrower group.
#[test]
fn a_new_file_of_a_narrower_group_replaces_the_wider_one() {
    let dir = app(&[("surface.contract", SHARED)]);
    let entry = dir.join("app.contract");
    let mut session = CompileSession::new();
    for (word, source) in [("native", "Native"), ("apple", "Apple"), ("ios", "Phone")] {
        let (_, read) = session
            .observe_source_paths(|s| s.compile_path_ported_for_target(&entry, "ios").map(drop));
        let file = dir.join(format!("surface.{word}.contract"));
        assert!(read.contains(&file), "{word}: {read:?}");
        std::fs::write(&file, SHARED.replace("\"Web\"", &format!("\"{source}\""))).unwrap();
        let contract::PortCompiled::Ordinary(plan, _) = session
            .compile_path_ported_for_target(&entry, "ios")
            .unwrap()
        else {
            panic!("expected an ordinary plan");
        };
        assert!(holds(&plan.encode(), source), "{source}");
    }
}

/// What each part of an app with stores lacks is told where it is read.
#[test]
fn a_member_that_a_store_lacks_names_the_file() {
    let source = |read: &str| {
        format!(
            "store Desk:
  members \"./part.contract\" by platform
  derive twice = title + title
store Other:
  state name = \"\"
component App:
  store desk = Desk()
  members \"./app-part.contract\"
  provide:
    desk
  view:
    column:
      text desk.twice
      Child()
component Child:
  inject:
    desk: Desk
  view:
    text {read}
component Unrelated:
  store desk = Other()
  view:
    text desk.name
"
        )
    };
    let dir = Folder::new();
    let part = "members Desk:\n  state title = \"a\"\n  state note = \"b\"\n  action go:\n    note = \"c\"\n";
    let own = "members App:\n  action press:\n    desk.go()\n";
    let says = |source: &str, own: &str, apple: &str| {
        write(&dir, "app.contract", source);
        write(&dir, "app-part.contract", own);
        write(&dir, "part.contract", part);
        write(&dir, "part.apple.contract", apple);
        compiled(&dir, Some("web")).unwrap();
        compiled(&dir, Some("ios")).unwrap_err()
    };
    let wanted = "`part.apple.contract`, which ios reads, does not declare it, and `part.contract` does. Declare it in `part.apple.contract` too";
    let none = "members App:\n  state unused = 1\n";
    for (read, own, apple, name) in [
        // In the store itself, in a component that injects it, and in a file of its owner.
        (
            "desk.note",
            none,
            part.replace("state title = \"a\"", "state other = \"a\""),
            "title",
        ),
        (
            "desk.note",
            none,
            "members Desk:\n  state title = \"a\"\n".to_owned(),
            "note",
        ),
        (
            "desk.title",
            own,
            "members Desk:\n  state title = \"a\"\n".to_owned(),
            "go",
        ),
    ] {
        let errors = says(&source(read), own, &apple);
        let error = errors.iter().find(|e| e.message.contains(wanted));
        let error = error.unwrap_or_else(|| panic!("{name}: {errors:?}"));
        assert!(error.message.contains(&format!("`{name}`")), "{errors:?}");
    }
    // Another store with the same alias has nothing to do with these files.
    let source = source("desk.title").replace("text desk.name", "text desk.title");
    write(&dir, "app.contract", &source);
    write(&dir, "app-part.contract", none);
    write(
        &dir,
        "part.apple.contract",
        "members Desk:\n  state title = \"a\"\n",
    );
    write(&dir, "part.web.contract", part);
    let errors = compiled(&dir, Some("ios")).unwrap_err();
    assert!(
        errors[0].message.contains("has no member `title`"),
        "{errors:?}"
    );
    assert!(!errors[0].message.contains("part."), "{errors:?}");
}

/// The files of other targets are read for the words of an error alone.
#[test]
fn a_program_does_not_read_the_files_of_other_targets() {
    let dir = Folder::new();
    let source = "component App:\n  members \"./a.contract\" by platform\n  members \"./b.contract\" by platform\n  view:\n    text a\n";
    write(&dir, "app.contract", source);
    write(&dir, "a.contract", "members App:\n  state a = \"a\"\n");
    let b = format!("members App:\n  state b = \"{}\"\n", "b".repeat(200));
    write(&dir, "b.contract", &b);
    let long = format!("members App:\n  state a = \"{}\"\n", "a".repeat(900));
    write(&dir, "a.web.contract", &long);
    write(&dir, "a.ios.contract", &long);
    let policy = contract::WorkspacePolicy::new(&*dir, 1_000, 1_000).unwrap();
    let entry = dir.join("app.contract").canonicalize().unwrap();
    let report = contract::edits::check_path_source_with_policy(&entry, source, &policy);
    assert!(report.ok, "{:?}", report.diagnostics);
}

#[test]
fn an_error_about_something_else_gets_no_word_about_the_platforms() {
    let without = "members App:\n  state other = 1\n";
    for (source, id) in [
        // A property, and a value of another component, have the name of a member.
        ("component App:\n  members \"./surface.contract\" by platform\n  view:\n    column label=1:\n      text `${other}`\n", ""),
        // `App` is not above the use of `Child`.
        ("component App:\n  members \"./surface.contract\" by platform\n  view:\n    column:\n      text `${other}`\n      Side()\ncomponent Side:\n  view:\n    Child()\ncomponent Child:\n  inject:\n    label: string\n  view:\n    text label\n", "above"),
    ] {
        let dir = app(&[("surface.contract", "members App:\n  state other = 1\n  state label = \"a\"\n  provide:\n    label\n"), ("surface.apple.contract", without)]);
        write(&dir, "app.contract", source);
        let errors = compiled(&dir, Some("ios")).unwrap_err();
        assert_eq!(errors[0].message.contains("surface."), id == "above", "{errors:?}");
    }
    let dir = app(&[
        (
            "surface.contract",
            "members Part:\n  state label = \"a\"\n  provide:\n    label\n",
        ),
        ("surface.apple.contract", "members Part:\n"),
    ]);
    write(&dir, "app.contract", "component App:\n  view:\n    column:\n      Part()\n      Child()\ncomponent Part:\n  members \"./surface.contract\" by platform\n  view:\n    text \"part\"\ncomponent Child:\n  inject:\n    label: string\n  view:\n    text label\n");
    let errors = compiled(&dir, Some("ios")).unwrap_err();
    assert_eq!(errors[0].id, "syntax-missing-provide", "{errors:?}");
    assert!(!errors[0].message.contains("surface."), "{errors:?}");
}

#[test]
fn actions_can_name_their_parameters_differently() {
    let go = |params: &str| {
        format!(
            "members App:\n  state label = \"A\"\n  action go({params}):\n    label = `${{1}}`\n"
        )
    };
    for (named, apple, alike) in [
        ("id", "item", true),
        ("id", "item: string", true),
        ("id", "item, more", false),
        ("id: number", "id: string", false),
    ] {
        let dir = app(&[
            ("surface.contract", &go(named)),
            ("surface.apple.contract", &go(apple)),
        ]);
        write(
            &dir,
            "app.contract",
            &APP.replace("press=go", "press=go(\"a\")"),
        );
        let errors = compiled(&dir, Some("ios")).err().unwrap_or_default();
        let refused = errors.iter().any(|e| e.id == "contract-members-interface");
        assert_eq!(refused, !alike, "{named} and {apple}: {errors:?}");
    }
}

/// The report of a check holds the text of the named file, which an error points into.
#[test]
fn a_member_that_differs_is_shown_in_both_files() {
    let other = SHARED.replace("  action go:\n    label = \"Gone\"\n", "  state go = 1\n");
    let dir = app(&[
        ("surface.contract", SHARED),
        ("surface.ios.contract", &other),
    ]);
    let mut files = Default::default();
    let errors = CompileSession::new()
        .check_target(&dir.join("app.contract"), Some("ios"), &mut files)
        .map(drop)
        .unwrap_err();
    let related = errors[0].related[0].file.as_ref().unwrap();
    assert_eq!(files[&*related.to_string_lossy()], SHARED);
    // So is the refusal of a named file that cannot be compared.
    write(&dir, "surface.contract", "members App:\n  state = 1\n");
    let errors = compiled(&dir, Some("ios")).unwrap_err();
    assert_eq!(errors[0].id, "contract-members-interface", "{errors:?}");
}
