//! A target in the last presentation on the private desktop.
use std::{
    io,
    time::{Duration, Instant},
};

pub(super) type Target = (String, i32, i32, String);

pub(super) fn target<'a>(targets: &'a [Target], id: &str) -> Result<&'a Target, String> {
    let mut found = targets.iter().filter(|t| t.0 == id);
    let first = found
        .next()
        .ok_or_else(|| format!("No painted element has testId {id:?}."))?;
    if found.next().is_some() {
        return Err(format!("Multiple painted targets have testId {id:?}."));
    }
    Ok(first)
}

pub(super) fn point(targets: &[Target], id: &str) -> Result<(i32, i32), String> {
    let &(_, x, y, _) = target(targets, id)?;
    if !(0..=32767).contains(&x) || !(0..=32767).contains(&y) {
        return Err(format!("{id:?} is outside the pointer range."));
    }
    Ok((x, y))
}

pub(super) fn retry(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::NotFound || matches!(e.raw_os_error(), Some(5 | 32 | 33))
}

pub(super) fn unchanged(
    last: &mut Option<(String, Instant)>,
    reason: String,
    now: Instant,
) -> bool {
    if let Some((previous, since)) = last {
        if *previous == reason {
            return now.duration_since(*since) >= Duration::from_secs(3);
        }
    }
    *last = Some((reason, now));
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_painted_target_in_pointer_range_can_receive_a_tap() {
        let row = |x, y| ("meter".into(), x, y, String::new());
        let rows = [row(0, 32767), row(1, 2)];
        assert_eq!(point(&rows[..1], "meter"), Ok((0, 32767)));
        assert!(point(&rows, "meter").unwrap_err().contains("Multiple"));
        assert!(point(&rows, "other").unwrap_err().contains("No painted"));
        for bad in [row(-1, 0), row(0, 32768)] {
            assert!(point(&[bad], "meter").unwrap_err().contains("range"));
        }
    }

    #[test]
    fn a_busy_receipt_is_retried() {
        for code in [5, 32, 33] {
            assert!(retry(&io::Error::from_raw_os_error(code)));
        }
        assert!(!retry(&io::ErrorKind::InvalidData.into()));
    }

    #[test]
    fn changing_text_gets_a_fresh_settling_interval() {
        let mut last = None;
        let start = Instant::now();
        let mut stable =
            |s, value: &str| unchanged(&mut last, value.into(), start + Duration::from_secs(s));
        assert!(!stable(0, "one"));
        assert!(!stable(2, "two"));
        assert!(!stable(3, "two"));
        assert!(stable(5, "two"));
    }
}
