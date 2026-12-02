//! The stage under the owner layout (LLP 1123, stage 5): a sheet's routes
//! are owners in blocks of their own, which the sheet's handle bands.
use super::*;

/// Under the owner layout a sheet's route is an owner whose band is the
/// sheet's handle: it lies below the handle in its block, as it shows and in
/// the drawing its sheet keeps as it slides out (LLP 1123 D2).
#[test]
fn under_the_owner_layout_a_sheets_route_lies_below_its_handle_shown_and_leaving() {
    let source = APP.replace(
        r#"text "Top of the modal" testId="form-body""#,
        r##"text "Top of the modal" testId="form-body"
            column testId="form-mark" height=20 background-color="#00ff00""##,
    );
    let mut p = phone_source(&source);
    p.host.runner_mut().kernel_mut().set_owner_layout(true);
    tap(&mut p, "open-form");
    after(&mut p, 1000.0);
    let route = p.host().kernel().node(id(&p, "route-form")).unwrap().frame;
    assert!(near(route.y, SHEET_HANDLE), "{route:?}");
    let body = rect(&mut p, "form-body");
    assert!(near(body.1, STATUS + SHEET_HANDLE), "{body:?}");
    // The mark's middle, below the sheet's top
    let below = rect(&mut p, "form-mark").1 + 10.0 - STATUS;
    let marked = |p: &mut Presenter<()>, y: f32| red(p, 206, y as u32) == 0;
    assert!(marked(&mut p, STATUS + below));
    assert!(p.system_back(p.host().now()));
    p.run_commands(|| ());
    after(&mut p, 16.0);
    let top = p.stage.closing.first().unwrap().top.at(p.host.now());
    assert!(top > STATUS + 1.0, "its exit plays: {top}");
    assert!(marked(&mut p, top + below), "{top}");
    assert!(!marked(&mut p, top + below - SHEET_HANDLE), "{top}");
}
