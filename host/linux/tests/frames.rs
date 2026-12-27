//! An app drawn into another program's picture (LLP 1231 D2).
use exact_linux::frames::{Frame, Frames, Held, Plan, Rect, Size, Value};
use exact_linux::{Answer, Calls, Host, Picture};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

const STEP: Duration = Duration::from_millis(20);

fn compile(source: &str) -> Plan {
    contract::compile(source).unwrap_or_else(|e| panic!("{e}"))
}

fn sized(source: &str, width: u32, height: u32, scale: f32) -> Result<Frames, String> {
    let size = Size {
        width,
        height,
        scale,
    };
    Frames::open(compile(source), size)
}

fn open(source: &str) -> Frames {
    sized(source, 64, 48, 1.).unwrap()
}

/// Blue, green, red and alpha.
fn pixel(frame: &Frame<'_>, x: usize, y: usize) -> [u8; 4] {
    let at = y * frame.stride + x * 4;
    frame.pixels[at..at + 4].try_into().unwrap()
}

fn area(x: i32, y: i32, w: i32, h: i32) -> Option<Rect> {
    Some(Rect::snap(x as f32, y as f32, w as f32, h as f32))
}

#[test]
fn seeded_clear_root_keeps_the_alpha_that_the_app_declares() {
    let mut frames = open(
        r##"component App
  view
    box width=20 height=10 background-color="#ff800080" translate="2px 50%"
"##,
    );
    let frame = frames.frame();
    assert_eq!((frame.width, frame.height, frame.stride), (64, 48, 256));
    assert_eq!(frame.damage, area(0, 0, 64, 48));
    // Each colour is stored times its alpha of 128.
    assert_eq!(pixel(&frame, 5, 5), [0, 64, 128, 128]);
    assert_eq!([pixel(&frame, 1, 5), pixel(&frame, 2, 4)], [[0; 4]; 2]);
    assert_eq!(pixel(&frame, 63, 47), [0; 4]);
    let text = |ink: &str| {
        format!("component App\n  view\n    text \"MMMM\" font-size=20 color=\"{ink}\"\n")
    };
    let mut labels = [text("white"), text("#ffffff80")].map(|source| open(&source));
    for (label, most) in labels.iter_mut().zip([255, 128]) {
        let frame = label.frame();
        let pixels = frame.pixels.chunks(4);
        // White ink stored times its coverage has four equal bytes.
        let odd = pixels.clone().find(|p| *p != [p[3]; 4]);
        assert_eq!(odd, None, "ink of {most}");
        assert_eq!(pixels.map(|p| p[3]).max(), Some(most));
    }
}

#[test]
fn seeded_round_corners_are_smooth_over_any_picture() {
    let view = |inside: &str| format!("component App\n  view\n{inside}");
    let plain = r#"    box width=40 height=40 border-radius=20 background-color="white"
"#;
    let clipped = r#"    box width=40 height=40 border-radius=20 overflow="hidden"
      box width=60 height=60 background-color="white"
"#;
    let mut shown = Vec::new();
    for source in [plain, clipped] {
        let mut frames = open(&view(source));
        let frame = frames.frame();
        // Laid over black and over white, the white disc has the same edge.
        let over = |x, y, under: u32| {
            let [ink, _, _, alpha] = pixel(&frame, x, y).map(u32::from);
            ink + under * (255 - alpha) / 255
        };
        for (x, y) in [(0, 0), (39, 0), (0, 39), (39, 39), (4, 4)] {
            assert_eq!([over(x, y, 0), over(x, y, 255)], [0, 255], "{x}, {y}");
        }
        assert_eq!([over(20, 20, 0), over(20, 20, 255)], [255, 255]);
        let mut area = 0.;
        let mut partial = 0;
        for (x, y) in (0..40).flat_map(|y| (0..40).map(move |x| (x, y))) {
            let [b, g, r, a] = pixel(&frame, x, y);
            assert_eq!([b, g, r], [a; 3], "{x}, {y}");
            assert_eq!(pixel(&frame, 39 - x, y), [a; 4], "{x}, {y}");
            assert_eq!(over(x, y, 255), 255, "{x}, {y}");
            let far = (x as f64 - 19.5).hypot(y as f64 - 19.5);
            assert!(a == 255 || far > 19.2, "{x}, {y} is inside with {a}");
            assert!(a == 0 || far < 20.8, "{x}, {y} is outside with {a}");
            partial += usize::from(!matches!(a, 0 | 255));
            area += f64::from(a) / 255.;
        }
        assert!(partial > 80, "{partial} partly covered pixels");
        assert!((area - 400. * std::f64::consts::PI).abs() < 1., "{area}");
        shown.push(frame.pixels.to_vec());
    }
    assert!(shown[0] == shown[1], "a clip and a box differ");
    // The ground stays inside the border, and the border's two edges are smooth.
    let mut ring = open(&view(
        r##"    box width=40 height=40 border-radius=20 border="4px solid #0000ff" background-color="#ff0000"
"##,
    ));
    let frame = ring.frame();
    let diagonal: Vec<_> = (0..20).map(|i| pixel(&frame, i, i)).collect();
    let outer = diagonal.iter().filter(|p| !matches!(p[3], 0 | 255));
    let outer: Vec<_> = outer.collect();
    assert!(
        !outer.is_empty() && outer.iter().all(|p| p[2] == 0),
        "{diagonal:?}"
    );
    let mixed = |p: &&[u8; 4]| p[0] > 0 && p[2] > 0;
    assert!(
        diagonal.iter().any(|p| mixed(&p) && p[3] == 255),
        "{diagonal:?}"
    );
    assert_eq!(
        [pixel(&frame, 20, 1), pixel(&frame, 20, 20)],
        [[255, 0, 0, 255], [0, 0, 255, 255]]
    );
    // The white ground of a button does not show around its black border.
    let mut button = open(
        r#"component App
  state n = 0
  action add
    n = n + 1
  view
    button "a" press=add width=40 height=30
"#,
    );
    let frame = button.frame();
    let rim = [(0, 0), (1, 0), (0, 1), (38, 29)].map(|(x, y)| pixel(&frame, x, y));
    assert!(
        rim.iter()
            .all(|p| p[..3] == [0; 3] && !matches!(p[3], 0 | 255)),
        "{rim:?}"
    );
}

const TIMED: &str = r#"component App
  state ticks = 0
  task tick mount
    every(250, step)
  action step
    ticks = ticks + 1
  view
    box width="100%" height="100%" background-color="white"
      box width=(ticks * 8) height=10 background-color="blue"
"#;

const MOVING: &str = r##"keyframes slide:
  from translate="0px 0px"
  to translate="40px 0px"
component App
  state shown = false
  task start mount
    after(200, show)
  action show
    shown = true
  view
    column
      box width=20 height=10 background-color="red" opacity=(shown ? 0.5 : 1) transition="opacity 1600ms linear"
      box width=10 height=10 background-color=(shown ? "#0000ff" : "#00ff00") transition="background-color 800ms linear"
      box width=10 height=10 background-color="black" animation="slide 2s linear infinite"
"##;

/// The pixels after `steps` steps of this length.
fn after(source: &str, step: Duration, steps: u32) -> Vec<u8> {
    let mut frames = open(source);
    for _ in 0..steps {
        frames.advance(step).unwrap();
    }
    frames.frame().pixels.to_vec()
}

#[test]
fn seeded_steps_give_the_frame_that_a_window_shows_at_that_time() {
    // Drive a session as the window's loop does: sleep to each deadline and wake it there.
    let mut window = Host::boot(compile(TIMED), "/", (), (), (64, 48)).unwrap();
    let clock = Rc::new(Cell::new(0.));
    let read = clock.clone();
    window.lend_clock(Box::new(move || read.get())).unwrap();
    window.frame().unwrap();
    while let Some(due) = window.deadline().filter(|&due| due <= 1000.) {
        clock.set(due);
        window.wake(due).unwrap();
        window.frame().unwrap();
    }
    let shown: Vec<u8> = (window.presented().unwrap().frame.pixels.iter())
        .flat_map(|word| word.to_le_bytes())
        .collect();
    let stepped = after(TIMED, STEP, 50);
    assert_eq!(
        &stepped[31 * 4..][..8],
        [255, 0, 0, 255, 255, 255, 255, 255]
    );
    assert!(stepped == shown, "the frame differs from the window's");
    // 2.03 seconds times 1000 is just below 2030 in binary.
    let late = TIMED.replace("every(250", "every(2030");
    let due = after(&late, Duration::from_millis(2030), 1);
    assert_eq!(due[..4], [255, 0, 0, 255]);
}

#[test]
fn seeded_motion_follows_the_steps_and_repeats_to_the_byte() {
    let stepped = after(MOVING, STEP, 50);
    assert!(stepped == after(MOVING, STEP, 50), "a second run differs");
    assert!(
        stepped == after(MOVING, STEP * 50, 1),
        "one long step differs"
    );
    let at = |x: usize, y: usize| &stepped[(y * 64 + x) * 4..][..4];
    // At one second the fade is halfway from 1 to 0.5, and the slide halfway along 40.
    assert_eq!(at(5, 5), [0, 0, 191, 191]);
    assert_eq!(at(5, 15), [255, 0, 0, 255]);
    // The colour is halfway from green to blue at 600 ms.
    let halfway = after(MOVING, STEP, 30);
    assert_eq!(halfway[(15 * 64 + 5) * 4..][..4], [127, 128, 0, 255]);
    assert_eq!([at(19, 25), at(20, 25)], [[0; 4], [0, 0, 0, 255]]);
    assert_eq!([at(29, 25), at(30, 25)], [[0, 0, 0, 255], [0; 4]]);
}

#[test]
fn seeded_keyframes_take_the_colour_scheme_of_their_node() {
    let source = r##"keyframes glow:
  from background-color="light-dark(#ff0000, #0000ff)"
  to background-color="light-dark(#ff0000, #0000ff)"
component App
  view
    column
      box width=10 height=10 color-scheme="dark" background-color="light-dark(#ff0000, #0000ff)"
      box width=10 height=10 color-scheme="dark" animation="glow 1s infinite"
      box width=10 height=10 animation="glow 1s infinite"
"##;
    let mut frames = open(source);
    frames.advance(STEP).unwrap();
    let frame = frames.frame();
    let [blue, red] = [[255, 0, 0, 255], [0, 0, 255, 255]];
    assert_eq!([5, 15, 25].map(|y| pixel(&frame, 5, y)), [blue, blue, red]);
}

#[test]
fn seeded_hidden_box_starts_its_motion_when_it_is_shown() {
    let source = r#"keyframes appear:
  from opacity=0
  to opacity=1
component App
  state shown = false
  action toggle
    shown = !shown
  view
    column display=(shown ? "flex" : "none")
      box width=10 height=10 background-color="black" animation="appear 1s linear both"
      box width=10 height=10 background-color="black" opacity=(shown ? 1 : 0) transition="opacity 1s linear"
"#;
    let mut frames = open(source);
    // The second time, the boxes have been shown before.
    for _ in 0..2 {
        frames.advance(STEP * 30).unwrap();
        frames.act("toggle", &[]).unwrap();
        let alphas = |frame: Frame<'_>| [5, 15].map(|y| pixel(&frame, 5, y)[3]);
        // A box that was not displayed has no earlier opacity to change from.
        assert_eq!(alphas(frames.frame()), [0, 255]);
        frames.advance(STEP * 25).unwrap();
        assert_eq!(alphas(frames.frame()), [128, 255]);
        frames.act("toggle", &[]).unwrap();
        assert_eq!(alphas(frames.frame()), [0, 0]);
    }
}

const COUNTER: &str = r#"component App
  state count = 0
  action add
    count = count + 1
  action set(n: number)
    count = n
  view
    column gap=4
      button press=add appearance="none" width=30 height=10 background-color="gray" testId="add"
        text "+"
      box width=(count * 8) height=10 background-color="blue"
"#;

#[test]
fn seeded_press_shows_in_the_next_frame_and_an_idle_step_reports_no_damage() {
    let mut frames = open(COUNTER);
    assert_eq!(frames.frame().damage, area(0, 0, 64, 48));
    frames.advance(STEP).unwrap();
    assert_eq!(frames.frame().damage, None);
    frames.press(5, 5).unwrap();
    let frame = frames.frame();
    assert_eq!(frame.damage, area(0, 14, 8, 10));
    assert_eq!(pixel(&frame, 4, 18), [255, 0, 0, 255]);
    // The damage of several steps is one rectangle.
    frames.press(5, 5).unwrap();
    frames.act("set", &[Value::Number(4.)]).unwrap();
    assert_eq!(frames.frame().damage, area(8, 14, 24, 10));
    frames.press(50, 40).unwrap();
    assert_eq!(frames.frame().damage, None);
    frames.key("Tab", Held::default()).unwrap();
    frames.key("Enter", Held::default()).unwrap();
    assert_eq!(pixel(&frames.frame(), 36, 18), [255, 0, 0, 255]);
}

#[test]
fn seeded_two_apps_in_one_program_share_no_state() {
    let mut one = open(COUNTER);
    let mut two = open(COUNTER);
    let mut timed = open(TIMED);
    let before = two.frame().pixels.to_vec();
    one.press(5, 5).unwrap();
    one.advance(STEP * 50).unwrap();
    two.advance(STEP).unwrap();
    assert!(one.frame().damage.is_some());
    let frame = two.frame();
    assert_eq!(frame.damage, None);
    assert!(frame.pixels == before);
    timed.advance(STEP).unwrap();
    assert_eq!(pixel(&timed.frame(), 0, 0), [255; 4]);
}

#[test]
fn seeded_scale_draws_and_presses_in_the_frames_own_pixels() {
    let mut frames = sized(COUNTER, 128, 96, 2.).unwrap();
    frames.frame();
    // Layout pixel 29 is the button's last. The next one is outside it.
    frames.press(60, 10).unwrap();
    assert_eq!(frames.frame().damage, None);
    frames.press(59, 19).unwrap();
    assert_eq!(frames.frame().damage, area(0, 28, 16, 20));
    for (width, scale) in [(0, 1.), (64, 0.), (64, f32::NAN), (64, 1000.)] {
        assert!(sized(COUNTER, width, 48, scale).is_err());
    }
}

const ROUTED: &str = r#"routes nav:
  home "/"
  score "/score"
component App
  view
    box width=10 height=10 background-color=(top(nav).name == "score" ? "red" : "blue")
"#;

#[test]
fn seeded_path_opens_a_route() {
    let mut frames = open(ROUTED);
    assert_eq!(pixel(&frames.frame(), 5, 5), [255, 0, 0, 255]);
    frames.open_path("/score").unwrap();
    assert_eq!(pixel(&frames.frame(), 5, 5), [0, 0, 255, 255]);
    assert!(frames.open_path("/missing").is_err());
}

#[test]
fn seeded_pictures_fill_the_images_that_ask_for_them() {
    let mut frames =
        open("component App\n  view\n    image \"badge\" width=8 height=8 aria-label=\"Badge\"\n");
    assert_eq!(pixel(&frames.frame(), 4, 4), [0; 4]);
    let badge = |source: &str| {
        (source == "badge").then(|| Picture {
            width: 1,
            height: 1,
            pixels: vec![0xff0000ff],
        })
    };
    frames.pictures(Box::new(badge)).unwrap();
    let frame = frames.frame();
    assert_eq!(frame.damage, area(0, 0, 8, 8));
    assert_eq!(pixel(&frame, 4, 4), [0, 0, 255, 255]);
}

/// Keeps the app's one call until the test answers it.
struct Kept(Rc<Cell<Option<Answer>>>);

impl Calls for Kept {
    fn call(&mut self, source: &str, _: &[Value], answer: Answer) {
        assert_eq!(source, "score");
        self.0.set(Some(answer));
    }
}

#[test]
fn seeded_poll_shows_an_answer_from_another_thread() {
    let source = r#"type Score = { points: number }
component App
  resource now = score() as shape Score else empty()
  view
    box width=(pending(now) ? 0 : now.points) height=10 background-color="blue"
"#;
    let kept = Rc::new(Cell::new(None));
    let size = Size {
        width: 64,
        height: 48,
        scale: 1.,
    };
    let calls = Kept(kept.clone());
    let mut frames = Frames::open_with(compile(source), calls, (), size).unwrap();
    assert_eq!(pixel(&frames.frame(), 5, 5), [0; 4]);
    let answer = kept.take().expect("opening asks for the score");
    let reply = move || answer.give(Ok(Value::record(vec![Value::Number(20.)])));
    std::thread::spawn(reply).join().unwrap();
    assert_eq!(frames.frame().damage, None);
    frames.poll().unwrap();
    assert_eq!(frames.frame().damage, area(0, 0, 20, 10));
}

#[test]
fn seeded_app_that_a_frame_cannot_show_is_refused_by_name() {
    for (view, named) in [
        ("box rotate=\"45deg\"", "rotate"),
        ("scroll height=10", "scroll"),
        ("input value=\"a\" aria-label=\"Name\"", "input"),
        ("box popover=\"auto\" id=\"menu\"", "popover"),
        ("text \"a\" transition=\"color 1s\"", "transition: color"),
        ("box transition=\"border-color 1s\"", "border-color"),
        ("box transition=\"all 1s\"", "transition: all"),
    ] {
        let source = format!("component App\n  view\n    {view}\n");
        let error = open_error(&source);
        assert!(error.to_lowercase().contains(named), "{view}: {error}");
    }
    let time = "type Now = { epochAtZero: number }\ncomponent App\n  resource now = exactTime() as shape Now\n  view\n    box\n";
    let error = open_error(time);
    assert!(error.contains("exactTime"), "{error}");
    for (stop, named) in [
        ("rotate=\"90deg\"", "@keyframes turn moves rotate"),
        (
            "transform=\"rotate(90deg)\"",
            "@keyframes turn moves transform",
        ),
    ] {
        let error = open_error(&format!(
            "keyframes turn:\n  to {stop}\ncomponent App\n  view\n    box animation=\"turn 1s\"\n"
        ));
        assert!(error.contains(named), "{error}");
    }
    let kept = "component App\n  state score = 0 persist\n  view\n    text `${score}`\n";
    let error = open_error(kept);
    assert!(error.contains("persist"), "{error}");
    let lang = "component App\n  state size = 7\n  action seek(n: number)\n    size = langOf(\"tile\").length + n\n  view\n    box id=\"tile\" width=size\n";
    let error = open_error(lang);
    assert!(error.contains("langOf"), "{error}");
}

fn open_error(source: &str) -> String {
    sized(source, 64, 48, 1.)
        .err()
        .unwrap_or_else(|| panic!("opened {source}"))
}

#[test]
fn seeded_pressed_link_to_another_site_is_the_callers_to_open() {
    let source = r#"routes nav:
  home "/"
  next "/next"
component App
  view
    column width="100%" height="100%" background-color=(top(nav).name == "next" ? "red" : "white")
      link "Site" href="https://a.example/x?y=1" width=30 height=10
      link "Next" href="/next" width=30 height=10
      link "File" href="file:///etc/passwd" width=30 height=10
"#;
    let mut frames = open(source);
    let site = ["https://a.example/x?y=1"];
    assert_eq!(frames.take_links(), [""; 0]);
    for _ in 0..2 {
        frames.press(5, 5).unwrap();
        assert_eq!(frames.take_links(), site);
        frames.advance(STEP).unwrap();
        frames.poll().unwrap();
        assert_eq!(frames.take_links(), [""; 0]);
    }
    // Presses between two calls wait in their order.
    frames.press(5, 5).unwrap();
    frames.press(5, 5).unwrap();
    assert_eq!(frames.take_links(), [site[0]; 2]);
    let mut keys = open(source);
    keys.key("Tab", Held::default()).unwrap();
    keys.key("Enter", Held::default()).unwrap();
    assert_eq!(keys.take_links(), site);
    frames.press(5, 25).unwrap();
    assert_eq!(frames.take_links(), [""; 0]);
    frames.press(5, 15).unwrap();
    assert_eq!(frames.take_links(), [""; 0]);
    assert_eq!(pixel(&frames.frame(), 60, 40), [0, 0, 255, 255]);
}
