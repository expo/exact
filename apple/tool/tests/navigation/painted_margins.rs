use super::super::paint_capture;
use super::{
    build, fixture, json, last,
    painted_backing::{appearance, near, samples},
    prepare_native, walk, Options, Result, Simulator, Value,
};

const ROOT_FILL: [u8; 3] = [190, 41, 109];

fn margin_points(stack: &Value) -> [[f64; 2]; 7] {
    let width = stack["navigationFrame"][2].as_f64().unwrap();
    let height = stack["navigationFrame"][3].as_f64().unwrap();
    let bar_y = stack["bar"][1].as_f64().unwrap();
    let bar_height = stack["bar"][3].as_f64().unwrap();
    assert!(bar_y >= 0. && bar_height >= 30., "{stack}");
    [
        [40., 20.],
        [width - 50., 20.],
        [30., bar_y + bar_height / 2.],
        [width - 35., bar_y + bar_height / 2.],
        [width / 3., height * 0.4],
        [width * 0.7, height * 0.7],
        [40., height - 14.],
    ]
}

#[test]
#[ignore = "reads external screen, bar and safe-area pixels in light and dark appearance"]
fn the_navigation_view_shows_the_root_fill_in_its_margins() -> Result<()> {
    prepare_native()?;
    let source = fixture("painted-margins", include_str!("painted_margins.contract"));
    let mut device = Simulator::create()?;
    let mut failures = Vec::new();
    for development in [true, false] {
        let product = build::build_app_from(
            Options {
                simulator: true,
                development,
                reference: false,
            },
            "painted-margins",
            &source,
        )?;
        for style in ["light", "dark"] {
            appearance(&device, style)?;
            for delay in [None, Some(0)]
                .into_iter()
                .take(if style == "light" { 2 } else { 1 })
            {
                let reading = paint_capture::walk(
                    &mut device,
                    &product,
                    &[],
                    delay,
                    |state, _, scale, shot| {
                        margin_points(&state["stack"])
                            .into_iter()
                            .all(|point| near(shot.at_point(point, scale), ROOT_FILL))
                    },
                )?;
                let record = last(&reading);
                let stack = &record["stack"];
                assert_eq!(record["refusal"], "");
                assert_eq!(stack["parent"], "SceneBox");
                let points = margin_points(stack);
                let colors = samples(&reading, &points);
                eprintln!(
                    "root margins dev={development} {style} delay={delay:?}: {stack} {colors:?}"
                );
                for (point, color) in points.into_iter().zip(colors) {
                    if !near(color, ROOT_FILL) {
                        failures.push(format!(
                            "dev={development} {style} delay={delay:?}: root point {point:?} had {color:?}"
                        ));
                    }
                }
            }
        }
    }
    a_page_fill_reaches_its_own_margins(&mut device, &mut failures)?;
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    device.delete()
}

#[test]
#[ignore = "reads the pixels around the bars of a tab, on a phone and beside an empty pane on a tablet"]
fn a_tab_continues_its_colour_from_the_first_frame() -> Result<()> {
    prepare_native()?;
    let source = fixture("tab-ground", include_str!("tab_ground.contract"));
    let product = build::build_app_from(
        Options {
            simulator: true,
            development: true,
            reference: false,
        },
        "tab-ground",
        &source,
    )?;
    let mut failures = Vec::new();
    for tablet in [false, true] {
        let mut device = if tablet {
            Simulator::pad(&format!("tab-ground-{}", std::process::id()))?
        } else {
            Simulator::create()?
        };
        appearance(&device, "light")?;
        let record = walk(&mut device, &product, "/", &[], "")?;
        assert_eq!(last(&record)["refusal"], "");
        let [width, height] = [2, 3].map(|at| {
            last(&record)["stack"]["navigationFrame"][at]
                .as_f64()
                .unwrap()
        });
        // Beside the title and the tab bar, and at the top of the empty pane.
        let points = if tablet {
            vec![[20., 60.], [600., 60.], [600., 120.]]
        } else {
            vec![[30., 80.], [width - 100., 80.], [20., height - 80.]]
        };
        for (point, color) in points.iter().zip(samples(&record, &points)) {
            if !near(color, ROOT_FILL) {
                failures.push(format!("tablet={tablet}: {point:?} had {color:?}"));
            }
        }
        device.delete()?;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}

/// A page continues its own colour, also over a root with another one, unless the page is a part of
/// its screen.
fn a_page_fill_reaches_its_own_margins(
    device: &mut Simulator,
    failures: &mut Vec<String>,
) -> Result<()> {
    const HOME: [u8; 3] = [22, 138, 205];
    const NIGHT: [u8; 3] = [16, 16, 24];
    const WHITE: [u8; 3] = [255; 3];
    let plain = include_str!("page_ground.contract");
    let painted = plain.replace("main width", "main background-color=\"#be296d\" width");
    assert_ne!(plain, painted);
    let plain = fixture("page-ground", plain);
    let painted = fixture("page-ground-painted", &painted);
    appearance(device, "light")?;
    for (source, development, rest) in [
        (&plain, true, WHITE),
        (&plain, false, WHITE),
        (&painted, false, ROOT_FILL),
    ] {
        let product = build::build_app_from(
            Options {
                simulator: true,
                development,
                reference: false,
            },
            "page-ground",
            source,
        )?;
        for (steps, wanted) in [
            (vec![], HOME),
            (vec![json!({"press":"Show detail"})], NIGHT),
            (
                vec![json!({"press":"Show detail"}), json!({"back":"true"})],
                HOME,
            ),
            (vec![json!({"press":"Show short"})], rest),
            (vec![json!({"press":"Show card"})], rest),
        ] {
            let record = walk(device, &product, "/", &steps, "")?;
            assert_eq!(last(&record)["refusal"], "");
            let stack = &last(&record)["stack"];
            let frame = &stack["navigationFrame"];
            let edge = |at: usize| frame[at].as_f64().unwrap();
            // This stack ends at the safe areas. The last point is in the lower one.
            assert!(edge(1) > 40., "{stack}");
            let mut points = margin_points(stack).to_vec();
            points.push([edge(2) / 4., edge(1) + edge(3) + 10.]);
            // The glass of the Back button lies over a pushed page.
            points.retain(|point| wanted == HOME || point[0] != 30.);
            if wanted == NIGHT {
                // The title of a pushed page is drawn once, over the page's own colour.
                let [y, height] = [1, 3].map(|at| stack["bar"][at].as_f64().unwrap());
                let title: Vec<[f64; 2]> = (0..180)
                    .map(|step| [edge(2) / 2. - 30. + f64::from(step) / 3., y + height / 2.])
                    .collect();
                // The clock is at the start of the status bar.
                let clock: Vec<[f64; 2]> = (0..180)
                    .map(|step| [45. + f64::from(step) / 3., y / 2. + 2.])
                    .collect();
                for (part, points) in [("title", title), ("clock", clock)] {
                    if !samples(&record, &points)
                        .iter()
                        .any(|rgb| rgb.iter().all(|&channel| channel > 200))
                    {
                        failures.push(format!(
                            "dev={development} {rest:?}: a dark page has a dark {part}"
                        ));
                    }
                }
            }
            for (point, color) in points.iter().zip(samples(&record, &points)) {
                // The short page and the card can colour part of the middle.
                let middle = point[1] > 200. && point[1] < 700.;
                if !near(color, wanted) && !(wanted == rest && middle) {
                    failures.push(format!(
                        "dev={development} {rest:?} page after {steps:?}: {point:?} had {color:?}, not {wanted:?}"
                    ));
                }
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "reads the pixels of a sheet behind its bar and the home indicator"]
fn a_sheet_page_fills_the_sheet_when_the_window_is_covered() -> Result<()> {
    prepare_native()?;
    let source = fixture("sheet-ground", include_str!("sheet_ground.contract"));
    let mut device = Simulator::create()?;
    for development in [true, false] {
        let options = Options {
            simulator: true,
            development,
            reference: false,
        };
        let product = build::build_app_from(options, "sheet-ground", &source)?;
        for (style, wanted) in [("light", [22, 138, 205]), ("dark", [16, 16, 24])] {
            appearance(&device, style)?;
            let steps = [json!({"press":"Show note"})];
            let record = walk(&mut device, &product, "/", &steps, "")?;
            assert_eq!(last(&record)["refusal"], "");
            let frame = &last(&record)["stack"]["navigationFrame"];
            let [width, height] = [2, 3].map(|at| frame[at].as_f64().unwrap());
            let points = [[40., 110.], [width / 2., 400.], [40., height - 14.]];
            for (point, color) in points.iter().zip(samples(&record, &points)) {
                assert!(
                    near(color, wanted),
                    "development={development} {style}: {point:?} had {color:?}"
                );
            }
        }
    }
    device.delete()
}

#[test]
#[ignore = "samples a pushed page and split detail through rotations and changes of paint"]
fn a_wrapped_surface_follows_its_page() -> Result<()> {
    let mut failures = Vec::new();
    for tablet in [false, true] {
        // Keep the phone on a single stack when it turns sideways.
        let split = include_str!("surface.contract");
        let stack = split.replace("minWidth=600", "minWidth=1000");
        let source = fixture("surface", if tablet { split } else { &stack });
        let product = build::build_app_from(
            Options {
                simulator: true,
                development: false,
                reference: false,
            },
            "surface",
            &source,
        )?;
        let name = format!("page-surface-{}", std::process::id());
        let mut device = if tablet {
            Simulator::pad(&name)?
        } else {
            Simulator::named(&name)?
        };
        for style in ["light", "dark"] {
            appearance(&device, style)?;
            let mut steps = vec![
                json!({"press":"Paper","wait-for-clock":"settle"}),
                json!({"orientation":"landscape","wait-for-clock":"settle"}),
            ];
            let grouped = if style == "light" {
                [255; 3]
            } else {
                [28, 28, 30]
            };
            let mut expected = vec![grouped; 2];
            if !tablet {
                steps.push(json!({"orientation":"portrait","wait-for-clock":"settle"}));
                expected.push(grouped);
            }
            if !tablet && style == "light" {
                let blue = [22, 138, 205];
                // Each press advances Paper by one mode. Opacity and height change without a new fill.
                for colour in [
                    [16, 16, 24],
                    blue,
                    ROOT_FILL, // clear
                    blue,
                    ROOT_FILL, // half opaque
                    blue,
                    ROOT_FILL,    // half height
                    [28, 28, 30], // dark scope
                    blue,         // mirrored bottom edge
                    blue,         // clear overlay
                    ROOT_FILL,    // inset from the bounds of a transparent bar’s page
                ] {
                    steps.push(json!({"press":"Next","wait-for-clock":"settle"}));
                    expected.push(colour);
                }
            }
            let sample_x = |width| if tablet { 620. } else { width * 0.73 };
            let record = paint_capture::walk(
                &mut device,
                &product,
                &steps,
                None,
                |state, index, scale, shot| {
                    if index == 0 {
                        return true;
                    }
                    // The simulator can still be presenting the preceding orientation.
                    let x = sample_x(state["stack"]["navigationFrame"][2].as_f64().unwrap());
                    x * scale < shot.width as f64
                        && near(shot.at_point([x, 20.], scale), expected[index - 1])
                },
            )?;
            let scale = record["scale"].as_f64().unwrap();
            let states = record["walk"].as_array().unwrap();
            let height = |state: &Value| state["stack"]["navigationFrame"][3].as_f64().unwrap();
            assert!(
                height(&states[2]) < height(&states[1]),
                "the window must turn"
            );
            if !tablet {
                assert_eq!(height(&states[1]), height(&states[3]));
            }
            for (index, wanted) in (1..).zip(expected) {
                let state = &states[index];
                assert_eq!(state["refusal"], "");
                assert_eq!(state["url"], "/paper");
                let stack = &state["stack"];
                let path = state["screenshot"].as_str().unwrap();
                let shot = super::super::Screenshot::open(std::path::Path::new(path));
                let frame = &stack["navigationFrame"];
                let width = frame[2].as_f64().unwrap();
                let bottom = frame[1].as_f64().unwrap() + height(state);
                let x = sample_x(width);
                let mut points = vec![[x, 20.], [x, bottom - 8.]];
                if tablet {
                    assert_eq!(stack["backing"], 0, "the sidebar keeps its material");
                } else if wanted == ROOT_FILL {
                    assert_eq!(stack["backing"], 0, "the root shows through");
                } else if index == 2 {
                    assert!(width > height(state));
                    points.extend([[10., 230.], [width - 10., 230.]]);
                }
                if index <= 3 {
                    points.push([x, bottom / 2.]);
                }
                for point in points {
                    let actual = shot.at_point(point, scale);
                    if !near(actual, wanted) {
                        failures.push(format!("tablet={tablet} {style} step {index} at {point:?} had {actual:?}, expected {wanted:?}"));
                    }
                }
            }
        }
        device.delete()?;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}
