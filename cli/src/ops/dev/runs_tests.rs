use super::super::{dev_tests::http_request, server::DevServer};
use super::*;
use std::net::TcpStream;

const PAGE: &str = "component App:\n  view:\n    text \"Milk\"\n";

fn app() -> tempfile::TempDir {
    let app = tempfile::tempdir().unwrap();
    let manifest = r#"{"app":{"id":"com.example.warm","name":"Warm"}}"#;
    fs::write(app.path().join("app.json"), manifest).unwrap();
    fs::write(app.path().join("app.contract"), PAGE).unwrap();
    app
}

fn start(app: &Path, release: bool) -> DevServer {
    DevServer::bind(app.into(), Some(0), false, release).unwrap()
}

fn home(server: &DevServer) -> (u16, String) {
    let stream = TcpStream::connect(("127.0.0.1", server.port())).unwrap();
    let (status, _, body) = http_request(stream, "GET", "/", "");
    (status, body)
}

/// Stop a run as if its process had ended.
fn end(app: &Path, server: DevServer) {
    drop(server);
    let mut child = Command::new(std::env::current_exe().unwrap())
        .arg("--list")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    child.wait().unwrap();
    let own = format!("run-{}-", std::process::id());
    for run in fs::read_dir(app.join(".exact/dev-web")).unwrap().flatten() {
        let name = run.file_name().into_string().unwrap();
        if let Some(at) = name.strip_prefix(&own) {
            fs::rename(
                run.path(),
                run.path().with_file_name(format!("run-{pid}-{at}")),
            )
            .unwrap();
        }
    }
}

#[test]
fn a_restart_serves_the_last_site_before_it_builds() {
    let app = app();
    let mut server = start(app.path(), false);
    assert_eq!(home(&server).0, 503);
    let built = server.refresh();
    assert!(built.passed, "{}", built.summary);
    end(app.path(), server);

    let mut server = start(app.path(), false);
    let (status, page) = home(&server);
    assert!(status == 200 && page.contains("Milk"), "{status} {page}");
    // The build that confirms the site reloads no page.
    let version = |server: &DevServer| {
        let stream = TcpStream::connect(("127.0.0.1", server.port())).unwrap();
        http_request(stream, "GET", "/__exact_dev/version", "").2
    };
    let opened = version(&server);
    let confirmed = server.refresh();
    assert!(confirmed.passed, "{}", confirmed.summary);
    assert_eq!(version(&server), opened);

    // Each start leaves the site to the next one, also a start that ended before its build.
    for _ in 0..2 {
        end(app.path(), server);
        server = start(app.path(), false);
        assert_eq!(home(&server).0, 200);
    }
}

#[test]
fn a_restart_builds_first_after_an_edit_or_for_another_flavor() {
    let app = app();
    let run = |release| {
        let mut server = start(app.path(), release);
        let status = home(&server).0;
        let built = server.refresh();
        assert!(built.passed, "{}", built.summary);
        end(app.path(), server);
        status
    };
    assert_eq!(run(false), 503);
    assert_eq!(run(true), 503);
    assert_eq!(run(true), 200);
    fs::write(
        app.path().join("app.contract"),
        PAGE.replace("Milk", "Eggs"),
    )
    .unwrap();
    assert_eq!(run(true), 503);
}

#[test]
fn a_kept_site_depends_on_the_settings_and_lookups_of_its_build() {
    let app = app();
    let outside = tempfile::tempdir().unwrap();
    let lookup = outside.path().join("shared.contract");
    let lookups = BTreeSet::from([lookup.clone()]);
    fs::write(
        app.path().join("app.json"),
        r#"{"app":{"id":"com.example.warm","name":"Warm"},"env":["API_URL"]}"#,
    )
    .unwrap();
    let key = |variables: &[(&str, &str)]| {
        let variables = variables.iter().map(|(k, v)| ((*k).into(), (*v).into()));
        inputs(app.path(), false, &lookups, None, variables).unwrap()
    };
    let first = key(&[("API_URL", "https://a.example"), ("SHLVL", "1")]);
    assert_eq!(
        key(&[("API_URL", "https://a.example"), ("SHLVL", "2")]),
        first
    );
    assert_ne!(key(&[("API_URL", "https://b.example")]), first);
    assert_ne!(
        key(&[("API_URL", "https://a.example"), ("EXACT_X", "1")]),
        first
    );
    let set = [("API_URL", "https://a.example")];
    fs::write(app.path().join(".env.local"), "OTHER=1").unwrap();
    let with_file = key(&set);
    assert_ne!(with_file, first);
    write_in(app.path(), contract::SURFACE_ARGUMENTS_FILE, "{}");
    let with_surfaces = key(&set);
    assert_ne!(with_surfaces, with_file);
    fs::write(&lookup, PAGE).unwrap();
    assert_ne!(key(&set), with_surfaces);
}

#[test]
fn a_source_saved_during_the_build_keeps_no_site() {
    let app = app();
    let none = BTreeSet::new();
    let at = fs::metadata(app.path().join("app.contract")).unwrap();
    let at = at.modified().unwrap();
    let step = std::time::Duration::from_secs(1);
    let key = |before| inputs(app.path(), false, &none, Some(before), std::iter::empty());
    assert!(key(at + step).is_some());
    assert!(key(at).is_none());
}

#[test]
fn a_restart_rejects_a_replacement_with_the_same_size_and_time() {
    let app = app();
    let mut server = start(app.path(), false);
    let built = server.refresh();
    assert!(built.passed, "{}", built.summary);
    end(app.path(), server);
    let path = app.path().join("app.contract");
    let staged = app.path().join("next");
    fs::write(&staged, PAGE.replace("Milk", "Eggs")).unwrap();
    super::super::dev_tests::replace_preserving_time(&staged, &path);
    let mut server = start(app.path(), false);
    assert_eq!(home(&server).0, 503);
    assert!(server.refresh().passed);
    assert!(home(&server).1.contains("Eggs"));
}

/// `exact dev 2>dev.txt` in the app's folder writes to a file that the walk of its sources finds.
#[cfg(unix)]
#[test]
fn a_restart_serves_the_last_site_when_the_app_holds_the_messages() {
    const APP: &str = "EXACT_TEST_MESSAGES_APP";
    let Some(app) = std::env::var_os(APP) else {
        let app = app();
        let messages = app.path().join("dev.txt");
        let test = Command::new(std::env::current_exe().unwrap())
            .args(["--nocapture", "--exact"])
            .arg(std::thread::current().name().unwrap())
            .env(APP, app.path())
            .stdout(Stdio::null())
            .stderr(fs::File::create(&messages).unwrap())
            .status()
            .unwrap();
        let messages = fs::read_to_string(messages).unwrap();
        assert!(messages.contains("serving") && test.success(), "{messages}");
        return;
    };
    let app = Path::new(&app);
    let mut server = start(app, false);
    assert!(server.refresh().passed);
    eprintln!("serving");
    end(app, server);
    assert_eq!(home(&start(app, false)).0, 200);
}

/// The record leaves out a file that the walk of the app's folder would report, and the walk does
/// not go behind a link.
#[cfg(unix)]
#[test]
fn a_restart_sees_a_linked_folder_and_an_edit_behind_it() {
    let temp = tempfile::tempdir().unwrap();
    let temp = temp.path().canonicalize().unwrap();
    let (app, shared) = (temp.join("app"), temp.join("shared"));
    let runs = ["one", "two", "three"].map(|name| temp.join(name));
    for folder in [&app, &shared].into_iter().chain(&runs) {
        fs::create_dir(folder).unwrap();
    }
    let word = shared.join("word.ts");
    fs::write(app.join("app.contract"), PAGE).unwrap();
    fs::write(&word, "one").unwrap();
    let keep = |run: &Path| {
        fs::create_dir_all(run.join("gen-1")).unwrap();
        let lookups = [app.join("lib/word.ts")];
        let later = SystemTime::now() + std::time::Duration::from_secs(60);
        super::keep(&app, run, &run.join("gen-1"), false, &lookups, later, None);
    };
    let take = |from: &Path, to: &Path| take(&app, &[from.to_owned()], to, false);
    let [one, two, three] = &runs;
    keep(one);
    std::os::unix::fs::symlink("../shared", app.join("lib")).unwrap();
    assert_eq!(take(one, three), None, "the link is new");
    keep(two);
    fs::write(&word, "three").unwrap();
    assert_eq!(take(two, three), None, "the file behind the link changed");
    keep(two);
    assert!(take(two, three).is_some(), "nothing changed");
}

#[test]
fn package_workers_inherit_the_page_policy_even_before_the_restart_build() {
    let app = app();
    let write = |name: &str, text| fs::write(app.path().join(name), text).unwrap();
    write(
        "app.contract",
        "component App:\n  resource x = greet() as shape string\n  view:\n    text x\n",
    );
    fs::create_dir_all(app.path().join("node_modules/words")).unwrap();
    write("node_modules/words/index.ts", "export const word = 'hello'");
    write(
        "app.ts",
        "import {word} from 'words'\nexport function greet() { return word }",
    );
    let check = |server: &DevServer| {
        let stream = TcpStream::connect(("127.0.0.1", server.port())).unwrap();
        let (status, headers, body) = http_request(stream, "GET", "/", "");
        assert_eq!(status, 200);
        let policy = headers
            .lines()
            .find(|s| s.starts_with("Content-Security-Policy: "))
            .expect("missing policy");
        assert!(policy.contains("worker-src 'self' blob:"));
        assert!(!policy.contains("unsafe-"));
        let script = body
            .split_once("<script data-exact-dev=")
            .and_then(|(_, tag)| tag.split_once('>'))
            .unwrap()
            .1
            .split_once("</script>")
            .unwrap()
            .0;
        let hash = exact_static_web::chunk_api::inline_digest(script.as_bytes());
        assert!(policy.contains(&format!("'sha256-{hash}'")));
    };
    let mut server = start(app.path(), false);
    let built = server.refresh();
    assert!(built.passed, "{}", built.summary);
    check(&server);
    end(app.path(), server);
    check(&start(app.path(), false));

    // A release preview can change just the HTTP header, leaving all files identical.
    let mut server = start(app.path(), true);
    let first = server.refresh();
    assert!(first.passed, "{}", first.summary);
    write(
        "app.json",
        r#"{"app":{"id":"com.example.warm","name":"Warm"},"host":{"web":{"csp":{"connect-src":["https://tools.example"]}}}}"#,
    );
    let changed = server.refresh();
    assert!(changed.passed, "{}", changed.summary);
    let stream = TcpStream::connect(("127.0.0.1", server.port())).unwrap();
    let (_, headers, _) = http_request(stream, "GET", "/", "");
    assert!(headers.contains("https://tools.example"), "{headers}");
    assert_ne!(changed.revision, first.revision);
}

#[test]
fn web_restarts_and_live_edits_follow_typescript_resolution() {
    use watch::{InputWatch, SourceTarget};

    let temp = app();
    let root = temp.path().canonicalize().unwrap();
    fs::write(
        root.join("app.contract"),
        "component App:\n  resource title = load() as shape string\n  view:\n    text title\n",
    )
    .unwrap();
    let entry = root.join("app.ts");
    let helper = root.join("benches/helper.ts");
    fs::create_dir(root.join("benches")).unwrap();
    fs::write(&entry, "export function load() { return 'Local' }").unwrap();
    fs::write(&helper, "export const label = 'One'").unwrap();
    let mut watch = InputWatch::new(&root);
    let mut run = |expected, edit| {
        let mut changed = false;
        watch.rebuild(false, |_| changed = true);
        let mut server = start(&root, false);
        assert_eq!((home(&server).0, changed), (expected, edit));
        let built = server.refresh();
        assert!(built.passed, "{}", built.summary);
        watch.observe(SourceTarget::Web, built.source_paths, true);
        end(&root, server);
        // Settle any lookups discovered by this build.
        watch.rebuild(false, |_| {});
    };
    run(503, false);
    run(200, false);
    fs::write(&helper, "export const label = 'Two'").unwrap();
    run(200, false);
    run(200, false);
    fs::write(
        &entry,
        "import {label} from './benches/helper'; export function load() { return label }",
    )
    .unwrap();
    run(503, true);
    fs::write(&helper, "export const label = 'Three'").unwrap();
    run(503, true);

    // The absent first choice still decides which module the import loads.
    let folder = helper.with_extension("");
    fs::create_dir(&folder).unwrap();
    fs::rename(&helper, folder.join("index.ts")).unwrap();
    run(503, true);
    run(200, false);
    fs::write(&helper, "export const label = 'Four'").unwrap();
    run(503, true);

    fs::write(&entry, "export function load() { return 'Local' }").unwrap();
    run(503, true);
    fs::write(&helper, "export const label = 'Unused'").unwrap();
    run(200, false);

    fs::write(
        root.join("app.json"),
        r#"{"app":{"id":"com.example.warm","name":"Warm"},"before_build":["prepare","benches/helper.ts"]}"#,
    )
    .unwrap();
    run(503, true);
    fs::write(&helper, "export const label = 'Prepare'").unwrap();
    run(503, true);
}

#[cfg(unix)]
#[test]
fn web_settings_use_the_same_root_as_lookups() {
    let temp = app();
    let root = temp.path().canonicalize().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let link = dir.path().join("alias");
    std::os::unix::fs::symlink(&root, &link).unwrap();
    let env = root.join(".env");
    fs::write(&env, "LANGUAGE=en").unwrap();
    let hash = |p: &Path| inputs(p, false, &[env.clone()].into(), None, std::iter::empty());
    let before = hash(&root).unwrap();
    assert_eq!(Some(before.clone()), hash(&link));
    fs::write(&env, "LANGUAGE=fr-FR").unwrap();
    assert_ne!(Some(before), hash(&link));
}

#[test]
fn web_saves_during_publication() {
    let temp = app();
    let root = temp.path().canonicalize().unwrap();
    let helper = root.join("helper.ts");
    fs::write(&helper, "export const n=1").unwrap();
    let mut inputs = watch::InputWatch::new(&root);
    inputs.observe(watch::SourceTarget::Web, vec![], true);
    fs::write(root.join("app.contract"), PAGE.replace("Milk", "Tea")).unwrap();
    let mut builds = 0;
    inputs.rebuild(false, |inputs| {
        builds += 1;
        fs::write(&helper, "export const n=2").unwrap();
        assert!(!inputs.superseded_by(Some(&[])));
    });
    assert_eq!(builds, 1);

    fs::write(root.join("app.ts"), "import './helper'").unwrap();
    let mut held = Vec::new();
    inputs.rebuild(false, |inputs| {
        if held.is_empty() {
            fs::write(&helper, "export const n=3").unwrap();
        }
        let paths = vec![helper.clone()];
        held.push(inputs.superseded_by(Some(&paths)));
        inputs.observe(watch::SourceTarget::Web, paths, true);
    });
    assert_eq!(held, [true, false]);
}

#[test]
fn web_keeps_inputs_that_no_build_reports() {
    let temp = app();
    let root = temp.path().canonicalize().unwrap();
    let inputs = |lists: &str| {
        let manifest = r#"{"app":{"id":"com.example.warm","name":"Warm"}LISTS}"#;
        fs::write(root.join("app.json"), manifest.replace("LISTS", lists)).unwrap();
        contract::Manifest::read(&root).unwrap();
        watch::WebInputs::new(&root, [])
    };
    let plain = inputs("").unwrap();
    for name in [
        "types.d.ts",
        "modules/example/api.ts",
        "strings/en.json",
        "delivery.json",
        "lib/package.json",
        "lib/tsconfig.test.json",
        "tool.unknown",
        "Makefile",
    ] {
        assert!(plain.uses(&root, &root.join(name)), "{name}");
    }
    // The build lists these folders, so a new file there needs no name in a source.
    for (lists, folder, file) in [
        (r#","assets":["assets/demo"]"#, "assets/demo", "new.png"),
        (
            r#","host":{"web":{"assets":["assets/demo"]}}"#,
            "assets/demo",
            "new.ts",
        ),
        (
            r#","web_worlds":{"game":{"dir":"demo"}}"#,
            "demo",
            "bridge.json",
        ),
    ] {
        let listed = inputs(lists).unwrap();
        let path = root.join(folder).join(file);
        assert!(!plain.uses(&root, &path), "{lists}");
        assert!(listed.uses(&root, &path), "{lists}");
        assert!(
            !listed.uses(&root, &root.join("assets/other").join(file)),
            "{lists}"
        );
    }
    assert!(inputs(r#","before_build":["make"]"#).is_none());
    assert!(inputs(r#","surfaces":{"meter":"meter_view::Meter"}"#).is_none());
    let inputs = inputs("").unwrap();
    let code = root.join("app.rs");
    assert!(watch::WebInputs::new(&root, [&code]).is_none());
    let helper = root.join("helper.ts");
    fs::write(&helper, "export const n=1").unwrap();
    #[cfg(unix)]
    {
        let link = root.join("link.ts");
        std::os::unix::fs::symlink(&helper, &link).unwrap();
        assert!(inputs.uses(&root, &link));
        let imported = watch::WebInputs::new(&root, [&link]).unwrap();
        assert!(imported.uses(&root, &helper));
    }
    for native in [false, true] {
        let mut inputs = watch::InputWatch::new(&root);
        inputs.observe(watch::SourceTarget::Web, vec![], true);
        if native {
            inputs.opens(Some("macos"));
        } else {
            inputs.observe(watch::SourceTarget::Web, vec![], false);
        }
        fs::write(&helper, format!("export const native={native}")).unwrap();
        let mut builds = 0;
        inputs.rebuild(false, |_| builds += 1);
        assert_eq!(builds, 1);
    }
}

#[test]
fn web_keeps_inputs_read_by_a_rust_module_without_app_ts() {
    let temp = app();
    let root = temp.path().canonicalize().unwrap();
    write_in(
        &root,
        "app.json",
        r#"{"app":{"id":"com.example.warm","name":"Warm"},"rust":{"module":{"package":"letters"}}}"#,
    );
    // Only the Rust evaluator sees the crate and the files its include_str! reads.
    contract::Manifest::read(&root).unwrap();
    let paths = BTreeSet::from([root.join("app.contract")]);
    let key = || inputs(&root, false, &paths, None, std::iter::empty()).unwrap();
    let files = ["notes/data.md", "assets/data.ts"];
    for file in files {
        write_in(&root, file, "One");
    }
    let mut watch = watch::InputWatch::new(&root);
    watch.observe(
        watch::SourceTarget::Web,
        paths.iter().cloned().collect(),
        true,
    );
    for file in files {
        let before = key();
        write_in(&root, file, "Three");
        let mut live = false;
        watch.rebuild(false, |_| live = true);
        assert_eq!((before != key(), live), (true, true), "{file}");
    }
}

/// Runs `exact dev web` after each edit of `file`, a script that the page's bundle does not hold.
fn follows_script(app: &Path, file: &str, texts: [&str; 2], skips_unused: bool) {
    use watch::{InputWatch, SourceTarget};

    let root = app.canonicalize().unwrap();
    fs::create_dir_all(root.join("benches")).unwrap();
    let unused = root.join("benches/unused.ts");
    fs::write(&unused, "export const n = 1").unwrap();
    let mut watch = InputWatch::new(&root);
    let mut run = || {
        let mut changed = false;
        watch.rebuild(false, |_| changed = true);
        let mut server = start(&root, false);
        let warm = home(&server).0 == 200;
        let built = server.refresh();
        assert!(
            built.passed,
            "{file}: {} {:?}",
            built.summary, built.warnings
        );
        watch.observe(SourceTarget::Web, built.source_paths, true);
        end(&root, server);
        watch.rebuild(false, |_| {});
        (warm, changed)
    };
    run();
    assert_eq!(run(), (true, false), "{file}");
    for text in texts {
        fs::write(root.join(file), text).unwrap();
        assert_eq!(run(), (false, true), "{file}: {text}");
    }
    fs::write(&unused, "export const n = 2").unwrap();
    assert_eq!(
        run(),
        (skips_unused, !skips_unused),
        "{file}: an unused script"
    );
}

fn write_in(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn web_restarts_and_live_edits_follow_scripts_that_only_the_compiler_reads() {
    // No source of this page comes from app.ts. The compiler still reads its imports.
    let temp = app();
    write_in(
        temp.path(),
        "app.ts",
        "import './lib/more'; export const n = 1;",
    );
    write_in(temp.path(), "lib/more.ts", "export const more = 1;");
    follows_script(
        temp.path(),
        "lib/more.ts",
        [
            "export const more = 2;",
            "import './next'; export const more = 3;",
        ],
        true,
    );

    // An import that nothing reads can be missing while the page builds.
    follows_script(
        temp.path(),
        "lib/next.ts",
        ["export const next = 1;", "export const next = 2;"],
        true,
    );
    write_in(
        temp.path(),
        "app.ts",
        "import './lib/data.json'; import './lib/other.js';",
    );
    write_in(temp.path(), "lib/data.json", "{}");
    write_in(temp.path(), "lib/other.js", "export {};");
    follows_script(
        temp.path(),
        "lib/data.json",
        [r#"{"n":1}"#, r#"{"n":2}"#],
        true,
    );
    follows_script(
        temp.path(),
        "lib/other.js",
        ["export const n = 1;", "export const n = 2;"],
        true,
    );
}

#[test]
fn web_restarts_and_live_edits_keep_every_script_when_an_import_cannot_be_read() {
    let temp = app();
    let root = temp.path();
    write_in(root, "app.ts", "import './bad'; import './good';");
    fs::write(root.join("bad.ts"), [0xff]).unwrap();
    write_in(root, "good.ts", "export const n = 1;");
    follows_script(
        root,
        "good.ts",
        ["export const n = 2;", "export const n = 3;"],
        false,
    );
}

#[test]
fn web_restarts_and_live_edits_follow_referenced_types() {
    // A referenced file adds types and no import.
    let temp = app();
    write_in(
        temp.path(),
        "app.ts",
        "/// <reference path=\"./lib/types.ts\" />\nexport const n = 1;",
    );
    write_in(temp.path(), "lib/types.ts", "interface Row { n: number }");
    follows_script(
        temp.path(),
        "lib/types.ts",
        [
            "interface Row { n: string }",
            "interface Row { n: boolean }",
        ],
        true,
    );
}

#[test]
fn web_restarts_and_live_edits_follow_scripts_that_a_local_module_imports() {
    // A module of the app can import scripts outside its folder.
    let temp = app();
    write_in(
        temp.path(),
        "app.json",
        r#"{"app":{"id":"com.example.warm","name":"Warm"},"packages":["local/meter"]}"#,
    );
    write_in(
        temp.path(),
        "app.contract",
        "use meter-view from \"local/meter\"\ncomponent App:\n  view:\n    meter-view label=\"One\" width=100 height=80\n",
    );
    write_in(
        temp.path(),
        "modules/meter/module.contract",
        "module:\n  view meter-view:\n    prop label: string\n",
    );
    write_in(
        temp.path(),
        "modules/meter/web/index.ts",
        "import { unit } from '../../../lib/unit';\nexport const roster = { 'meter-view': { view: class { constructor({ element }: any) { element.textContent = unit; } } } };\n",
    );
    write_in(temp.path(), "lib/unit/index.ts", "export const unit = 'm';");
    follows_script(
        temp.path(),
        "lib/unit/index.ts",
        ["export const unit = 'km';", "export const unit = 'cm';"],
        true,
    );
    // A file with the folder's name takes precedence over its index.
    follows_script(
        temp.path(),
        "lib/unit.json",
        [r#"{"unit":"mm"}"#, r#"{"unit":"cm"}"#],
        true,
    );
    follows_script(
        temp.path(),
        "lib/unit.js",
        ["export const unit = 'yd';", "export const unit = 'in';"],
        true,
    );
    follows_script(
        temp.path(),
        "lib/unit.ts",
        ["export const unit = 'mi';", "export const unit = 'ft';"],
        true,
    );
}

const PARTS: &str = r#"use meter-view from "local/meter"
use Label from "./src/label.test.contract"
font "One" = "assets/One.ttf"

data about: string from "./notes/about.md"

component App:
  resource unit = load() as shape string
  view:
    column font-family="One":
      text t("title")
      text about markup="markdown"
      image "assets/hero.svg" alt="Hero" width=10 height=10
      text unit
      Label()
      canvas surface=garden() height=80
      meter-view label="One" width=100 height=80
"#;
const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"/>"#;
const FONT: &[u8] = include_bytes!("../../../../layout/corpus/data/flow-square.ttf");

/// An edit of a file that the site does not use builds nothing, in a running server and for the
/// next start. After any other edit both build.
#[test]
fn web_restarts_and_live_edits_follow_what_the_build_read() {
    use watch::{InputWatch, SourceTarget};

    let temp = app();
    let root = temp.path().canonicalize().unwrap();
    for (file, text) in [
        (
            "app.json",
            r#"{"app":{"id":"com.example.warm","name":"Warm"},"packages":["local/meter"],"modules":["app-sources"],
                "worlds":{"garden":"game"},"web_worlds":{"garden":{"dir":"preview"}}}"#,
        ),
        ("app.contract", PARTS),
        ("src/label.test.contract", "component Label:\n  view:\n    text \"Milk\"\n"),
        ("dist/bundle.js", "// one"),
        ("preview/bridge.json", r#"{"files":["embed.mjs","word.txt"]}"#),
        ("preview/embed.mjs", "export default {}"),
        ("preview/word.txt", "One"),
        ("notes/about.md", "*One*"),
        ("assets/hero.svg", SVG),
        ("strings/en.json", r#"{"title":"One"}"#),
        (
            "app.ts",
            "import { unit } from './lib/unit';\nimport words from './lib/words.json';\nexport function load() { return unit + words.metre; }",
        ),
        ("lib/unit/index.ts", "export const unit = 'm';"),
        ("lib/words.json", r#"{"metre":"metre"}"#),
        (
            "modules/meter/module.contract",
            "module:\n  view meter-view:\n    prop label: string\n",
        ),
        (
            "modules/meter/web/index.ts",
            "export const roster = { 'meter-view': { view: class { constructor() {} } } };",
        ),
        ("modules/meter/ios/Meter.swift", "import UIKit"),
    ] {
        write_in(&root, file, text);
    }
    fs::write(root.join("assets/One.ttf"), FONT).unwrap();

    let mut watch = InputWatch::new(&root);
    let mut run = |file: &str| {
        let mut live = false;
        watch.rebuild(false, |_| live = true);
        let mut server = start(&root, false);
        let warm = home(&server).0 == 200;
        if warm {
            let clean = tempfile::tempdir().unwrap();
            let out = clean.path().join("site");
            let mut session =
                exact_static_web::DevSession::with_surfaces(crate::web_surfaces::compile);
            let (built, _) = session.build_observed(&exact_static_web::Build {
                app: root.clone(),
                out: out.clone(),
                development: true,
                fragment: None,
            });
            assert_eq!(built.exit_code, 0, "{file}");
            let own = format!("run-{}-", std::process::id());
            let runs = fs::read_dir(root.join(".exact/dev-web")).unwrap().flatten();
            let mut runs = runs.filter(|run| run.file_name().to_str().unwrap().starts_with(&own));
            let kept = runs.next().unwrap().path().join("gen-0");
            let same = super::super::server::same_tree(&kept, &out).unwrap();
            assert!(same, "{file}: a clean build differs");
        }
        let built = server.refresh();
        assert!(built.passed, "{file}: {}", built.summary);
        watch.observe(SourceTarget::Web, built.source_paths, true);
        end(&root, server);
        // Settle any lookups discovered by this build.
        watch.rebuild(false, |_| {});
        (warm, live)
    };
    run("the first start");
    assert_eq!(run("no edit"), (true, false));
    let (unused, used) = ((true, false), (false, true));
    let text = |text: &str| text.as_bytes().to_vec();
    let mut font = FONT.to_vec();
    font[1000] ^= 1;
    for (file, bytes, expected) in [
        ("README.md", text("# One"), unused),
        ("README.md", text("# Two"), unused),
        ("benches/results.md", text("# Results"), unused),
        ("benches/results.json", text("{}"), unused),
        ("assets/hero.md", text("Drawn by hand"), unused),
        ("assets/unnamed.svg", text(SVG), unused),
        ("assets/Two.ttf", FONT.to_vec(), unused),
        ("preview/word.txt", text("Two"), used),
        (
            "preview/bridge.json",
            text(r#"{"files":["embed.mjs"]}"#),
            used,
        ),
        ("src/item.test.contract", text("// test"), unused),
        ("dist/bundle.js", text("// two"), unused),
        (
            "src/label.test.contract",
            text("component Label:\n  view:\n    text \"Eggs\"\n"),
            used,
        ),
        ("notes/about.md", text("*Two*"), used),
        ("assets/hero.svg", text(&SVG.replace("10", "20")), used),
        ("lib/words.json", text(r#"{"metre":"meter"}"#), used),
        // The last build looked for this file in vain.
        ("lib/unit.ts", text("export const unit = 'km';"), used),
        ("assets/One.ttf", font, used),
        ("strings/en.json", text(r#"{"title":"Two"}"#), used),
        ("strings/de.json", text(r#"{"title":"Zwei"}"#), used),
        // A module's folder counts as a whole.
        (
            "modules/meter/ios/Meter.swift",
            text("import SwiftUI"),
            used,
        ),
        ("modules/meter/README.md", text("# Meter"), used),
        ("app.forma", text("forma app\n"), used),
    ] {
        write_in(&root, file, "");
        fs::write(root.join(file), bytes).unwrap();
        assert_eq!(run(file), expected, "{file}");
    }
}
