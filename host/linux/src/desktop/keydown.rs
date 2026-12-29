//! A key waits for the app's decision off the GTK call stack.
use super::*;
use futures_channel::oneshot;
use glib::Propagation::{Proceed, Stop};
use std::collections::HashSet;

pub(super) struct Stroke {
    pub name: String,
    pub held: crate::Held,
    pub repeat: bool,
    pub locks: u8,
}

pub(super) fn watch(state: &WindowState) -> Rc<Cell<u64>> {
    let window = &state.window;
    let editors = state.editors.clone();
    let input = state.input.clone();
    let visit = Rc::new(Cell::new(0));
    let current = visit.clone();
    let owner = window.downgrade();
    let focus = Rc::new(Cell::new(0_u64));
    let serial = focus.clone();
    let changed = move |_: &Window| serial.set(serial.get() + 1);
    window.connect_focus_widget_notify(changed.clone());
    let target = move || {
        let window = owner.upgrade().filter(|w| w.is_active())?;
        let (node, generation) = native::focused_node(&window)?;
        let target = Target {
            visit: current.get(),
            node,
            generation,
        };
        Some((target, focus.get()))
    };
    let keys = gtk4::EventControllerLegacy::new();
    keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let (send, mut events) = unbounded();
    let down = Rc::new(RefCell::new(HashSet::new()));
    let held = down.clone();
    let passing = Rc::new(Cell::new(false));
    let replay = passing.clone();
    let focused = target.clone();
    window.connect_is_active_notify(move |window| {
        changed(window);
        held.borrow_mut().clear();
    });
    let weak = window.downgrade();
    keys.connect_event(move |_, event| {
        let Some(key) = event
            .downcast_ref::<gdk::KeyEvent>()
            .filter(|_| !passing.get())
        else {
            return Proceed;
        };
        let Some(t) = focused() else { return Proceed };
        let stroke = if event.event_type() == gdk::EventType::KeyPress {
            let Some(window) = weak.upgrade() else {
                return Proceed;
            };
            let field = gtk4::prelude::GtkWindowExt::focus(&window).and_downcast::<gtk4::Text>();
            if editors.composing(&window)
                || field.is_some_and(|f| f.input_purpose() == gtk4::InputPurpose::Password)
            {
                return Proceed;
            }
            let Some(name) = name(key.keyval()) else {
                return Proceed;
            };
            Some(Stroke {
                name,
                held: native::aim::held(event),
                repeat: !down.borrow_mut().insert(key.keycode()),
                locks: native::aim::locks(event),
            })
        } else if down.borrow_mut().remove(&key.keycode()) {
            None
        } else {
            return Proceed;
        };
        let _ = send.unbounded_send((t, event.clone(), stroke));
        Stop
    });
    // Window shortcuts such as Escape in full screen keep priority.
    state.layers.root.add_controller(keys);
    // A release must not overtake its press. Run GTK's default before offering the
    // next press to the worker so a field's edit reaches the app first.
    glib::spawn_future_local(async move {
        while let Some((owner, event, stroke)) = events.next().await {
            if target() != Some(owner) {
                continue;
            }
            if let Some(stroke) = stroke {
                let (answer, prevented) = oneshot::channel();
                if input.send(Action::Key(owner.0, stroke, answer)).is_err() {
                    break;
                }
                if prevented.await != Ok(false) || target() != Some(owner) {
                    continue;
                }
            }
            if let Some(surface) = event.surface() {
                replay.set(true);
                // GdkSurface::event takes a G_TYPE_POINTER borrowed for the signal.
                let pointer = event.as_ptr().cast::<std::ffi::c_void>();
                surface.emit_by_name::<bool>("event", &[&pointer]);
                replay.set(false);
            }
        }
    });
    visit
}

fn name(key: gdk::Key) -> Option<String> {
    use gdk::Key as K;
    match key {
        K::Escape => Some("Escape".into()),
        K::Insert | K::KP_Insert => Some("Insert".into()),
        K::Menu => Some("ContextMenu".into()),
        _ if (K::F1..=K::F35).contains(&key) => key.name().map(|s| s.to_string()),
        _ => editing_name(key),
    }
}

pub(super) fn editing_name(key: gdk::Key) -> Option<String> {
    use gdk::Key as K;
    let name = match key {
        K::Return | K::KP_Enter => "Enter",
        K::BackSpace => "Backspace",
        K::Delete | K::KP_Delete => "Delete",
        K::Tab | K::ISO_Left_Tab => "Tab",
        K::Up | K::KP_Up => "ArrowUp",
        K::Down | K::KP_Down => "ArrowDown",
        K::Left | K::KP_Left => "ArrowLeft",
        K::Right | K::KP_Right => "ArrowRight",
        K::Home | K::KP_Home => "Home",
        K::End | K::KP_End => "End",
        K::Page_Up | K::KP_Page_Up => "PageUp",
        K::Page_Down | K::KP_Page_Down => "PageDown",
        _ => {
            return key
                .to_unicode()
                .filter(|c| !c.is_control())
                .map(|c| c.to_string())
        }
    };
    Some(name.into())
}

#[cfg(all(test, feature = "context-menus"))]
#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn a_tab_stop_and_its_editor_share_keys() {
    use layers::tests::{in_window, Hand};
    let source = include_str!("../../tests/desktop/keys.contract");
    let name = "keydown::a_tab_stop_and_its_editor_share_keys";
    in_window(name, contract::compile(source).unwrap(), async {
        let hand = Hand::opened("Before").await;
        hand.click("1", "Before").await;
        hand.focused("Before").await;
        hand.key("Tab").await;
        hand.focused("Mailbox").await;
        hand.key("j").await;
        hand.shows("Keys j").await;
        hand.key("Page_Down").await;
        hand.shows("Keys jP").await;
        hand.key("Tab").await;
        hand.focused("seed").await;
        hand.key("End").await;
        hand.key("ctrl+a").await;
        hand.key("j").await;
        hand.shows("Keys jPj").await;
        hand.key("x").await;
        hand.shows("Draft x").await;
        hand.shows("Keys jPj").await;
        hand.0.close();
    });
}
