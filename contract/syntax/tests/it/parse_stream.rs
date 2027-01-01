use contract_syntax::{parse, Step, StreamEvent};

#[test]
fn answer_fetch_parses_streamed_parts_and_error() {
    let source = r#"answer fetch "https://a.example.test/s" with 200 header "x-a" "1" parts [
  at 0 "one-",
  at 50 "two"
]
answer fetch "https://a.example.test/cut" with 200 parts [at 0 "head"] error at 25
test "stream":
  expect no requests
"#;
    let file = parse(source).unwrap();
    let Step::AnswerFetch {
        status,
        headers,
        body,
        parts,
        ..
    } = &file.launch[0]
    else {
        panic!("{:?}", file.launch);
    };
    assert_eq!(*status, 200);
    assert!(body.is_empty());
    assert!(headers.iter().any(|(k, v)| k == "x-a" && v == "1"));
    assert_eq!(
        parts.as_deref(),
        Some(
            &[
                (0, StreamEvent::Value("one-".into())),
                (50, StreamEvent::Value("two".into())),
            ][..]
        )
    );
    let Step::AnswerFetch { parts, .. } = &file.launch[1] else {
        panic!("{:?}", file.launch);
    };
    assert_eq!(
        parts.as_deref(),
        Some(
            &[
                (0, StreamEvent::Value("head".into())),
                (25, StreamEvent::Error),
            ][..]
        )
    );
    for bad in [
        "answer fetch \"https://a\" with 204 parts [at 0 \"x\"]",
        "answer fetch \"https://a\" with 200 parts [at 10 \"a\", at 5 \"b\"]",
        "answer fetch \"https://a\" with 200 parts [at 0 \"a\"] close at 10",
    ] {
        let source = format!("test \"t\":\n  {bad}\n");
        assert!(parse(&source).is_err(), "{bad}");
    }
}

#[test]
fn a_socket_step_takes_text_and_a_close_code() {
    use contract_syntax::{SocketAnswer, SocketCheck};
    let source = r#"answer socket "wss://a.example.test" with [
  at 0 "hello",
  at 20 {"n": 1}
] close 4000 at 30
answer socket "wss://b.example.test" with [] error at 1
test "talks":
  expect sent "wss://a.example.test" times == 2
  expect sent "wss://a.example.test" == "hello"
  expect sent "wss://a.example.test" == {"n": 1}
"#;
    let file = parse(source).unwrap();
    let Step::AnswerSocket {
        answer: SocketAnswer::Schedule { events, code },
        ..
    } = &file.launch[0]
    else {
        panic!("{:?}", file.launch)
    };
    let value = |text: &str| StreamEvent::Value(text.into());
    let heard = [
        (0, value("hello")),
        (20, value(r#"{"n":1}"#)),
        (30, StreamEvent::Close),
    ];
    assert_eq!((&events[..], *code), (&heard[..], 4000));
    let checks = file.tests[0].steps.iter().map(|step| match step {
        Step::ExpectSocket { check, .. } => check.clone(),
        other => panic!("{other:?}"),
    });
    let expected = [
        SocketCheck::Times(2),
        SocketCheck::Text("hello".into()),
        SocketCheck::Json(r#"{"n":1}"#.into()),
    ];
    assert_eq!(checks.collect::<Vec<_>>(), expected);
    for line in [
        "answer socket \"wss://a\" with [] close 999 at 1",
        "answer socket \"wss://a\" with [] close 5000 at 1",
        "answer socket \"wss://a\" with [] error 1000 at 1",
        "answer socket \"wss://a\" with [at 5 1, at 4 2]",
        "answer events \"message\" with [] close 1000 at 1",
        "answer events \"message\" with [at 0 \"a\"] close",
        "expect sent \"wss://a\" times == 1.5",
        "expect sent \"wss://a\" != 1",
    ] {
        let source = format!("test \"t\":\n  {line}\n");
        assert!(parse(&source).is_err(), "{line}");
    }
}

#[test]
fn a_convex_answer_takes_an_object() {
    let prefix = r#"answer socket "wss://example.test/" with convex "#;
    let file = parse(&format!(
        "{prefix}{{\"queries\":{{}}}}\ntest \"read\":\n  tap \"go\"\n"
    ))
    .unwrap();
    let Step::AnswerSocket {
        answer: contract_syntax::SocketAnswer::Convex(json),
        ..
    } = &file.launch[0]
    else {
        panic!("{:?}", file.launch)
    };
    assert_eq!(json, r#"{"queries":{}}"#);
    assert!(parse(&format!("{prefix}[]\n")).is_err());
}
