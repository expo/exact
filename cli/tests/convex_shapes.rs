//! `exact check` and `exact fix` write the shapes of a Convex app from the types of its backend.
//! The `convex` package here has only the types that `@exact/convex` and the app use.

use exact_op::{Envelope, Verdict};
use std::fs;
use tempfile::TempDir;

const PACKAGE: &str = r#"{"name":"convex","version":"1.0.0","exports":{"./browser":"./index.js","./server":"./index.js","./values":"./index.js"}}"#;
const TYPES: &str = r#"export type FunctionReference<K, V = "public", A = any, R = any> = { _type: K; _visibility: V; _args: A; _returnType: R }
export type FunctionArgs<F extends FunctionReference<any>> = F["_args"]
export type FunctionReturnType<F extends FunctionReference<any>> = F["_returnType"]
export type PaginationOptions = { numItems: number; cursor: string | null }
export type PaginationResult<T> = {
  page: T[]; isDone: boolean; continueCursor: string
  splitCursor?: string | null; pageStatus?: "SplitRecommended" | "SplitRequired" | null
}
export type GenericId<T extends string> = string & { __tableName: T }
export type Value = any
export declare function convexToJson(value: Value): any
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
        "export class ConvexClient {}\nexport const anyApi = {}\nexport const convexToJson = value => value",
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
    let (fixed, written) = apply(app, found);
    assert_eq!(fixed.verdict, Verdict::Pass, "{}", fixed.text);
    written
}

/// The same for a check with findings that have no edit, which `exact fix` reports again.
fn apply(app: &TempDir, found: &Envelope) -> (Envelope, String) {
    let records = serde_json::to_string(&found.findings).unwrap();
    fs::write(app.path().join("check.json"), records).unwrap();
    let fixed = exact_cli::run(&["fix".into(), "check.json".into()], app.path());
    let written = fs::read_to_string(app.path().join("app.contract")).unwrap();
    (fixed, written)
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

#[test]
fn a_wrong_field_of_a_built_in_record_does_not_declare_it() {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let guide = guide("Let Exact write the shapes", "app.contract");
    let app = tasks(
        &guide
            .replace(
                "  mutation added",
                "  resource failed = last() as shape Failure else empty(code=\"\", message=\"\", reason=\"\")\n  mutation added",
            )
            .replace("text task.text", "text `${task.text} ${failed.nothing}`"),
    );
    let last = "\nexport const last = () => ({ code: \"\", message: \"\", reason: \"\" })\n";
    let ts = fs::read_to_string(app.path().join("app.ts")).unwrap();
    fs::write(app.path().join("app.ts"), ts + last).unwrap();
    let found = check(&app);
    assert!(
        said(&found).contains("[type-unknown-field] `Failure` has no field `nothing`"),
        "{}",
        said(&found)
    );
    assert!(!said(&found).contains("Declare `"), "{}", said(&found));
}

#[test]
fn a_list_of_values_that_can_be_null_is_written() {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let guide = guide("Let Exact write the shapes", "app.contract");
    let nullable = "done: boolean; marks: (string | null)[]; owners: ({ name: string } | null)[]";
    let api = TASKS.replacen("done: boolean", nullable, 1);
    for contract in [
        component(guide),
        guide.to_owned(),
        guide.replacen("done: bool,", "done: bool,\n  marks: string[],", 1),
    ] {
        let app = tasks(&contract);
        backend(&app, &api);
        let written = fix(&app, &check(&app));
        assert!(
            written.contains("marks: option<string>[]")
                && written.contains("owners: option<TaskOwners>[]"),
            "{written}"
        );
        let after = check(&app);
        assert_eq!(after.verdict, Verdict::Pass, "{}", said(&after));
    }
}

#[test]
fn a_string_with_a_brace_a_quote_or_slashes_is_part_of_its_field() {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let guide = guide("Let Exact write the shapes", "app.contract");
    let (_, rest) = guide.split_once("type NewTask").unwrap();
    for text in [r#""\"}""#, r#""https://example.com""#] {
        let link = format!("  link: string = {text},\n");
        let app = tasks(&guide.replacen("  done: bool,\n", &format!("  done: bool,\n{link}"), 1));
        backend(
            &app,
            &TASKS.replacen("done: boolean", "done: boolean; owner: string", 1),
        );
        let written = fix(&app, &check(&app));
        assert!(
            written.contains(&link)
                && written.contains("  owner: string,\n}\n")
                && written.ends_with(rest),
            "{written}"
        );
        let after = check(&app);
        assert_eq!(after.verdict, Verdict::Pass, "{}", said(&after));
    }
}

#[test]
fn an_answer_that_no_shape_can_hold_is_refused() {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let app = tasks(&component(guide(
        "Let Exact write the shapes",
        "app.contract",
    )));
    let (_, add) = TASKS.split_once("\n  add").unwrap();
    for (answer, named) in [
        (
            "({ a: number } | { b: string })[]",
            "`{ a: number; } | { b: string; }`",
        ),
        ("Record<string, number>[]", "`{ [x: string]: number; }`"),
        ("bigint[]", "`bigint`"),
    ] {
        let list = format!("tasks: {{ list: F<\"query\", \"public\", {{}}, {answer}>\n  add{add}");
        backend(&app, &list);
        let found = said(&check(&app));
        assert!(
            found.contains(&format!(
                "A Contract shape cannot hold `tasks`, which is {named}."
            )),
            "{found}"
        );
    }
}

#[test]
fn declarations_follow_a_grouped_use() {
    check_theme("{\n  Base,\n}", "", "Base");
}

#[test]
fn a_style_with_an_imported_base_keeps_the_shapes_in_scope() {
    check_theme("Base", "style Child = Base with:\n  padding=12\n", "Child");
}

fn check_theme(names: &str, style: &str, class: &str) {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let body = component(guide("Let Exact write the shapes", "app.contract"));
    let body = body.replace("column:", &format!("column class={class}:"));
    let import = format!("use {names} from \"./theme.contract\"\n");
    let app = tasks(&format!("{import}{style}{body}"));
    fs::write(
        app.path().join("theme.contract"),
        "style Base:\n  width=120\n",
    )
    .unwrap();
    let written = fix(&app, &check(&app));
    assert!(
        written.starts_with(&format!("{import}\ntype Task = {{")),
        "{written}"
    );
    let after = check(&app);
    assert_eq!(after.verdict, Verdict::Pass, "{}", said(&after));
}

#[test]
fn a_missing_shape_does_not_repair_an_unrelated_placeholder() {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let body = component(guide("Let Exact write the shapes", "app.contract"));
    let body = body.replace(
        "  mutation added",
        "  resource status = last() as shape Status else empty(code=\"bad\")\n  mutation added",
    );
    let app = tasks(&format!("type Status = {{ code: number }}\n{body}"));
    let ts = guide("Let Exact write the shapes", "app.ts");
    fs::write(
        app.path().join("app.ts"),
        format!("{ts}\nexport const last = () => ({{ code: 0 }})\n"),
    )
    .unwrap();
    let found = check(&app);
    let (fixed, written) = apply(&app, &found);
    assert_eq!(fixed.verdict, Verdict::Findings, "{}", said(&found));
    assert!(written.contains("type Task = {"));
    assert_eq!(fixed.findings.len(), 1);
    assert!(fixed.findings[0]
        .actual
        .as_ref()
        .unwrap()
        .contains("status.code"));
}

#[test]
fn a_shape_fix_stays_in_the_file_that_needs_it() {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let body = component(guide("Let Exact write the shapes", "app.contract"));
    let body = body.replace("        button", "        Board()\n        button");
    let app = tasks(&format!("use Board from \"./board.contract\"\n{body}"));
    let board = r#"component Board:
  resource other = read() as shape Task[] else empty()
  view:
    text "OK"
"#;
    fs::write(app.path().join("board.contract"), board).unwrap();
    let found = check(&app);
    let board: Vec<_> = found
        .findings
        .iter()
        .filter(|d| d.range.as_ref().is_some_and(|r| r.file == "board.contract"))
        .collect();
    assert_eq!(board.len(), 2, "{}", said(&found));
    assert!(board.iter().all(|d| d.fixes.is_empty()), "{}", said(&found));
}

#[test]
fn a_rename_preserves_the_row_among_semicolon_separated_fields() {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let guide = guide("Let Exact write the shapes", "app.contract");
    let app = tasks(&guide.replace(",\n", ";\n"));
    backend(&app, &TASKS.replace("done: boolean", "complete: boolean"));
    let found = check(&app);
    assert!(
        said(&found).contains("`done` is now `complete: bool`"),
        "{}",
        said(&found)
    );
    assert_eq!(
        fix(&app, &found),
        guide.replace("done: bool", "complete: bool")
    );
}

#[test]
fn a_nested_record_leaves_a_string_enum_its_name() {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let body = component(guide("Let Exact write the shapes", "app.contract"));
    let app = tasks(&format!("enum TaskOwner = *\"home\" | \"work\"\n{body}"));
    backend(
        &app,
        &TASKS.replace("done: boolean", "owner: { name: string }"),
    );
    let written = fix(&app, &check(&app));
    assert!(
        written.contains("owner: TaskOwner2,") && written.contains("type TaskOwner2 = "),
        "{written}"
    );
    let after = check(&app);
    assert_eq!(after.verdict, Verdict::Pass, "{}", said(&after));
}

#[test]
fn lists_fit_in_the_direction_the_source_passes_them() {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let body = component(guide("Let Exact write the shapes", "app.contract"));
    let app = tasks(&body.replace("NewTask(text=", "NewTask(pair=[\"a\", \"b\"], text="));
    let input = TASKS.replace(
        "task: { kind:",
        "task: { pair: ReadonlyArray<string>; kind:",
    );
    let api = input.replace(
        "done: boolean",
        "note: string | \"a\"; pair: [string, string]",
    );
    backend(&app, &api);
    let written = fix(&app, &check(&app));
    assert!(
        written.contains("note: string,") && written.matches("pair: string[]").count() == 2,
        "{written}"
    );
    let after = check(&app);
    assert_eq!(after.verdict, Verdict::Pass, "{}", said(&after));
}

#[test]
fn an_immutable_result_and_a_fixed_length_argument_are_refused_by_name() {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let app = tasks(&component(guide(
        "Let Exact write the shapes",
        "app.contract",
    )));
    let api = TASKS
        .replace("done: boolean", "tags: ReadonlyArray<string>")
        .replace("task: { kind:", "task: { pair: [string, string]; kind:");
    backend(&app, &api);
    let found = check(&app);
    for name in ["tasks.tags", "add.pair"] {
        assert!(
            said(&found).contains(&format!("cannot hold `{name}`")),
            "{}",
            said(&found)
        );
    }
    assert!(found.findings.iter().all(|d| d.fixes.is_empty()));
}

#[test]
fn a_value_that_can_be_undefined_is_a_field_that_can_be_left_out() {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let guide = guide("Let Exact write the shapes", "app.contract");
    let app = tasks(&component(guide));
    let api = TASKS.replacen(
        "done: boolean",
        "done: boolean; note: string | undefined",
        1,
    );
    backend(&app, &api);
    let written = fix(&app, &check(&app));
    assert!(written.contains("  note: string? = none,\n"), "{written}");
    let after = check(&app);
    assert_eq!(after.verdict, Verdict::Pass, "{}", said(&after));
    // The whole answer has no field to leave out.
    backend(&app, &api.replacen("}[]>", "}[] | undefined>", 1));
    fs::write(app.path().join("app.contract"), component(guide)).unwrap();
    let found = said(&check(&app));
    assert!(
        found.contains("A Contract shape cannot hold `tasks`, which is ")
            && !found.contains("Declare `Task`"),
        "{found}"
    );
}

#[test]
fn an_answer_that_can_be_null_names_its_type() {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let guide = guide("Let Exact write the shapes", "app.contract");
    let one = guide.replace("Task[] else empty()", "Task").replace(
        "for task in list key=task._id:\n          text task.text",
        "text \"One\"",
    );
    let app = tasks(&component(&one));
    backend(&app, &TASKS.replacen("}[]>", "} | null>", 1));
    let found = check(&app);
    assert!(
        said(&found).contains("`tasks` answers `Task?`, not the type here."),
        "{}",
        said(&found)
    );
    let (_, written) = apply(&app, &found);
    assert!(written.contains("type Task = {"), "{written}");
    fs::write(
        app.path().join("app.contract"),
        written.replace("as shape Task", "as shape Task?"),
    )
    .unwrap();
    let after = check(&app);
    assert_eq!(after.verdict, Verdict::Pass, "{}", said(&after));
}

#[test]
fn an_error_after_a_wide_letter_has_its_place() {
    if exact_js_ts_build::Tools::resolve().is_err() {
        return;
    }
    let app = tasks(&component(guide(
        "Let Exact write the shapes",
        "app.contract",
    )));
    let ts = guide("Let Exact write the shapes", "app.ts");
    let ts = ts.replace("export const tasks", "/* é😀 */ export const tasks");
    fs::write(app.path().join("app.ts"), &ts).unwrap();
    backend(
        &app,
        &TASKS.replacen("done: boolean", "scores: Record<string, number>", 1),
    );
    let found = check(&app);
    let refused = |d: &&exact_diag::Diagnostic| d.message.contains("cannot hold `tasks.scores`");
    let range = found.findings.iter().find(refused).unwrap().range.as_ref();
    assert!(ts[range.unwrap().start..].starts_with("tasks = "));
}
