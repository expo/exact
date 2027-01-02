//! The mouse, the fingers, the wheel and the keys of a canvas that a surface draws.
use super::{
    thread::{Inbox, Input, Key, Point, HOVER},
    Live, View,
};
use crate::keymap::Value;
use gtk4::{gdk, glib, graphene, prelude::*, subclass::prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

pub(super) const DOWN: u8 = 0;
const MOVE: u8 = 1;
pub(super) const UP: u8 = 2;
pub(super) const CANCEL: u8 = 3;
const LEAVE: u8 = 5;
/// A wheel with steps has no phase.
const STEP: u8 = 255;
/// What points, in the flags of a [`Point`]. The mouse has neither.
const FINGER: u8 = 1 << 4;
const PEN: u8 = 2 << 4;

/// What stays down between two events.
#[derive(Default)]
pub(super) struct Held {
    /// A second button is not heard until the release of this one.
    button: Option<u32>,
    fingers: Vec<Option<gdk::EventSequence>>,
    /// Each key with the flag that it holds as a modifier.
    keys: Vec<(&'static str, u8)>,
    /// [`PEN`] while a pen moves the pointer.
    tool: u8,
    at: [f32; 2],
    hovers: bool,
    /// Whether the surface takes the scroll that goes on. None until its first step.
    scrolls: Option<bool>,
    pinched: f64,
}

#[cfg(feature = "surface-games")]
impl Held {
    /// Where the pointer was last, in the points of the canvas.
    pub(super) fn at(&self) -> [f32; 2] {
        self.at
    }
}

fn flags(state: gdk::ModifierType) -> u8 {
    use gdk::ModifierType as M;
    let held = [
        (M::SHIFT_MASK, 1),
        (M::CONTROL_MASK, 2),
        (M::ALT_MASK, 4),
        (M::SUPER_MASK | M::META_MASK, 8),
    ];
    let down = held.iter().filter(|(mask, _)| state.intersects(*mask));
    down.map(|(_, bit)| bit).sum()
}

/// The flag of a modifier key.
fn own(code: &str) -> u8 {
    match code {
        "ShiftLeft" | "ShiftRight" => 1,
        "ControlLeft" | "ControlRight" => 2,
        "AltLeft" | "AltRight" => 4,
        "MetaLeft" | "MetaRight" => 8,
        _ => 0,
    }
}

/// Joins an accent, or a sequence of the Compose key, with the character that ends it.
pub(super) struct Composer {
    context: gtk4::IMContextSimple,
    typed: Rc<Cell<Option<char>>>,
}
impl Default for Composer {
    fn default() -> Self {
        let context = gtk4::IMContextSimple::new();
        let typed = Rc::new(Cell::new(None));
        let to = typed.clone();
        // An accent and a character that do not join come together. The character is the last.
        context.connect_commit(move |_, text| to.set(text.chars().last()));
        Self { context, typed }
    }
}
impl Composer {
    /// The `KeyboardEvent.key` of a press. `name` is the one of its place on a US keyboard.
    fn value(
        &self,
        (code, name): (&str, &'static str),
        key: gdk::Key,
        chord: bool,
        event: Option<&gdk::Event>,
    ) -> Value {
        let composes = key == gdk::Key::Multi_key;
        if key == gdk::Key::ISO_Level3_Shift {
            return Value::Name("AltGraph");
        }
        let dead = key.name().is_some_and(|name| name.starts_with("dead_"));
        let typed = key.to_unicode().filter(|typed| !typed.is_control());
        let named = if crate::keymap::is_name(name) {
            Some(name)
        } else {
            let types = dead || typed.is_some();
            crate::keymap::unlocked(code).filter(|_| !types)
        };
        if let Some(name) = named.filter(|_| !composes) {
            if own(code) == 0 && !chord {
                self.context.reset();
            }
            return Value::Name(name);
        }
        // A chord leaves an accent to the next character that is typed.
        if let Some(event) = event.filter(|_| !chord) {
            self.typed.set(None);
            let took = self.context.filter_keypress(event);
            if let Some(typed) = self.typed.take() {
                return Value::Character(typed);
            }
            if took {
                return if composes {
                    Value::Name("Compose")
                } else {
                    Value::DEAD
                };
            }
        }
        if dead {
            return Value::DEAD;
        }
        typed.map_or(Value::Name(""), Value::Character)
    }
}

/// What becomes of a key that an input method hears first.
enum Heard {
    Taken,
    Character(char),
    Passed,
}

/// Writes the text of an input method into a canvas with `inputmode="text"`.
pub(super) struct Typing {
    pub(super) context: gtk4::IMMulticontext,
    inbox: Arc<Inbox>,
    /// The draft that the surface has.
    draft: RefCell<String>,
    /// Whether the input method took the draft back. Its text can still follow.
    ends: Cell<bool>,
    /// What a key alone committed while it is heard.
    pressed: RefCell<Option<String>>,
    focused: Cell<bool>,
}

impl Typing {
    pub(super) fn new(inbox: Arc<Inbox>) -> Rc<Self> {
        let typing = Rc::new(Self {
            context: gtk4::IMMulticontext::new(),
            inbox,
            draft: RefCell::default(),
            ends: Cell::default(),
            pressed: RefCell::default(),
            focused: Cell::default(),
        });
        let to = Rc::downgrade(&typing);
        typing.context.connect_commit(move |_, text| {
            if let Some(typing) = to.upgrade().filter(|typing| typing.focused.get()) {
                typing.commit(text);
            }
        });
        let to = Rc::downgrade(&typing);
        typing.context.connect_preedit_changed(move |context| {
            if let Some(typing) = to.upgrade().filter(|typing| typing.focused.get()) {
                typing.compose(&context.preedit_string().0);
            }
        });
        typing
    }

    fn commit(&self, text: &str) {
        self.ends.set(false);
        if self.draft.take().is_empty() {
            if let Some(pressed) = &mut *self.pressed.borrow_mut() {
                pressed.push_str(text);
                return;
            }
        }
        self.inbox.push(Input::Commit(text.into()));
    }

    fn compose(self: &Rc<Self>, text: &str) {
        if *self.draft.borrow() == text {
            self.ends.set(false);
        } else if text.is_empty() {
            self.ends.set(true);
            let typing = self.clone();
            glib::idle_add_local_once(move || typing.settle());
        } else {
            self.ends.set(false);
            if let Some(pressed) = &mut *self.pressed.borrow_mut() {
                if !pressed.is_empty() {
                    self.inbox.push(Input::Commit(std::mem::take(pressed)));
                }
            }
            self.draft.replace(text.into());
            self.inbox.push(Input::Draft(text.into()));
        }
    }

    /// Cancels a draft that no text followed.
    fn settle(&self) {
        if self.ends.take() {
            self.draft.take();
            self.inbox.push(Input::Commit(String::new()));
        }
    }

    /// A character that a key types alone stays a key, as without an input method.
    fn hear(&self, event: &gdk::Event) -> Heard {
        if !self.focused.get() {
            return Heard::Passed;
        }
        self.settle();
        self.pressed.replace(Some(String::new()));
        let took = self.context.filter_keypress(event);
        let text = self.pressed.take().unwrap_or_default();
        let mut letters = text.chars();
        match (letters.next(), letters.next()) {
            (Some(letter), None) => return Heard::Character(letter),
            (Some(_), Some(_)) => self.inbox.push(Input::Commit(text)),
            _ if !took => return Heard::Passed,
            _ => {}
        }
        Heard::Taken
    }

    fn attend(&self, view: &View) {
        if !self.focused.replace(true) {
            self.context.set_client_widget(Some(view));
            self.context.focus_in();
        }
    }

    fn leave(&self) {
        // The input method can commit its draft here, which the surface is to lose.
        if self.focused.replace(false) {
            self.context.reset();
            self.context.focus_out();
            self.context.set_client_widget(None::<&gtk4::Widget>);
            self.ends.set(!self.draft.borrow().is_empty());
            self.settle();
        }
    }
}

// The numbers of `MouseEvent.button`. GDK counts from 1 and keeps 4 to 7 for wheels.
fn number(button: u32) -> u8 {
    let number = if button > 7 { button - 5 } else { button - 1 };
    u8::try_from(number).unwrap_or(u8::MAX)
}

fn place(view: &View, event: &gdk::Event) -> Option<[f32; 2]> {
    let (x, y) = event.position()?;
    let native = view.native()?;
    let (left, top) = native.surface_transform();
    let at = graphene::Point::new((x - left) as f32, (y - top) as f32);
    let at = native.compute_point(view, &at)?;
    Some([at.x(), at.y()])
}

impl Live {
    /// Hands a point of the canvas to the surface, which counts from the first pixel of its picture.
    fn push(&self, mut point: Point) {
        if let Some(view) = self.view.upgrade() {
            let [x, y, ..] = view.imp().placed.get();
            point.at = [point.at[0] - x, point.at[1] - y];
        }
        self.inbox.push(Input::Point(point));
    }

    fn point(&self, phase: u8, contact: usize, button: u8, flags: u8, at: [f32; 2]) {
        self.push(Point {
            phase,
            contact: u8::try_from(contact).unwrap_or(u8::MAX),
            button,
            flags,
            at,
            ..Default::default()
        });
    }

    #[cfg(feature = "surface-games")]
    /// Passes on a button while the pointer is held, which has no place of its own then.
    pub(super) fn press_held(&self, phase: u8, button: u32) {
        let at = self.held.borrow().at;
        self.point(phase, 0, number(button), 0, at);
    }

    /// Cancels each contact.
    fn cancel(&self) {
        let (button, tool, fingers, at) = {
            let mut held = self.held.borrow_mut();
            let fingers = std::mem::take(&mut held.fingers);
            (held.button.take(), held.tool, fingers, held.at)
        };
        if let Some(button) = button {
            self.point(CANCEL, 0, number(button), tool, at);
        }
        for contact in (0..fingers.len()).filter(|&i| fingers[i].is_some()) {
            self.point(CANCEL, contact, 0, FINGER, at);
        }
    }

    fn release_keys(&self) {
        let keys = std::mem::take(&mut self.held.borrow_mut().keys);
        for (code, _) in keys {
            self.inbox.push(Input::Key(Key::up(code, 0)));
        }
        self.composer.context.reset();
        if let Some(typing) = self.typing() {
            typing.leave();
        }
    }

    fn typing(&self) -> Option<Rc<Typing>> {
        self.typing.borrow().clone()
    }

    /// Starts or ends the input method of the canvas.
    pub(super) fn types(&self, view: &View, types: bool) {
        if types == self.typing.borrow().is_some() {
            return;
        }
        if let Some(typing) = self.typing.take() {
            typing.leave();
        }
        if types {
            self.typing.replace(Some(Typing::new(self.inbox.clone())));
            if view.has_focus() {
                self.attend(view);
            }
        }
    }

    fn attend(&self, view: &View) {
        if let Some(typing) = self.typing() {
            typing.attend(view);
            self.place_caret();
        }
    }

    /// Shows the input method where its list goes: at the text cursor, or below a canvas that names
    /// none.
    pub(super) fn place_caret(&self) {
        let (Some(typing), Some(view)) = (self.typing(), self.view.upgrade()) else {
            return;
        };
        let [left, top, _, below] = view.imp().placed.get();
        let [x, y, height] = self.caret.get().unwrap_or([0., below, 0.]);
        let [x, y, height] = [x + left, y + top, height].map(|side| side.round() as i32);
        let place = gdk::Rectangle::new(x, y, 1, height);
        typing.context.set_cursor_location(&place);
    }

    pub(super) fn let_go(&self) {
        #[cfg(feature = "surface-games")]
        self.let_pointer_go();
        self.cancel();
        self.release_keys();
    }

    fn mouse(self: &Rc<Self>, view: &View, event: &gdk::Event) -> glib::Propagation {
        use gdk::EventType::{ButtonPress, ButtonRelease, GrabBroken, MotionNotify};
        use glib::Propagation::{Proceed, Stop};
        let kind = event.event_type();
        if kind == GrabBroken {
            self.cancel();
            return Proceed;
        }
        let Some(at) = place(view, event) else {
            return Proceed;
        };
        let pen = event.device().map(|device| device.source()) == Some(gdk::InputSource::Pen);
        let tool = if pen { PEN } else { 0 };
        self.held.borrow_mut().tool = tool;
        let flags = flags(event.modifier_state()) | tool;
        let button = event.downcast_ref::<gdk::ButtonEvent>().map(|e| e.button());
        let before = std::mem::replace(&mut self.held.borrow_mut().at, at);
        let held = self.held.borrow().button;
        match (kind, held) {
            (ButtonPress, None) => {
                let Some(button) = button.filter(|_| view.is_under(at)) else {
                    return Proceed;
                };
                view.grab_focus();
                self.held.borrow_mut().button = Some(button);
                self.point(DOWN, 0, number(button), flags, at);
                // A box around the canvas can open its menu.
                return if button == gdk::BUTTON_SECONDARY {
                    Proceed
                } else {
                    Stop
                };
            }
            (MotionNotify, Some(button)) => self.point(MOVE, 0, number(button), flags, at),
            (MotionNotify, None) if view.is_under(at) => {
                let hovered = std::mem::replace(&mut self.held.borrow_mut().hovers, true);
                // GTK repeats the last move after each new layout of the window.
                if !hovered || at != before {
                    self.point(HOVER, 0, 0, flags, at);
                }
            }
            (MotionNotify, None) => self.leave(),
            (ButtonRelease, Some(down)) if button == Some(down) => {
                self.held.borrow_mut().button = None;
                self.point(UP, 0, number(down), flags, at);
                if !view.contains(at[0].into(), at[1].into()) {
                    self.held.borrow_mut().hovers = true;
                    self.leave();
                } else if down == gdk::BUTTON_PRIMARY && !pen {
                    #[cfg(feature = "surface-games")]
                    self.take_pointer();
                }
            }
            _ => {}
        }
        Proceed
    }

    fn leave(&self) {
        let (at, tool, over) = {
            let mut held = self.held.borrow_mut();
            let over = held.button.is_none() && std::mem::take(&mut held.hovers);
            (held.at, held.tool, over)
        };
        if over {
            self.point(LEAVE, 0, 0, tool, at);
        }
    }

    fn finger(&self, view: &View, event: &gdk::Event) {
        use gdk::EventType::{TouchBegin, TouchEnd, TouchUpdate};
        let Some(at) = place(view, event) else {
            return;
        };
        let (kind, sequence) = (event.event_type(), Some(event.event_sequence()));
        let (contact, phase) = {
            let mut held = self.held.borrow_mut();
            held.at = at;
            let fingers = &mut held.fingers;
            if kind == TouchBegin {
                if !view.is_under(at) {
                    return;
                }
                let free = fingers.iter().position(Option::is_none);
                let contact = free.unwrap_or(fingers.len());
                if contact == fingers.len() {
                    fingers.push(None);
                }
                fingers[contact] = sequence;
                (contact, DOWN)
            } else {
                // A pinch has cancelled the fingers that made it.
                let Some(contact) = fingers.iter().position(|held| *held == sequence) else {
                    return;
                };
                if kind == TouchUpdate {
                    (contact, MOVE)
                } else {
                    fingers[contact] = None;
                    (contact, if kind == TouchEnd { UP } else { CANCEL })
                }
            }
        };
        if phase == DOWN {
            view.grab_focus();
        }
        let flags = flags(event.modifier_state()) | FINGER;
        self.point(phase, contact, 0, flags, at);
    }

    /// Whether `touch-action` leaves a scroll in this direction to the page.
    fn leaves(&self, dx: f64, dy: f64) -> bool {
        self.pans.get() & if dx.abs() > dy.abs() { 1 } else { 2 } != 0
    }

    fn wheel(&self, phase: u8, precise: bool, delta: [f32; 2], state: gdk::ModifierType) {
        let at = self.held.borrow().at;
        self.push(Point {
            kind: 1,
            phase,
            flags: flags(state) | u8::from(precise) << 4,
            at,
            delta,
            ..Default::default()
        });
    }

    fn scroll(
        &self,
        view: &View,
        unit: gdk::ScrollUnit,
        [dx, dy]: [f64; 2],
        state: gdk::ModifierType,
    ) -> glib::Propagation {
        if unit == gdk::ScrollUnit::Wheel {
            // Shift turns a wheel sideways, as in GTK's own scrollers.
            let turns = state.contains(gdk::ModifierType::SHIFT_MASK) && dx == 0.;
            let (dx, dy) = if turns { (dy, dx) } else { (dx, dy) };
            if self.leaves(dx, dy) {
                return glib::Propagation::Proceed;
            }
            // GTK's own scrollers turn a step into this many points.
            let step = f64::from(view.height().max(1)).powf(2. / 3.);
            let delta = [(dx * step) as f32, (dy * step) as f32];
            self.wheel(STEP, false, delta, state);
            return glib::Propagation::Stop;
        }
        let delta = [dx as f32, dy as f32];
        let first = self.held.borrow().scrolls.is_none();
        let leaves = self.leaves(dx, dy);
        let takes = *(self.held.borrow_mut().scrolls).get_or_insert(!leaves);
        if !takes {
            return glib::Propagation::Proceed;
        }
        self.wheel(if first { DOWN } else { MOVE }, true, delta, state);
        glib::Propagation::Stop
    }

    fn pinch(&self, phase: u8, scale: f64, at: Option<(f64, f64)>) {
        let step = {
            let mut held = self.held.borrow_mut();
            if let Some((x, y)) = at {
                held.at = [x as f32, y as f32];
            }
            let step = if phase == DOWN {
                1.
            } else {
                scale / held.pinched
            };
            held.pinched = scale;
            step as f32
        };
        let at = self.held.borrow().at;
        self.push(Point {
            kind: 2,
            phase,
            at,
            delta: [step, 0.],
            ..Default::default()
        });
    }

    fn press_key(
        &self,
        key: gdk::Key,
        keycode: u32,
        state: gdk::ModifierType,
        event: Option<&gdk::Event>,
    ) -> glib::Propagation {
        use gdk::ModifierType as M;
        #[cfg(feature = "surface-games")]
        if self.released_by(keycode) {
            return glib::Propagation::Stop;
        }
        let typing = self.typing();
        let heard = match (&typing, event) {
            (Some(typing), Some(event)) => typing.hear(event),
            _ => Heard::Passed,
        };
        if matches!(heard, Heard::Taken) {
            return glib::Propagation::Stop;
        }
        // X11 and Wayland number a key 8 above Linux.
        let place = keycode.checked_sub(8);
        let Some((code, name)) = place.and_then(|key| crate::keymap::key(key, false)) else {
            if let Heard::Character(letter) = heard {
                self.inbox.push(Input::Commit(letter.into()));
                return glib::Propagation::Stop;
            }
            return glib::Propagation::Proceed;
        };
        // The app's shortcuts and the desktop's stay in reach, and Ctrl+Tab moves the focus on.
        let chord = state.intersects(M::CONTROL_MASK | M::ALT_MASK | M::SUPER_MASK);
        let key = match heard {
            Heard::Character(letter) => Value::Character(letter),
            _ => {
                let event = event.filter(|_| typing.is_none());
                self.composer.value((code, name), key, chord, event)
            }
        };
        let own = if key == Value::Name(name) {
            own(code)
        } else {
            0
        };
        let mut held = self.held.borrow_mut();
        if !held.keys.iter().any(|(held, _)| *held == code) {
            held.keys.push((code, own));
        }
        drop(held);
        self.inbox.push(Input::Key(Key {
            code,
            key,
            // GDK tells of a modifier key only from the next event on.
            flags: flags(state) | own,
            down: true,
        }));
        let modifier = matches!(name, "Shift" | "Control" | "Alt" | "Meta");
        if modifier || chord {
            return glib::Propagation::Proceed;
        }
        glib::Propagation::Stop
    }

    fn release_key(&self, keycode: u32, state: gdk::ModifierType, event: Option<&gdk::Event>) {
        #[cfg(feature = "surface-games")]
        self.ends_release(keycode);
        if let (Some(typing), Some(event)) = (self.typing(), event) {
            typing.context.filter_keypress(event);
        }
        let key = keycode.checked_sub(8);
        let Some((code, _)) = key.and_then(|key| crate::keymap::key(key, false)) else {
            return;
        };
        let mut held = self.held.borrow_mut();
        let Some(place) = held.keys.iter().position(|(held, _)| *held == code) else {
            return;
        };
        let (_, own) = held.keys.remove(place);
        // The other key of a pair can still be down.
        let left = held.keys.iter().fold(0, |flags, (_, own)| flags | own);
        drop(held);
        let flags = flags(state) & (!own | left);
        self.inbox.push(Input::Key(Key::up(code, flags)));
    }
}

impl View {
    /// Whether the canvas itself, and no element inside it, is at this place.
    fn is_under(&self, [x, y]: [f32; 2]) -> bool {
        let found = self.pick(x.into(), y.into(), gtk4::PickFlags::DEFAULT);
        found.is_some_and(|found| found == *self.upcast_ref::<gtk4::Widget>())
    }
}

pub(super) fn listen(view: &View, live: &Rc<Live>) {
    let events = gtk4::EventControllerLegacy::new();
    let (weak, to) = (view.downgrade(), live.clone());
    events.connect_event(move |_, event| {
        use gdk::EventType::*;
        let Some(view) = weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        match event.event_type() {
            ButtonPress | ButtonRelease | MotionNotify | GrabBroken => to.mouse(&view, event),
            TouchBegin | TouchUpdate | TouchEnd | TouchCancel => {
                to.finger(&view, event);
                glib::Propagation::Proceed
            }
            _ => glib::Propagation::Proceed,
        }
    });
    view.add_controller(events);

    let motion = gtk4::EventControllerMotion::new();
    let to = live.clone();
    motion.connect_leave(move |_| to.leave());
    view.add_controller(motion);

    let scroll = gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::BOTH_AXES);
    let (weak, to) = (view.downgrade(), live.clone());
    scroll.connect_scroll(move |scroll, dx, dy| match weak.upgrade() {
        Some(view) => {
            if let Some(at) = scroll.current_event().and_then(|e| place(&view, &e)) {
                to.held.borrow_mut().at = at;
            }
            let state = scroll.current_event_state();
            to.scroll(&view, scroll.unit(), [dx, dy], state)
        }
        None => glib::Propagation::Proceed,
    });
    let to = live.clone();
    scroll.connect_scroll_begin(move |_| to.held.borrow_mut().scrolls = None);
    let to = live.clone();
    scroll.connect_scroll_end(move |scroll| {
        let took = to.held.borrow_mut().scrolls.take();
        if took == Some(true) {
            to.wheel(UP, true, [0.; 2], scroll.current_event_state());
        }
    });
    view.add_controller(scroll);

    // A finger that goes down here is the surface's, and no scroller around it takes it.
    let claim = gtk4::GestureClick::builder().touch_only(true).build();
    let to = live.clone();
    claim.connect_begin(move |claim, _| {
        if to.pans.get() == 0 {
            claim.set_state(gtk4::EventSequenceState::Claimed);
        }
    });
    let zoom = gtk4::GestureZoom::new();
    zoom.group_with(&claim);
    let to = live.clone();
    zoom.connect_begin(move |zoom, _| {
        to.cancel();
        to.pinch(DOWN, 1., zoom.bounding_box_center());
    });
    let to = live.clone();
    zoom.connect_scale_changed(move |zoom, scale| {
        to.pinch(MOVE, scale, zoom.bounding_box_center());
    });
    let to = live.clone();
    zoom.connect_end(move |_, _| {
        let scale = to.held.borrow().pinched;
        to.pinch(UP, scale, None);
    });
    view.add_controller(claim);
    view.add_controller(zoom);

    let keys = gtk4::EventControllerKey::new();
    let to = live.clone();
    keys.connect_key_pressed(move |keys, key, code, state| {
        to.press_key(key, code, state, keys.current_event().as_ref())
    });
    let to = live.clone();
    keys.connect_key_released(move |keys, _, code, state| {
        to.release_key(code, state, keys.current_event().as_ref());
    });
    let focus = gtk4::EventControllerFocus::new();
    let to = live.clone();
    focus.connect_leave(move |_| {
        #[cfg(feature = "surface-games")]
        to.let_pointer_go();
        to.release_keys();
    });
    let (weak, to) = (view.downgrade(), live.clone());
    focus.connect_enter(move |_| {
        if let Some(view) = weak.upgrade() {
            to.attend(&view);
        }
    });
    view.add_controller(keys);
    view.add_controller(focus);
}
