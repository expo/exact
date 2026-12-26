use super::*;

#[test]
fn seeded_field_tail_stops_after_one_cell_of_overhang() {
    let tail = "Wi界é i";
    let text = format!("{}{tail}", "hidden ".repeat(8));
    for (secure, shown) in [(false, tail), (true, "******")] {
        let end = font::width(shown) as i32 + 1;
        assert_eq!(field_tail(&text, end - 16, secure), (tail, end));
        assert_eq!(field_tail(tail, end, secure), (tail, end));
    }
}

#[test]
fn seeded_bitmap_batch_falls_back_in_the_middle_of_a_line() {
    let mut frame = Frame::new(40, 18, GROUND);
    let clip = Clip::to(frame.bounds());
    let mut quads = Vec::new();
    let first = Rect {
        x: 0,
        y: 0,
        w: 1,
        h: 1,
    };
    assert!(solid(&mut quads, first, SQUARE, clip, INK));
    quads.resize(MAX_QUADS - 1, quads[0]);
    let mut expected = frame.clone();
    expected.fill(first, SQUARE, clip, INK);
    expected.text("AB", 2, 0, 1, clip, INK);
    let mut slot = Some(&mut quads);
    caption::<true>(&mut frame, &mut slot, "AB", (2, 0), 1, clip, INK);
    assert!(slot.is_none() && quads.is_empty());
    assert_eq!(frame, expected);
}

#[test]
fn seeded_distant_text_skips_wrap_but_keeps_visible_overflow() {
    let collect = |text: &str, white_space, scale, top, y, h| {
        let label = Label {
            id: 0,
            text,
            rect: Rect::new(0, top, 2, 1),
            clip: Clip::to(Rect::new(0, y, 2, h)),
            ink: INK,
            button: false,
            white_space,
        };
        let mut lines = Vec::new();
        wrapped_for_paint(label, scale, |line, _, _| lines.push(line.to_owned()));
        lines
    };
    use WhiteSpace::*;
    let height = font::LINE as i32 * 2;
    for space in [Normal, Nowrap, Pre, PreLine, PreWrap] {
        for text in ["a b c", "\n\nA", " \n\n x  ", "ä 文 x", ""] {
            let lines = font::wrap(text, Some(1), space);
            let last = lines.len() as i32 * height;
            assert_eq!(collect(text, space, 2, -last, -1, 1), lines);
            assert!(collect(text, space, 2, -400_000, 0, 1).is_empty());
            assert_eq!(collect(text, space, 2, 0, 0, height), lines[..1]);
            let two = &lines[..lines.len().min(2)];
            assert_eq!(collect(text, space, 2, 0, 0, height + 1), two);
        }
    }
    assert_eq!(collect("\n\nA", Pre, 2, -3 * height + 1, 0, 1).len(), 3);
    assert!(!collect("x", Pre, u32::MAX, i32::MIN, i32::MAX, 1).is_empty());
}

#[test]
fn filled_rules_and_borders_preserve_half_point_ink() {
    struct Display(Grid);
    impl Native for Display {
        fn grid(&self) -> Grid {
            self.0
        }
    }
    let draw = |size: usize, raw: [f32; 4], paint: Paint, vertical| {
        let n = size as u32;
        let mut display = Display(Grid::new((4, 4), (n, n)));
        let mut frame = Frame::new(n, n, 0xffff_ffff);
        let [x, y, w, h] = raw;
        boxed::<false>(
            &mut frame,
            &paint,
            (Rect::snap(x, y, w, h), SQUARE, raw),
            Clip::to(Rect::snap(0., 0., 4., 4.)),
            255,
            &mut None,
            &mut display,
        );
        let mut ink: Vec<_> = (0..size)
            .map(|i| 255 - frame.pixels[if vertical { i } else { i * size }] as u8)
            .collect();
        ink.drain(..ink.iter().take_while(|&&v| v == 0).count());
        ink
    };
    let black = 0x0000_00ff;
    let fill = Paint {
        background_light: black,
        ..Paint::default()
    };
    let right = Paint {
        right: 0.5,
        right_light: black,
        ..Paint::default()
    };
    let bottom = Paint {
        bottom: 0.5,
        bottom_light: black,
        ..Paint::default()
    };
    let page = [0., 0., 4., 4.];
    for (size, want) in [
        (4, vec![128]),
        (6, vec![191]),
        (8, vec![255]),
        (12, vec![128, 255]),
    ] {
        assert_eq!(draw(size, [3.5, 0., 0.5, 4.], fill, true), want);
        assert_eq!(draw(size, page, right, true), want);
        assert_eq!(draw(size, [0., 3.5, 4., 0.5], fill, false), want);
        assert_eq!(draw(size, page, bottom, false), want);
    }
    assert_eq!(draw(4, [3.75, 0., 0.5, 4.], fill, true), [64]);
}
