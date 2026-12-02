//! The stage under the owner layout (LLP 1123, stage 5): a sheet's routes
//! are owners in blocks of their own, which the sheet's handle bands.
use super::*;

/// The frame `ms` on, rendered once.
fn sample(p: &mut Presenter<()>, ms: f64) -> std::sync::Arc<Pixmap> {
    let now = p.host().now() + ms;
    p.tick(now);
    p.frame()
}

/// A pixel's colour, down the sheet's middle.
fn color(frame: &Pixmap, y: f32) -> [u8; 3] {
    let c = frame.pixel(206, y as u32).unwrap();
    [c.red(), c.green(), c.blue()]
}

#[test]
fn under_the_owner_layout_a_sheets_route_lies_below_its_handle_shown_and_leaving() {
    const GREEN: [u8; 3] = [0, 255, 0];
    let source = APP.replace(
        r#"text "Top of the modal" testId="form-body""#,
        r##"text "Top of the modal" testId="form-body"
            column testId="form-mark" height=20 background-color="#00ff00""##,
    );
    let mut p = phone_source(&source);
    p.host.runner_mut().kernel_mut().set_owner_layout(true);
    tap(&mut p, "open-form");
    let rest = p.stage_settles_at().unwrap() - p.host().now();
    let shown = sample(&mut p, rest);
    let route = p.host().kernel().node(id(&p, "route-form")).unwrap().frame;
    assert!(near(route.y, SHEET_HANDLE), "{route:?}");
    let body = rect(&mut p, "form-body");
    assert!(near(body.1, STATUS + SHEET_HANDLE), "{body:?}");
    let mark = rect(&mut p, "form-mark");
    let below = mark.1 + mark.3 / 2.0 - STATUS;
    assert_eq!(color(&shown, STATUS + below), GREEN);
    // A frame into its exit after a Back, its kept drawing as it lay
    assert!(p.system_back(p.host().now()));
    p.run_commands(|| ());
    let leaving = sample(&mut p, 16.0);
    let top = p.stage.closing.first().unwrap().top.at(p.host.now());
    assert!(top > STATUS + 1.0, "its exit plays: {top}");
    assert_eq!(color(&leaving, top + below), GREEN, "{top}");
    assert_ne!(color(&leaving, top + below - SHEET_HANDLE), GREEN, "{top}");
}

/// While an authored part scales a route into a sheet, its bar keeps its
/// place against the route's border box, posed with it.
#[test]
fn under_the_owner_layout_a_scaled_route_in_a_sheet_keeps_its_bar() {
    let grows = "keyframes grow\n  from scale=0.5\nstyle Grows\n  ::view-transition-new\n    animation=\"grow 400ms linear both\"\ncomponent App";
    let source = APP.replace("component App", grows).replace(
        r#"testId="route-settings" position="absolute" inset=0
            text "Settings, inside the sheet""#,
        r#"class=Grows testId="route-settings" position="absolute" inset=0
            header
              text "Settings" role="heading"
            text "Settings, inside the sheet""#,
    );
    let mut p = phone_source(&source);
    p.host.runner_mut().kernel_mut().set_owner_layout(true);
    tap(&mut p, "open-info");
    after(&mut p, 1000.0);
    tap(&mut p, "open-settings");
    after(&mut p, 200.0);
    let route = id(&p, "route-settings");
    let items = &p.brush.stage.sheets;
    let at = (items.iter())
        .position(|item| matches!(item, Item::Route { id, .. } if *id == route))
        .expect("the arriving route");
    let Item::Route { place, .. } = items[at] else {
        unreachable!()
    };
    let bar = (items[at..].iter())
        .find_map(|item| match item {
            Item::Picture(_, ts) => Some(*ts),
            _ => None,
        })
        .expect("its bar");
    let frame = p.host().kernel().node(route).unwrap().frame;
    let inset = (frame.x, frame.y);
    let posed = place.at(inset);
    assert!(posed.sx < 0.99, "the part scales it: {posed:?}");
    // The bar in the route's own space: where it lies above the border box, unscaled
    let own = posed.invert().unwrap().pre_concat(bar);
    let (dx, dy) = (-inset.0, SHEET_HANDLE - inset.1);
    let unscaled = (own.sx - 1.0).abs() < 1e-3 && (own.sy - 1.0).abs() < 1e-3;
    assert!(
        unscaled && near(own.tx, dx) && near(own.ty, dy),
        "{own:?} against {dx} {dy}"
    );
}
