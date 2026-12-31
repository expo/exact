//! `exact check` and `exact fix` write the shapes of a Convex app from the types of its backend.
//! The `convex` package here has only the types that `@exact/convex` and the app use.

use exact_op::{Envelope, Verdict};
use std::fs;
use tempfile::TempDir;

const PACKAGE: &str = r#"{"name":"convex","version":"1.0.0","exports":{"./browser":"./index.js","./server":"./index.js"}}"#;
const TYPES: &str = r#"export type FunctionReference<K, V = "public", A = any, R = any> = { _type: K; _visibility: V; _args: A; _returnType: R }
export type FunctionArgs<F extends FunctionReference<any>> = F["_args"]
export type FunctionReturnType<F extends FunctionReference<any>> = F["_returnType"]
export type ConvexClientOptions = { unsavedChangesWarning?: boolean; webSocketConstructor?: any; initialAuthTokenReuse?: any }
export declare class ConvexClient {
  constructor(url: string, options?: ConvexClientOptions)
  closed: boolean
  onUpdate(query: any, args: any, show: (answer: any) => void, fail?: (error: Error) => void): () => void
  query(query: any, args: any): Promise<any>
  mutation(mutation: any, args: any): Promise<any>
  action(action: any, args: any): Promise<any>
  setAuth(fetch: (options: { forceRefreshToken: boolean }) => any, change?: (signedIn: boolean) => void): void
  close(): Promise<void>
  [name: string]: any
}
export declare const anyApi: any"#;
const GUIDE: &str = include_str!("../../docs/site/pages/typescript.md");

/// The block `name` of the guide's section `heading`.
fn guide(heading: &str, name: &str) -> &'static str {
    let (_, section) = GUIDE.split_once(&format!("# {heading}\n")).unwrap();
    let (_, block) = section.split_once(&format!(" {name}\n")).unwrap();
    block.split_once("```").unwrap().0
}

/// An app of the guide with `api`, the types of its backend.
fn app(ts: &str, contract: &str, sources: &str, api: &str) -> TempDir {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("node_modules/convex")).unwrap();
    fs::create_dir_all(root.join("convex/_generated")).unwrap();
    let package = |name: &str, text| fs::write(root.join("node_modules/convex").join(name), text);
    package("package.json", PACKAGE).unwrap();
    package("index.d.ts", TYPES).unwrap();
    package(
        "index.js",
        "export class ConvexClient {}\nexport const anyApi = {}",
    )
    .unwrap();
    let json = format!(
        r#"{{"app":{{"id":"com.example.tasks","name":"Tasks"}},"modules":["app-sources"],"env":["CONVEX_URL"],"dataActor":{{"scope":"session-reset","sources":[{sources}]}}}}"#
    );
    fs::write(root.join("app.json"), json).unwrap();
    fs::write(root.join("app.ts"), ts).unwrap();
    fs::write(root.join("app.contract"), contract).unwrap();
    backend(&dir, api);
    dir
}

fn backend(app: &TempDir, api: &str) {
    let text = format!(
        "import {{ anyApi, type FunctionReference as F }} from \"convex/server\"\n\
         type Id<T extends string> = string & {{ __tableName: T }}\n\
         export const api = anyApi as {{ {api} }}\n"
    );
    fs::write(app.path().join("convex/_generated/api.ts"), text).unwrap();
}

fn check(app: &TempDir) -> Envelope {
    exact_cli::run(&["check".into(), "web".into()], app.path())
}

/// Apply what the check found. Returns the app's Contract.
fn fix(app: &TempDir, found: &Envelope) -> String {
    let records = serde_json::to_string(&found.findings).unwrap();
    fs::write(app.path().join("check.json"), records).unwrap();
    let fixed = exact_cli::run(&["fix".into(), "check.json".into()], app.path());
    assert_eq!(fixed.verdict, Verdict::Pass, "{}", fixed.text);
    fs::read_to_string(app.path().join("app.contract")).unwrap()
}

fn said(envelope: &Envelope) -> String {
    let messages = envelope.findings.iter().map(|d| d.message.as_str());
    messages.collect::<Vec<_>>().join("\n")
}

/// `contract` from its component on, as a person starts it.
fn component(contract: &str) -> String {
    format!(
        "component App:{}",
        contract.split_once("component App:").unwrap().1
    )
}

const TASKS: &str = r#"tasks: {
  list: F<"query", "public", {}, { _creationTime: number; _id: Id<"tasks">; done: boolean; due?: number; kind: "home" | "work"; text: string }[]>
  add: F<"mutation", "public", { task: { kind: "home" | "work"; text: string; due?: number } }, null>
}"#;

fn tasks(contract: &str) -> TempDir {
    let ts = guide("Let Exact write the shapes", "app.ts");
    app(ts, contract, r#""tasks","add""#, TASKS)
}

#[test]
fn the_guides_shapes_are_the_ones_that_exact_writes() {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let first = guide("Use Convex", "app.contract");
    let messages = r#"messages: {
  list: F<"query", "public", { channel: string }, string[]>
  send: F<"mutation", "public", { channel: string }, null>
}"#;
    let second = guide("Let Exact write the shapes", "app.contract");
    for (app, want) in [
        (
            app(
                guide("Use Convex", "app.ts"),
                &component(first),
                r#""messages","send","connection""#,
                messages,
            ),
            first,
        ),
        (tasks(&component(second)), second),
    ] {
        let found = check(&app);
        assert!(said(&found).contains("Declare `"), "{}", said(&found));
        assert_eq!(fix(&app, &found), want);
        let after = check(&app);
        assert_eq!(after.verdict, Verdict::Pass, "{}", said(&after));
    }
}

#[test]
fn a_backend_change_names_the_field_and_the_fix_follows_it() {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let guide = guide("Let Exact write the shapes", "app.contract");
    let app = tasks(guide);
    let renamed = TASKS.replacen("text: string", "title: string", 1);
    backend(
        &app,
        &renamed.replacen(
            "done: boolean",
            "done: boolean; owner: { _id: Id<\"users\"> } | null",
            1,
        ),
    );
    let found = check(&app);
    assert_eq!(
        said(&found),
        "`Task` is old. In what `tasks` answers, `text` is now `title: string`, `owner` is new, as `owner: TaskOwner?`."
    );
    let range = found.findings[0].range.as_ref().unwrap();
    assert_eq!(&guide[range.start..range.end], "text");
    let written = fix(&app, &found);
    assert!(
        written.contains("\n  title: string,\n  owner: TaskOwner?,\n}"),
        "{written}"
    );
    assert!(
        written.starts_with("type TaskOwner = { _id: string }\n\n"),
        "{written}"
    );
    // What is left is the app's own use of the old name.
    assert!(said(&check(&app)).contains("`Task` has no field `text`"));
}

#[test]
fn a_field_without_a_contract_type_is_refused_by_name() {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let app = tasks(&component(guide(
        "Let Exact write the shapes",
        "app.contract",
    )));
    backend(
        &app,
        &TASKS.replacen("done: boolean", "scores: Record<string, number>", 1),
    );
    let found = said(&check(&app));
    assert!(
        found.contains(
            "A Contract shape cannot hold `tasks.scores`, which is `{ [x: string]: number; }`."
        ),
        "{found}"
    );
}

#[test]
fn a_declaration_with_a_comment_is_left_as_it_is() {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let guide = guide("Let Exact write the shapes", "app.contract");
    let app = tasks(&guide.replacen("  done: bool,", "  done: bool, // today", 1));
    backend(
        &app,
        &TASKS.replacen("done: boolean", "owner: { name: string }", 1),
    );
    let found = check(&app);
    assert_eq!(
        said(&found),
        "`Task` is old. In what `tasks` answers, `done` is gone, `owner` is new, as `owner: TaskOwner`."
    );
    assert!(found.findings[0].fixes.is_empty());
}

#[test]
fn an_app_without_the_package_is_checked_as_before() {
    let app = tasks(&component(guide(
        "Let Exact write the shapes",
        "app.contract",
    )));
    let ts = "export const tasks = () => [{ _id: \"a\", text: \"b\" }]\nexport const add = (task: { text: string }) => task.text\n";
    fs::write(app.path().join("app.ts"), ts).unwrap();
    let found = check(&app);
    assert!(found.findings[0]
        .message
        .starts_with("[type-unknown] unknown type `Task`"));
    assert!(
        found.findings.iter().all(|d| d.fixes.is_empty()),
        "{}",
        said(&found)
    );
}

#[test]
fn a_built_in_record_is_never_declared() {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let guide = guide("Let Exact write the shapes", "app.contract");
    let app = tasks(&guide.replace(
        "  mutation added",
        "  resource failed = last() as shape Failure\n  mutation added",
    ));
    let last = "\nexport const last = () => ({ code: \"\", message: \"\", reason: \"\" })\n";
    let ts = fs::read_to_string(app.path().join("app.ts")).unwrap();
    fs::write(app.path().join("app.ts"), ts + last).unwrap();
    backend(&app, &TASKS.replacen("text: string", "title: string", 1));
    let written = fix(&app, &check(&app));
    assert!(
        written.contains("title: string") && !written.contains("type Failure"),
        "{written}"
    );
}
