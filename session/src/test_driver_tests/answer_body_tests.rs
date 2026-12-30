use super::*;

/// Four resources that ask one address at once and differ only in their bodies.
const PARTS: &str = r#"type Args = { list: string, part: number }
type Page = { rows: string[] }
source page(args: Args, live: bool) -> Page:
  url "https://api.example/query"
  method POST
  readonly
  body json
component App:
  resource first = page(Args(list="jobs", part=0), true) as shape Page
  resource second = page(Args(list="jobs", part=1), true) as shape Page
  resource third = page(Args(list="jobs", part=2), true) as shape Page
  resource fourth = page(Args(list="jobs", part=10), true) as shape Page
  view:
    text `${first.rows.concat(second.rows).concat(third.rows).concat(fourth.rows).join(" ")}` testId="rows"
"#;

#[test]
fn an_answer_can_name_what_the_request_body_holds() {
    let tests = r#"answer fetch "https://api.example/query" with 200 {"rows":["none"]}
answer fetch "https://api.example/query" body {"args":{"part":0}} with 200 {"rows":["a","b"]}
answer fetch "https://api.example/query" body {"args":{"part":1}} with 200 {"rows":["c"]}
answer fetch "https://api.example/" body {"args":{"part":10}} with 200 {"rows":["shorter address"]}

test "each part gets its own rows":
  expect text "rows" == "a b c none none"

test "a body that names more wins, and a later line replaces the same body":
  answer fetch "https://api.example/query" method POST with 200 {"rows":["any"]}
  answer fetch "https://api.example/query" method POST body {"live":true,"args":{"part":10.0}} with 200 {"rows":["d"]}
  answer fetch "https://api.example/query" body {"args":{"part":1}} with 200 {"rows":["C"]}
  expect text "rows" == "a b C any d"

test "an unusable body":
  answer fetch "https://api.example/query" body {"live":true,"live":false} with 200 {"rows":[]}
"#;
    let run = |tests: &str| {
        let outcome = run_fixture(PARTS, tests);
        let said: Vec<_> = outcome.findings.into_iter().map(|f| f.message).collect();
        (outcome.text, said.join("\n"))
    };
    let (text, said) = run(tests);
    assert_eq!(text, "3 tests, 1 failed", "{said}");
    assert!(said.contains(r#"duplicate JSON member "live""#), "{said}");

    let (text, said) = run(r#"test "no part fits":
  answer fetch "https://api.example/query" body {"args":{"part":7}} with 200 {"rows":[]}
  expect text "rows" == ""
"#);
    assert_eq!(text, "1 tests, 1 failed", "{said}");
    let missing = r#"No reply for POST https://api.example/query {"args":{"list":"jobs","part":0},"live":true}. Add `answer fetch`"#;
    assert!(said.contains(missing), "{said}");
}
