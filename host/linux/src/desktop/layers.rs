//! GTK projects the worker's menu stack into the window overlay. Native
//! scroll offsets are known only after GTK allocates each anchor.
use super::*;
#[cfg(feature = "context-menus")]
use crate::host::shortcut::Ask;
use exact_core_engine::terminal_menus::Binding;
#[cfg(feature = "context-menus")]
use exact_engine_api::{MenuRequest, PointerType};

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Command {
    binding: Binding,
    serial: u64,
}

impl Command {
    pub fn opens(&self) -> bool {
        !self.binding.hide
    }
    pub fn read(surface: &backend::Surface<'_>, node: u32) -> Option<Box<Self>> {
        let scene = surface.view.snapshot;
        let open = surface.view.menus.map_or(&[][..], |m| &m.stack);
        let binding = surface
            .view
            .companion
            .menu_binding(scene, node, open, |n| surface.nav.covered(scene, n))?;
        // An outside click can dismiss one menu and open its sibling.
        // Only an item inside a menu depends on that stack's lifetime.
        let serial = if binding.parent.is_some() {
            surface.view.menus?.serial
        } else {
            0
        };
        // A new caption keeps the button's widget and the presses that are on their way.
        let binding = binding.unnamed();
        Some(Box::new(Self { binding, serial }))
    }
}

#[derive(Default)]
pub(super) struct Stack {
    active: u64,
    serial: u64,
    bindings: Vec<Binding>,
    /// The boxes that the menus of `bindings` name.
    anchors: Vec<Option<Target>>,
    hint: Option<Binding>,
}

impl Stack {
    #[cfg(test)]
    pub fn shown(&self) -> (u64, u64) {
        (self.active, self.serial)
    }

    /// Whether this control is the root of the open hint.
    pub fn is_hint(&self, target: Target) -> bool {
        let root = self.hint.as_ref().map(|h| h.root);
        root.is_some_and(|r| (r.node, r.generation) == (target.node, target.generation))
    }

    pub fn read(surface: &backend::Surface<'_>, active: u64) -> Self {
        let Some(menus) = surface.view.menus else {
            return Self::default();
        };
        let anchor = |b: &Binding| {
            let node = surface.view.companion.anchor(b.root.node)?;
            Some(Target {
                visit: active,
                node,
                generation: surface.view.snapshot.item(node)?.node.generation,
            })
        };
        Self {
            active,
            serial: menus.serial,
            anchors: menus.stack.iter().map(anchor).collect(),
            bindings: menus.stack.clone(),
            hint: menus.hint.as_deref().cloned(),
        }
    }
}

/// Whether an element handles a pointer event.
pub(super) fn hears_pointer(meta: &exact_core_engine::TerminalNodeMeta) -> bool {
    #[cfg(feature = "commands")]
    return meta.pointer.any();
    #[cfg(not(feature = "commands"))]
    {
        let _ = meta;
        false
    }
}

/// Whether the `hover` action of an element takes a `PointerEvent`.
pub(super) fn crosses(meta: &exact_core_engine::TerminalNodeMeta) -> bool {
    #[cfg(feature = "commands")]
    return meta.pointer.crosses;
    #[cfg(not(feature = "commands"))]
    {
        let _ = meta;
        false
    }
}

/// Whether an element answers a secondary click.
pub(super) fn asks_context(meta: &exact_core_engine::TerminalNodeMeta) -> bool {
    #[cfg(feature = "context-menus")]
    return meta.pointer.menu || meta.context_popover.is_some();
    #[cfg(not(feature = "context-menus"))]
    {
        let _ = meta;
        false
    }
}

#[cfg(feature = "context-menus")]
const CONTEXT: &str = "context";

/// Hear what asks for the context menu of an element, or of the one around a fixed box.
#[cfg(feature = "context-menus")]
pub(super) fn watch_menus(widget: &Widget, target: Target, c: &Control, tx: &Sender<Action>) {
    let asks = asks_context(&c.meta);
    if asks {
        watch_context(widget, target, Some(widget), c.kind == Kind::Field, tx);
    }
    if let Some(owner) = c.around.as_ref().and_then(|around| around.context) {
        native::name_around(widget, owner);
        if !asks {
            watch_context(widget, owner, None, false, tx);
        }
    }
}

/// Ask for the context menu of `target` on a right click or a held finger over `widget`, and on the
/// Menu key and Shift+F10 in it. It hears them before GTK's labels, which would open a menu of their
/// own. `shown` is the widget of the target, or `None` for a fixed box that it does not hold.
#[cfg(feature = "context-menus")]
pub(super) fn watch_context(
    widget: &Widget,
    target: Target,
    shown: Option<&Widget>,
    field: bool,
    tx: &Sender<Action>,
) {
    let named = |w: &Widget, name: &str| {
        let all = w.observe_controllers();
        let mut all = all.iter::<glib::Object>().flatten();
        all.any(|c| {
            let c = c.downcast_ref::<gtk4::EventController>();
            c.and_then(|c| c.name()).as_deref() == Some(name)
        })
    };
    // The closest element that asks answers. A field inside it keeps its edit menu.
    let owns = move |owner: &Widget, from: Option<Widget>| {
        let edits = |w: &Widget| !field && (w.is::<gtk4::Text>() || w.is::<gtk4::TextView>());
        let mut path = std::iter::successors(from, |w| w.parent());
        let found = path.find(|w| w == owner || edits(w) || named(w, CONTEXT));
        found.as_ref() == Some(owner)
    };
    let watch = |controller: &gtk4::EventController| {
        controller.set_name(Some(CONTEXT));
        controller.set_propagation_phase(gtk4::PropagationPhase::Capture);
        widget.add_controller(controller.clone());
    };
    let shown = shown.map(|w| w.downgrade());
    let of = |widget: &Widget, target| native::named(widget.root()?.upcast_ref(), target);
    let shown = Rc::new(move |widget: &Widget| match &shown {
        Some(shown) => shown.upgrade(),
        None => of(widget, target),
    });
    let tx = tx.clone();
    let holds = shown.clone();
    let send = Rc::new(move |widget: &Widget, anchor, request, text| {
        let shown = holds(widget);
        let corner = |w: &Widget| native::aim::bounds(w).map(|b| [b.x(), b.y()]);
        let own = shown.iter().filter_map(|w| Some((target.node, corner(w)?)));
        let out = |w: &Widget| {
            let owner = native::around(w).and_then(|owner| of(w, owner));
            owner.or_else(|| w.parent())
        };
        let around = std::iter::successors(shown.as_ref().and_then(out), out);
        let around = around.filter_map(|w| Some((native::node(&w)?.0, corner(&w)?)));
        let ask = Ask {
            anchor,
            request,
            corners: own.chain(around).collect(),
        };
        let _ = tx.send(Action::Context(target, Box::new(ask), text));
    });
    let sends = send.clone();
    let press = Rc::new(
        move |gesture: &gtk4::Gesture, event: &gdk::Event, x, y, pointer| {
            let widget = gesture.widget()?;
            let window = widget.root().and_downcast::<Window>()?;
            let point = graphene::Point::new(x as f32, y as f32);
            let at = widget.compute_point(&window, &point)?;
            let client = widget.compute_point(&native::aim::viewport(&window)?, &point)?;
            let picked = widget.pick(x, y, gtk4::PickFlags::DEFAULT);
            if !owns(&widget, picked.clone()) {
                return None;
            }
            let touch = pointer == PointerType::Touch;
            let hit = picked?;
            // As on Android, a gesture around the menu keeps the finger too.
            let mut path = std::iter::successors(Some(hit.clone()), |w| w.parent());
            if touch && path.any(|w| named(&w, gesture::HOLDS)) {
                return None;
            }
            gesture::claim(gesture, &hit);
            let label = hit.downcast::<Label>().ok();
            let text = label.filter(|l| l.is_selectable()).map(|label| {
                let (answer, free) = futures_channel::oneshot::channel();
                let place = widget.compute_point(&label, &point).unwrap_or(point);
                let label = label.downgrade();
                glib::spawn_future_local(async move {
                    let free = free.await.unwrap_or(false);
                    if let Some(label) = label.upgrade().filter(|l| free && l.is_mapped()) {
                        open_text_menu(&label, place);
                    }
                });
                answer
            });
            let mask = event.modifier_state();
            let mut release = native::aim::held(mask).release([client.x(), client.y()], None, 1);
            release.modifiers |= native::aim::locks(event.seat());
            let request = MenuRequest {
                at: release,
                pointer,
                // GDK gives the buttons that were down before this press.
                buttons: if touch {
                    0
                } else {
                    native::aim::buttons(mask) | 2
                },
                focus: None,
            };
            let anchor = [at.x().round() as i32, at.y().round() as i32, 0, 0];
            sends(&widget, anchor, request, text);
            Some(())
        },
    );
    let click = gtk4::GestureClick::new();
    click.set_button(gdk::BUTTON_SECONDARY);
    let clicked = press.clone();
    click.connect_pressed(move |click, _, x, y| {
        if let Some(event) = click.current_event() {
            let pointer = native::aim::pointer(&event);
            clicked(click.upcast_ref(), &event, x, y, pointer);
        }
    });
    watch(click.upcast_ref());
    let hold = gtk4::GestureLongPress::new();
    hold.set_touch_only(true);
    hold.connect_pressed(move |hold, x, y| {
        if let Some(event) = hold.last_event(hold.current_sequence().as_ref()) {
            press(hold.upcast_ref(), &event, x, y, PointerType::Touch);
        }
    });
    watch(hold.upcast_ref());
    let keys = gtk4::EventControllerKey::new();
    keys.connect_key_pressed(move |keys, key, _, mods| {
        let held = mods & gtk4::accelerator_get_default_mod_mask();
        let asks = key == gdk::Key::Menu && held.is_empty()
            || key == gdk::Key::F10 && held == gdk::ModifierType::SHIFT_MASK;
        let asked = asks.then(|| {
            let owner = keys.widget()?;
            let window = owner.root().and_downcast::<Window>()?;
            let focus = gtk4::prelude::GtkWindowExt::focus(&window)?;
            if !owns(&owner, Some(focus.clone())) {
                return None;
            }
            // A field is inside the widget of its element.
            let mut around = std::iter::successors(Some(focus.clone()), |w| w.parent());
            let (node, named) = around.find_map(|w| Some((native::node(&w)?.0, w)))?;
            // The frame of a dialog has its name and more around the element.
            let shown = match node == target.node {
                true => shown(&owner)?,
                false => named,
            };
            // A control that is scrolled away keeps its menu.
            let visible = native::aim::viewport(&window).and_then(|page| visible(&shown, &page));
            let middle = visible.or_else(|| native::aim::bounds(&shown))?.center();
            // A browser reports no modifier for Shift+F10 either.
            let mut at = crate::Held::NONE.release([middle.x(), middle.y()], None, 1);
            at.modifiers = native::aim::locks(WidgetExt::display(&owner).default_seat());
            let request = MenuRequest {
                at,
                pointer: PointerType::Mouse,
                buttons: 0,
                focus: Some(node),
            };
            send(&owner, bounds(&focus, &window)?, request, None);
            Some(())
        });
        match asked.flatten() {
            Some(()) => glib::Propagation::Stop,
            None => glib::Propagation::Proceed,
        }
    });
    watch(keys.upcast_ref());
}

/// Open the menu that GTK gives a selectable label, at a place in the label. GTK's own
/// action opens it where the selection is.
#[cfg(feature = "context-menus")]
fn open_text_menu(label: &Label, place: graphene::Point) {
    let _ = label.activate_action("menu.popup", None);
    let mut parts = std::iter::successors(label.first_child(), |w| w.next_sibling());
    if let Some(menu) = parts.find_map(|w| w.downcast::<gtk4::PopoverMenu>().ok()) {
        let (x, y) = (place.x() as i32, place.y() as i32);
        menu.set_pointing_to(Some(&gdk::Rectangle::new(x, y, 1, 1)));
    }
}

pub(in crate::desktop) fn bounds(widget: &Widget, within: &impl IsA<Widget>) -> Option<[i32; 4]> {
    let b = widget.compute_bounds(within)?;
    Some([b.x(), b.y(), b.width(), b.height()].map(|v| v.round() as i32))
}

/// The part of `widget` in `root` that every port around it shows.
fn visible(widget: &Widget, root: &Widget) -> Option<graphene::Rect> {
    let around = std::iter::successors(widget.parent(), |w| w.parent()).take_while(|w| w != root);
    let ports = around.filter(|w| w.overflow() == gtk4::Overflow::Hidden);
    let mut shown = widget.compute_bounds(root)?;
    for port in ports.chain([root.clone()]) {
        shown = shown.intersection(&port.compute_bounds(root)?)?;
    }
    (widget.is_mapped() && shown.area() > 0.).then_some(shown)
}

/// Where `widget` lies in `root`, while some of it shows in every port around it.
fn showing(widget: &Widget, root: &Widget) -> Option<[i32; 4]> {
    visible(widget, root).and_then(|_| bounds(widget, root))
}

/// Give the focus back, with the caret where it was in a field.
pub(super) fn refocus(widget: &Widget) {
    match widget.downcast_ref::<gtk4::Text>() {
        Some(field) => field.grab_focus_without_selecting(),
        None => widget.grab_focus(),
    };
}

struct Layer {
    root: Widget,
    /// A context menu belongs to a place in the window, not to a button.
    opener: Option<Widget>,
    /// The box that stands in for the opener's place.
    anchor: Option<Widget>,
    items: Vec<(Widget, bool)>,
}

impl Layer {
    /// The items that no `visibility` hides now.
    fn shown(&self) -> impl Iterator<Item = &(Widget, bool)> {
        self.items.iter().filter(|(w, _)| !native::concealed(w))
    }
}

#[derive(Default)]
struct Shown {
    stack: Stack,
    layers: Vec<Layer>,
    outside: bool,
    /// What had the focus before a context menu.
    back: Option<glib::WeakRef<Widget>>,
}

impl Shown {
    /// The menu in front, unless a box around it hides it.
    fn seen(&self) -> Option<&Layer> {
        self.layers.last().filter(|l| l.root.is_child_visible())
    }

    fn dismiss(&self, tx: &Sender<Action>, depth: usize) {
        let _ = tx.send(Action::Dismiss(self.stack.active, self.stack.serial, depth));
    }

    fn key(&self, tx: &Sender<Action>, key: gdk::Key) -> bool {
        let Some(depth) = self.layers.len().checked_sub(1) else {
            return false;
        };
        // Escape also closes a menu that a box around it hides.
        let Some(top) = self.seen() else {
            let closes = key == gdk::Key::Escape;
            if closes {
                self.dismiss(tx, depth);
            }
            return closes;
        };
        let items: Vec<_> = top.shown().collect();
        let at = items.iter().position(|(w, _)| w.has_focus());
        let len = items.len();
        use gdk::Key as K;
        match key {
            K::Left | K::Escape => self.dismiss(tx, depth),
            K::Right => {
                if let Some((widget, true)) = at.map(|i| items[i]) {
                    if let Some(button) = widget.downcast_ref::<Button>() {
                        button.emit_clicked();
                    }
                }
            }
            K::Tab | K::ISO_Left_Tab => self.dismiss(tx, 0),
            K::Down | K::Up | K::Home | K::End if len > 0 => {
                let next = match key {
                    K::Down => at.map_or(0, |i| (i + 1) % len),
                    K::Up => (at.unwrap_or(0) + len - 1) % len,
                    K::Home => 0,
                    _ => len - 1,
                };
                items[next].0.grab_focus();
            }
            _ => return false,
        }
        true
    }
}

pub(super) struct Display {
    pub root: gtk4::Overlay,
    hints: Rc<std::cell::OnceCell<Rc<hint::Hints>>>,
    hint_delays: [Option<u16>; 2],
    tx: Sender<Action>,
    shown: Rc<RefCell<Shown>>,
}

impl Display {
    pub fn new(
        root: &gtk4::Overlay,
        window: &Window,
        tx: Sender<Action>,
        hint_delays: [Option<u16>; 2],
    ) -> Self {
        let shown = Rc::new(RefCell::new(Shown::default()));
        let state = shown.clone();
        root.connect_get_child_position(move |root, child| {
            let shown = state.borrow();
            let i = shown.layers.iter().position(|layer| &layer.root == child)?;
            let Layer { opener, anchor, .. } = &shown.layers[i];
            let rect = match (opener, shown.stack.bindings[i].anchor) {
                (Some(opener), _) => anchor
                    .as_ref()
                    .and_then(|anchor| showing(anchor, root.upcast_ref()))
                    .or_else(|| bounds(opener, root))?,
                (None, at) => {
                    let ([x, y, w, h], [left, top, ..]) =
                        (at?, bounds(root.upcast_ref(), &root.root()?)?);
                    [x - left, y - top, w, h]
                }
            };
            let w = child.width_request();
            let h = child.height_request();
            let size = (root.width() as u32, root.height() as u32);
            let (x, y) = shown.stack.bindings[i].place(rect, [w, h], size);
            Some(gdk::Rectangle::new(x, y, w, h))
        });
        let state = shown.clone();
        let send = tx.clone();
        let hints = Rc::<std::cell::OnceCell<Rc<hint::Hints>>>::default();
        let front = Rc::downgrade(&hints);
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, mods| {
            // A hint lies in front of the menus.
            let hint = front.upgrade().and_then(|h| h.get().cloned());
            if hint.is_some_and(|h| h.key(key))
                || !mods.intersects(gdk::ModifierType::ALT_MASK | gdk::ModifierType::CONTROL_MASK)
                    && state.borrow().key(&send, key)
            {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        window.add_controller(keys);
        let state = shown.clone();
        let press = gtk4::GestureClick::new();
        let send = tx.clone();
        press.set_button(0);
        press.set_propagation_phase(gtk4::PropagationPhase::Capture);
        press.connect_pressed(move |click, _, x, y| {
            let mut shown = state.borrow_mut();
            if shown.layers.is_empty() {
                return;
            }
            let hit = click
                .widget()
                .and_then(|w| w.pick(x, y, gtk4::PickFlags::DEFAULT));
            let inside = |w: &Widget| hit.as_ref().is_some_and(|h| h == w || h.is_ancestor(w));
            if !shown
                .layers
                .iter()
                .any(|l| inside(&l.root) || l.opener.as_ref().is_some_and(inside))
            {
                shown.outside = true;
                shown.dismiss(&send, 0);
                let asked = shown.stack.bindings[0].anchor.is_some();
                let back = shown.back.as_ref().filter(|_| asked);
                let back = back.and_then(|w| w.upgrade());
                drop(shown);
                // What the click lands on can then take the focus.
                if let Some(widget) = back {
                    refocus(&widget);
                }
            }
        });
        window.add_controller(press);
        Self {
            root: root.clone(),
            hints,
            hint_delays,
            tx,
            shown,
        }
    }

    /// Tell the worker where the window shows the dialog and the menus, after each frame that
    /// moves, opens or closes one.
    pub fn follow(&self, card: &Rc<native::DialogSlot>, tx: &Sender<Action>) {
        let Some(clock) = self.root.frame_clock() else {
            return;
        };
        let (root, card) = (self.root.downgrade(), Rc::downgrade(card));
        let (menus, tx) = (Rc::downgrade(&self.shown), tx.clone());
        let last = RefCell::new(Vec::new());
        clock.connect_after_paint(move |_| {
            let Some(((root, card), menus)) =
                root.upgrade().zip(card.upgrade()).zip(menus.upgrade())
            else {
                return;
            };
            let layer = |node, generation, widget: &Widget| {
                let corner = widget.compute_bounds(&root)?;
                let at = [corner.x(), corner.y()];
                Some(exact_core_engine::ShownLayer {
                    node,
                    generation,
                    at,
                })
            };
            let menus = menus.borrow();
            let dialog = card.shown.get();
            let dialog =
                dialog.and_then(|t| layer(t.node, t.generation, card.popup().upcast_ref()));
            let menus = menus.layers.iter().zip(&menus.stack.bindings);
            let menus = menus.filter_map(|(l, b)| layer(b.root.node, b.root.generation, &l.root));
            let layers: Vec<_> = dialog.into_iter().chain(menus).collect();
            if *last.borrow() != layers {
                let _ = tx.send(Action::Layers(layers.clone()));
                last.replace(layers);
            }
        });
    }

    /// Whether a menu takes the keys now.
    pub fn menu_seen(&self) -> impl Fn() -> bool + Clone {
        let shown = self.shown.clone();
        move || shown.borrow().seen().is_some()
    }

    /// Whether a person sees a hint now.
    pub fn hint_seen(&self) -> impl Fn() -> bool + Clone {
        let hints = Rc::downgrade(&self.hints);
        move || (hints.upgrade()).is_some_and(|h| h.get().is_some_and(|h| h.seen()))
    }

    /// The first button with a hint sets up what a window needs to show one.
    pub fn watch_hint(&self, button: &Widget, target: Target) {
        self.hints
            .get_or_init(|| hint::Hints::attach(&self.root, self.tx.clone(), self.hint_delays))
            .watch(button, target);
    }

    pub fn mount(&self, stack: &Stack, widget: &Widget, target: Target) {
        match self.hints.get().filter(|_| stack.is_hint(target)) {
            Some(hints) => hints.hold(widget),
            None => self.root.add_overlay(widget),
        }
    }

    pub fn update(&self, stack: Stack, widgets: &HashMap<Target, Native>) -> Option<Widget> {
        if let Some(hints) = self.hints.get() {
            let opener = stack.hint.as_ref().and_then(|hint| {
                let target = |o: exact_core_engine::terminal_menus::Occurrence| Target {
                    visit: stack.active,
                    node: o.node,
                    generation: o.generation,
                };
                let opener = target(hint.opener);
                Some((opener, &widgets.get(&opener)?.widget))
            });
            hints.present(stack.hint.as_ref(), opener);
        }
        let mut previous = self.shown.borrow_mut();
        if previous.layers.is_empty() && stack.bindings.is_empty() {
            return None;
        }
        let mut layers = Vec::new();
        let target = |o: exact_core_engine::terminal_menus::Occurrence| Target {
            visit: stack.active,
            node: o.node,
            generation: o.generation,
        };
        let lookup = |o| widgets.get(&target(o)).map(|n| n.widget.clone());
        for (b, anchor) in stack.bindings.iter().zip(&stack.anchors) {
            let opener = lookup(b.opener).filter(|_| b.anchor.is_none());
            let Some(root) = lookup(b.root).filter(|_| opener.is_some() || b.anchor.is_some())
            else {
                *previous = Shown::default();
                return None;
            };
            let mut items = Vec::new();
            // Native button metrics reserve a minimum regardless of label length.
            // Measure unellipsized labels before the engine chooses a side.
            let mut width = root.width_request();
            let mut buttons = Vec::new();
            // The rows of a menu that scrolls are inside its scroller.
            let menu = widgets.get(&target(b.root));
            let mut child = menu.and_then(|n| n.container().first_child());
            while let Some(w) = child {
                child = w.next_sibling();
                let Some(button) = native::button(&w) else {
                    continue;
                };
                if let Some(label) = button.child().and_downcast::<Label>() {
                    let layout = label.layout().copy();
                    layout.set_width(-1);
                    width = width.max(layout.pixel_size().0 + 24);
                }
                buttons.push(w.clone());
                if w.is_sensitive() {
                    items.push((
                        button.clone().upcast(),
                        w.accessible_role() == gtk4::AccessibleRole::MenuItem,
                    ));
                }
            }
            let extra = (width.min(self.root.width()) - root.width_request()).max(0);
            if extra > 0 {
                root.set_width_request(root.width_request() + extra);
                for button in buttons {
                    button.set_width_request(button.width_request() + extra);
                }
            }
            if let Some(opener) = &opener {
                opener.update_state(&[gtk4::accessible::State::Expanded(Some(true))]);
            }
            let anchor = anchor.as_ref().and_then(|t| widgets.get(t));
            layers.push(Layer {
                root,
                opener,
                anchor: anchor.map(|n| n.widget.clone()),
                items,
            });
        }
        if exact_core_engine::terminal_menus::turn(&mut previous.stack.bindings, &stack.bindings) {
            self.root.queue_allocate();
        }
        let back = previous.back.take().or_else(|| {
            let focus = self.root.root()?.focus()?;
            Some(focus.downgrade())
        });
        let old = &previous.stack.bindings;
        let focus = if old == &stack.bindings {
            None
        } else if old.starts_with(&stack.bindings) {
            let trigger = old[stack.bindings.len()].opener;
            let t = Target {
                visit: previous.stack.active,
                node: trigger.node,
                generation: trigger.generation,
            };
            match old[stack.bindings.len()].anchor {
                Some(_) => back.as_ref().and_then(|w| w.upgrade()),
                None => widgets.get(&t).map(|n| n.widget.clone()),
            }
            .filter(|_| !previous.outside)
        } else {
            layers
                .last()
                .and_then(|l| l.shown().next())
                .map(|(w, _)| w.clone())
        };
        *previous = Shown {
            back: back.filter(|_| !stack.bindings.is_empty()),
            stack,
            layers,
            outside: false,
        };
        focus
    }
}

#[cfg(all(test, feature = "context-menus"))]
#[path = "layers_tests.rs"]
pub(super) mod tests;
