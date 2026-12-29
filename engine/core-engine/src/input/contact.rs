//! The pointer events and the selections that a host takes from its native widgets.
use super::*;
use exact_engine_api::{Contact, ContactEdge, TextSelection};

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// The handler of this event, and its record. A press that the system or the app ended is a
    /// `pointerup` where nothing hears `pointercancel`.
    pub(super) fn contact_event(
        &self,
        node: u32,
        contact: &Contact,
    ) -> Option<(SlotId, EventKind, Value)> {
        let (session, id) = self.mounted_node(node)?;
        let reader = session.reader();
        let edge = contact.edge;
        if !edge.ends() && (self.view.slot_disabled(&reader, id) || self.slot_inert(&reader, id)) {
            return None;
        }
        let kinds: &[EventKind] = match edge {
            ContactEdge::Down => &[EventKind::Pointerdown],
            ContactEdge::Move | ContactEdge::Over => &[EventKind::Pointermove],
            ContactEdge::Up => &[EventKind::Pointerup],
            ContactEdge::Cancel => &[EventKind::Pointercancel, EventKind::Pointerup],
        };
        let kind = *kinds.iter().find(|k| session.handler(id, **k).is_some())?;
        let held = matches!(edge, ContactEdge::Down | ContactEdge::Move);
        // A move changes no button (https://www.w3.org/TR/pointerevents3/#the-button-property).
        let button = if kind == EventKind::Pointermove {
            -1.
        } else {
            0.
        };
        let offset = Self::release_offset(&self.view, session, node, contact.at);
        let record = pointer_record(
            (["mouse", "touch", "pen"][contact.pointer as usize], 1.),
            offset,
            contact.at.client.map(f64::from),
            button,
            f64::from(u8::from(held)),
            contact.pressure.into(),
            contact.at.modifiers,
            session.pointer_facts(
                || self.contact_target(node, id, contact),
                contact.moved.map(f64::from),
                offset,
                contact.at.modifiers,
            ),
        );
        Some((id, kind, record))
    }

    /// The innermost element under a contact, also where the pointer left `node`. `None` is a
    /// point outside the page.
    fn contact_target(&self, node: u32, id: SlotId, contact: &Contact) -> Option<SlotId> {
        let Some(aim) = contact.aim else {
            return Some(id);
        };
        let session = self.session.as_ref()?;
        let (from, at) = self.contact_place(node, aim.map(f64::from), contact)?;
        Self::event_target(&self.view, session, from, at)
    }

    /// The element to search for the target of a contact, and the point in its border box.
    /// Without a point, the element is the target.
    fn contact_place(
        &self,
        node: u32,
        aim: [f64; 2],
        contact: &Contact,
    ) -> Option<(u32, Option<[f64; 2]>)> {
        let session = self.session.as_ref()?;
        let (scene, reader) = (self.view.scene.snapshot(), session.reader());
        let slot = |node| self.view.numbers.resolve(&reader, node);
        let covers = |node: u32, [x, y]: [f64; 2]| {
            scene.item(node).is_some_and(|item| {
                let [width, height] = [item.node.width, item.node.height].map(f64::from);
                (0.0..width).contains(&x) && (0.0..height).contains(&y)
            })
        };
        let around = || std::iter::successors(scene.parent(node), |&n| scene.parent(n));
        let modal = |n: &u32| {
            let row = slot(*n).and_then(|s| reader.get(s));
            row.is_some_and(|row| controls::is_dialog(&row.properties))
        };
        // The host places a dialog. Outside it is its backdrop.
        if let Some(dialog) = around().find(modal) {
            return Some(if covers(node, aim) {
                (node, Some(aim))
            } else {
                (dialog, None)
            });
        }
        // The pointer in the border box of an element around this one.
        let within = |node: u32| {
            let travel =
                |port| slot(port).map_or([0.; 2], |s| Self::travel(session, &self.view.numbers, s));
            let [x, y] = scene.press_offset(node, contact.at.client.map(f64::from), travel)?;
            let [left, top] = scene.padding_edge(node);
            Some([x + left, y + top])
        };
        let scrolls = |n: &u32| {
            let item = scene.item(*n);
            item.is_some_and(|i| i.node.flags & exact_scene::flag::SCROLLS != 0)
        };
        // A scroller can hide the part of the element under the pointer.
        let shown = |n| within(n).is_none_or(|at| covers(n, at));
        if covers(node, aim) && around().filter(scrolls).all(shown) {
            return Some((node, Some(aim)));
        }
        let page = around().last().unwrap_or(node);
        let at = within(page).filter(|at| covers(page, *at))?;
        Some((page, Some(at)))
    }

    /// Tell an element of the shown scene about the pointer.
    pub fn contact(&mut self, node: u32, contact: &Contact) -> Result<bool, String> {
        let event = self.contact_event(node, contact);
        self.tell_shown(event)
    }

    /// The `selectionchange` handler of a paragraph, and its `Selection`.
    pub(super) fn selection_event(
        &self,
        node: u32,
        selection: &TextSelection,
    ) -> Option<(SlotId, EventKind, Value)> {
        let (session, id) = self.mounted_node(node)?;
        let kind = EventKind::Selectionchange;
        session.handler(id, kind)?;
        let start = f64::from(selection.start);
        let length = selection.text.encode_utf16().count() as f64;
        let lines = selection.lines.iter();
        let lines = lines.map(|line| exact_core_plan::geometry_record(Some(line.map(f64::from))));
        let record = Value::record(vec![
            Value::str(&selection.text),
            Value::Number(start),
            Value::Number(start + length),
            Value::list(lines.collect()),
        ]);
        Some((id, kind, record))
    }

    /// Tell a paragraph of the shown scene what is selected in it.
    pub fn select_text(&mut self, node: u32, selection: &TextSelection) -> Result<bool, String> {
        let event = self.selection_event(node, selection);
        self.tell_shown(event)
    }

    fn tell_shown(&mut self, event: Option<(SlotId, EventKind, Value)>) -> Result<bool, String> {
        let Some((id, kind, record)) = event else {
            return Ok(false);
        };
        let sample = self.sample_turn_clock();
        let session = self.session.as_mut().expect("mounted target");
        let changed = session
            .dispatch_at_args(id, kind, &[record], sample)
            .map_err(|e| format!("{kind:?} dispatch failed: {e:?}"))?;
        #[cfg(not(exact_native))]
        self.after_companion_event(&changed);
        #[cfg(exact_native)]
        {
            let windows = self.project_changes(&changed, false);
            self.apply_changes(windows);
        }
        Ok(true)
    }
}
