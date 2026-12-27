//! An app drawn into another program's picture (LLP 1231 D2).
use exact_linux::frames::{Frame, Frames, Held, Plan, Rect, Size, Surroundings, Value};
use exact_linux::{Answer, Calls, Host, Picture};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, SystemTime};

const STEP: Duration = Duration::from_millis(20);

fn compile(source: &str) -> Plan {
    contract::compile(source).unwrap_or_else(|e| panic!("{e}"))
}

const SMALL: Size = Size {
    width: 64,
    height: 48,
    scale: 1.,
};

fn sized(source: &str, width: u32, height: u32, scale: f32) -> Result<Frames, String> {
    let size = Size {
        width,
        height,
        scale,
    };
    Frames::open(compile(source), size)
}

fn open(source: &str) -> Frames {
    Frames::open(compile(source), SMALL).unwrap()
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

/// These minutes after the start of 1970, in a zone two hours east of UTC.
fn at_minute(minutes: u64) -> Surroundings {
    Surroundings {
        time: SystemTime::UNIX_EPOCH + Duration::from_secs(minutes * 60),
        utc_offset: 120,
        time_zone: "Africa/Cairo".into(),
        ..Default::default()
    }
}

#[test]
fn seeded_time_and_scheme_change_while_the_clock_stands() {
    let clock = |label: &str| {
        format!(
            r##"component App
  state now = 0
  resource time = exactTime()
  task tick mount
    every(60000, step)
  action step
    now = performanceNow()
  view
    column background-color="light-dark(#ffffff, #000000)" width="100%" height="100%"
      text {label} font-size=20 color="light-dark(#000000, #ffffff)"
"##
        )
    };
    let shown = |label: &str, around: &Surroundings| {
        let source = clock(&format!("\"{label}\""));
        let mut frames = Frames::open_in(compile(&source), (), (), SMALL, around).unwrap();
        frames.frame().pixels.to_vec()
    };
    let source = clock("formatTime(time.epochAtZero + now, time.timeZone, \"short\")");
    let mut around = at_minute(61);
    let mut frames = Frames::open_in(compile(&source), (), (), SMALL, &around).unwrap();
    assert!(frames.frame().pixels == shown("3:01 AM", &around));
    // The app's own minute passes.
    frames.advance(Duration::from_secs(60)).unwrap();
    assert!(frames.frame().pixels == shown("3:02 AM", &around));
    around = at_minute(125);
    frames.surround(&around).unwrap();
    assert!(frames.frame().pixels == shown("4:05 AM", &around));
    around.dark = true;
    frames.surround(&around).unwrap();
    let frame = frames.frame();
    assert_eq!(pixel(&frame, 63, 47), [0, 0, 0, 255]);
    assert!(frame.pixels == shown("4:05 AM", &around));
    frames.surround(&around).unwrap();
    assert_eq!(frames.frame().damage, None);
}

#[test]
fn seeded_reduced_motion_shows_the_end_and_selects_the_other_transition() {
    let source = r##"keyframes pulse:
  from opacity=0
  to opacity=1
type Media = { prefersReducedMotion: bool }
component App
  state away = false
  resource media = exactViewport() as shape Media
  action toggle
    away = !away
  view
    column
      box width=10 height=10 background-color="black" translate=(away ? "40px 0px" : "0px 0px") transition=(media.prefersReducedMotion ? "none" : "translate 1s linear")
      box width=10 height=10 background-color="black" translate=(away ? "40px 0px" : "0px 0px") transition="translate 1s linear"
      box width=10 height=10 background-color="black" animation="pulse 1s linear infinite"
      box width=10 height=10 background-color="black" translate="4px" animation="pulse 2s linear both"
"##;
    let mut frames = open(source);
    let left = |frame: Frame<'_>| {
        [5, 15, 25, 35].map(|y| (0..64).find(|&x| pixel(&frame, x, y)[3] == 255))
    };
    frames.act("toggle", &[]).unwrap();
    frames.advance(STEP * 25).unwrap();
    assert_eq!(left(frames.frame()), [Some(20), Some(20), None, None]);
    let mut around = Surroundings {
        reduced_motion: true,
        ..Default::default()
    };
    frames.surround(&around).unwrap();
    // The endless animation leaves its box as it is styled.
    let ended = [Some(40), Some(40), Some(0), Some(4)];
    assert_eq!(left(frames.frame()), ended);
    frames.act("toggle", &[]).unwrap();
    assert_eq!(left(frames.frame())[..2], [Some(0), Some(0)]);
    around.reduced_motion = false;
    frames.surround(&around).unwrap();
    frames.act("toggle", &[]).unwrap();
    frames.advance(STEP * 25).unwrap();
    assert_eq!(left(frames.frame())[..2], [Some(20), Some(20)]);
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

/// Ten rows of 12 pixels in a port of 30, with one that can be pressed.
const ROWS: &str = r##"keyframes appear:
  from opacity=0
  to opacity=1
component App
  state picks = 0
  action pick
    picks = picks + 1
  action ask
    showModal("sure")
  view
    column
      box height=6 width=64
      column width=40 height=30 overflow-y="auto" border-radius=4
        box width=40 height=60 flex-shrink=0 background-color="white"
        button press=pick appearance="none" flex-shrink=0 width=40 height=12 background-color="red" aria-label="Pick"
        box width=40 height=48 flex-shrink=0 background-color="blue"
      box width=picks height=4 background-color="black"
      dialog id="sure" width=20 height=20 background-color="lime"
        column
          button press=pick appearance="none" width=20 height=10 background-color="yellow" aria-label="Pick here"
          button appearance="none" commandfor="sure" command="close" width=20 height=10 background-color="black" animation="appear 1s linear both" aria-label="Close"
"##;

#[test]
fn seeded_scrolled_row_is_drawn_and_pressed_where_it_shows() {
    let [white, red, blue] = [[255; 4], [0, 0, 255, 255], [255, 0, 0, 255]];
    let mut frames = open(ROWS);
    assert_eq!(pixel(&frames.frame(), 20, 30), white);
    // Outside the port, and without a move, nothing scrolls.
    frames.scroll(50, 20, 40.).unwrap();
    frames.scroll(20, 20, -9.).unwrap();
    assert_eq!(frames.frame().damage, None);
    frames.scroll(20, 20, 40.).unwrap();
    let frame = frames.frame();
    // The row is 60 into the content, so it now starts 20 below the top of the port.
    assert_eq!(
        [25, 26, 35].map(|y| pixel(&frame, 20, y)),
        [white, red, red]
    );
    // It would reach 38, two pixels past the end of the port.
    assert_eq!([36, 37].map(|y| pixel(&frame, 20, y)), [[0; 4]; 2]);
    assert_eq!(pixel(&frame, 0, 35), [0; 4]);
    for (y, picked) in [(37, 0), (25, 0), (30, 1)] {
        frames.press(20, y).unwrap();
        let shown = (0..3).filter(|&x| pixel(&frames.frame(), x, 37)[3] == 255);
        assert_eq!(shown.count(), picked, "a press at {y}");
    }
    frames.scroll(20, 20, 1e6).unwrap();
    assert_eq!(pixel(&frames.frame(), 20, 35), blue);
    // The end holds the last 30 of 120 pixels. From there, 40 back shows the row at 16.
    frames.scroll(20, 20, -40.).unwrap();
    let frame = frames.frame();
    assert_eq!(
        [15, 16, 27, 28].map(|y| pixel(&frame, 20, y)),
        [white, red, red, blue]
    );
    frames.scroll(20, 20, -1e6).unwrap();
    frames.scroll(20, 20, 40.).unwrap();
    assert_eq!(
        [25, 26].map(|y| pixel(&frames.frame(), 20, y)),
        [white, red]
    );
    let mut dense = Frames::open(
        compile(ROWS),
        Size {
            width: 128,
            height: 96,
            scale: 2.,
        },
    )
    .unwrap();
    dense.scroll(40, 40, 80.).unwrap();
    assert_eq!([51, 52].map(|y| pixel(&dense.frame(), 40, y)), [white, red]);
}

#[test]
fn seeded_dialog_takes_every_press_until_it_closes() {
    let mut frames = open(ROWS);
    frames.scroll(20, 20, 40.).unwrap();
    frames.advance(STEP * 100).unwrap();
    let picks = |frames: &mut Frames| {
        frames.key("Escape", Held::default()).unwrap();
        let frame = frames.frame();
        (0..8).filter(|&x| pixel(&frame, x, 37)[3] == 255).count()
    };
    // After a press, the button that the dialog focuses is not inverted.
    frames.press(60, 45).unwrap();
    frames.act("ask", &[]).unwrap();
    // The dialog is in the middle, 22 from the left and 14 from the top.
    let frame = frames.frame();
    assert_eq!(pixel(&frame, 30, 18), [0, 255, 255, 255]);
    // Its motion starts when it opens.
    assert_eq!(pixel(&frame, 30, 28), [0, 255, 0, 255]);
    // The page shows through a wash of black at 77 of 255.
    assert_eq!(pixel(&frame, 63, 47), [0, 0, 0, 77]);
    assert_eq!(pixel(&frame, 10, 30), [0, 0, 178, 255]);
    frames.press(10, 30).unwrap();
    frames.scroll(10, 30, -40.).unwrap();
    assert_eq!(frames.frame().damage, None);
    frames.press(30, 18).unwrap();
    assert_eq!(picks(&mut frames), 1);
    assert_eq!(pixel(&frames.frame(), 63, 47), [0; 4]);
    // The covered row takes a press again.
    frames.press(10, 30).unwrap();
    assert_eq!(picks(&mut frames), 2);
    frames.act("ask", &[]).unwrap();
    frames.press(30, 28).unwrap();
    assert_eq!(pixel(&frames.frame(), 63, 47), [0; 4]);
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
    let calls = Kept(kept.clone());
    let mut frames = Frames::open_with(compile(source), calls, (), SMALL).unwrap();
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
        ("list height=10", "list"),
        ("box overflow-x=\"auto\"", "overflow-x"),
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
    let page = "type Page = { hasFocus: bool }\ncomponent App\n  resource page = exactPage() as shape Page\n  view\n    box\n";
    let error = open_error(page);
    assert!(error.contains("exactPage"), "{error}");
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
    let chosen = "component App\n  state on = false\n  view\n    text \"a\" transition=(on ? \"none\" : \"color 1s\")\n";
    let error = open_error(chosen);
    assert!(error.contains("transition: color"), "{error}");
    let ended = "component App\n  action end\n    close()\n  view\n    button \"End\" press=end\n";
    let error = open_error(ended);
    assert!(error.contains("close()"), "{error}");
    let kept = "component App\n  state score = 0 persist\n  view\n    text `${score}`\n";
    let error = open_error(kept);
    assert!(error.contains("persist"), "{error}");
    let lang = "component App\n  state size = 7\n  action seek(n: number)\n    size = langOf(\"tile\").length + n\n  view\n    box id=\"tile\" width=size\n";
    let error = open_error(lang);
    assert!(error.contains("langOf"), "{error}");
}

fn open_error(source: &str) -> String {
    Frames::open(compile(source), SMALL)
        .err()
        .unwrap_or_else(|| panic!("opened {source}"))
}
