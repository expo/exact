//! `exact check web` and the build of the page give one verdict on an import of a package.
use crate::{build, check, tests::options};
use serde_json::{json, Value};

const SIZE: &str = "component App:\n  resource size = go() as shape number else empty()\n  view:\n    text `${size}`\n";
const PLAIN: &str = "component App:\n  view:\n    text \"Hello\"\n";
/// Only the iOS arm reads the source.
const ON_IOS: &str = "type Page = { platform: string }\ncomponent App:\n  resource page = exactPage() as shape Page\n  view:\n    column:\n      if page.platform == \"ios\":\n        Size()\ncomponent Size:\n  resource size = go() as shape number else empty()\n  view:\n    text `${size}`\n";

/// The page sends the request of this source itself.
const REQUEST: &str = "source go() -> number:\n  url \"https://api.example.test/size\"\ncomponent App:\n  resource size = go() as shape number else empty()\n  view:\n    text `${size}`\n";

const CALL: &str =
    "import { measure } from 'local/lens';\nexport const go = async () => measure();\n";
const CLIP: &str = concat!(
    "import { writeText } from '@exact",
    "/clipboard';\nexport const go = async () => { await writeText({ text: 'a' }); return 1; };\n"
);
const TYPE: &str =
    "import type { Frame } from 'local/lens';\nexport const go = async () => ({ width: 1 } as Frame).width;\n";
const REQUIRE: &str =
    "import lens = require(\"local/lens\");\nexport const go = async () => lens.measure();\n";

const TYPE_EQUALS: &str = "import type lens = require('local/lens');\nexport const go = async () => ({ width: 1 } as lens.Frame).width;\n";

const SIDE_EFFECT: &str = "import 'local/lens';\nexport const go = async () => 1;\n";
const STREAM: &str = concat!(
    "// A helper.\nimport { hingeChanges } from '@exact",
    "/sensors';\nexport const go = async () => (hingeChanges ? 1 : 2);\n"
);
const MAP: &str = concat!(
    "import { map } from '@exact",
    "/maps';\nexport const go = async () => (map ? 1 : 2);\n"
);
const HELPED: &str =
    "import { go as run } from './helper';\nexport const go = async () => run();\n";
const HELPED_MJS: &str =
    "import { go as run } from './helper.mjs';\nexport const go = async () => run();\n";
const HELPER: &str = "// A helper.\n\nimport { measure } from 'local/lens';\nexport const go = async () => measure();\n";
/// Another Contract file reads the source, and a function has its name.
const USES: &str = "use Size from \"./size.contract\"\nuse go as twice from \"./twice.contract\"\ncomponent App:\n  view:\n    column:\n      Size()\n      text `${twice(1)}`\n";

type File = (&'static str, &'static str);
const PROVIDER: File = (
    "modules/lens/web/index.mjs",
    "export async function measure() { return 2; }\n",
);
const SIZE_FILE: File = (
    "helper.ts",
    "export const more = 1;\nconst size = 1;\nexport default size;\n",
);
const ENTRY: File = (
    "modules/web/index.mjs",
    "export function implementation() { return { go: async () => 1 }; }\n",
);
const SIZED: File = (
    "size.contract",
    "component Size:\n  resource size = go() as shape number else empty()\n  view:\n    text `${size}`\n",
);
const TWICE: File = ("twice.contract", "fn go(n: number) -> number:\n  n * 2\n");
const KIT: File = (
    "../node_modules/lens-kit/package.json",
    "{\"name\": \"lens-kit\", \"main\": \"index.js\"}",
);
const RUST: File = (
    "app.rs",
    "use exact_app::Error;\n#[derive(Default)]\nstruct App;\nexact_app::export!(App: go);\nimpl App {\n    async fn go(&self) -> Result<f64, Error> { Ok(1.0) }\n}\n",
);

/// An app, and the file, line and words of its refusal.
struct Case {
    name: &'static str,
    settings: Value,
    contract: &'static str,
    script: &'static str,
    files: &'static [File],
    refusal: Option<(&'static str, usize, &'static [&'static str])>,
}

fn findings(case: &Case) -> [Vec<exact_diag::Diagnostic>; 2] {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    let mut manifest = json!({"app": {"id": "org.example.lens", "name": "Lens"},
        "packages": ["local/lens"]});
    for (key, value) in case.settings.as_object().unwrap() {
        manifest[key] = value.clone();
    }
    let manifest = manifest.to_string();
    let own = [
        ("app.json", manifest.as_str()),
        ("app.contract", case.contract),
        ("app.ts", case.script),
        (
            "modules/lens/module.contract",
            "type Frame = { width: number }\n\nmodule:\n  async measure() -> number\n",
        ),
        ("modules/lens/ios/Lens.swift", "// The provider\n"),
    ];
    for (name, text) in own.iter().chain(case.files) {
        let path = app.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let out = dir.path().join("out");
    let options = options(&app, &out);
    let (checked, built) = (check(&options), build(&options));
    assert_eq!(built.exit_code == 0, out.exists(), "{}", case.name);
    let errors = |mut found: Vec<exact_diag::Diagnostic>| {
        found.retain(|d| d.severity == exact_diag::Severity::Error);
        found
    };
    [errors(checked), errors(built.findings)]
}

#[test]
fn check_and_build_agree_on_each_package_import() {
    let trusted = || json!({"modules": ["app-sources"]});
    let mounted =
        || json!({"modules": ["app-sources"], "typescript": {"sources": {"shared": "../shared"}}});
    let actor = || json!({"dataActor": {"scope": "session-reset", "sources": ["go"]}});
    let clipboard = |mut settings: Value| {
        settings["packages"] = json!([concat!("@exact", "/clipboard")]);
        settings["grants"] = json!(["clipboard.write"]);
        settings
    };
    let maps = |mut settings: Value| {
        settings["packages"] = json!([concat!("@exact", "/maps")]);
        settings
    };
    let case = |name, settings, contract, script, files, refusal| Case {
        name,
        settings,
        contract,
        script,
        files,
        refusal,
    };
    const LACKS: &[&str] = &["`local/lens`", "modules/lens/web/", "works on ios."];
    const ACTOR_LACKS: &[&str] = &["`local/lens`", "`dataActor`", "works on ios."];
    const TRUSTED: &[&str] = &[
        "`local/lens`",
        "`app-sources`",
        "ios and web",
        "from Contract",
    ];
    const ACTOR: &[&str] = &[
        "`local/lens`",
        "`dataActor`",
        "ios and web",
        "from Contract",
    ];
    const MAPS: &[&str] = &[
        concat!("`@exact", "/maps`"),
        "android and web",
        "from Contract",
    ];
    let cases = [
        case(
            "only on iOS",
            json!({}),
            SIZE,
            CALL,
            &[],
            Some(("app.ts", 1, LACKS)),
        ),
        case(
            "only on iOS, in a helper",
            json!({}),
            SIZE,
            "export { go } from './helper';\n",
            &[("helper.ts", HELPER)],
            Some(("helper.ts", 3, LACKS)),
        ),
        case(
            "only on iOS, in a helper that is exported whole",
            json!({}),
            SIZE,
            "export * from './helper';\n",
            &[("helper.ts", HELPER)],
            Some(("helper.ts", 3, LACKS)),
        ),
        case(
            "the default export of a file",
            json!({}),
            SIZE,
            "import size from './helper';\nexport const go = async () => size;\n",
            &[SIZE_FILE],
            Some(("app.ts", 1, &["named import", "`import size from"])),
        ),
        case(
            "the default export of a file beside a name",
            json!({}),
            SIZE,
            "import size, { more } from './helper';\nexport const go = async () => size + more;\n",
            &[SIZE_FILE],
            Some((
                "app.ts",
                1,
                &["named import", "`import size, { more } from"],
            )),
        ),
        case(
            "only on iOS, in a helper of another kind",
            json!({}),
            SIZE,
            HELPED_MJS,
            &[("helper.mts", HELPER)],
            Some(("helper.mts", 3, LACKS)),
        ),
        case(
            "only on iOS, read by another Contract file",
            json!({}),
            USES,
            CALL,
            &[SIZED, TWICE],
            Some(("app.ts", 1, LACKS)),
        ),
        case(
            "only on iOS, without a name",
            json!({}),
            SIZE,
            SIDE_EFFECT,
            &[],
            Some(("app.ts", 1, LACKS)),
        ),
        case(
            "import equals, only on iOS",
            json!({}),
            SIZE,
            REQUIRE,
            &[],
            Some(("app.ts", 1, LACKS)),
        ),
        case(
            "import equals, only on iOS, in a helper",
            json!({}),
            SIZE,
            HELPED,
            &[("helper.ts", REQUIRE)],
            Some(("helper.ts", 1, LACKS)),
        ),
        case(
            "with a web provider",
            json!({}),
            SIZE,
            CALL,
            &[PROVIDER],
            None,
        ),
        case("only a type", json!({}), SIZE, TYPE, &[], None),
        case(
            "import equals",
            json!({}),
            SIZE,
            REQUIRE,
            &[PROVIDER],
            Some(("app.ts", 1, &["named import", "local/lens"])),
        ),
        case(
            "import type equals",
            json!({}),
            SIZE,
            TYPE_EQUALS,
            &[],
            None,
        ),
        case(
            "a page with only a request",
            json!({}),
            REQUEST,
            CALL,
            &[],
            None,
        ),
        case("a page without sources", json!({}), PLAIN, CALL, &[], None),
        case(
            "a source read only on iOS",
            json!({}),
            ON_IOS,
            CALL,
            &[],
            None,
        ),
        case(
            "a standard package",
            clipboard(json!({})),
            SIZE,
            CLIP,
            &[],
            None,
        ),
        case(
            "app-sources, only on iOS",
            trusted(),
            SIZE,
            CALL,
            &[],
            Some((
                "app.ts",
                1,
                &["`local/lens`", "`app-sources`", "works on ios."],
            )),
        ),
        case(
            "app-sources",
            trusted(),
            SIZE,
            CALL,
            &[PROVIDER],
            Some(("app.ts", 1, TRUSTED)),
        ),
        case(
            "app-sources, in a helper",
            trusted(),
            SIZE,
            "export { go } from './helper';\n",
            &[
                PROVIDER,
                (
                    "helper.ts",
                    "// A helper.\n\nexport { measure as go } from 'local/lens';\n",
                ),
            ],
            Some(("helper.ts", 3, TRUSTED)),
        ),
        case(
            "app-sources, in a folder of typescript.sources",
            mounted(),
            SIZE,
            "export { go } from './shared/helper';\n",
            &[PROVIDER, ("../shared/helper.ts", HELPER)],
            Some(("/shared/helper.ts", 3, TRUSTED)),
        ),
        case(
            "app-sources, in a package of a parent folder",
            trusted(),
            SIZE,
            "export { go } from 'lens-kit';\n",
            &[PROVIDER, KIT, ("../node_modules/lens-kit/index.js", HELPER)],
            Some(("node_modules/lens-kit/index.js", 3, TRUSTED)),
        ),
        case("app-sources, only a type", trusted(), SIZE, TYPE, &[], None),
        case(
            "app-sources, import equals",
            trusted(),
            SIZE,
            REQUIRE,
            &[PROVIDER],
            Some(("app.ts", 1, TRUSTED)),
        ),
        case(
            "app-sources with its own module",
            trusted(),
            SIZE,
            CALL,
            &[ENTRY],
            None,
        ),
        case(
            "app-sources without sources",
            trusted(),
            PLAIN,
            CALL,
            &[],
            None,
        ),
        case(
            "app-sources that Rust answers",
            trusted(),
            SIZE,
            "import { measure } from 'local/lens';\nexport const other = async () => measure();\n",
            &[RUST],
            None,
        ),
        case(
            "app-sources, a standard package",
            clipboard(trusted()),
            SIZE,
            CLIP,
            &[],
            Some((
                "app.ts",
                1,
                &[concat!("`@exact", "/clipboard`"), "`app-sources`", "web"],
            )),
        ),
        case(
            "dataActor",
            actor(),
            SIZE,
            CALL,
            &[PROVIDER],
            Some(("app.ts", 1, ACTOR)),
        ),
        case(
            "dataActor, import equals",
            actor(),
            SIZE,
            REQUIRE,
            &[PROVIDER],
            Some(("app.ts", 1, ACTOR)),
        ),
        case(
            "dataActor, only on iOS",
            actor(),
            SIZE,
            CALL,
            &[],
            Some(("app.ts", 1, ACTOR_LACKS)),
        ),
        case(
            "dataActor, without a name",
            actor(),
            SIZE,
            SIDE_EFFECT,
            &[PROVIDER],
            Some(("app.ts", 1, ACTOR)),
        ),
        case(
            "dataActor, a re-export",
            actor(),
            SIZE,
            "export { measure as go } from 'local/lens';\n",
            &[PROVIDER],
            Some(("app.ts", 1, ACTOR)),
        ),
        case(
            "dataActor, a re-export of everything",
            actor(),
            SIZE,
            "export * from 'local/lens';\nexport const go = async () => 1;\n",
            &[PROVIDER],
            Some(("app.ts", 1, ACTOR)),
        ),
        case("dataActor, only a type", actor(), SIZE, TYPE, &[], None),
        case(
            "dataActor, a standard package",
            clipboard(actor()),
            SIZE,
            CLIP,
            &[],
            Some((
                "app.ts",
                1,
                &[concat!("`@exact", "/clipboard`"), "`dataActor`", "web"],
            )),
        ),
        case(
            "app-sources, a package with only a view",
            maps(trusted()),
            SIZE,
            MAP,
            &[],
            Some(("app.ts", 1, MAPS)),
        ),
        case(
            "dataActor, a package with only a view",
            maps(actor()),
            SIZE,
            MAP,
            &[],
            Some(("app.ts", 1, MAPS)),
        ),
    ];
    let mut wrong = Vec::new();
    for case in &cases {
        let found = findings(case);
        let right = |found: &[exact_diag::Diagnostic]| match (case.refusal, found) {
            (None, []) => true,
            (Some((file, line, words)), [only]) => {
                let mut texts = case.files.iter().filter(|(name, _)| name.ends_with(file));
                let text = texts.next().map_or(case.script, |(_, text)| text);
                // Each import has a line of its own.
                let marked = only.range.as_ref().is_some_and(|r| {
                    r.file.ends_with(file)
                        && (r.line, r.column) == (line, 1)
                        && text.get(r.start..r.end) == text.lines().nth(line - 1)
                });
                marked && words.iter().all(|word| only.message.contains(word))
            }
            _ => false,
        };
        if !found.iter().all(|found| right(found)) {
            wrong.push((case.name, found));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_finding_about_app_json_leaves_the_import_its_place() {
    let case = Case {
        name: "a stream that the web lacks",
        settings: json!({"packages": [concat!("@exact", "/sensors")]}),
        contract: SIZE,
        script: HELPED_MJS,
        files: &[("helper.mts", STREAM)],
        refusal: None,
    };
    for found in findings(&case) {
        let place = |file: &str| {
            let ranges = found.iter().filter_map(|d| d.range.as_ref());
            let mut lines = ranges.filter(|r| r.file.ends_with(file)).map(|r| r.line);
            lines.next()
        };
        assert_eq!(place("helper.mts"), Some(2), "{found:#?}");
        assert_eq!(place("app.json"), Some(1), "{found:#?}");
    }
}

const ON_APP_JSON: &str = "contract-module-target-unsupported";
const ON_PAGE: &str = "web.static-required";
const LENS: &str = "local/lens";
const RADIO: &str = concat!("@exact", "/bluetooth");
/// The page calls one function of `app.ts` for files, and no source.
const PICKS: &str = "component App:\n  state names = \"\"\n  action receive(files: Picked[]):\n    names = \"chosen\"\n  view:\n    column:\n      input type=\"file\" change=receive aria-label=\"File\"\n      text names\n";
const SAVES: &str = "component App:\n  action keep:\n    saveFile(\"report\", \"app:/report\", \"Report.pdf\")\n  view:\n    button \"Save\" press=keep\n";
const SHARES: &str = "component App:\n  action send:\n    share(text=\"Report\", files=[\"app:/report\"])\n  view:\n    button \"Share\" press=send\n";
/// The page runs actions and a command, and nothing of `app.ts`.
const LINKS: &str = "component App:\n  action go:\n    share(text=\"Report\")\n  action first:\n    go()\n  view:\n    button \"Share\" press=first\n";
/// The page runs an action with the name of an export of `app.ts`.
const OWN_GO: &str = "component App:\n  state count = 0\n  action go:\n    count = 1\n  action first:\n    go()\n  view:\n    button \"Count\" press=first\n";
/// The same page, beside a component that reads the export and that it does not show.
const SPARE_GO: &str = "component App:\n  state count = 0\n  action go:\n    count = 1\n  action first:\n    go()\n  view:\n    button \"Count\" press=first\ncomponent Spare:\n  resource size = go() as shape number else empty()\n  view:\n    text `${size}`\n";
/// The same page, which shows that component on iOS.
const PHONE_GO: &str = "type Page = { platform: string }\ncomponent App:\n  resource page = exactPage() as shape Page\n  state count = 0\n  action go:\n    count = 1\n  action first:\n    go()\n  view:\n    column:\n      button \"Count\" press=first\n      if page.platform == \"ios\":\n        Phone()\ncomponent Phone:\n  resource size = go() as shape number else empty()\n  view:\n    text `${size}`\n";
/// The page never shows `Spare`.
const SPARE: &str = "component App:\n  view:\n    text \"Hello\"\ncomponent Spare:\n  state names = \"\"\n  action receive(files: Picked[]):\n    names = \"chosen\"\n  view:\n    column:\n      input type=\"file\" change=receive aria-label=\"File\"\n      text names\n";

/// Each refusal marks the whole import, and only an import that the page reaches has one.
#[test]
fn each_import_that_a_page_cannot_run_is_marked_where_it_stands() {
    let pages = [
        ("", json!({})),
        ("app-sources, ", json!({"modules": ["app-sources"]})),
        (
            "dataActor, ",
            json!({"dataActor": {"scope": "session-reset", "sources": ["go"]}}),
        ),
    ];
    let mut wrong = Vec::new();
    // `script` has the import between `«` and `»` if the page refuses it.
    let mut judge =
        |name: String, settings: &Value, package: &str, files, page, script: &str, id| {
            let plain = script.replace(['«', '»'], "");
            let marked = script.split_once('«').map(|(before, rest)| {
                let import = rest.split_once('»').unwrap().0;
                let (above, left) = before.rsplit_once('\n').unwrap_or(("", before));
                let line = above.lines().count() + 1;
                (id, line, left.chars().count() + 1, import)
            });
            let mut settings = settings.clone();
            settings["packages"] = json!([package]);
            let case = Case {
                name: "marked",
                settings,
                contract: page,
                script: Box::leak(plain.clone().into_boxed_str()),
                files,
                refusal: None,
            };
            for found in findings(&case) {
                let right = match (marked, found.as_slice()) {
                    (None, []) => true,
                    (Some((id, line, column, import)), [only]) => {
                        only.range.as_ref().is_some_and(|at| {
                            at.file.ends_with("app.ts")
                                && (only.id.as_str(), at.line, at.column) == (id, line, column)
                                && plain.get(at.start..at.end) == Some(import)
                        }) && only.message.contains(package)
                    }
                    _ => false,
                };
                if !right {
                    wrong.push((name.clone(), script.to_owned(), found));
                }
            }
        };
    const GO: &str = "\nexport const go = async () => 1;\n";
    for (setting, settings) in &pages {
        let trusted = *setting == "app-sources, ";
        for (import, runs) in [
            (format!("import '{RADIO}'"), true),
            // The bundler erases an empty list.
            (format!("import {{}} from '{RADIO}'"), !trusted),
            (format!("export {{}} from '{RADIO}'"), !trusted),
        ] {
            let script = format!("// A note.\n/* é */ «{import};»{GO}");
            let plain = script.replace(['«', '»'], "");
            let read = if runs { &script } else { &plain };
            let name = |page: &str| format!("{setting}{page}");
            judge(name("read"), settings, RADIO, &[], SIZE, read, ON_PAGE);
            // `dataActor` names a source that the page reads.
            if setting != &"dataActor, " {
                judge(name("unread"), settings, RADIO, &[], PLAIN, &plain, "");
            }
        }
        let missing = format!(
            "«import * as radio from '{RADIO}';»\nexport const go = async () => (radio ? 1 : 2);\n"
        );
        judge(
            format!("{setting}whole"),
            settings,
            RADIO,
            &[],
            SIZE,
            &missing,
            ON_APP_JSON,
        );
        if setting != &"dataActor, " {
            let script =
                "import { measure } from 'local/lens';\nexport const go = async () => measure();\n";
            let name = format!("{setting}an action of the same name");
            judge(name, settings, LENS, &[], OWN_GO, script, "");
            let name = format!("{setting}an action, and a source of a component not shown");
            judge(name, settings, LENS, &[], SPARE_GO, script, "");
            let name = format!("{setting}an action, and a source of an iOS component");
            judge(name, settings, LENS, &[], PHONE_GO, script, "");
        }
        for (script, runs) in [
            (format!("«import '{LENS}';»{GO}"), true),
            (format!("«import {{}} from '{LENS}';»{GO}"), !trusted),
            (format!("«import * as board from '{LENS}';»\nexport const go = async () => (board ? 1 : 2);\n"), true),
            (format!("export const go = async () => 1;\n«export {{ measure }} from '{LENS}';»\n"), true),
            (format!("export const go = async () => 1;\n«export * from '{LENS}';»\n"), true),
            (format!("export const go = async () => 1;\n«export * as board from '{LENS}';»\n"), true),
            (format!("export const go = async () => {{\n  const board = await «import('{LENS}')»;\n  return board ? 1 : 2;\n}};\n"), true),
        ] {
            let script = match runs {
                true => script,
                false => script.replace(['«', '»'], ""),
            };
            let name = format!("{setting}a package of the web");
            judge(name, settings, LENS, &[PROVIDER], SIZE, &script, ON_PAGE);
        }
    }
    let trusted = &pages[1].1;
    for (export, page) in [
        ("pickFiles", PICKS),
        ("saveFile", SAVES),
        ("shareFiles", SHARES),
    ] {
        let script = |export: &str| {
            format!("«import {{ measure }} from 'local/lens';»\nexport const {export} = async () => {{ await measure(); return []; }};\n")
        };
        let unread = script(export).replace(['«', '»'], "");
        for page in [PLAIN, SPARE, LINKS] {
            let name = format!("{export} that the page does not call");
            judge(name, trusted, LENS, &[], page, &unread, "");
        }
        let name = format!("{export} that the page calls");
        judge(name, trusted, LENS, &[], page, &script(export), ON_PAGE);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
