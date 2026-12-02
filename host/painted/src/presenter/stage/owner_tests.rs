//! The stage under the owner layout (LLP 1123, stage 5): a sheet's routes
//! are owners in blocks of their own, which the sheet's handle bands.
use super::*;

/// A pixel's colour.
fn color(frame: &Pixmap, y: f32) -> [u8; 3] {
    let c = frame.pixel(206, y as u32).unwrap();
    [c.red(), c.green(), c.blue()]
}

/// The sheet opened from `open`, at rest, under the owner layout.
fn opened(source: &str, open: &str) -> Presenter<()> {
    let mut p = phone_source(source);
    p.host.runner_mut().kernel_mut().set_owner_layout(true);
    tap(&mut p, open);
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    after(&mut p, rest);
    p
}

/// The top of the sheet sliding out after a Back, a frame into its exit.
fn leaving(p: &mut Presenter<()>) -> f32 {
    assert!(p.system_back(p.host().now()));
    p.run_commands(|| ());
    after(p, 16.0);
    let top = p.stage.closing.first().unwrap().top.at(p.host.now());
    assert!(top > STATUS + 1.0, "its exit plays: {top}");
    top
}

#[test]
fn under_the_owner_layout_a_sheets_route_lies_below_its_handle_shown_and_leaving() {
    const GREEN: [u8; 3] = [0, 255, 0];
    let source = APP.replace(
        r#"text "Top of the modal" testId="form-body""#,
        r##"text "Top of the modal" testId="form-body"
            column testId="form-mark" height=20 background-color="#00ff00""##,
    );
    let mut p = opened(&source, "open-form");
    let route = p.host().kernel().node(id(&p, "route-form")).unwrap().frame;
    assert!(near(route.y, SHEET_HANDLE), "{route:?}");
    let body = rect(&mut p, "form-body");
    assert!(near(body.1, STATUS + SHEET_HANDLE), "{body:?}");
    let mark = rect(&mut p, "form-mark");
    let below = mark.1 + mark.3 / 2.0 - STATUS;
    assert_eq!(color(&p.frame(), STATUS + below), GREEN);
    let top = leaving(&mut p);
    let frame = p.frame();
    assert_eq!(color(&frame, top + below), GREEN, "{top}");
    assert_ne!(color(&frame, top + below - SHEET_HANDLE), GREEN, "{top}");
}

/// The route paints its colour over its whole block, the handle's strip
/// included, as a controller view paints its root's (LLP 1123 D3), though
/// its box clips what it holds.
#[test]
fn under_the_owner_layout_a_sheets_route_paints_its_colour_behind_the_handle() {
    const BLUE: [u8; 3] = [0, 0, 255];
    let source = APP.replace(
        r#"testId="route-form" position="absolute" inset=0"#,
        r##"testId="route-form" position="absolute" inset=0 background-color="#0000ff" overflow="hidden""##,
    );
    let mut p = opened(&source, "open-form");
    assert_eq!(color(&p.frame(), STATUS + 10.0), BLUE);
    let top = leaving(&mut p);
    assert_eq!(color(&p.frame(), top + 10.0), BLUE, "{top}");
}
