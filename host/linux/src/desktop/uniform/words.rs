//! A text that the renderer draws. Its widget has the links in it, and shows and copies what is
//! selected.
use super::*;
use exact_scene::exgl::decode_base64;
use std::ops::Range;

struct Link {
    bytes: Range<usize>,
    address: String,
    /// Takes the focus, and names the link to assistive technology.
    widget: Widget,
}

// The text that has the selection.
thread_local!(static LAST: glib::WeakRef<Words> = glib::WeakRef::new());

/// The keys that copy the selection, for a window. What has the focus takes them first.
pub(super) fn copying() -> gtk4::ShortcutController {
    let copy = gtk4::CallbackAction::new(|widget, _| {
        let last = LAST.with(glib::WeakRef::upgrade);
        let here = last.filter(|words| words.root() == widget.root());
        let Some(text) = here.as_ref().and_then(Words::chosen) else {
            return glib::Propagation::Proceed;
        };
        widget.clipboard().set_text(&text);
        glib::Propagation::Stop
    });
    let trigger = gtk4::ShortcutTrigger::parse_string("<Control>c|<Control>Insert");
    let keys = gtk4::ShortcutController::new();
    keys.add_shortcut(gtk4::Shortcut::new(trigger, Some(copy)));
    keys
}

glib::wrapper! {
    pub(in crate::desktop) struct Words(ObjectSubclass<WordsData>)
        @extends Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

#[derive(Default)]
pub(in crate::desktop) struct WordsData {
    /// The lines as the scene has them, and read once something asks where a letter is.
    wire: RefCell<String>,
    lines: RefCell<Option<Rc<Lines>>>,
    links: RefCell<Vec<Link>>,
    /// Where a selection began and where it ends.
    selected: Cell<[usize; 2]>,
}

#[glib::object_subclass]
impl ObjectSubclass for WordsData {
    const NAME: &'static str = "ExactWords";
    type Type = Words;
    type ParentType = Widget;

    fn class_init(class: &mut Self::Class) {
        class.set_accessible_role(gtk4::AccessibleRole::Label);
        class.set_css_name("exact-words");
    }
}

impl ObjectImpl for WordsData {
    fn constructed(&self) {
        self.parent_constructed();
        self.obj().watch();
    }

    fn dispose(&self) {
        self.links
            .take()
            .iter()
            .for_each(|link| link.widget.unparent());
    }
}

impl WidgetImpl for WordsData {
    fn size_allocate(&self, _: i32, _: i32, _: i32) {
        self.obj().place();
    }

    fn snapshot(&self, snapshot: &gtk4::Snapshot) {
        let words = self.obj();
        let bytes = words.selection();
        if !bytes.is_empty() {
            for bounds in words.boxes(&bytes) {
                snapshot.append_color(&words.color(), &bounds);
            }
        }
        for link in &*self.links.borrow() {
            words.snapshot_child(&link.widget, snapshot);
        }
    }
}

impl Words {
    pub fn new() -> Self {
        glib::Object::new()
    }

    /// Shows the text whose lines the scene has as `wire`.
    pub fn update(&self, wire: &str, links: &[(Range<usize>, String)]) {
        let words = self.imp();
        if *words.wire.borrow() != wire {
            words.wire.replace(wire.to_owned());
            words.lines.take();
            words.selected.set([0; 2]);
            self.queue_draw();
        }
        let same = |(old, new): (&Link, &(Range<usize>, String))| {
            old.bytes == new.0 && old.address == new.1
        };
        let mut old = words.links.borrow_mut();
        if old.len() != links.len() || !old.iter().zip(links).all(same) {
            old.drain(..).for_each(|link| link.widget.unparent());
            old.extend(
                links
                    .iter()
                    .map(|(bytes, address)| self.link(bytes, address)),
            );
        }
        drop(old);
        self.place();
    }

    fn link(&self, bytes: &Range<usize>, address: &str) -> Link {
        let widget = quiet();
        widget.set_accessible_role(gtk4::AccessibleRole::Link);
        let lines = self.lines();
        let name = lines.0.source_text.get(bytes.clone()).unwrap_or(address);
        widget.update_property(&[Property::Label(name)]);
        widget.add_css_class(DRAWN);
        widget.set_focusable(true);
        widget.set_can_target(false);
        widget.set_parent(self);
        let keys = gtk4::EventControllerKey::new();
        let to = address.to_owned();
        keys.connect_key_pressed(move |_, key, _, _| {
            let opens = matches!(key, gdk::Key::Return | gdk::Key::KP_Enter);
            if opens {
                entry::launch(&to);
            }
            opens.into()
        });
        widget.add_controller(keys);
        Link {
            bytes: bytes.clone(),
            address: address.to_owned(),
            widget,
        }
    }

    fn lines(&self) -> Rc<Lines> {
        let words = self.imp();
        let mut lines = words.lines.borrow_mut();
        let read = || {
            Rc::new(Lines(
                decode_base64(&words.wire.borrow()).unwrap_or_default(),
            ))
        };
        lines.get_or_insert_with(read).clone()
    }

    fn boxes(&self, bytes: &Range<usize>) -> Vec<graphene::Rect> {
        let boxes = self.lines().boxes(bytes).into_iter();
        let boxes = boxes.map(|[left, top, right, bottom]| {
            graphene::Rect::new(left, top, right - left, bottom - top)
        });
        boxes.collect()
    }

    /// Puts each link's widget around its words.
    fn place(&self) {
        for link in &*self.imp().links.borrow() {
            let boxes = self.boxes(&link.bytes).into_iter();
            let whole = boxes.reduce(|a, b| a.union(&b));
            let Some(whole) = whole else { continue };
            let _ = link.widget.measure(gtk4::Orientation::Horizontal, -1);
            let to = gsk::Transform::new().translate(&graphene::Point::new(whole.x(), whole.y()));
            let [width, height] = [whole.width(), whole.height()].map(|side| side.ceil() as i32);
            link.widget.allocate(width, height, -1, Some(to));
        }
    }

    fn selection(&self) -> Range<usize> {
        let [from, to] = self.imp().selected.get();
        from.min(to)..from.max(to)
    }

    fn select(&self, selected: [usize; 2]) {
        if self.imp().selected.replace(selected) != selected {
            self.queue_draw();
        }
    }

    fn chosen(&self) -> Option<String> {
        let bytes = self.selection();
        let lines = self.lines();
        let text = lines.0.source_text.get(bytes)?;
        (!text.is_empty()).then(|| text.to_owned())
    }

    /// The address of the link at this point.
    fn address(&self, at: [f32; 2]) -> Option<String> {
        let links = self.imp().links.borrow();
        if links.is_empty() {
            return None;
        }
        let at = self.lines().at(at)?;
        let link = links.iter().find(|link| link.bytes.contains(&at))?;
        Some(link.address.clone())
    }

    /// Hears the pointer.
    fn watch(&self) {
        let here = |event: &gtk4::EventController| event.widget().and_downcast::<Words>();
        let point = |x: f64, y: f64| [x as f32, y as f32];

        let moves = gtk4::EventControllerMotion::new();
        moves.connect_motion(move |event, x, y| {
            let Some(words) = here(event.upcast_ref()) else {
                return;
            };
            words.set_cursor_from_name(Some(match words.address(point(x, y)) {
                Some(_) => "pointer",
                None => "text",
            }));
        });
        self.add_controller(moves);

        // A finger scrolls.
        let press = gtk4::GestureDrag::new();
        press.set_button(gdk::BUTTON_PRIMARY);
        press.connect_drag_begin(move |press, x, y| {
            let device = press.current_event_device().map(|device| device.source());
            if device == Some(gdk::InputSource::Touchscreen) {
                press.set_state(gtk4::EventSequenceState::Denied);
            } else if let Some(words) = here(press.upcast_ref()) {
                words.select([words.lines().nearest(point(x, y)); 2]);
            }
        });
        press.connect_drag_update(move |press, right, down| {
            let Some((words, (x, y))) = here(press.upcast_ref()).zip(press.start_point()) else {
                return;
            };
            let to = words.lines().nearest(point(x + right, y + down));
            words.select([words.imp().selected.get()[0], to]);
        });
        press.connect_drag_end(move |press, _, _| {
            if let Some(words) = here(press.upcast_ref()) {
                words.offer();
            }
        });
        self.add_controller(press.clone());

        let click = gtk4::GestureClick::new();
        click.set_button(gdk::BUTTON_PRIMARY);
        click.connect_released(move |click, times, x, y| {
            let Some(words) = here(click.upcast_ref()) else {
                return;
            };
            let (at, lines) = (point(x, y), words.lines());
            match times {
                1 if words.selection().is_empty() => {
                    if let Some(address) = words.address(at) {
                        entry::launch(&address);
                    }
                    return;
                }
                2 => {
                    let word = lines.word(lines.nearest(at));
                    words.select([word.start, word.end]);
                }
                3 => words.select([0, lines.0.source_text.len()]),
                _ => return,
            }
            words.offer();
        });
        self.add_controller(click.clone());
        click.group_with(&press);
    }

    /// Gives the selection to a middle click. No other text of the window keeps one.
    fn offer(&self) {
        let Some(text) = self.chosen() else { return };
        LAST.with(|last| {
            if let Some(other) = last.upgrade().filter(|other| other != self) {
                other.select([0; 2]);
            }
            last.set(Some(self));
        });
        self.primary_clipboard().set_text(&text);
    }
}
