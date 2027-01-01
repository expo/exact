//! The order in which the listeners around a press hear it. Each `pointerdowncapture` listener
//! hears it from the outside in, and then the nearest `pointerdown` listener does.
use super::*;

pub(crate) struct Listeners {
    /// From the innermost outward.
    pub captures: Vec<SlotId>,
    /// From the innermost outward. Only AppKit tells more than one.
    pub downs: Vec<SlotId>,
}

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// The listeners from `inner` up to the dialog or the sheet that holds it.
    pub(crate) fn down_listeners(
        &self,
        session: &Session<DATA, SELECT>,
        inner: SlotId,
    ) -> Listeners {
        use EventKind::{Pointerdown, Pointerdowncapture};
        let reader = session.reader();
        let mut captures = Vec::new();
        let mut downs = Vec::new();
        reader.ancestor(inner, |slot| {
            let hears = |event| session.handler(slot, event).is_some();
            if hears(Pointerdowncapture) {
                captures.push(slot);
            }
            // A move-only contact still lets the nearest down listener hear the press.
            if (cfg!(exact_host_appkit) || downs.is_empty()) && hears(Pointerdown) {
                downs.push(slot);
            }
            #[cfg(exact_native)]
            let opened = self
                .view
                .numbers
                .held(slot)
                .is_some_and(|n| self.view.dialogs.presented.contains(&n));
            #[cfg(not(exact_native))]
            let opened = reader
                .get(slot)
                .is_some_and(|row| point_reads::top_layer(&row).contains(&true));
            opened || self.view.is_active_modal_slot(&reader, slot)
        });
        Listeners { captures, downs }
    }
}

#[cfg(feature = "pointer-events")]
mod early {
    use super::*;

    /// A press before the host tells the element that holds it.
    pub(crate) struct Press {
        pub pointer: &'static str,
        pub pressure: f64,
        /// From the corner of the border box of the element that the host names.
        pub border: [f32; 2],
        pub client: [f32; 2],
        pub modifiers: u8,
    }

    /// What the listeners of a press did before the host tells its holder.
    #[derive(Clone, Copy)]
    pub(crate) struct Heard {
        /// The element under the press, before an action moved it.
        pub inner: SlotId,
        /// No other element hears this down.
        pub done: bool,
    }

    /// One listener, with its record.
    type Turn = (SlotId, u32, EventKind, Value);

    impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
        CoreEngine<DATA, EDITS, ROUTES, SELECT>
    {
        /// Tell the capture listeners around a press, wherever the host shows `node`. The nearest
        /// `pointerdown` also runs here if its element does not hold the press: a host tells a
        /// disabled element nothing, and an element inside that hears only moves holds its own.
        pub(crate) fn hear_press<E>(
            &mut self,
            node: u32,
            press: &Press,
            mut deliver: impl FnMut(&mut Self, SlotId, EventKind, Value) -> Result<(), E>,
        ) -> Result<Option<Heard>, E> {
            let Some((inner, last, turns)) = self.press_turns(node, press) else {
                return Ok(None);
            };
            let mut done = last;
            for (slot, generation, event, record) in turns {
                let Some(session) = self.session.as_ref() else {
                    break;
                };
                // An earlier action can have removed it.
                if self.slot_generation(slot) != Some(generation)
                    || self.slot_inert(&session.reader(), slot)
                {
                    continue;
                }
                deliver(self, slot, event, record)?;
                if self.session.as_ref().is_some_and(|s| s.stopped_key()) {
                    done = true;
                    break;
                }
            }
            Ok(Some(Heard { inner, done }))
        }

        /// Measure each listener before any action can move it. Also say whether the nearest
        /// `pointerdown` is among them.
        fn press_turns(&self, node: u32, press: &Press) -> Option<(SlotId, bool, Vec<Turn>)> {
            let session = self.session.as_ref()?;
            let inner = self.under(node, press.border)?;
            let listeners = self.down_listeners(session, inner);
            if listeners.captures.is_empty() {
                return None;
            }
            let reader = session.reader();
            let disabled = |slot| {
                let around = reader.ancestor(slot, |slot| self.view.slot_disabled(&reader, slot));
                around.is_some()
            };
            let holder = reader.ancestor(inner, |slot| {
                use EventKind::{Pointercancel, Pointerdown, Pointermove, Pointerup};
                let mut events = [Pointerdown, Pointermove, Pointerup, Pointercancel].into_iter();
                events.any(|event| session.handler(slot, event).is_some())
            });
            let mut downs = listeners.downs.into_iter();
            let down = downs.find(|slot| holder != Some(*slot) || disabled(*slot));
            let captures = listeners.captures.into_iter().rev();
            let route = captures
                .map(|slot| (slot, EventKind::Pointerdowncapture))
                .chain(down.map(|slot| (slot, EventKind::Pointerdown)));
            let points = self.points();
            let client = press.client.map(f64::from);
            let border = press.border.map(f64::from);
            let turn = |(slot, event)| {
                let generation = self.slot_generation(slot)?;
                let to = self
                    .view
                    .numbers
                    .held(slot)
                    .or_else(|| reader.number(slot))?;
                let placed = points.as_ref().and_then(|p| p.across(node, border, to));
                let offset = match placed {
                    Some(at) => {
                        let edge = Self::padding_edge(&self.view, session, to);
                        [at[0] - edge[0], at[1] - edge[1]]
                    }
                    None => self
                        .view
                        .scene
                        .snapshot()
                        .press_offset(to, client, |port| {
                            let port = self.view.numbers.resolve(&reader, port);
                            port.map_or([0.; 2], |port| {
                                Self::travel(session, &self.view.numbers, port)
                            })
                        })?,
                };
                let facts = session.pointer_facts(|| Some(inner), [0.; 2], offset, press.modifiers);
                let record = pointer_record(
                    (press.pointer, 1.),
                    offset,
                    client,
                    0.,
                    1.,
                    press.pressure,
                    press.modifiers,
                    facts,
                );
                Some((slot, generation, event, record))
            };
            Some((inner, down.is_some(), route.filter_map(turn).collect()))
        }
    }
}
#[cfg(feature = "pointer-events")]
pub(crate) use early::{Heard, Press};
