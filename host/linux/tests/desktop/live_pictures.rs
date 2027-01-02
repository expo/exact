//! Two releases have other pictures under the same names (LLP 1231.000 D30).
use super::*;
use crate::desktop::{
    origin::tests::{channels, target, wait_for, Pages},
    raster,
    updates::tests::{bootstrap, common::Fixture},
    worker::{self, Control, Frame},
    LaunchUrl,
};
use cairo::{Context, Format, ImageSurface};

const SIDE: i32 = 8;
const MORNING: [u8; 3] = [0xe0, 0x20, 0x10];
const EVENING: [u8; 3] = [0x10, 0x30, 0xd0];
const PICTURES: &str = r#"      image "assets/cover.png" testId="cover" width=8 height=8
      image "assets/logo.svg" testId="logo" width=8 height=8
      svg testId="mark" viewBox="0 0 8 8" width=8 height=8:
        rect width=8 height=8 fill="COLOUR"
      text testId="line":
        text "Rated "
        image "symbol:SYMBOL" width=12 height=10
"#;

/// A release whose cover, logo and drawing have this colour.
fn release(label: &str, colour: [u8; 3], symbol: &str) -> Vec<u8> {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("assets")).unwrap();
    let [red, green, blue] = colour;
    let hex = format!("#{red:02x}{green:02x}{blue:02x}");
    let cover = api::Raster {
        width: SIDE as u32,
        height: SIDE as u32,
        rgba: [red, green, blue, 255].repeat((SIDE * SIDE) as usize),
    };
    let logo = format!(
        r#"<svg viewBox="0 0 8 8" width="8" height="8"><rect width="8" height="8" fill="{hex}"/></svg>"#
    );
    fs::write(root.path().join("assets/cover.png"), cover.png().unwrap()).unwrap();
    fs::write(root.path().join("assets/logo.svg"), logo).unwrap();
    let place = "      button \"Increment\"";
    let pictures = PICTURES.replace("COLOUR", &hex).replace("SYMBOL", symbol);
    let source = SOURCE
        .replace("Morning", label)
        .replacen(place, &format!("{pictures}{place}"), 1);
    package_in(root.path(), &source, SLOTS).unwrap()
}

/// What the cover, the logo and the drawing show, and whether the line has its symbol.
type Shown = ([[u8; 3]; 3], bool);

fn all(colour: [u8; 3]) -> Shown {
    ([colour; 3], true)
}

/// The colour in the middle of a picture or a drawing.
fn colour(control: &Control, sources: &mut raster::Sources) -> [u8; 3] {
    let ink = raster::rgba(0xff);
    let mut drawn = match &control.photo {
        Some(photo) => {
            let size = (SIDE, SIDE);
            let shown = photo.compose(size, size, sources, false, ink);
            shown.expect("the picture is not ready")
        }
        None => {
            let surface = ImageSurface::create(Format::ARgb32, SIDE, SIDE).unwrap();
            let (graphic, side) = (control.graphic.as_ref().unwrap(), f64::from(SIDE));
            let cr = Context::new(&surface).unwrap();
            graphic.draw(&cr, side, side, false, ink).unwrap();
            drop(cr);
            surface
        }
    };
    let at = (SIDE / 2 * drawn.stride() + SIDE / 2 * 4) as usize;
    let data = drawn.data().unwrap();
    let [_, red, green, blue] =
        u32::from_ne_bytes(data[at..at + 4].try_into().unwrap()).to_be_bytes();
    [red, green, blue]
}

fn shown(frame: &Frame, sources: &mut raster::Sources) -> Shown {
    let find = |id: &str| {
        let mut controls = frame.controls.iter();
        let found = controls.find(|c| c.meta.test_id.as_deref() == Some(id));
        found.unwrap_or_else(|| panic!("no {id}"))
    };
    let line = find("line").inner.as_ref().unwrap();
    let symbol = line.parts.spaces.iter().any(|part| part.graphic.is_some());
    let pictures = ["cover", "logo", "mark"];
    (pictures.map(|id| colour(find(id), sources)), symbol)
}

struct End(mpsc::Sender<Action>);

impl Drop for End {
    fn drop(&mut self) {
        let _ = self.0.send(Action::End);
    }
}

struct Page {
    input: mpsc::Sender<Action>,
    frames: Pages,
}

impl Page {
    fn send(&self, action: Action) {
        self.input.send(action).unwrap();
    }

    #[track_caller]
    fn wait(&mut self, ready: impl Fn(&Frame) -> bool) -> Frame {
        wait_for(&self.input, &mut self.frames, ready)
    }

    fn show(&self, f: &Frame) {
        self.send(Action::Live(Event::Painted(
            f.step,
            f.receipt.id,
            Instant::now(),
        )));
        self.send(Action::Presented(f.receipt.id));
    }

    /// Press `name` in `frame` and wait for a frame that is `ready`.
    #[track_caller]
    fn press(&mut self, frame: &Frame, name: &str, ready: impl Fn(&Frame) -> bool) -> Frame {
        self.show(frame);
        self.send(Action::Press(target(frame, name).unwrap()));
        self.wait(ready)
    }
}

/// An open release, before its window asks for frames.
struct Opened {
    owner: Owner,
    host: Host,
    catalogue: vector::Catalogue,
    images: api::Images,
}

/// Opens the release that the store selects, as a launch does. `next` is published once the window
/// is healthy.
fn open(f: &Fixture, install: Installation, next: Option<&[u8]>) -> Opened {
    let session = install.launch().unwrap();
    let mut content = install.load(&session).unwrap();
    let catalogue = std::mem::take(&mut content.catalogue);
    let images = content.app.images.clone();
    let (seen, measure) = (Default::default(), Box::new(crate::font::Measurer));
    let (mut owner, host) =
        Owner::start(install, session, content, (540, 480), &seen, measure).unwrap();
    if let Some(next) = next {
        let start = Instant::now();
        publish(f, &owner.install, 1, next);
        owner.painted(1, start).unwrap();
        owner.healthy(1, start + Duration::from_secs(30)).unwrap();
    }
    Opened {
        owner,
        host,
        catalogue,
        images,
    }
}

impl Opened {
    /// `lose` is the number of a replacement whose pictures never reach the window.
    fn drive(self, channels: worker::Channels, lose: Option<u32>) -> Result<(), String> {
        let (mut owner, mut boundary, mut replaced) = (self.owner, Boundary::default(), 0);
        let mut control = |host: &mut Host, event: Event| {
            let step = boundary.turn(&mut owner, host, event)?;
            if step == Step::Replace {
                if lose == Some(replaced) {
                    host.media.as_mut().unwrap().art = None;
                }
                replaced += 1;
            }
            Ok(step)
        };
        worker::drive::<false, _>(
            self.host,
            Default::default(),
            self.catalogue,
            self.images,
            27.,
            Instant::now(),
            channels,
            Some(&mut control),
        )?;
        health::finish(&mut owner.session, true, 0, false)
    }

    /// Answers what `hand` sees in the frames.
    fn show<T: Send + 'static>(
        self,
        lose: Option<u32>,
        hand: impl FnOnce(&mut Page) -> T + Send + 'static,
    ) -> T {
        let (channels, frames) = channels(
            LaunchUrl::default(),
            #[cfg(feature = "commands")]
            false,
        );
        let input = channels.input.clone();
        let window = std::thread::spawn(move || {
            // The worker waits for this window, also after a failure here.
            let _end = End(input.clone());
            hand(&mut Page { input, frames })
        });
        self.drive(channels, lose).unwrap();
        window.join().unwrap()
    }
}

fn installed() -> (Fixture, Installation, Vec<u8>) {
    let (f, install) = app(
        api::Provider::Live,
        release("Morning", MORNING, "star-fill"),
    );
    (f, install, release("Evening", EVENING, "heart-fill"))
}

/// What the window shows before an update, after it, and once the update has failed.
fn live(lose: Option<u32>) -> [Shown; 3] {
    let (f, install, next) = installed();
    open(&f, install, Some(&next)).show(lose, |page| {
        let first = page.wait(|f| target(f, "Check").is_some());
        let offer = page.press(&first, "Check", |f| target(f, "Update now").is_some());
        let frozen = page.press(&offer, "Update now", |f| f.step == Step::Freeze);
        page.show(&frozen);
        let next = page.wait(|f| f.step == Step::Replace);
        assert!(target(&next, "Evening").is_some());
        // The release shows before one of its later frames fails.
        let counted = page.press(&next, "Increment", |f| target(f, "Count 1").is_some());
        page.send(Action::Live(Event::Failed(counted.receipt.id)));
        let back = page.wait(|f| target(f, "Morning").is_some());
        let mut sources = Default::default();
        [&first, &next, &back].map(|f| shown(f, &mut sources))
    })
}

/// The installed app, as the next launch finds it.
fn reopened(f: &Fixture) -> Installation {
    let folder = &f.embedded.directory;
    let receipt = package::blob(&fs::read(folder.join(ASSET)).unwrap());
    Installation::open(&bootstrap(f), receipt, folder, f.dir.path()).unwrap()
}

fn launched(f: &Fixture) -> Shown {
    open(f, reopened(f), None).show(None, |page| {
        let first = page.wait(|f| target(f, "Check").is_some());
        shown(&first, &mut Default::default())
    })
}

#[test]
fn seeded_a_live_update_and_its_rollback_each_show_their_own_pictures() {
    assert_eq!(live(None), [MORNING, EVENING, MORNING].map(all));
    // Without the pictures of a replacement, the window goes on with those that it has.
    assert_ne!(live(Some(0))[1], all(EVENING));
    assert_ne!(live(Some(1))[2], all(MORNING));
}

#[test]
fn seeded_the_next_launch_and_its_rollback_each_show_their_own_pictures() {
    let (f, install, next) = installed();
    publish(&f, &install, 1, &next);
    assert_eq!(launched(&f), all(EVENING));
    // One failed start keeps the release, and a second one ends it.
    drop(install.launch().unwrap());
    assert_eq!(launched(&f), all(EVENING));
    drop(install.launch().unwrap());
    drop(install.launch().unwrap());
    assert_eq!(launched(&f), all(MORNING));
}

#[test]
fn seeded_a_launch_refuses_the_pictures_of_another_release() {
    let (f, install, next) = installed();
    publish(&f, &install, 1, &next);
    let session = install.launch().unwrap();
    assert!(install.load(&session).is_ok());
    let name = exact_delivery::encode_hex(package::blob(&next).sha256);
    let stored = install.config.store_root.join("blobs").join(name);
    assert_eq!(fs::read(&stored).unwrap(), next);
    fs::remove_file(&stored).unwrap();
    fs::write(&stored, release("Evening", MORNING, "heart-fill")).unwrap();
    assert!(install.load(&session).is_err());
}

/// How many pixels of the window have each of the two colours.
#[cfg(feature = "context-menus")]
fn counted(window: &Window) -> [usize; 2] {
    let (w, h) = (window.width(), window.height());
    let frame = gtk4::Snapshot::new();
    gtk4::WidgetPaintable::new(Some(window)).snapshot(&frame, w.into(), h.into());
    let Some(node) = frame.to_node() else {
        return [0; 2];
    };
    let area = gtk4::graphene::Rect::new(0., 0., w as f32, h as f32);
    let texture = window.renderer().unwrap().render_texture(node, Some(&area));
    let mut pixels = vec![0; (w * h * 4) as usize];
    gdk::prelude::TextureExtManual::download(&texture, &mut pixels, w as usize * 4);
    [MORNING, EVENING].map(|[red, green, blue]| {
        let same = |pixel: &&[u8]| pixel[..3] == [blue, green, red];
        pixels.chunks(4).filter(same).count()
    })
}

/// The cover, the logo and the drawing change in the open window.
#[cfg(feature = "context-menus")]
#[test]
#[ignore = "requires Xvfb with xdotool and no window manager"]
fn an_update_changes_the_pictures_in_its_window() {
    use crate::desktop::layers::tests::{alone, Hand};
    let hand = async {
        let hand = Hand::opened("Check").await;
        // A text above can put an edge between two pixels. Two pictures cannot have this many.
        let all = |count: usize| count > 2 * (SIDE * SIDE) as usize;
        hand.eventually(|w| matches!(counted(w), [old, 0] if all(old)))
            .await;
        hand.click("1", "Check").await;
        hand.click("1", "Update now").await;
        hand.shows("Evening").await;
        hand.eventually(|w| matches!(counted(w), [0, new] if all(new)))
            .await;
        hand.0.close();
    };
    let name = "updates::live::tests::pictures::an_update_changes_the_pictures_in_its_window";
    alone(name, hand, |name| {
        let options = Options {
            live: Some(Default::default()),
            ..Default::default()
        };
        crate::desktop::window(name, options, |_, channels| {
            let (f, install, next) = installed();
            open(&f, install, Some(&next)).drive(channels, None)
        })
    });
}
