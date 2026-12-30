//! Only the test program publishes the window and its painted targets.
use display::frame::Grid;
use std::{fs, path::PathBuf};

// A stale press or release becomes Cancel or Lift before dispatch.
pub(super) fn button(event: &crate::Input) -> bool {
    use crate::Input;
    match event {
        Input::Down(..) | Input::Up(..) | Input::MouseUp(..) => true,
        #[cfg(feature = "pointers")]
        Input::MouseDown(..) => true,
        _ => false,
    }
}

pub(super) fn publish<C: crate::Sources>(
    display: &crate::Display<C>,
    window: usize,
    buttons: Option<usize>,
) -> Result<(), String> {
    let host = &display.host;
    let Some(frame) = host.presented().filter(|_| !host.stale()) else {
        return Ok(());
    };
    let grid = Grid::new(host.size(), display.view.shown);
    let mut targets = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for place in &frame.places {
        let Some(id) = host
            .companion()
            .nodes
            .get(&place.node)
            .filter(|m| !m.secure)
            .and_then(|m| m.test_id.as_deref())
        else {
            continue;
        };
        let bounds = grid.rect(place.rect.intersect(place.clip));
        // A wrapped link has one hit rectangle per fragment. Tap inside
        // the first visible one, since the union can include another link.
        if bounds.is_empty() || !seen.insert(place.node) {
            continue;
        }
        let text = crate::tree::visible_text(host.snapshot(), place.node);
        targets.push((id, bounds.x + bounds.w / 2, bounds.y + bounds.h / 2, text));
    }
    let bytes = serde_json::to_vec(&(window, buttons, targets)).map_err(|e| e.to_string())?;
    let dir =
        PathBuf::from(std::env::var_os("EXACT_TEST_DIRECTORY").ok_or("missing test directory")?);
    let next = dir.join("next");
    fs::write(&next, bytes)
        .and_then(|()| replace(|| fs::rename(&next, dir.join("shown"))))
        .map_err(|e| e.to_string())
}

fn replace(mut rename: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        match rename() {
            // The reader may still hold the previous frame. If the case times
            // out, leave the window alive for the driver to close.
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                if Instant::now() >= deadline {
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            result => return result,
        }
    }
}

#[test]
fn a_reader_cannot_abort_the_presentation() {
    let mut errors = [5, 32, 33].into_iter();
    replace(|| match errors.next() {
        Some(code) => Err(std::io::Error::from_raw_os_error(code)),
        None => Ok(()),
    })
    .unwrap();
    assert!(replace(|| Err(std::io::ErrorKind::NotFound.into())).is_err());
}
