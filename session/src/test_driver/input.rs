use super::*;

pub fn burst_refusal(host: &str) -> String {
    format!("{host} tests do not support `burst`. Remove any `on` list and run `exact test` without a host to hold replies between inputs.")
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
    fixtures: Option<&Path>,
    faults: Option<&Faults>,
    requests: bool,
    hint: impl Fn(&str) -> String,
) -> Result<(), String> {
    if requests
        && (target(step).is_some() || matches!(step, Step::Back { .. } | Step::Burst { .. }))
    {
        take_requests(client)?;
    }
    let (inputs, active) = match step {
        Step::Burst { steps, .. } => {
            if !matches!(
                call(client, Op::TestBurst)?,
                Answer::Verdict(Verdict::Accepted)
            ) {
                return Err("A burst requires an authored test session.".into());
            }
            (steps.as_slice(), faults)
        }
        _ => (std::slice::from_ref(step), None),
    };
    for (i, input) in inputs.iter().enumerate() {
        if let Some(faults) = active {
            let mut table = faults.lock();
            if table.unpresented_command.is_some() {
                break;
            }
            table.active_step = input.span();
        }
        if let Err(err) = drive(client, input, fixtures, i + 1 == inputs.len()) {
            if let Some(t) = target(input).filter(|_| err.contains("found no ")) {
                return Err(format!("{err}{}", hint(t)));
            }
            return Err(err);
        }
    }
    Ok(())
}
