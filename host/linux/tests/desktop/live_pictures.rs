//! Two releases have other pictures under the same names (LLP 1231.000 D30).
use super::*;
use crate::desktop::{
    backend::{Backend, Surface},
    origin::tests::{channels, target, wait_for, Pages},
    raster,
    updates::tests::{bootstrap, common::Fixture},
    worker::{self, Control, Frame},
    LaunchUrl,
};
use crate::Painted;
use cairo::{Context, Format, ImageSurface};
use exact_image_api::ImageSize;
use std::borrow::{Borrow, BorrowMut};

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

/// What the cover, the logo and the drawing show, and the pixels of the symbol in the line.
type Shown = ([[u8; 3]; 3], Option<Vec<u8>>);

fn drawing(graphic: &vector::Graphic) -> ImageSurface {
    let surface = ImageSurface::create(Format::ARgb32, SIDE, SIDE).unwrap();
    let (cr, side) = (Context::new(&surface).unwrap(), f64::from(SIDE));
    let drawn = graphic.draw(&cr, side, side, false, raster::rgba(0xff));
    drawn.unwrap();
    drop(cr);
    surface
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
        None => drawing(control.graphic.as_ref().unwrap()),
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
    let mut symbols = line.parts.spaces.iter().filter_map(|p| p.graphic.as_ref());
    let symbol = symbols.next().map(|graphic| {
        let mut drawn = drawing(graphic);
        let pixels = drawn.data().unwrap().to_vec();
        pixels
    });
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
    /// What the uniform renderer has called each picture. It keeps the pixels of a number.
    #[cfg(feature = "uniform")]
    numbers: std::cell::RefCell<std::collections::HashSet<u32>>,
}

impl Page {
    fn send(&self, action: Action) {
        self.input.send(action).unwrap();
    }

    #[track_caller]
    fn wait(&mut self, ready: impl Fn(&Frame) -> bool) -> Frame {
        wait_for(&self.input, &mut self.frames, |frame| {
            #[cfg(feature = "uniform")]
            for number in &frame.sheets.numbers()[0] {
                let is_new = self.numbers.borrow_mut().insert(*number);
                assert!(is_new, "two pictures have the number {number}");
            }
            ready(frame)
        })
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
    images: raster::Opening,
}

/// Opens the release that the store selects, as a launch does. `next` is published once the window
/// is healthy.
fn open(f: &Fixture, install: Installation, next: Option<&[u8]>) -> Opened {
    let session = install.launch().unwrap();
    let mut content = install.load(&session).unwrap();
    let (catalogue, images) = content.opening(1);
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
    /// `lose` is the number of a replacement that brings the pictures of the release before it.
    fn drive<B: Backend + BorrowMut<Host>>(
        self,
        window: impl FnOnce(Host) -> B,
        channels: worker::Channels,
        lose: Option<u32>,
    ) -> Result<(), String> {
        let (mut owner, mut boundary, mut replaced) = (self.owner, Boundary::default(), 0);
        let mut last = lose.map(|_| (owner.app.images.clone(), self.catalogue.clone()));
        let mut control = |window: &mut B, event: Event| {
            let host = window.borrow_mut();
            let step = boundary.turn(&mut owner, host, event)?;
            if step == Step::Replace {
                if let Some((images, drawings)) = &mut last {
                    let art = host.media.as_mut().unwrap().art.as_mut().unwrap();
                    if lose == Some(replaced) {
                        (art.images, art.drawings) = (images.clone(), drawings.clone());
                    }
                    (*images, *drawings) = (art.images.clone(), art.drawings.clone());
                }
                replaced += 1;
            }
            Ok(step)
        };
        worker::drive::<false, _>(
            window(self.host),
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
        self.show_in(|host| host, lose, hand)
    }

    fn show_in<T: Send + 'static, B: Backend + BorrowMut<Host>>(
        self,
        backend: impl FnOnce(Host) -> B,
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
            hand(&mut Page {
                input,
                frames,
                #[cfg(feature = "uniform")]
                numbers: Default::default(),
            })
        });
        self.drive(backend, channels, lose).unwrap();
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

/// The frames before an update, with it, and once it has failed. `during` runs while it shows.
fn updated(page: &mut Page, during: impl FnOnce(&Frame)) -> [Frame; 3] {
    let first = page.wait(|f| target(f, "Check").is_some());
    let offer = page.press(&first, "Check", |f| target(f, "Update now").is_some());
    let frozen = page.press(&offer, "Update now", |f| f.step == Step::Freeze);
    page.show(&frozen);
    let next = page.wait(|f| f.step == Step::Replace);
    assert!(target(&next, "Evening").is_some());
    during(&next);
    // The release shows before one of its later frames fails.
    let counted = page.press(&next, "Increment", |f| target(f, "Count 1").is_some());
    page.send(Action::Live(Event::Failed(counted.receipt.id)));
    let back = page.wait(|f| target(f, "Morning").is_some());
    [first, next, back]
}

fn live(lose: Option<u32>) -> [Shown; 3] {
    let (f, install, next) = installed();
    open(&f, install, Some(&next)).show(lose, |page| {
        let frames = updated(page, |_next| {
            // The renderer lets go of the last cover and logo.
            #[cfg(feature = "uniform")]
            assert_eq!(_next.sheets.numbers()[1].len(), 2);
        });
        let mut sources = Default::default();
        frames.map(|f| shown(&f, &mut sources))
    })
}

/// The installed app, as the next launch finds it.
fn reopened(f: &Fixture) -> Installation {
    let folder = &f.embedded.directory;
    let receipt = package::blob(&fs::read(folder.join(ASSET)).unwrap());
    Installation::open(&bootstrap(f), receipt, folder, f.dir.path()).unwrap()
}

fn launched(f: &Fixture) -> [[u8; 3]; 3] {
    open(f, reopened(f), None).show(None, |page| {
        let first = page.wait(|f| target(f, "Check").is_some());
        shown(&first, &mut Default::default()).0
    })
}

#[test]
fn seeded_a_live_update_and_its_rollback_each_show_their_own_pictures() {
    let [(first, star), (next, heart), (back, same)] = live(None);
    assert_eq!(
        [first, next, back],
        [[MORNING; 3], [EVENING; 3], [MORNING; 3]]
    );
    assert!(star.is_some() && heart.is_some());
    assert!(
        star != heart && star == same,
        "the symbol of another release"
    );
}

#[test]
fn seeded_a_window_can_show_the_pictures_of_the_wrong_release() {
    assert_eq!(live(Some(0))[1].0, [MORNING; 3]);
    assert_eq!(live(Some(1))[2].0, [EVENING; 3]);
}

/// The uniform renderer finds a symbol by the name that the engine gives it, and an `svg` by its place.
#[cfg(feature = "uniform")]
#[test]
fn seeded_the_uniform_sheets_draw_the_symbol_and_the_svg_of_each_release() {
    let (f, install, next) = installed();
    let sheets = open(&f, install, Some(&next)).show(None, |page| {
        updated(page, |_| {}).map(|frame| frame.sheets.outlines())
    });
    let drawn = [MORNING, EVENING, MORNING].into_iter().zip(sheets);
    let symbols = drawn.map(|([red, green, blue], outlines)| {
        let (marks, symbols): (Vec<_>, Vec<_>) = outlines
            .into_iter()
            .partition(|(colour, _)| *colour == [red, green, blue, 255]);
        assert_eq!(marks.len(), 1, "the svg element");
        assert!(!symbols.is_empty(), "no symbol");
        symbols
    });
    let [star, heart, back] = symbols.collect::<Vec<_>>().try_into().unwrap();
    assert!(
        star != heart && star == back,
        "the symbol of another release"
    );
}

/// A window of a drawing app. Its pictures are those of its installation.
struct Drawing(Host);

impl Borrow<Host> for Drawing {
    fn borrow(&self) -> &Host {
        &self.0
    }
}

impl BorrowMut<Host> for Drawing {
    fn borrow_mut(&mut self) -> &mut Host {
        &mut self.0
    }
}

impl Backend for Drawing {
    fn surface(&self) -> Surface<'_> {
        Backend::surface(&self.0)
    }
    fn provider(&self) -> &impl crate::Http {
        Backend::provider(&self.0)
    }
    fn stale(&self) -> bool {
        Backend::stale(&self.0)
    }
    fn hold(&mut self) {
        Backend::hold(&mut self.0);
    }
    fn present(&mut self, painted: Painted, sizes: &[ImageSize]) -> Result<(), String> {
        Backend::present(&mut self.0, painted, sizes)
    }
    fn settle(&mut self) -> Result<(), String> {
        Backend::settle(&mut self.0)
    }
    fn input(&mut self, action: Action) -> Result<(), String> {
        Backend::input(&mut self.0, action)
    }
    #[cfg(feature = "commands")]
    fn pick_files(&mut self, _: Target, _: Option<&str>) -> Result<bool, String> {
        Ok(false)
    }
    #[cfg(feature = "sounds")]
    fn sounds(&mut self) -> &mut crate::sounds::Sounds {
        &mut self.0.sounds
    }
}

#[test]
fn seeded_an_update_of_a_drawing_keeps_the_pictures_of_its_installation() {
    let (f, install, _) = installed();
    let next = release("Evening", MORNING, "star-fill");
    let shown = open(&f, install, Some(&next)).show_in(Drawing, None, |page| {
        let mut sources = Default::default();
        updated(page, |_| {}).map(|frame| shown(&frame, &mut sources))
    });
    let [first, next, back] = shown;
    assert_eq!(first.0, [MORNING; 3]);
    assert!(first.1.is_some() && first == next && next == back);
}

/// A photo that is decoded on demand asks for this many pixels.
#[test]
fn seeded_a_live_window_opens_with_the_scale_of_its_display() {
    let (_f, install, _) = installed();
    let session = install.launch().unwrap();
    for (scale, pixels) in [(1, (8, 8)), (2, (16, 16))] {
        let (_, opening) = install.load(&session).unwrap().opening(scale);
        assert_eq!(opening.device((8., 8.)), pixels);
    }
}

/// The window keeps nothing of a release with pictures once it shows one without.
#[test]
fn seeded_a_release_without_pictures_ends_those_of_the_last_one() {
    let (f, install, _) = installed();
    let next = package(&SOURCE.replace("Morning", "Evening"), SLOTS).unwrap();
    let opened = open(&f, install, Some(&next));
    let drawings = opened.catalogue.values().map(std::sync::Arc::downgrade);
    let drawings: Vec<_> = drawings.collect();
    assert_eq!(drawings.len(), 1);
    opened.show(None, move |page| {
        let [_, _, back] = updated(page, |_| {
            assert!(drawings.iter().all(|drawing| drawing.strong_count() == 0));
        });
        assert_eq!(shown(&back, &mut Default::default()).0, [MORNING; 3]);
    });
}

#[test]
fn seeded_the_next_launch_and_its_rollback_each_show_their_own_pictures() {
    let (f, install, next) = installed();
    publish(&f, &install, 1, &next);
    assert_eq!(launched(&f), [EVENING; 3]);
    // One failed start keeps the release, and a second one ends it.
    drop(install.launch().unwrap());
    assert_eq!(launched(&f), [EVENING; 3]);
    drop(install.launch().unwrap());
    drop(install.launch().unwrap());
    assert_eq!(launched(&f), [MORNING; 3]);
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
        // A text above can put an edge between two pixels, which leaves fewer of the exact colour.
        let more_than_one = (SIDE * SIDE) as usize;
        hand.eventually(|w| matches!(counted(w), [old, 0] if old > more_than_one))
            .await;
        let [old, _] = counted(&hand.0);
        hand.click("1", "Check").await;
        hand.click("1", "Update now").await;
        // The new pictures stand where the old ones did.
        hand.eventually(|w| counted(w) == [0, old]).await;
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
            open(&f, install, Some(&next)).drive(|host| host, channels, None)
        })
    });
}
