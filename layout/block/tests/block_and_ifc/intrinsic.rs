//! The least and preferred widths of a block that holds text and floats.
use super::*;

fn ask_intrinsic(tree: &SimpleTree, root: NodeKey) -> MinMaxSizes {
    let FrameAnswer::Intrinsic(sizes) = uncached::question(
        tree,
        &FragmentArena::default(),
        &registry(),
        Question {
            node: root,
            solver: Solver::Block,
            kind: QuestionKind::Intrinsic(IntrinsicInput::new(HeightKnown::First)),
        },
    ) else {
        panic!("expected intrinsic sizes");
    };
    sizes
}

fn cleared_float(w: f32, side: FloatSide, clear: ClearSide) -> BoxStyle {
    BoxStyle {
        float: side,
        clear,
        ..sized(w, 20.)
    }
}

/// Side-aware float-run `max-content` accumulation across all four child classes
/// (floats, independent formatting contexts, normal in-flow blocks, and inline
/// runs), matching Blink/Chrome 156 (LLP 1236.001 D1).
#[test]
fn float_run_intrinsic_max_content_matches_chrome_across_all_child_classes() {
    // 1. Adjacent left + right floats: 50L + 30R -> min=50, max=80.
    {
        let mut t = SimpleTree::default();
        let root = t.insert(None, block());
        t.insert(Some(root), float(50., 20., FloatSide::Left));
        t.insert(Some(root), float(30., 20., FloatSide::Right));
        assert_eq!(
            ask_intrinsic(&t, root),
            MinMaxSizes {
                min_content: px(50),
                max_content: px(80),
            }
        );
    }

    // 2. Same-side clear: 50L, 30L clear:left -> min=50, max=50.
    {
        let mut t = SimpleTree::default();
        let root = t.insert(None, block());
        t.insert(Some(root), float(50., 20., FloatSide::Left));
        t.insert(
            Some(root),
            cleared_float(30., FloatSide::Left, ClearSide::Left),
        );
        assert_eq!(
            ask_intrinsic(&t, root),
            MinMaxSizes {
                min_content: px(50),
                max_content: px(50),
            }
        );
    }

    // 3a. Opposite-side clear with opposing float kept active:
    //     20L, 40R, 50L clear:left -> clears left (20), keeps 40R -> 50+40 = 90.
    {
        let mut t = SimpleTree::default();
        let root = t.insert(None, block());
        t.insert(Some(root), float(20., 20., FloatSide::Left));
        t.insert(Some(root), float(40., 20., FloatSide::Right));
        t.insert(
            Some(root),
            cleared_float(50., FloatSide::Left, ClearSide::Left),
        );
        assert_eq!(
            ask_intrinsic(&t, root),
            MinMaxSizes {
                min_content: px(50),
                max_content: px(90),
            }
        );
    }

    // 3b. Opposite-side clear with NO opposing float on cleared side:
    //     50L, 30R clear:right -> nothing on right to clear -> 50+30 = 80.
    {
        let mut t = SimpleTree::default();
        let root = t.insert(None, block());
        t.insert(Some(root), float(50., 20., FloatSide::Left));
        t.insert(
            Some(root),
            cleared_float(30., FloatSide::Right, ClearSide::Right),
        );
        assert_eq!(
            ask_intrinsic(&t, root),
            MinMaxSizes {
                min_content: px(50),
                max_content: px(80),
            }
        );
    }

    // 3c. Clear opposing side when float exists there:
    //     50L, 30R clear:left -> clears left (50), leaves 30R -> max(50, 30) = 50.
    {
        let mut t = SimpleTree::default();
        let root = t.insert(None, block());
        t.insert(Some(root), float(50., 20., FloatSide::Left));
        t.insert(
            Some(root),
            cleared_float(30., FloatSide::Right, ClearSide::Left),
        );
        assert_eq!(
            ask_intrinsic(&t, root),
            MinMaxSizes {
                min_content: px(50),
                max_content: px(50),
            }
        );
    }

    // 4. clear: both resets both sides:
    //    30L, 40R, 20L clear:both -> max(30+40, 20) = 70;
    //    30L, 40R, 80L clear:both -> max(30+40, 80) = 80.
    for (third, expected_min, expected_max) in [(20., 40, 70), (80., 80, 80)] {
        let mut t = SimpleTree::default();
        let root = t.insert(None, block());
        t.insert(Some(root), float(30., 20., FloatSide::Left));
        t.insert(Some(root), float(40., 20., FloatSide::Right));
        t.insert(
            Some(root),
            cleared_float(third, FloatSide::Left, ClearSide::Both),
        );
        assert_eq!(
            ask_intrinsic(&t, root),
            MinMaxSizes {
                min_content: px(expected_min),
                max_content: px(expected_max),
            }
        );
    }

    // 5. Float + independent BFC sibling (`overflow: hidden`):
    //    50L + 60px BFC -> 110px (sits beside float);
    //    50L + 30R + 60px BFC clear:left -> clears left (50), sits beside 30R -> 90px;
    //    50L + 30R + 60px BFC clear:both -> clears both -> max(80, 60) = 80px.
    for (right, clear, expected_max) in [
        (0., ClearSide::None, 110),
        (30., ClearSide::None, 140),
        (30., ClearSide::Left, 90),
        (30., ClearSide::Both, 80),
    ] {
        let mut t = SimpleTree::default();
        let root = t.insert(None, block());
        t.insert(Some(root), float(50., 20., FloatSide::Left));
        if right > 0. {
            t.insert(Some(root), float(right, 20., FloatSide::Right));
        }
        let mut bfc = sized(60., 20.);
        bfc.overflow = [Overflow::Hidden; 2];
        bfc.clear = clear;
        t.insert(Some(root), bfc);
        assert_eq!(
            ask_intrinsic(&t, root),
            MinMaxSizes {
                min_content: px(60),
                max_content: px(expected_max),
            },
            "right={right} clear={clear:?}"
        );
    }

    // 6. Float + normal in-flow block sibling flushes and resets the float run:
    //    50L + 60px block -> max(50, 60) = 60;
    //    50L + 20px block + 40L -> max(50, 20, 40) = 50.
    {
        let mut t = SimpleTree::default();
        let root = t.insert(None, block());
        t.insert(Some(root), float(50., 20., FloatSide::Left));
        t.insert(Some(root), sized(60., 20.));
        assert_eq!(
            ask_intrinsic(&t, root),
            MinMaxSizes {
                min_content: px(60),
                max_content: px(60),
            }
        );
    }
    {
        let mut t = SimpleTree::default();
        let root = t.insert(None, block());
        t.insert(Some(root), float(50., 20., FloatSide::Left));
        t.insert(Some(root), sized(20., 20.));
        t.insert(Some(root), float(40., 20., FloatSide::Left));
        assert_eq!(
            ask_intrinsic(&t, root),
            MinMaxSizes {
                min_content: px(50),
                max_content: px(50),
            }
        );
    }

    // 7. Floats + inline text (`floats-in-inline-content-intrinsic-size-001.html`):
    //    Using a 10px Ahem-equivalent shaper (`em: 10.`) so `"xxxx"` = 40px and `"xx"` = 20px:
    //    a) 50L + 30R + "xxxx" (40px) -> min=50, max=120.
    //    b) 50L + 30L clear:left + "xxxx" (40px) -> min=50, max=90.
    //    c) inline-encountered float between text runs: "xx" (20px) + 50L + "xx" (20px) -> min=50, max=90.
    //    d) inline-encountered clearing floats: 50L + "xxxx" (40px) + 30L clear:left + "xx" (20px)
    //       (no space between "xxxx" and "xx", so min-content joins "xxxxxx" = 60px, max = 50+60 = 110px;
    //       with a space "xxxx " + "xx", min-content = max(50, 40, 30, 20) = 50px, max = 50+70 = 120px).
    let ask_em10 = |tree: &SimpleTree, root: NodeKey| -> MinMaxSizes {
        let mut r = registry();
        r.block = |_, k| {
            Ok(Box::new(
                exact_layout_block::BlockFrame::new(k)
                    .with_font_services(Box::new(DeterministicShaper { em: 10. })),
            ))
        };
        let arena = FragmentArena::default();
        let mut frame = (r.factory(Solver::Block))(
            root,
            &QuestionKind::Intrinsic(IntrinsicInput::new(HeightKnown::First)),
        )
        .unwrap();
        let mut child: Option<FrameAnswer> = None;
        let mut shaping = Vec::new();
        loop {
            let mut ctx = StepContext {
                prior: None,
                tree,
                arena: &arena,
                node: root,
                key: None,
                child: child.map(Ok),
                child_proof: None,
                provisional: None,
                shaping: &shaping,
                inline_cache: None,
            };
            match frame.step(&mut ctx, &mut Budget::new(64)) {
                FrameStep::Continue => (),
                FrameStep::Refuse(e) => panic!("unexpected refusal: {e:?}"),
                FrameStep::Ask(q) => {
                    child = Some(uncached::question(tree, &arena, &r, q));
                }
                FrameStep::Shape(inputs) => {
                    shaping = inputs
                        .into_iter()
                        .map(|(_, i)| {
                            Ok(std::rc::Rc::new(
                                DeterministicShaper { em: 10. }.shape(&i.request()),
                            ))
                        })
                        .collect();
                }
                FrameStep::Finish(FrameAnswer::Intrinsic(sizes)) => return sizes,
                FrameStep::Finish(_) => panic!("expected intrinsic sizes"),
            }
        }
    };
    let font10 = TextStyle {
        font: FontStyle {
            size: 10.,
            ..Default::default()
        },
        line_height: Some(px(10)),
        ..Default::default()
    };
    {
        let mut t = SimpleTree::default();
        let root = t.insert(None, block());
        t.set_text_style(root, font10.clone());
        t.insert(Some(root), float(50., 20., FloatSide::Left));
        t.insert(Some(root), float(30., 20., FloatSide::Right));
        let span = t.insert(Some(root), BoxStyle::default());
        t.set_text_style(span, font10.clone());
        t.set_text(span, "xxxx".into());
        assert_eq!(
            ask_em10(&t, root),
            MinMaxSizes {
                min_content: px(50),
                max_content: px(120),
            }
        );
    }
    // Text without a box of its own still shares its line with the floats before it.
    {
        let mut t = SimpleTree::default();
        let root = t.insert(None, block());
        t.set_text_style(root, font10.clone());
        t.insert(Some(root), float(50., 20., FloatSide::Left));
        t.insert(Some(root), float(30., 20., FloatSide::Right));
        let text = t.insert(
            Some(root),
            BoxStyle {
                display: Display::Contents,
                ..Default::default()
            },
        );
        t.set_text_style(text, font10.clone());
        t.set_text(text, "xxxx".into());
        assert_eq!(
            ask_em10(&t, root),
            MinMaxSizes {
                min_content: px(50),
                max_content: px(120),
            }
        );
    }
    {
        let mut t = SimpleTree::default();
        let root = t.insert(None, block());
        t.set_text_style(root, font10.clone());
        t.insert(Some(root), float(50., 20., FloatSide::Left));
        t.insert(
            Some(root),
            cleared_float(30., FloatSide::Left, ClearSide::Left),
        );
        let span = t.insert(Some(root), BoxStyle::default());
        t.set_text_style(span, font10.clone());
        t.set_text(span, "xxxx".into());
        assert_eq!(
            ask_em10(&t, root),
            MinMaxSizes {
                min_content: px(50),
                max_content: px(90),
            }
        );
    }
    {
        let mut t = SimpleTree::default();
        let root = t.insert(None, block());
        t.set_text_style(root, font10.clone());
        let a = t.insert(Some(root), BoxStyle::default());
        t.set_text_style(a, font10.clone());
        t.set_text(a, "xx".into());
        t.insert(Some(root), float(50., 20., FloatSide::Left));
        let b = t.insert(Some(root), BoxStyle::default());
        t.set_text_style(b, font10.clone());
        t.set_text(b, "xx".into());
        assert_eq!(
            ask_em10(&t, root),
            MinMaxSizes {
                min_content: px(50),
                max_content: px(90),
            }
        );
    }
    {
        let mut t = SimpleTree::default();
        let root = t.insert(None, block());
        t.set_text_style(root, font10.clone());
        t.insert(Some(root), float(50., 20., FloatSide::Left));
        let a = t.insert(Some(root), BoxStyle::default());
        t.set_text_style(a, font10.clone());
        t.set_text(a, "xxxx".into());
        t.insert(
            Some(root),
            cleared_float(30., FloatSide::Left, ClearSide::Left),
        );
        let b = t.insert(Some(root), BoxStyle::default());
        t.set_text_style(b, font10.clone());
        t.set_text(b, "xx".into());
        assert_eq!(
            ask_em10(&t, root),
            MinMaxSizes {
                min_content: px(60),
                max_content: px(110),
            }
        );
    }
    {
        // Leading floats followed by whitespace-only inline content (committed == 0 lines)
        // must still contribute their leading float run width to max-content.
        let mut t = SimpleTree::default();
        let root = t.insert(None, block());
        t.set_text_style(root, font10.clone());
        t.insert(Some(root), float(50., 20., FloatSide::Left));
        t.insert(Some(root), float(30., 20., FloatSide::Left));
        let ws = t.insert(Some(root), BoxStyle::default());
        t.set_text_style(ws, font10);
        t.set_text(ws, "   ".into());
        assert_eq!(
            ask_em10(&t, root),
            MinMaxSizes {
                min_content: px(50),
                max_content: px(80),
            }
        );
    }
}

#[test]
fn pre_wrap_conditionally_hanging_spaces_count_toward_max_content() {
    for (text, white_space, min, max) in [
        ("The ", WhiteSpace::PreWrap, 48, 64),
        (" ", WhiteSpace::PreWrap, 0, 16),
        ("a \nb  ", WhiteSpace::PreWrap, 16, 48),
        ("The ", WhiteSpace::Normal, 48, 48),
        ("The ", WhiteSpace::Pre, 64, 64),
    ] {
        let mut t = SimpleTree::default();
        let root = t.insert(None, block());
        t.set_text(root, text.into());
        t.set_text_style(
            root,
            TextStyle {
                white_space,
                ..Default::default()
            },
        );
        assert_eq!(
            ask_intrinsic(&t, root),
            MinMaxSizes {
                min_content: px(min),
                max_content: px(max)
            },
            "{text:?} {white_space:?}"
        );
    }
}
