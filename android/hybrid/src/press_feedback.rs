//! Send the canvas the look each `:active` button takes under the finger.

use exact_scene::{motion::press_flag, PressFeedback};

const PRESS_TAIL_MAGIC: u32 = 0x4558_5046;

/// `[node, flags, opacity bits, scale bits, background argb]`
pub(crate) type PressRow = [u32; 5];

impl crate::Session {
    /// Append the whole list when it differs from the last one sent. A whole delta without the tail
    /// tells the canvas that no button has a pressed look of its own.
    pub(crate) fn encode_press_tail(
        &mut self,
        buf: &mut Vec<u8>,
        whole: bool,
        ignore_colour_scope: bool,
    ) {
        let snapshot = &self.snapshot;
        let current: Vec<PressRow> = snapshot
            .rows::<PressFeedback>()
            .iter()
            .map(|(&id, (row, _))| {
                let id = id as u32;
                let background = if row.flags & press_flag::HAS_BG == 0 {
                    0
                } else if crate::material::effective_dark(
                    snapshot,
                    id,
                    self.dark,
                    ignore_colour_scope,
                ) {
                    row.bg_dark
                } else {
                    row.bg_light
                };
                let argb = crate::delta::rgba_to_argb(background);
                [
                    id,
                    row.flags,
                    row.opacity.to_bits(),
                    row.scale.to_bits(),
                    argb,
                ]
            })
            .collect();
        if current == self.sent_presses && !(whole && !current.is_empty()) {
            return;
        }
        buf.extend_from_slice(&PRESS_TAIL_MAGIC.to_le_bytes());
        buf.extend_from_slice(&(current.len() as u32).to_le_bytes());
        buf.extend(current.iter().flatten().flat_map(|word| word.to_le_bytes()));
        self.sent_presses = current;
    }
}
