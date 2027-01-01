use super::{assert_all_tests_passed, exact, fs};

#[test]
#[ignore = "compiles streams on the host and on the web"]
fn compiled_stream_events_follow_the_resource() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    let module = app.join("modules/deck");
    fs::create_dir_all(&module).unwrap();
    fs::write(
        app.join("app.json"),
        r#"{"app":{"id":"dev.exact.events","name":"Events"},"packages":["local/deck"]}"#,
    )
    .unwrap();
    fs::write(
        module.join("module.contract"),
        "module:\n  stream ticks: number lossless(4)\n",
    )
    .unwrap();
    let code = r#"use exact_app::{Error, EveryStream};
#[derive(Default)]
struct App;
exact_app::export!(App: ticks);
impl App {
    async fn ticks(&self, out: EveryStream<f64>) -> Result<(), Error> {
        out.send(99.0).await?;
        std::future::pending().await
    }
}
"#;
    fs::write(module.join("app.rs"), code).unwrap();
    fs::write(app.join("app.rs"), code.replace("ticks", "points")).unwrap();
    fs::write(
        app.join("app.c"),
        r#"#include "exact_types.h"
typedef struct { int unused; } App;
static void bids(App *app, exact_call *call) {
    (void)app;
    exact_stream_open(call, EXACT_STREAM_LATEST, 1u);
    exact_stream_end(call);
}
EXACT_EXPORT(App, bids);
"#,
    )
    .unwrap();
    fs::write(
        app.join("app.contract"),
        r#"use ticks from "local/deck"
component App:
  resource first = ticks() as shape number else empty()
  resource second = points() as shape number else empty()
  resource third = bids() as shape number else empty()
  view:
    text `${first} / ${second} / ${third}` testId="values"
"#,
    )
    .unwrap();
    fs::write(
        app.join("app.test.contract"),
        r#"test "the test supplies the module and both app streams":
  answer events "first" with [at 1 31, at 2 32]
  answer events "second" with [at 1 42, at 2 43]
  answer events "third" with [at 1 53, at 2 54] close at 3
  clock +1
  expect text "values" == "31 / 42 / 53"
  clock +1
  expect text "values" == "32 / 43 / 54"
  clock +1
  expect no failures
"#,
    )
    .unwrap();
    for args in [&["test"][..], &["test", "web"]] {
        assert_all_tests_passed(&exact(args, app), &args.join(" "));
    }
}

#[test]
#[ignore = "runs a TypeScript loop over a compiled stream on the host and the web"]
fn imported_events_run_the_generator_even_when_the_resource_has_the_same_name() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    fs::create_dir_all(app.join("modules/deck")).unwrap();
    fs::write(
        app.join("app.json"),
        r#"{"app": {"name": "Case", "id": "dev.exact.example"}, "packages": ["local/deck"]}"#,
    )
    .unwrap();
    fs::write(
        app.join("modules/deck/module.contract"),
        r#"module:
  stream ticks: number lossless(4)
"#,
    )
    .unwrap();
    fs::write(
        app.join("modules/deck/app.rs"),
        r#"use exact_app::{EveryStream, Error};
#[derive(Default)]
struct App;
exact_app::export!(App: ticks);
impl App {
    async fn ticks(&self, out: EveryStream<f64>) -> Result<(), Error> {
        out.send(99.0).await?;
        out.send(99.0).await?;
        Ok(())
    }
}
"#,
    )
    .unwrap();
    fs::write(
        app.join("app.ts"),
        r#"import { ticks } from "local/deck"
export async function* sum() {
  let n = 0
  for await (const x of ticks()) { n += x; yield n }
}
"#,
    )
    .unwrap();
    fs::write(
        app.join("app.test.contract"),
        r#"test "sum":
  answer events "ticks" with [at 1 10, at 2 10] close at 3
  clock +1
  expect text "n" == "10"
  clock +1
  expect text "n" == "20"
"#,
    )
    .unwrap();
    for resource in ["ticks", "total"] {
        fs::write(
            app.join("app.contract"),
            r#"component App:
  resource ticks = sum() as shape number else empty()
  view:
    text `${ticks}` testId="n"
"#
            .replace("ticks", resource),
        )
        .unwrap();
        for args in [&["test"][..], &["test", "web"]] {
            assert_all_tests_passed(&exact(args, app), resource);
        }
    }
}

#[test]
#[ignore = "compiles a read and a TypeScript function for the host and web"]
fn events_refuse_ordinary_reads() {
    for (name, code) in [
        (
            "app.ts",
            r#"export function score(): number { return 33 }
"#,
        ),
        (
            "app.rs",
            r#"#[derive(Default)]
struct App;
exact_app::export!(App: score);
impl App {
    async fn score(&self) -> Result<f64, exact_app::Error> { Ok(33.0) }
}
"#,
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path();
        fs::write(app.join(name), code).unwrap();
        fs::write(
            app.join("app.json"),
            r#"{"app": {"name": "Case", "id": "dev.exact.example"}}"#,
        )
        .unwrap();
        fs::write(
            app.join("app.contract"),
            r#"component App:
  resource n = score() as shape number else empty()
  view:
    text `${n}` testId="n"
"#,
        )
        .unwrap();
        fs::write(
            app.join("app.test.contract"),
            r#"test "a read":
  answer events "n" with [at 1 10]
  clock +1
  expect text "n" == "10"
"#,
        )
        .unwrap();
        for args in [&["test"][..], &["test", "web"]] {
            let out = exact(args, app);
            let msg = format!("{:?}", out.findings);
            assert!(
                out.exit_code != 0 && msg.contains("No stream resource named"),
                "{name} {args:?}: {msg}"
            );
        }
    }
}
