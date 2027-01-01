//! `EXACT_TS_BUNDLER` changes the bundler of an app, and nothing that the app does.
use super::*;
use std::fs;
use std::path::Path;

const BUNDLERS: [&str; 2] = ["", "bun"];

fn exact(app: &Path, bundler: &str, args: &[&str]) -> (bool, serde_json::Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_exact"))
        .args(args)
        .arg("--json")
        .current_dir(app)
        .env("EXACT_TS_BUNDLER", bundler)
        .output()
        .unwrap();
    let envelope = serde_json::from_slice(&output.stdout).unwrap();
    (output.status.success(), envelope)
}

fn write(app: &Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        let path = app.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

fn tools_or_skip() -> bool {
    let bun = Command::new("bun").arg("--version").output().is_ok();
    let found = bun && exact_js_ts_build::Tools::resolve().is_ok();
    if !found {
        eprintln!("SKIP both bundlers: install Bun and the TypeScript tools");
    }
    found
}

/// The app and its package get the actor's timers, which follow the clock of the test.
#[test]
fn a_session_actor_passes_the_same_test_with_either_bundler() {
    if !tools_or_skip() {
        return;
    }
    let app = tempfile::tempdir().unwrap();
    write(
        app.path(),
        &[
            (
                "app.json",
                r#"{"app":{"id":"dev.exact.bundlers","name":"Bundlers"},"dataActor":{"scope":"session-reset","sources":["wait"]}}"#,
            ),
            (
                "app.contract",
                r#"routes nav:
  home "/"

component App:
  resource word = wait("milk") as shape string
  view:
    text word testId="word"
"#,
            ),
            (
                "app.test.contract",
                r#"test "timers":
  expect text "word" == ""
  clock +100
  expect text "word" == "Hello milk"
  expect no failures
"#,
            ),
            (
                "app.ts",
                r#"import { later } from "later";

export async function wait(text: string): Promise<string> {
  const word = await later(text);
  await new Promise((done) => setTimeout(done, 5));
  return `Hello ${word}`;
}
"#,
            ),
            (
                "node_modules/later/package.json",
                r#"{"name":"later","type":"module","main":"index.js","types":"index.d.ts"}"#,
            ),
            (
                "node_modules/later/index.js",
                "export const later = (word) => new Promise((done) => setTimeout(done, 1, word));\n",
            ),
            (
                "node_modules/later/index.d.ts",
                "export function later(word: string): Promise<string>;\n",
            ),
        ],
    );
    for bundler in BUNDLERS {
        let (passed, said) = exact(app.path(), bundler, &["test"]);
        assert!(passed, "{bundler}: {said}");
    }
}

/// The web code of a module takes packages from the app as they are, so the bundler meets the
/// `browser` field, CommonJS and a package with the name of a module of Node.
#[test]
fn the_web_code_of_a_module_answers_the_same_with_either_bundler() {
    if !tools_or_skip() {
        return;
    }
    let app = tempfile::tempdir().unwrap();
    write(
        app.path(),
        &[
            (
                "app.json",
                r#"{"app":{"id":"dev.exact.bundlers","name":"Bundlers"},"packages":["local/one"]}"#,
            ),
            (
                "app.contract",
                r#"use ping from "local/one"
component App:
  resource said = ping() as shape string
  view:
    text said
"#,
            ),
            (
                "modules/one/module.contract",
                "module:\n  read ping() -> string\n",
            ),
            (
                "modules/one/web/index.mjs",
                r#"import { Buffer } from "buffer";
import old from "old";
import { files } from "old/files.mjs";
import nested from "nested/lib/index.js";
import text from "./text.js" with { type: "text" };
import shader from "./one.wgsl" with { type: "text" };
export const ping = async () => [Buffer, old.size, files(), nested, text, shader, process.env.NODE_ENV].join();
"#,
            ),
            ("modules/one/web/text.js", "exports.a = 1;"),
            ("modules/one/web/one.wgsl", "shader"),
            // A setting for Bun as a runtime, which a build must not follow.
            ("bunfig.toml", "preload = [\"./absent.ts\"]\n"),
            (
                "node_modules/buffer/package.json",
                r#"{"name":"buffer","exports":{".":{"node":"./none.js","browser":"./index.js"}}}"#,
            ),
            ("node_modules/buffer/index.js", "exports.Buffer = 'package';\n"),
            (
                "node_modules/old/package.json",
                r#"{"name":"old","main":"index.js","browser":{"fs":false,"./list.js":false,"./left":false}}"#,
            ),
            ("node_modules/left/index.js", "module.exports = [];\n"),
            // A library can do without a module of Node.
            (
                "node_modules/old/index.js",
                "// A comment\n'use strict';\nif (typeof window) exports.size = 4;\nexports.default = 'not this';\ntry { require('crypto'); } catch {}\n",
            ),
            (
                "node_modules/old/files.mjs",
                "import fs from 'fs';\nimport list from './list';\nimport left from 'left';\nexport const files = () => `${fs.readFileSync} ${list.length} ${left.length}`;\n",
            ),
            ("node_modules/old/list.js", "module.exports = [];\n"),
            // The inner package.json has no `browser`, so the outer one holds. `..` is its `main`.
            (
                "node_modules/nested/package.json",
                r#"{"name":"nested","main":"./index.js","browser":{"fs":false,"./index.js":false}}"#,
            ),
            ("node_modules/nested/index.js", "module.exports = 'on';\n"),
            ("node_modules/nested/lib/package.json", r#"{"type":"module"}"#),
            (
                "node_modules/nested/lib/index.js",
                "import fs from 'fs';\nimport own from '..';\nexport default JSON.stringify([fs, own]);\n",
            ),
        ],
    );
    for bundler in BUNDLERS {
        let build = |name: &str| {
            let out = app.path().join(format!("{name}{bundler}"));
            let args = ["build", "web", "--out", out.to_str().unwrap()];
            (exact(app.path(), bundler, &args), out)
        };
        let answers = |name: &str| {
            let ((built, said), out) = build(name);
            assert!(built, "{bundler}: {said}");
            let provider = fs::read_dir(out.join("exact-pkg/local/one")).unwrap();
            let provider = provider.map(|file| file.unwrap().path()).next().unwrap();
            let run = Command::new("bun")
                .args(["-e", "const { ping } = await import(process.argv[1]); process.stdout.write(await ping());"])
                .arg(&provider)
                .current_dir(&out)
                .output()
                .unwrap();
            let answer = String::from_utf8_lossy(&run.stdout);
            let why = String::from_utf8_lossy(&run.stderr);
            assert_eq!(
                answer,
                "package,4,undefined undefined undefined,[{},{}],exports.a = 1;,shader,development",
                "{bundler}: {why}"
            );
        };
        answers("out");

        // What stops a build has one text with either bundler.
        let entry = app.path().join("modules/one/web/index.mjs");
        for (line, reason) in [
            (
                "import 'child_process';",
                "Could not resolve \\\"child_process\\\"",
            ),
            (
                "export const open = () => import('child_process');",
                "Could not resolve \\\"child_process\\\"",
            ),
            (
                "import './one.css';",
                "package styles and assets separately",
            ),
            (
                "export const open = () => import('./lazy.mjs');",
                "package styles and assets separately",
            ),
            (
                "import './half.js';",
                "modules/one/web/half.js:2:1: A file that uses `import.meta`",
            ),
        ] {
            let source = fs::read_to_string(&entry).unwrap();
            write(
                app.path(),
                &[
                    ("modules/one/web/index.mjs", &format!("{line}\n{source}")),
                    ("modules/one/web/one.css", "a { color: red }\n"),
                    ("modules/one/web/lazy.mjs", "import './one.css';\n"),
                    (
                        "modules/one/web/half.js",
                        "const here = import.meta.url;\nmodule.exports = here;\n",
                    ),
                ],
            );
            let ((built, said), _) = build("refused");
            fs::write(&entry, source).unwrap();
            assert!(
                !built && said["findings"].to_string().contains(reason),
                "{bundler}: {said}"
            );
        }
        // esbuild refuses an `await` outside a function in the web code of a module.
        if bundler == "bun" {
            let source = fs::read_to_string(&entry).unwrap();
            let source = format!("import './late.js';\n{source}");
            let late = "// This file exports nothing, so it has no `exports`.\nawait null;\n";
            write(app.path(), &[("modules/one/web/late.js", late)]);
            fs::write(&entry, source).unwrap();
            answers("late");
        }
    }
}
