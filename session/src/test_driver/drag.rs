use super::*;
use exact_engine_api::{Touch, TouchPhase};

/// A live control without pointer bindings needs a host to recognize its press.
pub(super) fn run(
    client: &Client,
    step: &Step,
    has_request_assertions: bool,
) -> Result<bool, String> {
    let Step::Drag {
        target,
        dx,
        dy,
        from,
        press,
        over,
        hold,
        ..
    } = step
    else {
        unreachable!()
    };
    let node = find(client, target)?.ok_or_else(|| format!("no drag target {target:?}"))?;
    let mount = match call(client, Op::TestPointerMount(node))? {
        Answer::TestPointerMount(Some(mount)) => mount,
        Answer::TestPointerMount(None) => return Ok(false),
        Answer::Verdict(Verdict::Dropped) => {
            return Err(format!("drag target {target:?} is unavailable"))
        }
        _ => return Err("could not inspect the drag target".into()),
    };
    let measures = ["left", "top", "width", "height"].map(|key| (target.clone(), key.into()));
    let Answer::Layout(frame) = call(client, Op::Layout(measures.into()))? else {
        return Err("could not read the drag frame".into());
    };
    let [left, top, width, height]: [f64; 4] =
        frame?.try_into().map_err(|_| "missing drag frame")?;
    let (x, y) = from.unwrap_or((width / 2., height / 2.));
    for &ms in [press, over, hold].into_iter().flatten() {
        if ms < 0. || !ms.is_finite() {
            return Err("drag durations must be finite and nonnegative".into());
        }
    }
    if has_request_assertions {
        take_requests(client)?;
    }
    let end = (x + dx, y + dy);
    for (phase, (x, y), delays) in [
        (TouchPhase::Down, (x, y), [None, None]),
        (TouchPhase::Move, end, [*press, *over]),
        (TouchPhase::Up, end, [*hold, None]),
    ] {
        for ms in delays.into_iter().flatten() {
            advance(client, TestClock::Advance(ms))?;
            settle(client)?;
        }
        let event = Event::Touch(Touch {
            node,
            mount,
            phase,
            offset: [x, y],
            client: [x + left, y + top],
        });
        if !matches!(
            call(client, Op::Input(event))?,
            Answer::Verdict(Verdict::Accepted)
        ) {
            return Err(format!("touch {phase:?} refused on {target:?}"));
        }
        settle(client)?;
    }
    Ok(true)
}
