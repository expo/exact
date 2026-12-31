use super::{
    build, fixture, json, last,
    painted_backing::{appearance, near, samples},
    prepare_native, walk, walk_capturing, Options, Result, Simulator,
};

#[test]
#[ignore = "presents a commanded sheet and checks its routed UIKit subtree on an owned simulator"]
fn a_painted_stack_stays_inside_its_sheet() -> Result<()> {
    prepare_native()?;
    let source = fixture("painted-sheet", include_str!("painted_sheet.contract"));
    let mut device = Simulator::create()?;
    pushed_visit_changes_presenter(&mut device)?;
    first_sheet_preserves_the_home_link_frame(&mut device)?;
    let steps = [json!({"press":"Open sheet"})];
    for development in [true, false] {
        let product = build::build_app_from(
            Options {
                simulator: true,
                development,
                reference: false,
            },
            "painted-sheet",
            &source,
        )?;
        for style in ["light", "dark"] {
            appearance(&device, style)?;
            let record = walk(&mut device, &product, "/", &steps, "")?;
            let row = last(&record);
            let stack = &row["stack"];
            let checkpoint = format!("sheet development={development}, {style}");
            assert_eq!(row["refusal"], "", "{checkpoint}: refusal");
            assert_eq!(
                stack["insidePresentedController"], true,
                "{checkpoint}: stack inside presented controller"
            );
            assert_eq!(
                stack["ownedByPresentedController"], true,
                "{checkpoint}: stack owned by presented controller"
            );
            let shown = row["labels"]
                .as_array()
                .unwrap()
                .iter()
                .any(|label| label["text"] == "Sheet screen" && label["shown"] == true);
            assert!(
                shown,
                "{checkpoint}: Sheet screen visibility actual {shown}, expected true"
            );
            let f = &stack["frame"];
            let point = [
                f[0].as_f64().unwrap() + f[2].as_f64().unwrap() / 2.,
                f[1].as_f64().unwrap() + 42.,
            ];
            let colors = samples(&record, &[point]);
            assert!(
                near(colors[0], [22, 138, 205]),
                "{checkpoint}: actual pixel {:?}, expected near [22, 138, 205]",
                colors[0]
            );
            if development && style == "light" {
                let seed = walk(
                    &mut device,
                    &product,
                    "/",
                    &steps,
                    "lifts-stack-outside-wrapper",
                )?;
                assert_eq!(last(&seed)["refusal"], "");
                assert_eq!(last(&seed)["stack"]["insidePresentedController"], false);
                eprintln!("lifts-stack-outside-wrapper: refused for sheet containment");
            }
        }
    }
    mixed_fullscreen_reveals_presenter_in_dark_mode(&mut device)?;
    fullscreen_background_reaches_both_edges(&mut device)?;
    device.delete()
}

fn first_sheet_preserves_the_home_link_frame(device: &mut Simulator) -> Result<()> {
    let source = fixture("sheet-return", include_str!("sheet_return.contract"));
    let product = build::build_app_from(
        Options {
            simulator: true,
            development: false,
            reference: false,
        },
        "sheet-return",
        &source,
    )?;
    let steps = [
        json!({"press": "Open sheet", "wait-for-label": "Close"}),
        json!({"press": "Close"}),
    ];
    let record = walk_capturing(device, &product, "/", &steps, "", |_| false)?;
    let states = &record["walk"];
    assert_eq!(states[1]["url"], "/sheet");
    assert!(states[1]["sheetContentFrame"].is_array(), "{record}");
    let guide = &states[0]["stack"]["contentFrame"];
    let [before, after] = [&states[0], &states[2]].map(|state| {
        assert_eq!(state["url"], "/");
        assert!(state.get("sheetContentFrame").is_none(), "{state}");
        super::super::root_chrome(state, guide).unwrap();
        state["labels"]
            .as_array()
            .unwrap()
            .iter()
            .find(|label| label["text"] == "Open sheet" && label["shown"] == true)
            .expect("visible home link")["frame"]
            .clone()
    });
    assert_eq!(before, after, "home link moved across the first sheet");
    assert_eq!(before[1], guide[1].as_f64().unwrap() + 96.);
    Ok(())
}

fn pushed_visit_changes_presenter(device: &mut Simulator) -> Result<()> {
    let source = fixture("requested", include_str!("../sheet_request/app.contract"));
    let product = build::build_app_from(
        Options {
            simulator: true,
            development: false,
            reference: false,
        },
        "requested",
        &source,
    )?;
    let steps = [
        "Open", "Change", "Close", "Open", "Tap", "Expand", "Close", "Open", "Shrink", "Close",
    ]
    .map(|name| match name {
        "Expand" | "Shrink" => json!({"press": name, "wait-for-control": "Close"}),
        _ => json!({"press": name}),
    });
    let record = walk_capturing(device, &product, "/", &steps, "", |_| false)?;
    let states = &record["walk"];
    for (index, full) in [
        (2, false),
        (4, false),
        (5, false),
        (6, true),
        (8, true),
        (9, false),
    ] {
        let row = &states[index];
        assert_eq!(row["url"], "/note", "{index}: {row}");
        assert_eq!(row["projectedFullscreen"], full, "{index}: {row}");
        let sheet = row["formSheet"] == true || row["pageSheet"] == true;
        assert_eq!(sheet, !full, "{index}: {row}");
        assert_eq!(row["fullScreen"], full, "{index}: {row}");
        assert!(row["modalVisit"].is_number());
    }
    assert_eq!(states[4]["modalVisit"], states[6]["modalVisit"]);
    assert_eq!(states[8]["modalVisit"], states[9]["modalVisit"]);
    assert_ne!(states[6]["modalVisit"], states[8]["modalVisit"]);
    for index in [3, 7, 10] {
        let row = &states[index];
        assert_eq!(row["url"], "/", "{index}: {row}");
        assert!(row["sheetContentFrame"].is_null(), "{row}");
    }
    Ok(())
}

fn fullscreen_product(name: &str, background: &str, development: bool) -> Result<build::Product> {
    let mut app = include_str!("painted_fullscreen.contract").to_owned();
    if background != "transparent" {
        app = app
            .replace(" viewport-fit=\"cover\"", "")
            .replace(" navigationBar=\"none\"", "")
            .replace("transparent", background);
    }
    build::build_app_from(
        Options {
            simulator: true,
            development,
            reference: false,
        },
        name,
        &fixture(name, &app),
    )
}

fn fullscreen_background_reaches_both_edges(device: &mut Simulator) -> Result<()> {
    for development in [false, true] {
        for (name, background, expected) in [
            ("fullscreen-ground", "#f6f4ec", [246, 244, 236]),
            ("painted-fullscreen", "transparent", [20, 101, 187]),
        ] {
            let product = fullscreen_product(name, background, development)?;
            for style in ["dark", "light"] {
                appearance(device, style)?;
                let record = walk_capturing(
                    device,
                    &product,
                    "/",
                    &[json!({"press":"Show overlay"})],
                    "",
                    |index| index == 1,
                )?;
                let row = last(&record);
                assert_eq!(row["refusal"], "");
                assert_eq!(row["hits"]["Dismiss"], "Dismiss");
                if background != "transparent" {
                    let top = row["sheetContentFrame"][1].as_f64().unwrap();
                    let dismiss = row["labels"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|label| label["shown"] == true && label["text"] == "Dismiss")
                        .unwrap();
                    let frame = &dismiss["frame"];
                    let y = frame[1].as_f64().unwrap();
                    let bottom = top + row["sheetContentFrame"][3].as_f64().unwrap();
                    assert!(
                        top > 0. && y >= top && y + frame[3].as_f64().unwrap() <= bottom,
                        "{row}"
                    );
                }
                let path = std::path::Path::new(row["screenshot"].as_str().unwrap());
                let shot = super::super::Screenshot::open(path);
                let pixels =
                    [24, shot.height / 3, shot.height - 24].map(|y| shot.pixel(shot.width / 4, y));
                assert_eq!(
                    pixels, [expected; 3],
                    "{name} development={development} {style}"
                );
            }
        }
    }
    Ok(())
}

fn mixed_fullscreen_reveals_presenter_in_dark_mode(device: &mut Simulator) -> Result<()> {
    let product = fullscreen_product("mixed", "light-dark(#f6f4ec, transparent)", false)?;
    appearance(device, "light")?;
    super::super::walk_with_capture(
        device,
        &product,
        "/",
        &[json!({"press":"Show overlay"})],
        "",
        &[],
        |device, name, _, index, _| {
            if index == 0 {
                return Ok(None);
            }
            let sample = || -> Result<_> {
                let path = device.screenshot(name)?;
                let shot = super::super::Screenshot::open(&path);
                Ok((path, shot))
            };
            let (_, light) = sample()?;
            let x = light.width / 4;
            assert_eq!(light.pixel(x, light.height / 3), [246, 244, 236]);
            assert_eq!(light.pixel(x, light.height - 24), [20, 101, 187]);
            appearance(device, "dark")?;
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            loop {
                let (path, dark) = sample()?;
                let pixel = dark.pixel(x, dark.height / 3);
                if near(pixel, [20, 101, 187]) {
                    return Ok(Some(path));
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "expected blue behind overlay, saw {pixel:?}"
                );
                std::thread::sleep(std::time::Duration::from_millis(75));
            }
        },
    )?;
    Ok(())
}
