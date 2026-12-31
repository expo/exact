//! `pan`, `panrelease` and `pancancel` without a window (LLP 1271.005 D15).
#![cfg(feature = "standard")]
mod support;
use exact_windows::{Button, Held, Input, Input::*};
use exact_windows_app::Standard;

type Display = exact_windows::Display<Standard>;

const NONE: Held = Held::NONE;
const ESCAPE: Input = Stroke("Escape", NONE, false);

fn open_at(source: &str, dpi: u32) -> Display {
    let mut display = support::open(source);
    let size = (200 * dpi / 96, 200 * dpi / 96);
    send(&mut display, [Resize(size, dpi), Expose]);
    display
}

fn send<const N: usize>(display: &mut Display, inputs: [Input; N]) {
    for input in inputs {
        support::send(display, input);
    }
}

fn down(x: i32, y: i32) -> Input {
    MouseDown(x, y, NONE)
}

/// A move with the button down that has not left the four pixels of a click.
fn near(x: i32, y: i32) -> Input {
    MouseMove(x, y, NONE, Button::Down)
}

fn drag(x: i32, y: i32) -> Input {
    MouseMove(x, y, NONE, Button::Dragged)
}

/// Release the button while the pointer moves this fast.
fn release(display: &mut Display, x: i32, y: i32, speed: [f32; 2]) {
    let message = display.targets().capture(MouseUp(x, y, NONE));
    let message = message.with_speed(speed);
    assert!(display.deliver(message, |frame, _| Ok(frame)).unwrap());
}

fn heard(display: &Display) -> String {
    let log = display.host.text("log").unwrap_or_default();
    log.trim_end().to_owned()
}

fn page(body: &str) -> String {
    format!(
        r##"component App:
  state log = ""
  state off = false
  state shown = true
  action pan(dx: number, dy: number):
    log = `${{log}}pan ${{dx}},${{dy}} `
  action drop(vx: number, vy: number):
    log = `${{log}}drop ${{vx}},${{vy}} `
  action stop:
    log = `${{log}}stop `
  action outer(dx: number, dy: number):
    log = `${{log}}outer ${{dx}},${{dy}} `
  action go:
    log = `${{log}}press `
  action start(e: PointerEvent):
    log = `${{log}}down `
  action move(e: PointerEvent):
    log = `${{log}}move `
  action end(e: PointerEvent):
    log = `${{log}}up `
  action close(dx: number, dy: number):
    log = `${{log}}pan ${{dx}},${{dy}} `
    off = true
  action open:
    showModal("ask")
  action hide(dx: number, dy: number):
    log = `${{log}}pan ${{dx}},${{dy}} `
    shown = false
  action ask(dx: number, dy: number):
    log = `${{log}}pan ${{dx}},${{dy}} `
    showModal("ask")
  view:
    column align-items="start" width=200 height=200:
{body}
      text log testId="log" position="absolute" top=160 left=0
"##
    )
}

/// A box from (20, 10) to (120, 50) with these attributes.
fn boxed(attributes: &str) -> String {
    page(&format!(
        "      column margin-left=20 margin-top=10 width=100 height=40 {attributes}:\n        text \"Drag\""
    ))
}

const ALL: &str = "pan=pan panrelease=drop pancancel=stop";

#[test]
fn seeded_a_drag_gives_its_distances_and_its_speed() {
    let mut display = open_at(&boxed(ALL), 96);
    // Four pixels are still a click, and a click is no drag.
    send(
        &mut display,
        [down(30, 20), near(34, 20), MouseUp(34, 20, NONE)],
    );
    assert_eq!(heard(&display), "");
    // The first distance is from the press. The last two places are outside the window.
    send(
        &mut display,
        [down(30, 20), near(33, 20), drag(36, 21), drag(36, 21)],
    );
    assert_eq!(heard(&display), "pan 6,1");
    send(&mut display, [drag(-20, 21), drag(-20, 400)]);
    // The release can be the first message from its place.
    release(&mut display, -30, 400, [-640., 12.5]);
    let all = "pan 6,1 pan -56,0 pan 0,379 pan -10,0 drop -640,12.5";
    assert_eq!(heard(&display), all);
    // Nothing goes on after the end.
    send(
        &mut display,
        [MouseMove(60, 20, NONE, Button::Up), Cancel, ESCAPE],
    );
    assert_eq!(heard(&display), all);
}

#[test]
fn seeded_distances_are_layout_pixels_at_any_scale() {
    let mut display = open_at(&boxed(ALL), 192);
    send(
        &mut display,
        [down(60, 40), drag(71, 40), MouseUp(71, 43, NONE)],
    );
    assert_eq!(heard(&display), "pan 5.5,0 pan 0,1.5 drop 0,0");
}

#[test]
fn seeded_touch_action_keeps_its_axis_for_the_scroller() {
    let list = page(&format!(
        "      scroll width=100 height=100:\n        column height=100 {ALL} touch-action=\"pan-y\":\n          text \"First\"\n        column height=300 pan=outer touch-action=\"pan-y\":\n          text \"Second\""
    ));
    let mut display = open_at(&list, 96);
    // The first move beyond the threshold decides for the whole press.
    send(
        &mut display,
        [
            down(30, 20),
            drag(32, 30),
            drag(90, 30),
            MouseUp(90, 30, NONE),
        ],
    );
    assert_eq!(heard(&display), "");
    // The wheel scrolls the list below a drag to the side, which goes on.
    let wheel = Wheel(40, 20, 100.);
    send(
        &mut display,
        [down(30, 20), drag(40, 22), wheel, drag(40, 60)],
    );
    send(&mut display, [MouseUp(40, 60, NONE)]);
    assert_eq!(heard(&display), "pan 10,2 pan 0,38 drop 0,0");
    send(
        &mut display,
        [down(30, 20), drag(40, 20), MouseUp(40, 20, NONE)],
    );
    assert_eq!(heard(&display), "pan 10,2 pan 0,38 drop 0,0 outer 10,0");
}

#[test]
fn seeded_a_drag_takes_the_press_of_a_button_inside_it() {
    let body = format!(
        "      column width=100 height=60 {ALL}:\n        button \"Go\" press=go pointerdown=start pointermove=move pointerup=end width=100 height=40"
    );
    let mut display = open_at(&page(&body), 96);
    send(&mut display, [down(30, 20), MouseUp(30, 20, NONE)]);
    assert_eq!(heard(&display), "down up press");
    // The button hears its pointer events, each before that of the drag. It is not pressed, even
    // when the pointer comes back.
    send(
        &mut display,
        [down(30, 20), drag(40, 20), MouseUp(30, 20, NONE)],
    );
    assert_eq!(
        heard(&display),
        "down up press down move pan 10,0 up pan -10,0 drop 0,0"
    );
}

#[test]
fn seeded_a_button_with_a_drag_is_pressed_only_by_a_click() {
    let body = format!("      button \"Go\" press=go {ALL} width=100 height=40");
    let mut display = open_at(&page(&body), 96);
    send(&mut display, [down(30, 20), MouseUp(31, 20, NONE)]);
    assert_eq!(heard(&display), "press");
    send(
        &mut display,
        [down(30, 20), drag(40, 20), MouseUp(30, 20, NONE)],
    );
    assert_eq!(heard(&display), "press pan 10,0 pan -10,0 drop 0,0");
}

#[test]
fn seeded_the_inner_of_two_drags_moves() {
    let body = "      column pan=outer width=100 height=80:\n        column pan=pan width=100 height=40:\n          text \"In\"";
    let mut display = open_at(&page(body), 96);
    send(
        &mut display,
        [down(30, 20), drag(40, 20), MouseUp(40, 20, NONE)],
    );
    send(
        &mut display,
        [down(30, 60), drag(40, 60), MouseUp(40, 60, NONE)],
    );
    assert_eq!(heard(&display), "pan 10,0 outer 10,0");
}

#[test]
fn seeded_escape_and_a_lost_mouse_interrupt_a_drag_once() {
    for (name, interruption) in [
        ("escape", ESCAPE),
        ("lost", Cancel),
        ("press", down(30, 20)),
    ] {
        for (handlers, end) in [
            (ALL, " stop"),
            ("pan=pan panrelease=drop", " drop 0,0"),
            ("pan=pan", ""),
        ] {
            let mut display = open_at(&boxed(handlers), 96);
            send(&mut display, [down(30, 20), near(32, 20), interruption]);
            assert_eq!(heard(&display), "", "{name}");
            send(
                &mut display,
                [Cancel, down(30, 20), drag(40, 20), interruption],
            );
            let all = format!("pan 10,0{end}");
            assert_eq!(heard(&display), all, "{name}");
            if !matches!(interruption, MouseDown(..)) {
                // The rest of the contact is no drag.
                send(&mut display, [drag(60, 20), MouseUp(60, 20, NONE)]);
                assert_eq!(heard(&display), all, "{name}");
            }
        }
    }
}

#[test]
fn seeded_escape_during_a_drag_leaves_the_dialog_open() {
    let body = format!(
        "      button \"Ask\" press=open width=100 height=40\n      dialog id=\"ask\" width=120 height=100:\n        column {ALL} width=100 height=60 testId=\"card\":\n          text \"Drag\""
    );
    let mut display = open_at(&page(&body), 96);
    send(&mut display, [down(30, 20), MouseUp(30, 20, NONE)]);
    // The dialog is in the middle of the window.
    let (x, y) = (60, 70);
    send(&mut display, [down(x, y), drag(x + 10, y), ESCAPE]);
    assert_eq!(heard(&display), "pan 10,0 stop");
    assert_eq!(display.host.view().companion.open_modals, ["ask"]);
    // The next Escape is for the dialog.
    send(&mut display, [ESCAPE]);
    assert!(display.host.view().companion.open_modals.is_empty());
}

#[test]
fn seeded_a_drag_ends_when_the_page_takes_its_element() {
    let button = |pan: &str| {
        format!("      button \"Go\" press=go disabled=off pan={pan} panrelease=drop pancancel=stop width=100 height=40")
    };
    let choice = "      column width=100 height=40 pan=(off ? none : close) panrelease=drop pancancel=stop:\n        text \"Drag\"";
    let hidden = "      column width=100 height=40 display=(off ? \"none\" : \"flex\") pan=close panrelease=drop pancancel=stop:\n        text \"Drag\"";
    let removed = "      if shown:\n        column width=100 height=40 pan=hide panrelease=drop pancancel=stop:\n          text \"Drag\"";
    let covered = "      column width=100 height=40 pan=ask panrelease=drop pancancel=stop:\n        text \"Drag\"\n      dialog id=\"ask\" width=80 height=60:\n        text \"Sure?\"";
    for (body, end) in [
        (button("close").as_str(), " stop"),
        (choice, " stop"),
        (covered, " stop"),
        (hidden, " stop"),
        // Nothing is left to hear the end.
        (removed, ""),
    ] {
        let mut display = open_at(&page(body), 96);
        send(&mut display, [down(30, 20), drag(40, 20)]);
        assert_eq!(heard(&display), format!("pan 10,0{end}"), "{body}");
        send(&mut display, [drag(60, 20), MouseUp(60, 20, NONE)]);
        assert_eq!(heard(&display), format!("pan 10,0{end}"), "{body}");
    }
}

/// The move that would begin or continue a drag first runs `pointermove`, whose action can take
/// the element.
#[test]
fn seeded_a_move_that_takes_the_element_drags_nothing() {
    let button = "button \"Go\" disabled=off pan=pan";
    let choice = "button \"Go\" pan=(off ? none : pan)";
    let hidden = "button \"Go\" display=(off ? \"none\" : \"flex\") pan=pan";
    let covered = "button \"Go\" pan=pan";
    for (body, act) in [
        (button, "off = true"),
        (choice, "off = true"),
        (hidden, "off = true"),
        (covered, "showModal(\"ask\")"),
    ] {
        // The second move takes the element, or the first.
        for (limit, before, end) in [(1, "", ""), (2, "pan 10,0 ", "stop")] {
            let body = format!(
                "      {body} pointermove=take panrelease=drop pancancel=stop width=100 height=40\n      dialog id=\"ask\" width=80 height=60:\n        text \"Sure?\""
            );
            let source = page(&body).replace(
                "  action stop:",
                &format!(
                    "  state moves = 0\n  action take(e: PointerEvent):\n    let next = moves + 1\n    moves = next\n    if next >= {limit}:\n      {act}\n  action stop:"
                ),
            );
            let mut display = open_at(&source, 96);
            send(&mut display, [down(30, 20), drag(40, 20), drag(50, 20)]);
            send(&mut display, [MouseUp(50, 20, NONE)]);
            assert_eq!(heard(&display), format!("{before}{end}").trim(), "{body}");
        }
    }
}

/// The action of `pointerdown` can remove the element or turn its `pan` off.
#[test]
fn seeded_a_drag_stays_with_the_element_of_its_press() {
    let source = r##"component App:
  state log = ""
  state rows = ["a"]
  state off = false
  action start(e: PointerEvent):
    log = `${log}down `
    rows = ["b"]
    off = true
  action pan(row: string, dx: number, dy: number):
    log = `${log}${row} ${dx},${dy} `
  view:
    column align-items="start" width=200 height=200:
      for row in rows key=row:
        column width=100 height=40 pointerdown=start pan=pan(row):
          text row
      column width=100 height=40 pointerdown=start pan=(off ? none : pan("c")):
        text "c"
      text log testId="log"
"##;
    for y in [20, 60] {
        let mut display = open_at(source, 96);
        send(&mut display, [down(30, y), drag(40, y), drag(50, y)]);
        send(&mut display, [MouseUp(50, y, NONE)]);
        assert_eq!(heard(&display), "down", "{y}");
    }
}

/// A part of a dialog can stand outside its card.
#[test]
fn seeded_a_drag_beside_the_card_leaves_the_dialog_open() {
    let body = format!(
        "      button \"Ask\" press=open width=100 height=40\n      dialog id=\"ask\" closedby=\"any\" width=80 height=60 padding=0 overflow=\"visible\":\n        column {ALL} position=\"absolute\" left=0 top=70 width=80 height=30 testId=\"grip\":\n          text \"Drag\""
    );
    let mut display = open_at(&page(&body), 96);
    send(&mut display, [down(30, 20), MouseUp(30, 20, NONE)]);
    assert_eq!(display.host.view().companion.open_modals, ["ask"]);
    let shown = display.host.presented().unwrap();
    let (grip, card) = (shown.pointers[0].0.rect, shown.card.unwrap());
    let (x, y) = (grip.x + 40, grip.y + 20);
    assert!(y > card.y + card.h);
    send(&mut display, [down(x, y), drag(x + 10, y)]);
    send(&mut display, [MouseUp(x + 10, y, NONE)]);
    assert_eq!(heard(&display), "pan 10,0 drop 0,0");
    assert_eq!(display.host.view().companion.open_modals, ["ask"]);
    // A press beside the card still closes it.
    send(&mut display, [down(5, 10), MouseUp(5, 10, NONE)]);
    assert!(display.host.view().companion.open_modals.is_empty());
}

/// The page can move between a message of the window and the turn that reads it.
#[test]
fn seeded_a_release_over_a_page_that_moved_keeps_its_speed() {
    let mut display = open_at(&boxed(ALL), 96);
    send(&mut display, [down(30, 20), drag(40, 20)]);
    let late = display.targets().capture(MouseUp(50, 20, NONE));
    send(&mut display, [Resize((210, 200), 96), Expose]);
    let late = late.with_speed([500., 0.]);
    assert!(display.deliver(late, |frame, _| Ok(frame)).unwrap());
    assert_eq!(heard(&display), "pan 10,0 pan 10,0 drop 500,0");
}

/// A divider between two panes, as in a workspace with a sidebar.
#[test]
fn seeded_a_divider_moves_with_the_pointer_and_settles() {
    let source = r##"component App:
  state wide = 80
  state from = 80
  derive side = min(max(wide, 40), 160)
  action pull(dx: number, dy: number):
    wide = wide + dx
  action settle(vx: number, vy: number):
    let next = vx < -500 ? 40 : side
    wide = next
    from = next
  action undo:
    wide = from
  view:
    row width=200 height=200:
      column width=side flex-shrink=0 testId="side":
        text "Files"
      column width=8 height=200 cursor="ew-resize" pan=pull panrelease=settle pancancel=undo
      column flex=1:
        text "Editor"
"##;
    let mut display = open_at(source, 96);
    let wide = |display: &Display| support::bounds(display, "side")[2];
    send(&mut display, [down(84, 100), drag(94, 100)]);
    assert_eq!(wide(&display), 90);
    // Past its limit the divider waits until the pointer is back.
    send(&mut display, [drag(190, 100), drag(174, 100)]);
    assert_eq!(wide(&display), 160);
    send(&mut display, [drag(134, 100), MouseUp(134, 100, NONE)]);
    assert_eq!(wide(&display), 130);
    // The divider went with it, so the next drag starts there.
    send(&mut display, [down(134, 100), drag(104, 100)]);
    assert_eq!(wide(&display), 100);
    send(&mut display, [Cancel]);
    assert_eq!(wide(&display), 130);
    send(&mut display, [down(134, 100), drag(120, 100)]);
    release(&mut display, 110, 100, [-900., 0.]);
    assert_eq!(wide(&display), 40);
}
