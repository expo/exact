//! `captureScreenshot` on its way to the host's canvas, and the answer (LLP 1020.002 D7).
use super::*;
use exact_plan::Value;

/// What to write of a canvas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanvasCapture {
    /// The `app:/` file.
    pub path: String,
    /// The float bits of the `x`, `y`, `width` and `height` of the part to draw, in layout units.
    pub clip: Option<[u32; 4]>,
}

impl CanvasCapture {
    pub(super) fn new(args: &[Value]) -> Option<Self> {
        let [path, clip] = args else {
            return None;
        };
        let clip = match clip {
            Value::Option(None) => None,
            Value::Record(rect) => {
                let mut sides = [0; 4];
                for (side, value) in sides.iter_mut().zip(rect.iter()) {
                    *side = (value.as_number()? as f32).to_bits();
                }
                Some(sides)
            }
            _ => return None,
        };
        let path = path.as_str()?.into();
        Some(Self { path, clip })
    }
}

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    pub(super) fn is_canvas(&self, slot: exact_core::SlotId) -> bool {
        self.session.as_ref().is_some_and(|session| {
            let site = self.view.sites.site(session.core(), slot);
            matches!(site, Some((Kind::Canvas, _)))
        })
    }

    /// The canvas can be under a dialog by now, so only its mount is checked.
    #[cfg(exact_native)]
    pub(super) fn finish_capture(
        &mut self,
        target: Target,
        value: &str,
        writes: &mut Vec<Write>,
    ) -> Verdict {
        let event = EventKind::Capture;
        let slot = self.session.as_ref().and_then(|session| {
            session
                .shown_target(&self.view.numbers, target.node, target.generation)
                .filter(|&slot| session.handler(slot, event).is_some())
        });
        let Some(slot) = slot else {
            return Verdict::Dropped;
        };
        let Some(record) = answer(value) else {
            return Verdict::AppRefused;
        };
        self.deliver_action(slot, event, Some(record), writes)
    }
}

/// A `FrameCapture` from five lines: the width and the height of the picture in pixels, the
/// error, its message and the path, which can hold line breaks.
#[cfg(exact_native)]
fn answer(value: &str) -> Option<Value> {
    let mut lines = value.splitn(5, '\n');
    let mut line = || lines.next();
    let [width, height] = [line()?.parse::<u32>().ok()?, line()?.parse::<u32>().ok()?];
    let [error, message, path] = [line()?, line()?, line()?];
    Some(Value::record(vec![
        Value::str(path),
        Value::Number(width.into()),
        Value::Number(height.into()),
        Value::str(error),
        Value::str(message),
    ]))
}
