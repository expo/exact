//! GTK owns each editor's history. A single native Undo may delete and
//! then reinsert text, but the app must only observe the final value.
use super::*;
use gtk4::{gdk, Text, TextBuffer};

fn available(text: &Text) -> bool {
    text.is_visible()
        && text.enables_undo()
        && text.is_editable()
        && text.is_focus()
        && !matches!(
            text.input_purpose(),
            gtk4::InputPurpose::Password | gtk4::InputPurpose::Pin
        )
}

/// Outside a user action GtkEditable treats every write as irreversible.
/// The focused delegate groups a committed replacement just like typing.
pub(super) fn commit(text: &Text, [a, z]: [i32; 2], value: &str) -> bool {
    if !available(text) {
        return false;
    }
    let Some(context) = scroll::input_context(text.upcast_ref()) else {
        return false;
    };
    let live = text
        .selection_bounds()
        .unwrap_or_else(|| (text.position(), text.position()));
    let matching = live == (a, z);
    if text.is_overwrite_mode() && (a == z || !matching) {
        return false;
    }
    if !matching {
        text.set_position(a);
    }
    // Avoid selecting an explicit range just to delete it. Doing so
    // would expose unselected text through the primary clipboard.
    let remove = (!matching && a != z)
        .then(|| text.connect_insert_text(move |text, _, _| text.delete_text(a, z)));
    context.emit_by_name::<()>("commit", &[&value]);
    if let Some(id) = remove {
        text.disconnect(id);
    }
    true
}

fn composing(edit: &FieldEdit) -> bool {
    edit.marked.get() || edit.settling.get()
}

fn invalidate(edit: &FieldEdit) -> u64 {
    let next = edit.selection.get().wrapping_add(1);
    edit.selection.set(next);
    next
}

// X11 can deliver the loss of PRIMARY for the deleted range after the
// same entry has selected its replacement. A new gesture, owner or edit
// always takes precedence over that one pending selection.
pub(super) fn selection(text: &Text, edit: &Rc<FieldEdit>) {
    let version = invalidate(edit);
    if text.selection_bounds().is_none()
        || !text.display().backend().is_x11()
        || !text.has_focus()
        || !available(text)
    {
        return;
    }
    let focus = edit.focus_serial.get();
    let sent = edit.sent.get();
    let ends = [text.selection_bound(), text.position()];
    let weak = Rc::downgrade(edit);
    let widget = text.downgrade();
    glib::idle_add_local_once(move || {
        let (Some(edit), Some(text)) = (weak.upgrade(), widget.upgrade()) else {
            return;
        };
        if edit.selection.get() == version
            && edit.focus_serial.get() == focus
            && edit.sent.get() == sent
            && !composing(&edit)
            && text.has_focus()
            && text.is_mapped()
            && available(&text)
            && text.selection_bounds().is_none()
            && ends.contains(&text.position())
            && text.primary_clipboard().formats().mime_types().is_empty()
        {
            text.select_region(ends[0], ends[1]);
        }
    });
}

pub(super) fn watch(native: &Native, edit: &Rc<FieldEdit>) {
    if let Some(entry) = native.widget.downcast_ref::<Entry>() {
        if let Some(text) = entry.delegate().and_downcast::<Text>() {
            shortcuts(&text, edit, &native.applying);
        }
    } else if let Some(view) = editor(&native.widget) {
        for name in ["undo", "redo"] {
            group(&view.buffer(), name, edit, &native.applying);
        }
    }
}

fn shortcuts(text: &Text, edit: &Rc<FieldEdit>, applying: &Rc<Cell<bool>>) {
    use gdk::{Key, ModifierType as M};
    let weak = Rc::downgrade(edit);
    let events = gtk4::EventControllerLegacy::new();
    events.set_propagation_phase(gtk4::PropagationPhase::Capture);
    events.connect_event(move |_, event| {
        if matches!(
            event.event_type(),
            gdk::EventType::ButtonPress | gdk::EventType::TouchBegin | gdk::EventType::KeyPress
        ) {
            if let Some(edit) = weak.upgrade() {
                invalidate(&edit);
            }
        }
        glib::Propagation::Proceed
    });
    text.add_controller(events);
    let keys = gtk4::ShortcutController::new();
    keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
    for (key, mods, action) in [
        (Key::z, M::CONTROL_MASK, "text.undo"),
        (Key::z, M::CONTROL_MASK | M::SHIFT_MASK, "text.redo"),
        (Key::y, M::CONTROL_MASK, "text.redo"),
    ] {
        let edit = Rc::downgrade(edit);
        let applying = applying.clone();
        keys.add_shortcut(gtk4::Shortcut::new(
            Some(gtk4::KeyvalTrigger::new(key, mods)),
            Some(gtk4::CallbackAction::new(move |widget, _| {
                let Some(edit) = edit.upgrade() else {
                    return glib::Propagation::Proceed;
                };
                let text = widget.downcast_ref::<Text>().unwrap();
                if !available(text) || applying.get() || composing(&edit) {
                    return glib::Propagation::Proceed;
                }
                let before = text.text();
                applying.set(true);
                let result = text.activate_action(action, None);
                applying.set(false);
                let after = text.text();
                if after != before {
                    edit.publish(after.into());
                    selection(text, &edit);
                }
                result.is_ok().into()
            })),
        ));
    }
    text.add_controller(keys);
}

fn group(buffer: &TextBuffer, signal: &str, edit: &Rc<FieldEdit>, applying: &Rc<Cell<bool>>) {
    let before = Rc::new(RefCell::new(None));
    let old = before.clone();
    let guard = applying.clone();
    let source = |values: &[glib::Value]| {
        let buffer = values[0].get::<TextBuffer>().unwrap();
        let (a, z) = buffer.bounds();
        buffer.text(&a, &z, true)
    };
    buffer.connect_local(signal, false, move |values| {
        if !guard.replace(true) {
            old.replace(Some(source(values)));
        }
        None
    });
    let weak = Rc::downgrade(edit);
    let guard = applying.clone();
    buffer.connect_local(signal, true, move |values| {
        if let Some(before) = before.take() {
            guard.set(false);
            let after = source(values);
            if before != after {
                if let Some(edit) = weak.upgrade() {
                    edit.publish(after.into());
                }
            }
        }
        None
    });
}
