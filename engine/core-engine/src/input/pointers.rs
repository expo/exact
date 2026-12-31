//! The pointer that an event reports, and the hover of a native element.
use super::*;

#[cfg(exact_native)]
impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    pub(super) fn dispatch_hover(
        &mut self,
        #[cfg_attr(
            not(any(exact_host_appkit, all(exact_android_canvas, exact_pointer_events))),
            allow(unused_variables)
        )]
        target: Target,
        id: SlotId,
        kind: exact_scene::NativeEvent,
        value: &str,
        writes: &mut Vec<Write>,
    ) -> Verdict {
        use exact_scene::NativeEvent;
        let event_kind = EventKind::Hover;
        let entered = kind == NativeEvent::HoverEnter;
        #[cfg(any(
            exact_host_appkit,
            exact_hover_pointer,
            all(exact_android_canvas, exact_pointer_events),
            test
        ))]
        let value = if cfg!(any(exact_hover_pointer, exact_android_canvas))
            || exact_core_plan::EVENT_FACTS
        {
            #[cfg(not(exact_android_canvas))]
            let (bounds, pointer) = value
                .split_once('|')
                .map_or((value, None), |(bounds, pointer)| (bounds, Some(pointer)));
            #[cfg(exact_android_canvas)]
            let bounds = value;
            let session = self.session.as_ref().expect("mounted target");
            if session
                .handler_row(id, event_kind)
                .is_some_and(|h| self.plan.hover_pointer(&h))
            {
                #[cfg(exact_android_canvas)]
                let args = self.gesture_args(
                    target,
                    kind,
                    value,
                    self.view.scene.snapshot().padding_edge(target.node),
                );
                #[cfg(all(exact_host_appkit, not(exact_android_canvas)))]
                let args = pointer.and_then(|sample| {
                    self.gesture_args(target, NativeEvent::PointerMove, sample, [0.; 2])
                });
                #[cfg(not(any(exact_host_appkit, exact_android_canvas)))]
                let args = {
                    // A cancelled recognizer has no place. A real exit can be outside the box.
                    let sample = pointer
                        .or_else(|| (!entered && value.is_empty()).then_some("0,0,0,0,0,0,0"));
                    sample.and_then(|sample| self.hover_pointer_args(id, kind, sample))
                };
                let Some(mut args) = args else {
                    return Verdict::AppRefused;
                };
                args.insert(0, Value::Bool(entered));
                return self.deliver_action_args(id, event_kind, &args, writes);
            }
            bounds
        } else {
            value
        };
        match gesture_commit::hover_args(entered, value) {
            Some(args) => self.deliver_action_args(id, event_kind, &args, writes),
            None => Verdict::AppRefused,
        }
    }
}

#[cfg(any(
    exact_engine_development,
    not(any(exact_core_no_std, target_os = "android", target_os = "ios")),
    all(
        exact_native,
        any(
            exact_host_appkit,
            exact_context_events,
            exact_pointer_events,
            exact_hover_pointer,
            test
        )
    )
))]
pub(crate) fn pointer_record(
    (pointer, id): (&str, f64),
    [x, y]: [f64; 2],
    [client_x, client_y]: [f64; 2],
    button: f64,
    buttons: f64,
    pressure: f64,
    flags: u8,
    optional: impl IntoIterator<Item = Value>,
) -> Value {
    // PointerEvent fields follow the Contract declaration order.
    let mut fields = Vec::with_capacity(13);
    fields.extend([x, y, button, buttons, pressure].map(Value::Number));
    fields.push(Value::str(pointer));
    fields.extend([id, client_x, client_y].map(Value::Number));
    fields.extend([1, 2, 4, 8].map(|mask| Value::Bool(flags & mask != 0)));
    fields.extend(optional);
    Value::record(fields)
}
