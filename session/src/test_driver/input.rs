use super::*;

pub fn burst_refusal(host: &str) -> String {
    format!("{host} tests do not support `burst`. Remove any `on` list and run `exact test` without a host to hold replies between inputs.")
}

fn key_refusal(target: &str, key: &str, verdict: Verdict) -> String {
    use exact_engine_api::MAX_NATIVE_KEY_BYTES;
    if key == "Enter" {
        return format!("Enter was refused for {target:?}. Use a visible, enabled input with a submit handler and no keydown handler.");
    }
    if verdict == Verdict::Dropped {
        return format!("Key {key:?} needs a focused control with a keydown handler. Check the focus of {target:?}.");
    }
    if key.is_empty() || key.len() > MAX_NATIVE_KEY_BYTES {
        return format!("Use a key of 1 to {MAX_NATIVE_KEY_BYTES} UTF-8 bytes for {target:?}.");
    }
    format!("Key input was refused for {target:?}. Use a keyboard host to test password fields.")
}

fn target(step: &Step) -> Option<&str> {
    match step {
        Step::Pick { target, .. }
        | Step::Tap { target, .. }
        | Step::TapRefusal { target, .. }
        | Step::Clipboard { target, .. }
        | Step::Key { target, .. }
        | Step::Type { target, .. }
        | Step::TypeRefusal { target, .. } => Some(target),
        _ => None,
    }
}

pub(super) fn run(
    client: &Client,
    step: &Step,
    mut case: Option<(&Path, &mut TestResult)>,
    faults: Option<&Faults>,
    requests: bool,
    hint: impl Fn(&str) -> String,
) -> Result<(), String> {
    if requests
        && (target(step).is_some() || matches!(step, Step::Back { .. } | Step::Burst { .. }))
    {
        take_requests(client)?;
    }
    let mut send = |input: &Step, wait| {
        let case = case.as_mut().map(|(root, result)| (*root, &mut **result));
        drive(client, input, case, wait).map_err(|err| {
            match target(input).filter(|_| err.contains("found no ")) {
                Some(t) => format!("{err}{}", hint(t)),
                None => err,
            }
        })
    };
    let Step::Burst { steps, .. } = step else {
        return send(step, true);
    };
    if !matches!(
        call(client, Op::TestBurst)?,
        Answer::Verdict(Verdict::Accepted)
    ) {
        return Err("A burst requires an authored test session.".into());
    }
    for input in steps {
        if let Some(faults) = faults {
            faults.lock().active_step = input.span();
        }
        send(input, false)?;
        if faults.is_some_and(|f| f.lock().unpresented_command.is_some()) {
            return Ok(());
        }
    }
    settle(client)
}

pub(super) fn post(client: &Client, step: &Step, event: Event, wait: bool) -> Result<(), String> {
    let Answer::Verdict(verdict) = call(client, Op::Input(event))? else {
        return Err("The session returned no input verdict".into());
    };
    let refused = || format!("the Contract test's {} was refused", step.kind());
    let expect_refusal = |kind| {
        let detail = match verdict {
            Verdict::CommitRefused | Verdict::Dropped => return settle(client),
            Verdict::Accepted => "but it was accepted".to_owned(),
            other => format!("got {other:?}"),
        };
        Err(format!(
            "the Contract test expected {kind} to be refused, {detail}"
        ))
    };
    match (step, verdict) {
        (Step::TapRefusal { .. }, _) => expect_refusal("Tap"),
        (Step::TypeRefusal { .. }, _) => expect_refusal("Type"),
        (_, Verdict::Accepted) if !wait => Ok(()),
        (_, Verdict::Accepted) => settle(client),
        (Step::Key { target, key, .. }, v @ (Verdict::Dropped | Verdict::AppRefused)) => {
            Err(key_refusal(target, key, v))
        }
        (Step::Pick { target, .. }, Verdict::Dropped) => Err(format!(
            "pick {target:?} needs a visible, enabled file input"
        )),
        (Step::Pick { target, paths, .. }, Verdict::AppRefused) if paths.len() > 1 => Err(format!(
            "picking several files on {target:?} requires multiple=true"
        )),
        // Only a refused commit ties a recorded cause to this input.
        (_, Verdict::CommitRefused) => match recorded(client, Range::Last)?.as_slice() {
            [Recorded {
                commit: Commit::Refused { cause },
                ..
            }] => Err(format!("{} ({cause})", refused())),
            _ => Err(refused()),
        },
        _ => Err(refused()),
    }
}
