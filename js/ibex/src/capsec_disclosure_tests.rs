use super::*;

fn outcome(answer: Value, console: &[&str]) -> Result<CallOutcome, RuntimeFault> {
    Ok(CallOutcome {
        value_bytes: answer.to_bytes(),
        entropy_draws: 0,
        clock_reads: 0,
        console_lines: console.iter().map(|line| (*line).to_owned()).collect(),
        engine_crossings: 1,
    })
}

fn refused(result: Result<CallOutcome, RuntimeFault>) -> String {
    match result {
        Err(RuntimeFault::RuntimeError { detail, .. }) => detail,
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn a_string_leaf_of_a_json_value_is_found_in_the_answer() {
    let kept = Disclosure::default();
    kept.record(
        "totp.entries",
        r#"[{"issuer":"Example","key":"JBSWY3DPEHPK3PXP"}]"#,
    );
    let listed = Value::list(vec![Value::str("code for JBSWY3DPEHPK3PXP")]);
    let why = refused(kept.screen(outcome(listed, &[])));
    assert!(
        why.contains("the answer") && why.contains("`totp.entries`"),
        "{why}"
    );
    assert!(
        why.contains("`[0].key`") && !why.contains("JBSWY3DP"),
        "{why}"
    );
    let short = kept.screen(outcome(Value::str("Example"), &[]));
    assert!(short.is_ok(), "{short:?}");
}

#[test]
fn a_quoted_copy_is_found_in_a_console_line_and_a_failure() {
    let kept = Disclosure::default();
    let pem = "-----BEGIN KEY-----\nMIIBVgIBADANBg\n-----END KEY-----";
    kept.record("auth.key", pem);
    let quoted = format!("loaded {}", serde_json::to_string(pem).unwrap());
    let why = refused(kept.screen(outcome(Value::str("ok"), &[&quoted])));
    assert!(
        why.contains("a console line") && !why.contains("MIIB"),
        "{why}"
    );
    let thrown = Err(RuntimeFault::runtime_error(format!("bad key {pem}")));
    assert!(refused(kept.screen(thrown)).contains("a failure detail"));
    kept.clear();
    assert!(kept.screen(outcome(Value::str(pem), &[])).is_ok());
}

#[test]
fn short_values_numbers_and_booleans_are_not_found() {
    let kept = Disclosure::default();
    kept.record("pin", "123456");
    kept.record("flags", r#"{"on":true,"count":12345678,"tag":"short"}"#);
    let answer = Value::str("123456 12345678 true short");
    assert!(kept.screen(outcome(answer, &["123456"])).is_ok());
}
