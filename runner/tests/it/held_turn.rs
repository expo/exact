//! A call into a Rust data source that holds the UI thread past a
//! TypeScript turn's default budget (100 ms) is journaled while the runner
//! measures, as exact-js journals such a turn, and not while it does not.
use exact_kernel::Kernel;
use exact_plan::Value;
use exact_runner::{Answer, DataError, DataSource, Outcome, Request, Response, Runner, Store};

const APP: &str = "component App
  state n = 0
  resource rows = rows(n) as shape string
  resource quick = quick(n) as shape string
  resource said = said(n) as shape string
  mutation saved as shape string
  action bump
    n = 1
  action save
    send saved = save(1)
  view
    text `${rows} ${quick} ${said}`
";

const HELD: &str = "a data turn held the UI thread";

/// Past the budget with `n` = 1: `rows` in `parse`, `said` and `save` in
/// `answer`. `said` journals its own hold as exact-js hands it over.
#[derive(Default)]
struct Slow {
    logs: Vec<String>,
}

fn hold(args: &[Value]) {
    if args == [Value::Number(1.)] {
        std::thread::sleep(std::time::Duration::from_millis(110));
    }
}

impl DataSource for Slow {
    fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
        Err(DataError::UnknownSource(source.into()))
    }

    fn grants(&self) -> &str {
        "net.fetch https://example.test"
    }

    fn answer(&mut self, _: &mut Store, source: &str, args: &[Value]) -> Result<Answer, DataError> {
        match source {
            "rows" => Ok(Answer::Later(Request::get("https://example.test/rows"))),
            "quick" => Ok(Answer::Now(Value::str(source))),
            "said" => {
                hold(args);
                if args == [Value::Number(1.)] {
                    self.logs
                        .push(format!("console: {HELD} 110 ms (0 ms of its own): `said`"));
                }
                Ok(Answer::Now(Value::str(source)))
            }
            _ => {
                hold(args);
                Ok(Answer::Now(Value::str(source)))
            }
        }
    }

    fn parse(
        &mut self,
        _: &mut Store,
        source: &str,
        args: &[Value],
        _: Outcome,
    ) -> Result<Answer, DataError> {
        hold(args);
        Ok(Answer::Now(Value::str(source)))
    }

    fn take_logs(&mut self) -> Vec<String> {
        std::mem::take(&mut self.logs)
    }
}

/// The sources the journal says held the thread. `quick` is left out: a
/// machine that keeps this thread off the core 100 ms would name it rightly.
fn held(r: &Runner<Slow>) -> Vec<String> {
    let mut held: Vec<String> = (r.journal())
        .filter_map(|line| Some(line.split_once(HELD)?.1.to_string()))
        .map(|line| line.rsplit_once(' ').unwrap().1.to_string())
        .filter(|source| source != "`quick`")
        .collect();
    held.sort();
    held
}

#[test]
fn a_call_that_holds_the_ui_thread_is_journaled_once_while_measuring() {
    for measuring in [true, false] {
        let plan = contract::compile(APP).unwrap();
        let mut r = Runner::boot(
            plan,
            Slow::default(),
            Kernel::with_monospace(),
            Default::default(),
            "/",
        )
        .unwrap();
        r.measure(measuring, false);
        r.act("save", vec![]).unwrap();
        r.act("bump", vec![]).unwrap();
        let asked = (r.take_requests().into_iter())
            .last()
            .expect("rows(1) asked");
        r.fulfill(
            asked.ticket,
            Outcome::Response(Response {
                status: 200,
                headers: Vec::new(),
                body: Vec::new(),
            }),
        )
        .unwrap();
        assert_eq!(r.resource("rows"), Some(&Value::str("rows")));
        let expected: &[&str] = if measuring {
            &["`rows`", "`said`", "`save`"]
        } else {
            &["`said`"]
        };
        assert_eq!(held(&r), expected, "measuring: {measuring}");
    }
}
