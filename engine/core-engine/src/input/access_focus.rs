//! Which listening elements hold the element that VoiceOver reads (LLP 1172.015 E3).
use super::*;

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// The cursor is on `target`, or outside this session when `value` is `none`. Each listener
    /// that it left hears `false` before each one that it entered hears `true`. A listener around
    /// both elements hears nothing.
    pub(super) fn move_access_focus(
        &mut self,
        target: Target,
        value: &str,
        writes: &mut Vec<Write>,
    ) -> Verdict {
        let kind = EventKind::Accessibilityfocuschange;
        let mut now = Vec::new();
        let Some((session, id)) = self.shown_node(target.node, target.generation) else {
            return Verdict::Dropped;
        };
        if value != "none" {
            session.reader().ancestor(id, |slot| {
                if session.handler(slot, kind).is_some() {
                    now.push(slot);
                }
                false
            });
        }
        let before = core::mem::take(&mut self.receiver.access_focus);
        let left = before.iter().filter(|slot| !now.contains(slot));
        let entered = now.iter().rev().filter(|slot| !before.contains(slot));
        let told = left
            .map(|&slot| (slot, false))
            .chain(entered.map(|&slot| (slot, true)));
        let mut verdict = Verdict::Dropped;
        for (slot, within) in told {
            // An earlier action can have removed this listener.
            if self.focus_listener_live(slot) {
                verdict = self.deliver_action(slot, kind, Some(Value::Bool(within)), writes);
                if verdict != Verdict::Accepted {
                    break;
                }
            }
        }
        self.receiver.access_focus = now.into_boxed_slice();
        verdict
    }
}
