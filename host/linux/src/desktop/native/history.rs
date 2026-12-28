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
#[cfg(feature = "commands")]
pub(super) fn commit(text: &Text, [a, z]: [i32; 2], value: &str) -> bool {
    if !available(text) {
        return false;
    }
    let Some(context) = scroll::input_context(text.upcast_ref()) else {
        return false;
    };
    if !context.preedit_string().0.is_empty() {
        return true;
    }
    let live = text
        .selection_bounds()
        .unwrap_or_else(|| (text.position(), text.position()));
    let matching = live == (a, z);
    // An explicit insertion consumes no following character, even when
    // the keyboard would overtype it.
    let overwrite = text.is_overwrite_mode() && (a == z || !matching);
    if overwrite {
        text.set_overwrite_mode(false);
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
    if overwrite {
        text.set_overwrite_mode(true);
    }
    true
}

/// A `format` in the history of a text area. GTK restores the text of a step, not its selection.
#[cfg(feature = "commands")]
pub(super) struct Format {
    /// The byte at which the text changed.
    pub at: usize,
    /// The text there before and after.
    pub texts: [String; 2],
    /// The anchor and the caret before and after.
    pub ends: [[i32; 2]; 2],
}

#[cfg(feature = "commands")]
impl Format {
    /// The ends to select if Undo or Redo of this step turned `from` into `to`.
    fn ends(&self, undo: bool, from: &str, to: &str) -> Option<[i32; 2]> {
        let [then, now] = if undo { [1, 0] } else { [0, 1] };
        let (head, tail) = from.split_at_checked(self.at)?;
        let rest = tail.strip_prefix(self.texts[then].as_str())?;
        let same = to
            .strip_prefix(head)?
            .strip_prefix(self.texts[now].as_str())?
            == rest;
        same.then_some(self.ends[now])
    }
}

pub(super) fn composing(edit: &FieldEdit) -> bool {
    edit.marked.get() || edit.settling.get()
}

pub(super) fn invalidate(edit: &FieldEdit) -> u64 {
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
            watch_selection(&text, edit);
            shortcuts(text.upcast_ref(), edit, &native.applying);
        }
    } else if let Some(view) = editor(&native.widget) {
        shortcuts(view.upcast_ref(), edit, &native.applying);
        for name in ["undo", "redo"] {
            group(&view, name, edit, &native.applying);
        }
    }
}

fn watch_selection(text: &Text, edit: &Rc<FieldEdit>) {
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
}

// A virtual keyboard may send lowercase z with the Shift modifier.
fn shortcuts(widget: &Widget, edit: &Rc<FieldEdit>, applying: &Rc<Cell<bool>>) {
    use gdk::{Key, ModifierType as M};
    let keys = gtk4::EventControllerKey::new();
    keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let weak = Rc::downgrade(edit);
    let applying = applying.clone();
    keys.connect_key_pressed(move |controller, key, _, state| {
        let mods = state & gtk4::accelerator_get_default_mod_mask();
        let action = match key.to_lower() {
            Key::z if mods == M::CONTROL_MASK => "text.undo",
            Key::z if mods == M::CONTROL_MASK | M::SHIFT_MASK => "text.redo",
            Key::y if mods == M::CONTROL_MASK => "text.redo",
            _ => return glib::Propagation::Proceed,
        };
        let Some(edit) = weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        if applying.get() || composing(&edit) {
            return glib::Propagation::Proceed;
        }
        let widget = controller.widget().unwrap();
        if let Some(view) = widget.downcast_ref::<TextView>() {
            if !view.is_focus() || !view.is_editable() {
                return glib::Propagation::Proceed;
            }
            return view.activate_action(action, None).is_ok().into();
        }
        let text = widget.downcast::<Text>().unwrap();
        if !available(&text) {
            return glib::Propagation::Proceed;
        }
        let before = text.text();
        applying.set(true);
        let result = text.activate_action(action, None);
        applying.set(false);
        let after = text.text();
        if after != before {
            edit.publish(after.into());
            selection(&text, &edit);
        }
        result.is_ok().into()
    });
    widget.add_controller(keys);
}

fn group(view: &TextView, signal: &str, edit: &Rc<FieldEdit>, applying: &Rc<Cell<bool>>) {
    let buffer = view.buffer();
    let before = Rc::new(RefCell::new(None));
    let old = before.clone();
    let guard = applying.clone();
    let source = |values: &[glib::Value]| {
        let buffer = values[0].get::<TextBuffer>().unwrap();
        let (a, z) = buffer.bounds();
        buffer.text(&a, &z, true)
    };
    // On X11 the buffer hears late that the step gave up the primary selection, and drops the
    // range selected since. It keeps the primary selection apart from the step.
    #[cfg(feature = "commands")]
    let held = Rc::new(RefCell::new(None));
    #[cfg(feature = "commands")]
    let (apart, weak_view, weak) = (held.clone(), view.downgrade(), Rc::downgrade(edit));
    buffer.connect_local(signal, false, move |values| {
        if !guard.replace(true) {
            old.replace(Some(source(values)));
            #[cfg(feature = "commands")]
            if let (Some(view), Some(edit)) = (weak_view.upgrade(), weak.upgrade()) {
                if view.is_realized() && !edit.apart.get() {
                    let primary = view.primary_clipboard();
                    view.buffer().remove_selection_clipboard(&primary);
                    apart.replace(Some(primary));
                }
            }
        }
        None
    });
    let weak = Rc::downgrade(edit);
    let guard = applying.clone();
    #[cfg(feature = "commands")]
    let undo = signal == "undo";
    buffer.connect_local(signal, true, move |values| {
        if let Some(before) = before.take() {
            guard.set(false);
            let after = source(values);
            if before != after {
                if let Some(edit) = weak.upgrade() {
                    #[cfg(feature = "commands")]
                    {
                        let formats = edit.formats.borrow();
                        let mut found = formats.iter().rev();
                        if let Some([anchor, cursor]) =
                            found.find_map(|f| f.ends(undo, &before, &after))
                        {
                            let b = values[0].get::<TextBuffer>().unwrap();
                            b.select_range(&b.iter_at_offset(cursor), &b.iter_at_offset(anchor));
                        }
                    }
                    edit.publish(after.into());
                }
            }
            #[cfg(feature = "commands")]
            if let Some(primary) = held.take() {
                let b = values[0].get::<TextBuffer>().unwrap();
                b.add_selection_clipboard(&primary);
            }
        }
        None
    });
}
