use crate::{Display, Input::*, Program};
use windows::core::Interface;

const MARKS: &str = r##"component App:
  state first = true
  action move:
    first = !first
  view:
    column width=300:
      button "Next" width=80 height=36 press=move
      text:
        text "Ticket" background-color=(first ? "#00ff00" : "transparent")
        text " to Ticket"
      text:
        text "Red" color="#ff0000"
        text " and black"
"##;

/// The layouts held for one text, by identity.
fn held(display: &Display, text: &str) -> Vec<*mut std::ffi::c_void> {
    let labels = display.view.labels.as_ref().unwrap();
    let held = labels.layouts.values().filter(|l| l.text.as_ref() == text);
    held.map(|l| l.layout.as_raw()).collect()
}

#[test]
fn seeded_a_moving_mark_reuses_its_layout_and_mixed_ink_stays_out() {
    let plan = contract::compile(MARKS).unwrap();
    let program = Program::decode(&plan.encode(), "/").unwrap();
    let program = program.with_directwrite();
    let mut display = Display::open(&program, (300, 120), 96, || {}).unwrap();
    let marks = |d: &Display| {
        let pixels = &d.host.presented().unwrap().frame.pixels;
        pixels.contains(&0xff00ff00)
    };
    display.dispatch(Expose, |f, _| Ok(f)).unwrap();
    let before = held(&display, "Ticket to Ticket");
    assert!(before.len() == 1 && marks(&display));
    for input in [Down(30, 18), Up(30, 18), Expose] {
        display.dispatch(input, |f, _| Ok(f)).unwrap();
    }
    assert!(!marks(&display));
    assert_eq!(held(&display, "Ticket to Ticket"), before);
    // Its brushes belong to one render target.
    assert!(held(&display, "Red and black").is_empty());
}

const ROWS: &str = r##"component App:
  state warm = false
  action mark:
    warm = !warm
  view:
    column width=500 height="100%":
      button "Mark" width=80 height=30 press=mark
      list flex-grow=1 flex-basis=0:
        for n in range(40) key=n:
          li padding-top=3 padding-bottom=3:
            text `Message ${n}` font-weight=600 color=(warm ? "#aa3300" : "#000000")
            row gap=9:
              text "Reply" color="#33445588"
              text "Reply" color="#33445588"
              text `Here is the wide body of message ${n}, past the edge` white-space="nowrap"
"##;

/// Where the pixels of each kept label are.
fn kept(display: &Display) -> Vec<*const u32> {
    let labels = display.view.labels.as_ref().unwrap();
    let kept = labels.kept.labels.values();
    kept.map(|drawn| drawn.pixels.as_ptr()).collect()
}

fn open(source: &str, size: (u32, u32), dpi: u32) -> Display {
    let plan = contract::compile(source).unwrap();
    let program = Program::decode(&plan.encode(), "/").unwrap();
    let mut display = Display::open(&program.with_directwrite(), size, dpi, || {}).unwrap();
    display.dispatch(Expose, |f, _| Ok(f)).unwrap();
    display
}

#[test]
fn seeded_a_kept_label_shows_what_a_new_window_draws() {
    for (size, wide, dpi) in [
        ((260, 200), (420, 200), 96),
        ((325, 250), (525, 250), 120),
        ((520, 400), (840, 400), 192),
    ] {
        let act = |display: &mut Display, inputs: &[crate::Input]| {
            for &input in inputs {
                display.dispatch(input, |f, _| Ok(f)).unwrap();
            }
        };
        let press = [Down(20, 12), Up(20, 12)];
        let mut display = open(ROWS, size, dpi);
        let mut offset = 0.;
        let same = |display: &Display, (size, dpi), offset, warm: bool| {
            let mut fresh = open(ROWS, size, dpi);
            act(&mut fresh, if warm { &press } else { &[] });
            act(&mut fresh, &[Wheel(100, 150, offset)]);
            let [shown, fresh] = [display, &fresh].map(|d| d.host.presented().unwrap());
            assert_eq!(shown.scrollers, fresh.scrollers);
            assert!(shown.frame == fresh.frame, "{offset} at {dpi}, {warm}");
        };
        for step in [5., 38., 200., -23., 0.5] {
            let before = kept(&display);
            act(&mut display, &[Wheel(100, 150, step)]);
            offset += step;
            same(&display, (size, dpi), offset, false);
            if step == 5. {
                let after = kept(&display);
                let stay = before.iter().filter(|label| after.contains(label));
                assert_eq!(stay.count(), before.len(), "drawn again at {dpi}");
            }
        }
        act(&mut display, &press);
        same(&display, (size, dpi), offset, true);
        // At so near a scale, a label at the left edge still covers the same pixels.
        for (size, dpi) in [(wide, dpi), (wide, dpi - 1)] {
            act(&mut display, &[Resize(size, dpi)]);
            same(&display, (size, dpi), offset, true);
        }
    }
}

#[test]
fn seeded_a_label_larger_than_the_frame_is_drawn_without_being_kept() {
    // Some lines have ink at both edges of the frame, so a run could go on into the next line.
    for (ink, dpi) in [("#223344", 96), ("#22334480", 96), ("#223344", 192)] {
        let source = format!(
            r#"component App:
  view:
    column width=200 height=120:
      text "mil ———" font-size=72 line-height="60px" white-space="nowrap" color="{ink}"
"#
        );
        let [short, tall] =
            [50, 120].map(|height| open(&source, (200 * dpi / 96, height * dpi / 96), dpi));
        assert!(kept(&short).is_empty() && kept(&tall).len() == 1);
        let [short, tall] = [&short, &tall].map(|d| &d.host.presented().unwrap().frame.pixels);
        assert!(short.iter().any(|&p| p != short[0]));
        assert!(short[..] == tall[..short.len()], "{ink} at {dpi}");
    }
}

#[test]
fn seeded_the_quick_blend_gives_the_pixels_of_the_exact_one() {
    for alpha in 0..=255 {
        for under in 0..=255 {
            for ink in [
                alpha << 24,
                alpha * 0x0101_0101,
                alpha << 24 | alpha / 2 << 8,
            ] {
                let pixel = 0xff00_0000 | under << 16 | (255 - under) << 8 | under;
                let mut exact = pixel;
                super::blend(&mut exact, ink, 255);
                assert_eq!(super::cover(pixel, ink), exact, "{ink:x} over {pixel:x}");
            }
        }
    }
}

#[test]
fn seeded_the_labels_that_enter_take_one_drawing() {
    // The CPU draws the button itself, and the walk records the labels after it.
    let source = r##"component App:
  view:
    column width=300 height="100%":
      text "Head"
      button "Next" width=80 height=30
      list flex-grow=1 flex-basis=0:
        for n in range(200) key=n:
          li height=24:
            text `Message ${n}` white-space="nowrap"
"##;
    let mut display = open(source, (300, 400), 96);
    let drawings = |display: &Display| {
        let labels = display.view.labels.as_ref().unwrap();
        labels.software.as_ref().unwrap().drawings
    };
    let before = (kept(&display).len(), drawings(&display));
    let wheel = Wheel(100, 200, 96.);
    display.dispatch(wheel, |f, _| Ok(f)).unwrap();
    assert!(kept(&display).len() >= before.0 + 4);
    assert_eq!(drawings(&display), before.1 + 1);
}
