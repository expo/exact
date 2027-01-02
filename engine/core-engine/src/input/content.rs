//! Loads, failures and messages of pictures, pages and app surfaces.
use super::*;

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    pub(super) fn dispatch_content(
        &mut self,
        target: Target,
        kind: exact_scene::NativeEvent,
        event_kind: EventKind,
        value: &str,
        writes: &mut Vec<Write>,
    ) -> Verdict {
        use exact_scene::NativeEvent;
        let session = self.session.as_ref().expect("mounted target");
        let Some(id) = self.live_native_slot(target, true) else {
            return Verdict::Dropped;
        };
        // Field Return goes through submit_field. A native view
        // supplies its own Submit. Only an image and an app's surface can fail.
        let (node, image) = match self.view.sites.site(session.core(), id) {
            Some((k, n)) => (Some(k), n.node_type == NodeType::Image as u8),
            None => (None, false),
        };
        #[cfg(exact_android_frames)]
        if node == Some(Kind::WebView) && self.stale_document(kind, target, value) {
            return Verdict::Dropped;
        }
        // An earlier timer can change the source or close a dialog in this turn.
        #[cfg(exact_android_image_events)]
        if image
            && matches!(kind, NativeEvent::Load | NativeEvent::ImageError)
            && self.image_scene_pending()
        {
            return Verdict::Dropped;
        }
        let surface = exact_core_plan::SURFACES && node == Some(Kind::Canvas);
        if (kind == NativeEvent::ImageError && !image && !surface)
            || node == Some(Kind::Field)
            || (kind == NativeEvent::Submit && node != Some(Kind::NativeView))
        {
            return Verdict::Dropped;
        }
        if session.handler(id, event_kind).is_none() {
            return Verdict::Accepted;
        }
        let payload = match event_kind {
            EventKind::Message => Some(Value::str(value)),
            EventKind::Error if surface => Some(Value::str(value)),
            EventKind::Error => Some(Value::str("error")),
            #[cfg(all(exact_load_sizes, not(exact_core_no_std)))]
            EventKind::Load if image => self.load_size(target.node, value),
            _ => None,
        };
        self.deliver_action(id, event_kind, payload, writes)
    }
}
