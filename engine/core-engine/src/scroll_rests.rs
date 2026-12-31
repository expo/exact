//! What a host says of a scroller that came to rest.
use super::*;

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// The `SnapEvent` of the elements on the block and on the inline axis.
    pub(crate) fn snap_event(&self, snapped: [Option<SlotId>; 2]) -> Value {
        let target = |slot| self.snap_target(slot?);
        let snapped = snapped.map(target);
        Value::record(snapped.map(|t| t.map_or(Value::NONE, Value::some)).into())
    }

    /// The element's authored `id` and the key of the innermost loop row around it.
    fn snap_target(&self, slot: SlotId) -> Option<Value> {
        let core = self.session.as_ref()?.core();
        let row = core.reader().get(slot)?;
        let id = row.properties.owned(StringProperty::Id).ok()?;
        let key = exact_core_plan::paint::loop_key(core, slot);
        Some(Value::record(vec![
            Value::str(id.as_deref().unwrap_or("")),
            key.map_or(Value::NONE, |key| Value::some(Value::str(key))),
        ]))
    }
}

/// For a host that scrolls its content itself, in the engine's process.
#[cfg(feature = "scroll-rests")]
impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// Whether this element has an action for `event`.
    pub fn node_hears(&self, node: u32, event: EventKind) -> bool {
        let mounted = self.mounted_node(node);
        mounted.is_some_and(|(session, id)| session.handler(id, event).is_some())
    }

    /// Whether something covers this scroller or makes it inert, so that it tells no `scroll`.
    pub fn drops_scroll(&self, node: u32) -> bool {
        let mounted = self.mounted_node(node);
        mounted.is_some_and(|(_, id)| self.covers(id, node))
    }

    /// A scroller came to rest on other elements: the one on the block axis and the one on the
    /// inline axis.
    pub fn terminal_snapped(&mut self, node: u32, snapped: [Option<u32>; 2]) -> Result<(), String> {
        let slot = |element: Option<u32>| Some(self.mounted_node(element?)?.1);
        let event = self.snap_event(snapped.map(slot));
        self.companion_event(node, EventKind::Scrollsnapchange, Some(event))
    }

    pub fn terminal_scrollend(&mut self, node: u32) -> Result<(), String> {
        self.companion_event(node, EventKind::Scrollend, None)
    }
}
