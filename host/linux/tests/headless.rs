//! CPU exports from one Contract session (LLP 1231 D2).
use exact_linux::headless::{Picture, Session};

const PAGE: &str = r##"component App
  state currentFrame = 0
  action seek(n: number)
    currentFrame = n
  view
    column width="100%" height="100%" background-color=(currentFrame == 3 ? "#143659" : "#badeff")
      text `${currentFrame}`
"##;

#[test]
fn seeded_first_input_and_later_frames_pair_pixels_with_their_own_tree() {
    // The opening revision still awaits presentation when the first input arrives.
    let mut movie = Session::compile(PAGE, (48, 24)).unwrap();
    let mut still = Session::compile(PAGE, (48, 24)).unwrap();
    let first = movie.render_frame("seek", 3).unwrap();
    assert_eq!((first.width, first.height), (48, 24));
    assert_eq!(first.pixels.len(), 48 * 24);
    assert_eq!(first.pixels[48 * 24 - 1], 0xff143659);
    let tree = first.tree().unwrap();
    assert_eq!(tree[0].frame, (0., 0., 48., 24.));
    assert_eq!(tree[0].children[0].name, "3");
    let revision = first.revision;
    let storage = first.pixels.as_ptr();

    let repeated = movie.render().unwrap();
    assert_eq!(repeated.revision, revision);
    assert_eq!(repeated.pixels.as_ptr(), storage);
    let next = movie.render_frame("seek", 0).unwrap();
    assert!(next.revision > revision);
    assert_eq!(next.pixels.last(), Some(&0xffbadeff));
    let initial = still.render().unwrap();
    assert_eq!(initial.tree().unwrap()[0].children[0].name, "0");
    assert_eq!(next.tree().unwrap(), initial.tree().unwrap());
    assert_eq!(next.pixels, initial.pixels);
    assert_eq!(tree[0].children[0].name, "3");
}

#[test]
fn seeded_missing_or_malformed_image_never_becomes_a_blank_still() {
    let source = "component App\n  view\n    image \"tile\" width=2 height=1 aria-label=\"Tile\"\n";
    let mut session = Session::compile(source, (2, 1)).unwrap();
    let tile = |pixels| Picture {
        width: 2,
        height: 1,
        pixels,
    };
    assert!(session.render().err().unwrap().contains("tile"));
    assert!(session.set_image("tile", tile(vec![0])).is_err());
    session
        .set_image("tile", tile(vec![0x56789aff, 0x00000080]))
        .unwrap();
    assert_eq!(session.render().unwrap().pixels, [0xff56789a, 0xff7f7f7f]);
}

#[test]
fn seeded_invalid_size_action_and_unsupported_drawing_fail_with_a_remedy() {
    for size in [(0, 1), (1, 0), (u32::MAX, 2), (4096, 4097)] {
        assert!(Session::compile(PAGE, size)
            .err()
            .unwrap()
            .contains("pixels"));
    }
    let mut session = Session::compile(PAGE, (48, 24)).unwrap();
    let error = session.render_frame("missing", 3).err().unwrap();
    assert!(
        error.contains("missing") && error.contains("number"),
        "{error}"
    );
    assert_eq!(
        session.render().unwrap().tree().unwrap()[0].children[0].name,
        "0"
    );
    let dashed = "component App\n  view\n    column border=\"1px dashed #000000\"\n";
    let error = Session::compile(dashed, (48, 24)).err().unwrap();
    assert!(
        error.contains("border") && error.contains("solid"),
        "{error}"
    );
}

#[test]
fn seeded_only_the_requested_frame_needs_a_picture() {
    let source = r#"component App
  state currentFrame = 0
  action seek(n: number)
    currentFrame = n
  view
    image (currentFrame == 0 ? "opening" : "title") width=1 height=1
"#;
    let mut session = Session::compile(source, (1, 1)).unwrap();
    let title = Picture {
        width: 1,
        height: 1,
        pixels: vec![0x123456ff],
    };
    session.set_image("title", title).unwrap();
    assert_eq!(
        session.render_frame("seek", 4).unwrap().pixels,
        [0xff123456]
    );
    assert!(session
        .render_frame("seek", 0)
        .err()
        .unwrap()
        .contains("opening"));
    assert!(session.render().is_err());
    assert_eq!(
        session.render_frame("seek", 2).unwrap().pixels,
        [0xff123456]
    );
}

#[test]
fn seeded_unsupported_glyph_is_never_exported_as_a_question_mark() {
    let mut session =
        Session::compile("component App\n  view\n    text \"Café\"\n", (60, 32)).unwrap();
    let error = session.render().err().unwrap();
    assert!(error.contains('é') && error.contains("image"), "{error}");
}
