//! Map authored input to the same typed message a local provider sends.
use super::*;
use contract::test_views::{Binding, View};
use exact_plan::ActionsId;

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
where
    Self: DataPath,
{
    fn view_fixture(&self, id: SlotId) -> Option<&View> {
        let views = self.inspect.dev.as_ref()?.views.as_ref()?;
        let props = self.session.as_ref()?.reader().get(id)?.properties;
        let set = props.carried()?;
        let tag = carried::column_text(set.as_ref(), PropId::NativeViewModuleName)?;
        tag.with_str(|name| views.get(name))
    }

    pub(super) fn view_name(&self, id: SlotId) -> Option<String> {
        let label = self.view_fixture(id)?.name.as_ref()?;
        let props = self.session.as_ref()?.reader().get(id)?.properties;
        let set = props.carried()?;
        let json = carried::column_text(set.as_ref(), PropId::NativeViewProps)?;
        let values = json.with_str(|s| serde_json::from_str::<Json>(s).ok())?;
        Some(values.get(label)?.as_str()?.to_owned())
    }

    pub(super) fn view_binding(&self, id: SlotId, kind: EventKind) -> Option<&Binding> {
        let view = self.view_fixture(id)?;
        match kind {
            EventKind::Press => view.tap.as_ref(),
            EventKind::Pointerdown => view.down.as_ref(),
            EventKind::Pointermove => view.movement.as_ref(),
            EventKind::Pointerup => view.up.as_ref(),
            _ => None,
        }
    }

    pub(super) fn view_handler(&self, id: SlotId, event: &str) -> Option<ActionsId> {
        let session = self.session.as_ref()?;
        let site = session.node_site(id)?;
        self.plan.node(site).handlers.iter().find_map(|index| {
            let handler = self.plan.handler(index);
            (self.plan.view_event_name(handler) == Some(event)).then_some(handler.action)
        })
    }

    pub(super) fn deliver_view_message(
        &mut self,
        id: SlotId,
        payload: Value,
        writes: &mut Vec<Write>,
    ) -> Verdict {
        // A raw message listener accepts any string and bypasses the typed decoder.
        let handler = self
            .session
            .as_ref()
            .and_then(|s| s.handler_row(id, EventKind::Message));
        if !handler.is_some_and(|row| self.plan.view_event_name(&row).is_some()) {
            self.log.refused.push((
                self.log.next_index(),
                refusal::Reason::Named("Bind the declared view event to a typed action."),
            ));
            return Verdict::CommitRefused;
        }
        self.deliver_action(id, EventKind::Message, Some(payload), writes)
    }

    pub(super) fn view_message(
        &self,
        id: SlotId,
        kind: EventKind,
        offset: Option<[f64; 2]>,
    ) -> Option<Value> {
        let binding = self.view_binding(id, kind)?;
        let mut wire = serde_json::json!({"exact:event": binding.event, "args": binding.args});
        if let Some(point) = offset {
            coordinates(&mut wire["args"], point);
        }
        Some(Value::str(&wire.to_string()))
    }
}

fn coordinates(value: &mut Json, point: [f64; 2]) {
    match value {
        Json::String(s) if s == "$x" => *value = point[0].into(),
        Json::String(s) if s == "$y" => *value = point[1].into(),
        Json::Array(items) => items.iter_mut().for_each(|v| coordinates(v, point)),
        Json::Object(fields) => fields.values_mut().for_each(|v| coordinates(v, point)),
        _ => {}
    }
}
