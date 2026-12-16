use exact_windows::Program;

const BLOCKS: &str = r##"component App:
  view:
    column(width=360, height=48, position="relative", overflow="hidden", background-color="#ffffff", border-radius=0):
      text("██████████████████", position="absolute", left=-3, top=-20, width=900, font-size=72, opacity=0.5, color="#ff0000")
      box(position="absolute", left=92, top=0, width=22, height=48, background-color="#0000ff")
"##;

fn program() -> Program {
    compile(include_str!("labels.contract"))
}

fn compile(source: &str) -> Program {
    let plan = contract::compile(source).unwrap();
    Program::decode(&plan.encode(), "/").unwrap()
}

#[test]
fn multilingual_plan_is_admitted() {
    program();
    compile(BLOCKS);
}

#[cfg(all(windows, feature = "directwrite"))]
mod native {
    use super::{compile, program, BLOCKS};
    use exact_windows::{Display, Frame, Input::*};

    fn colored(frame: &Frame) -> bool {
        frame.pixels.iter().any(|pixel| {
            let [_, r, g, b] = pixel.to_be_bytes();
            r != g || g != b
        })
    }

    #[test]
    fn seeded_color_glyph_and_click_after_reflow() {
        let open = |plan: &_| Display::open(plan, (620, 460), 96, || {}).unwrap();
        let mut bitmap = open(&program());
        bitmap.dispatch(Expose, |f, _| Ok(f)).unwrap();
        assert!(!colored(&bitmap.host.presented().unwrap().frame));
        let mut display = open(&program().with_directwrite());
        let mut send = |input| {
            display.dispatch(input, |f, _| Ok(f)).unwrap();
            let image = display.host.presented().unwrap();
            assert!(colored(&image.frame), "lost the color globe");
            image.controls[0].rect
        };
        let wide = send(Expose);
        let narrow = send(Resize((360, 660), 144));
        assert!(narrow.y > wide.y);
        assert_eq!(send(Expose), narrow);
        let x = (narrow.x + 8) * 3 / 2;
        let y = (narrow.y + 8) * 3 / 2;
        send(Down(x, y));
        send(Up(x, y));
        assert_eq!(display.host.text("status").as_deref(), Some("أهلاً وسهلاً"));
    }

    fn render(source: &str) -> Frame {
        let program = compile(source).with_directwrite();
        let mut display = Display::open(&program, (372, 320), 96, || {}).unwrap();
        let mut shown = None;
        display
            .composed(
                display.targets().capture(Expose),
                None,
                |base, commands, _| {
                    assert!(commands.is_empty());
                    shown = Some(base.clone());
                    Ok((base, commands))
                },
            )
            .unwrap();
        shown.unwrap()
    }

    #[test]
    fn seeded_native_ink_respects_clip_opacity_and_paint_order() {
        let open = render(BLOCKS);
        let clipped = render(&BLOCKS.replace("border-radius=0", "border-radius=24"));
        let mut cut = 0;
        for y in 0..48 {
            for x in 0..360 {
                let before = open.pixel(x, y).unwrap();
                let after = clipped.pixel(x, y).unwrap();
                if (92..114).contains(&x) {
                    assert_eq!(after, 0xff0000ff);
                    continue;
                }
                if after != before {
                    assert_eq!(after, 0xffffffff);
                    assert!(!(24..336).contains(&x));
                    cut += 1;
                }
            }
        }
        assert!(cut > 40);
        for x in [8, 88, 120, 254, 255, 256, 257, 352] {
            let [alpha, red, green, blue] = clipped.pixel(x, 24).unwrap().to_be_bytes();
            assert_eq!((alpha, red, green), (255, 255, blue));
            assert!((126..=130).contains(&green), "column {x} has green {green}");
        }
        assert!(clipped
            .pixels
            .iter()
            .skip(48 * 372)
            .all(|&v| v == 0xffffffff));
    }

    #[test]
    fn seeded_native_label_and_title_each_reject_question_marks() {
        let source = include_str!("labels.contract");
        let actual = render(source);
        for (word, missing) in [("مرحبا", "?????"), ("שלום", "????")] {
            let replacement = render(&source.replace(word, missing));
            assert!(actual != replacement, "missing {word}");
        }
    }
}
