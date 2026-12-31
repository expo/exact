//! What a check says of a reading. The session and a browser page both supply readings.
use contract_syntax::Step;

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

/// `saved` and `pixels` are equal crops, with `channels` bytes in a pixel and `row` pixels in a
/// row. `except` is the share of pixels, in hundredths of a percent, that may differ by more than
/// `within`. `size` is that of the crop in the step, whose pixels the place in the message counts.
pub(crate) fn screenshot(
    (target, name, (within, except)): (&str, &str, (u8, u16)),
    (saved, pixels): (&[u8], &[u8]),
    (row, channels): (usize, usize),
    size: (u32, u32),
) -> Option<String> {
    let pairs = saved.chunks(channels).zip(pixels.chunks(channels));
    let mut differing = pairs
        .enumerate()
        .filter(|(_, (a, b))| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > within))
        .map(|(pixel, _)| pixel);
    let first = differing.next()?;
    let count = 1 + differing.count() as u64;
    let total = (saved.len() / channels) as u64;
    let allowed = total * u64::from(except) / 10_000;
    if count <= allowed {
        return None;
    }
    let x = first % row * size.0 as usize / row;
    let y = first / row * size.1 as usize / (total as usize / row);
    // Rounded up, so that a limit of the printed share accepts this count.
    let share = (count * 10_000).div_ceil(total) as f64 / 100.0;
    let limit = f64::from(except) / 100.0;
    Some(format!(
        "screenshot {target:?} differs from {name:?} at crop pixel ({x}, {y}) by more than {within}: {count} of {total} pixels differ ({share}%), and the limit is {allowed} ({limit}%)"
    ))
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

#[cfg(test)]
#[test]
fn a_narrow_crop_names_its_row_in_the_pixels_of_the_step() {
    // One pixel by 100 at 150%: two columns, 150 rows, and a change in the last row.
    let saved = vec![0; 2 * 150 * 3];
    let mut pixels = saved.clone();
    pixels[149 * 2 * 3] = 1;
    let why = screenshot(
        ("rule", "before", (0, 0)),
        (&saved, &pixels),
        (2, 3),
        (1, 100),
    );
    assert!(why.unwrap().contains("pixel (0, 99)"));
}
