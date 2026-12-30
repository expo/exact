//! What a check says of a reading. The session and a browser page both supply readings.
use contract_syntax::Step;
use exact_core_engine::sounds::Sound;

pub(crate) fn tree(target: &str, present: bool, found: bool) -> Option<String> {
    let verb = if present { "have" } else { "omit" };
    (present != found).then(|| format!("expected tree to {verb} {target:?}"))
}

/// `actual` is `None` when no node has the test ID. `hint` then says what may be meant.
pub(crate) fn text(
    target: &str,
    value: &str,
    actual: Option<&str>,
    hint: impl FnOnce() -> String,
) -> Option<String> {
    let found = match actual {
        Some(actual) if actual == value => return None,
        Some(actual) => format!("got Some({actual:?})"),
        None => format!("but no node has testId {target:?}{}", hint()),
    };
    Some(format!("expected text {target:?} to be {value:?}, {found}"))
}

pub(crate) fn name(step: &Step, read: Result<String, String>) -> Option<String> {
    let Step::ExpectName { target, value, .. } = step else {
        unreachable!("only a name check reads a name")
    };
    match read {
        Ok(name) if name == *value => None,
        Ok(name) => Some(format!(
            "expected name {target:?} to be {value:?}, got {name:?}"
        )),
        Err(why) => Some(why),
    }
}

pub(crate) fn focused(target: &str, read: Result<bool, String>) -> Option<String> {
    match read {
        Ok(true) => None,
        Ok(false) => Some(format!("expected {target:?} to be focused")),
        Err(why) => Some(why),
    }
}

/// `actual` is `None` when no node has the test ID.
pub(crate) fn disabled(step: &Step, actual: Option<bool>) -> Option<String> {
    let Step::ExpectDisabled {
        target, disabled, ..
    } = step
    else {
        unreachable!("only `expect disabled` and `expect enabled` read this")
    };
    match actual {
        None => Some(format!("no node has test ID {target:?}")),
        Some(actual) if actual == *disabled => None,
        Some(_) => {
            let expected = if *disabled { "disabled" } else { "enabled" };
            Some(format!("expected {expected} {target:?}"))
        }
    }
}

/// `files` are the sounds that the app declares.
pub(crate) fn sound(step: &Step, files: &[String], heard: &[Sound]) -> Option<String> {
    let Step::ExpectSound {
        src,
        present,
        at,
        gain,
        ends,
        playback_rate,
        pan,
        by,
        ..
    } = step
    else {
        unreachable!("only `expect sound` reads the sounds")
    };
    if !files.contains(src) {
        let declared = match files {
            [] => "no sound".into(),
            files => files.join(", "),
        };
        return Some(format!(
            "the app does not declare the sound {src:?}. It declares {declared}"
        ));
    }
    // A clip's length is seldom a whole number of milliseconds.
    let near = |want: &Option<f64>, found: f64| want.is_none_or(|n| (n - found).abs() < 0.01);
    let of_file = || heard.iter().filter(|sound| sound.src == *src);
    let found = of_file().any(|sound| {
        near(at, sound.at)
            && near(gain, sound.gain)
            && near(playback_rate, sound.rate)
            && near(pan, sound.pan)
            && match sound.end {
                Some((at, how)) => near(ends, at) && by.as_ref().is_none_or(|by| by == how),
                None => ends.is_none() && by.is_none(),
            }
    });
    if found == *present {
        return None;
    }
    let played: Vec<_> = of_file()
        .map(|sound| {
            let Sound {
                at,
                gain,
                rate,
                pan,
                ..
            } = sound;
            let end = match sound.end {
                Some((at, by)) => format!(" ends {} by {by}", rounded(at)),
                None => " without an end".into(),
            };
            let at = rounded(*at);
            format!("at {at} gain {gain} playbackRate {rate} pan {pan}{end}")
        })
        .collect();
    let played = match played.as_slice() {
        [] => "did not play it".into(),
        played => format!("played it {}", played.join("; ")),
    };
    let want = if *present { "a" } else { "no" };
    Some(format!(
        "expected {want} matching sound {src:?}, and the app {played}"
    ))
}

/// Milliseconds as a test writes them.
fn rounded(ms: f64) -> f64 {
    (ms * 100.).round() / 100.
}
