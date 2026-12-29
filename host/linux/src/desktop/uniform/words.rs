//! A text that the renderer draws. Its widget has the links in it, and shows and copies what is
//! selected.
use super::*;
use exact_scene::exgl::{decode_base64, ExglDocument, ExglGlyph, ExglLine};
use std::ops::Range;

/// Where the lines of a text are, in CSS pixels from its box, as layout placed them.
#[derive(Default)]
struct Lines(ExglDocument);

/// The letters of a line in the order that they are drawn in.
fn glyphs(line: &ExglLine) -> impl Iterator<Item = &ExglGlyph> {
    line.runs.iter().flat_map(|run| &run.glyphs)
}

impl Lines {
    /// The line at this height, the nearest one if there is none.
    fn line(&self, y: f32) -> Option<&ExglLine> {
        let lines = &self.0.lines;
        let below = |line: &&ExglLine| y < line.origin_y + line.height;
        lines.iter().find(below).or(lines.last())
    }

    /// The byte in the text whose letter starts nearest to this point.
    fn nearest(&self, [x, y]: [f32; 2]) -> usize {
        let Some(line) = self.line(y) else { return 0 };
        let edges = glyphs(line).flat_map(|glyph| {
            let ends = [glyph.source_start, glyph.source_end];
            let [from, to] = if self.0.rtl { [ends[1], ends[0]] } else { ends };
            [(glyph.x, from), (glyph.x + glyph.advance, to)]
        });
        let nearest = edges.min_by(|(a, _), (b, _)| (a - x).abs().total_cmp(&(b - x).abs()));
        nearest.map_or(0, |(_, at)| at as usize)
    }

    /// The byte of the letter at this point.
    fn at(&self, [x, y]: [f32; 2]) -> Option<usize> {
        let line = self.line(y).filter(|line| y >= line.origin_y)?;
        let line = (y < line.origin_y + line.height).then_some(line)?;
        let there = |glyph: &&ExglGlyph| (glyph.x..glyph.x + glyph.advance).contains(&x);
        Some(glyphs(line).find(there)?.source_start as usize)
    }

    /// A box around these bytes for each line that has some of them.
    fn boxes(&self, bytes: &Range<usize>) -> Vec<graphene::Rect> {
        let boxed = |line: &ExglLine| {
            let within = |glyph: &&ExglGlyph| bytes.contains(&(glyph.source_start as usize));
            let sides = glyphs(line).filter(within);
            let sides = sides.map(|glyph| (glyph.x, glyph.x + glyph.advance));
            let (from, to) = sides.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
            Some(graphene::Rect::new(
                from,
                line.origin_y,
                to - from,
                line.height,
            ))
        };
        self.0.lines.iter().filter_map(boxed).collect()
    }

    /// The word around a byte.
    fn word(&self, at: usize) -> Range<usize> {
        let text = &self.0.source_text;
        let letter = |c: char| c.is_alphanumeric() || c == '\'' || c == '\u{2019}';
        let end = text[at..]
            .find(|c| !letter(c))
            .map_or(text.len(), |to| at + to);
        let before = text[..at].char_indices().rev();
        let start = before.take_while(|(_, c)| letter(*c)).last();
        start.map_or(at, |(from, _)| from)..end
    }
}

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
            for bounds in words.lines().boxes(&bytes) {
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

    /// Puts each link's widget around its words.
    fn place(&self) {
        for link in &*self.imp().links.borrow() {
            let boxes = self.lines().boxes(&link.bytes).into_iter();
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Two lines of letters that are 10 wide and 20 high.
    fn lines(rows: [&str; 2]) -> Lines {
        let mut at = 0;
        let line = |(row, text): (usize, &str)| {
            let glyphs = text.char_indices().map(|(nth, letter)| ExglGlyph {
                x: nth as f32 * 10.,
                advance: 10.,
                source_start: (at + nth) as u32,
                source_end: (at + nth + letter.len_utf8()) as u32,
                ..Default::default()
            });
            let run = exact_scene::exgl::ExglRun {
                glyphs: glyphs.collect(),
                ..Default::default()
            };
            at += text.len();
            ExglLine {
                origin_y: row as f32 * 20.,
                height: 20.,
                runs: vec![run],
                ..Default::default()
            }
        };
        Lines(ExglDocument {
            source_text: rows.concat(),
            lines: rows.into_iter().enumerate().map(line).collect(),
            ..Default::default()
        })
    }

    #[test]
    fn a_point_finds_the_letter_that_it_is_on() {
        let lines = lines(["one two ", "three"]);
        assert_eq!(lines.nearest([14., 5.]), 1);
        assert_eq!(lines.nearest([16., 5.]), 2);
        assert_eq!(lines.nearest([500., 500.]), 13);
        assert_eq!(lines.at([14., 25.]), Some(9));
        assert_eq!(lines.at([60., 25.]), None);
        assert_eq!(lines.word(5), 4..7);
        assert_eq!(lines.word(13), 8..13);
        let boxes = lines.boxes(&(4..10));
        let sides = boxes.iter().map(|b| (b.x(), b.y(), b.width(), b.height()));
        let expected = [(40., 0., 40., 20.), (0., 20., 20., 20.)];
        assert_eq!(sides.collect::<Vec<_>>(), expected);
    }
}
