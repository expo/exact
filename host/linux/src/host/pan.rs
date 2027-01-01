//! `pan`, `panrelease` and `pancancel` from a drag of the mouse (LLP 1271.005 D15).
use super::*;
use exact_plan::EventKind::{Pan as Move, Pancancel, Panrelease};

pub use exact_motion::{Value as Place, VelocityTracker as Pace};

/// A press of the primary button on an element that handles `pan`.
#[derive(Clone, Copy)]
pub(super) struct Pan {
    node: u32,
    generation: u32,
    /// The press, and from its first `pan` on, the place that the element heard last.
    at: (f32, f32),
    began: bool,
    /// Layout pixels in a second at the release.
    speed: [f32; 2],
}

/// Whether a drag this way is for the `pan`, and not for the page that `touch-action` lets scroll
/// (LLP 1215.003 D1). A finger that moves left scrolls the page right.
fn takes(scrolls: u8, dx: f32, dy: f32) -> bool {
    const LEFT: u8 = 1;
    const RIGHT: u8 = 2;
    const UP: u8 = 4;
    const DOWN: u8 = 8;
    let (across, down) = (dx.abs(), dy.abs());
    let way = if across > down || across == down && scrolls == LEFT | RIGHT {
        if dx < 0. {
            RIGHT
        } else {
            LEFT
        }
    } else if dy < 0. {
        DOWN
    } else {
        UP
    };
    scrolls & way == 0
}

impl<C: Calls, H: Http, const D: bool, const E: bool, const R: bool, const S: u32>
    Host<C, H, D, E, R, S>
{
    /// The speed of the release that comes next, which the window measures from every move.
    pub fn pointer_speed(&mut self, speed: [f32; 2]) {
        if let Some(pan) = &mut self.mouse.pan {
            pan.speed = speed;
        }
    }

    pub(super) fn begin_pan(&mut self, node: Option<u32>, at: (f32, f32)) {
        let item = node.and_then(|node| self.snapshot.item(node));
        self.mouse.pan = item.map(|item| {
            Box::new(Pan {
                node: item.node.node,
                generation: item.node.generation,
                at,
                began: false,
                speed: [0.; 2],
            })
        });
    }

    /// The first move beyond [`DRAG`] decides whether this is a pan, and takes the press.
    pub(super) fn move_pan(&mut self, at: (f32, f32), dragged: bool) -> Result<(), String> {
        // An action of the same move or release can take the element first.
        self.end_lost_pan()?;
        let Some(mut pan) = self.mouse.pan.as_deref().copied() else {
            return Ok(());
        };
        let (dx, dy) = (at.0 - pan.at.0, at.1 - pan.at.1);
        if !pan.began {
            if !dragged {
                return Ok(());
            }
            if !takes(self.handlers(pan.node).scrolls, dx, dy) {
                self.mouse.pan = None;
                return Ok(());
            }
            self.pointer_leave();
        }
        pan = Pan {
            at,
            began: true,
            ..pan
        };
        self.mouse.pan = Some(Box::new(pan));
        if (dx, dy) == (0., 0.) {
            return Ok(());
        }
        self.engine.terminal_pan(pan.node, Move, [dx, dy])?;
        self.settle()
    }

    /// The press ended at a place or, without one, by an interruption.
    pub(super) fn end_pan(&mut self, end: Option<(f32, f32)>) -> Result<(), String> {
        if let Some(at) = end {
            self.move_pan(at, false)?;
            // The last action can cover or disable its own element.
            self.end_lost_pan()?;
        }
        let Some(pan) = self.mouse.pan.take().filter(|pan| pan.began) else {
            return Ok(());
        };
        if !self.holds_pan(&pan) {
            return Ok(());
        }
        let event = end.map_or(Pancancel, |_| Panrelease);
        self.engine.terminal_pan(pan.node, event, pan.speed)?;
        self.settle()
    }

    /// Interrupt a pan whose element the page disabled, hid, covered or turned off.
    pub(super) fn end_lost_pan(&mut self) -> Result<(), String> {
        let lost = self.mouse.pan.as_ref().is_some_and(|pan| {
            let node = pan.node;
            !self.holds_pan(pan)
                || !self.handlers(node).pan
                || !self.enabled(node)
                || self.inert(node)
                || !self.displayed(node)
                || self.behind_dialog(node)
        });
        match lost {
            true => self.end_pan(None),
            false => Ok(()),
        }
    }

    /// Whether the element of the press is still mounted.
    fn holds_pan(&self, pan: &Pan) -> bool {
        let item = self.snapshot.item(pan.node);
        item.is_some_and(|item| item.node.generation == pan.generation)
    }

    /// Escape ends a pan that has begun, and does nothing else.
    pub(super) fn escape_pan(&mut self) -> Result<bool, String> {
        let pans = self.mouse.pan.as_ref().is_some_and(|pan| pan.began);
        if pans {
            self.pointer_cancel()?;
        }
        Ok(pans)
    }
}

#[cfg(test)]
mod tests {
    use super::takes;
    use exact_core_plan::presentation::open_pans;

    /// The rule of `blocksScroll` in `apple/transform/PanDirections.swift`.
    #[test]
    fn touch_action_keeps_its_directions_from_a_pan() {
        // A drag to the left, to the right, up, down and down to the right at 45 degrees.
        let ways = [(-9., 2.), (9., 2.), (2., -9.), (2., 9.), (9., 9.)];
        for (action, pans) in [
            ("auto", [true; 5]),
            ("none", [true; 5]),
            ("pinch-zoom", [true; 5]),
            ("pan-x", [false, false, true, true, false]),
            ("pan-y", [true, true, false, false, false]),
            ("pan-left", [true, false, true, true, true]),
            ("pan-right", [false, true, true, true, true]),
            ("pan-up", [true, true, true, false, false]),
            ("pan-down", [true, true, false, true, true]),
            ("pan-left pan-y", [true, false, false, false, false]),
        ] {
            let scrolls = open_pans(action).unwrap_or_default() as u8;
            assert_eq!(ways.map(|(x, y)| takes(scrolls, x, y)), pans, "{action}");
        }
    }
}
