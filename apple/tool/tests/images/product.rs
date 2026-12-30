use super::*;
use std::io::BufReader;

fn simulator(development: bool) -> Options {
    Options {
        simulator: true,
        development,
        reference: false,
    }
}

fn copy_fixture(dir: &std::path::Path, name: &str) {
    fs::copy(root().join("apps/apple-images").join(name), dir.join(name)).unwrap();
}

#[test]
#[ignore = "checks whole and fractional image widths in a list on a 3x simulator"]
fn image_product_compares_list_mount_requests() -> Result<()> {
    crate::hourly::catalogue(true)?;
    let server = network::Server::start();
    let source = root().join("target/image-mount-source");
    fs::create_dir_all(&source).unwrap();
    copy_fixture(&source, "app.json");
    let fixture = include_str!("mount.contract");
    fs::write(
        source.join("app.contract"),
        fixture.replace("http://127.0.0.1:1", &server.base),
    )
    .unwrap();
    let product = build::build_app_from(
        simulator(true),
        "apple-image-mount",
        &source.join("app.contract"),
    )?;
    let mut device = Simulator::named(&format!("image-mount-{}", std::process::id()))?;
    {
        device.install(&product)?;
        for seed in ["control", "image-requests-before-frame"] {
            let row = device.launch_once(
                &product,
                "image-mount.json",
                &["--image-suite", "--image-mount", "--applier-seed", seed],
            )?;
            let count = server.counts.lock().unwrap().clone();
            server.counts.lock().unwrap().clear();
            let evidence = root().join(format!("target/image-mount-{seed}.json"));
            fs::write(
                evidence,
                serde_json::to_vec_pretty(&serde_json::json!({"observation":row,"requests":count}))
                    .unwrap(),
            )
            .unwrap();
            assert!(row["error"].is_null(), "{seed}: {row}");
            let first = &row["first"];
            let scroll = &row["scroll"];
            let first_rows = first["mounted"].as_array().unwrap();
            assert_eq!(first_rows.len(), 20, "{seed} mounted rows");
            assert_eq!(first["created"], 20, "{seed} created views");
            assert_eq!(first["removed"], 0, "{seed} retired views on first mount");
            assert!(scroll["created"].as_u64().unwrap() > 0, "{seed}: {row}");
            let first_visible = first["visible"].as_array().unwrap();
            let scroll_visible = scroll["visible"].as_array().unwrap();
            assert_eq!(first_visible.len(), 10);
            assert_eq!(scroll_visible.len(), 10);
            assert!(scroll_visible
                .iter()
                .all(|url| !first_visible.contains(url)));
            for (name, leg) in [("first", first), ("scroll", scroll)] {
                eprintln!(
                    "{seed} {name}: {} created, {} removed, {} demands, {} cancellations, {} ms",
                    leg["created"],
                    leg["removed"],
                    leg["demands"],
                    leg["cancelled"],
                    leg["elapsedMs"]
                );
                let created = leg["created"].as_u64().unwrap();
                if seed == "control" {
                    assert_eq!(leg["demands"], created, "{name}: redundant demand");
                    assert_eq!(leg["cancelled"], 0, "{name}: cancelled a sized demand");
                } else {
                    assert_eq!(leg["demands"], created * 2, "{name}: seed escaped");
                    assert_eq!(leg["cancelled"], created, "{name}: seed escaped");
                    let replacements = leg["replacements"].as_array().unwrap();
                    assert_eq!(replacements.len() as u64, created);
                    for demand in replacements {
                        let pair = |field: &str| {
                            let values = &demand[field];
                            [values[0].as_f64().unwrap(), values[1].as_f64().unwrap()]
                        };
                        let to = pair("to");
                        let scale = to[0] / 40.;
                        assert_eq!(pair("from"), [512. * scale; 2]);
                        assert_eq!(to, [40. * scale, 20. * scale]);
                    }
                }
            }
            if seed == "control" {
                for url in first_rows
                    .iter()
                    .chain(scroll["mounted"].as_array().unwrap())
                {
                    let path = url.as_str().unwrap().strip_prefix(&server.base).unwrap();
                    assert_eq!(count[path], 1, "request count at {path}");
                }
            }
        }
    }
    let release = build::build_app_from(
        simulator(false),
        "apple-image-mount",
        &source.join("app.contract"),
    )?;
    device.install(&release)?;
    let pid = device.start(&release, &[])?;
    let result = release_mount(&device, &server);
    device.stop(pid)?;
    device.delete()?;
    result
}

fn release_mount(device: &Simulator, server: &network::Server) -> Result<()> {
    let until = Instant::now() + Duration::from_secs(10);
    let name = "image-mount-release.png";
    fs::create_dir_all(root().join("target/skelios/evidence")).unwrap();
    while Instant::now() < until {
        let arrived = {
            let counts = server.counts.lock().unwrap();
            (0..20).all(|i| counts.contains_key(&format!("/mount/{i}/fast")))
        };
        if arrived {
            let screenshot = device.screenshot(name)?;
            if presented_image_scanlines(&screenshot)? >= 600 {
                let counts = server.counts.lock().unwrap();
                let requests = (0..20)
                    .map(|i| counts[&format!("/mount/{i}/fast")])
                    .collect::<Vec<_>>();
                assert_eq!(requests, [1; 20], "release initial requests");
                eprintln!("release first mount: 10 visible rows, requests={requests:?}");
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("the release image list did not present ten 20-point rows at 3x".into())
}

fn presented_image_scanlines(path: &std::path::Path) -> Result<usize> {
    matching_scanlines(path, |pixels| {
        pixels
            .filter(|pixel| pixel[0] >= 220 && pixel[1] <= 20 && pixel[2] <= 20)
            .count()
            >= 30
    })
}

#[test]
#[ignore = "checks an extended photo in a rasterized list on a 3x simulator"]
fn image_product_compares_extended_row_while_replacing_a_photo() -> Result<()> {
    // Release devices enable row rasterization by default. Opt in for this simulator build alone.
    if std::env::var("EXACT_APPLE_ROW_RASTER").as_deref() != Ok("1") {
        let child = std::process::Command::new(std::env::current_exe()?)
            .env("EXACT_APPLE_ROW_RASTER", "1")
            .args(["--ignored", "--exact", "--nocapture"])
            .arg(std::thread::current().name().unwrap())
            .stderr(std::process::Stdio::inherit())
            .output()?;
        let result = String::from_utf8_lossy(&child.stdout);
        assert!(
            child.status.success() && result.contains("test result: ok. 1 passed"),
            "{result}"
        );
        return Ok(());
    }
    let server = network::Server::start();
    let source = tempfile::tempdir()?;
    let dir = source.path();
    copy_fixture(dir, "app.json");
    let app = include_str!("extended.contract").replace("http://127.0.0.1:1", &server.base);
    fs::write(dir.join("app.contract"), app)?;
    let product =
        build::build_app_core_from(simulator(false), "extended-row", &dir.join("app.contract"))?;
    let mut device = Simulator::named("extended-row")?;
    device.install(&product)?;
    fs::create_dir_all(root().join("target/skelios/evidence"))?;
    let pid = device.start(&product, &[])?;
    let wait = |request: &str, name: &str, color: [u8; 3], height: usize| -> Result<_> {
        let until = Instant::now() + Duration::from_secs(12);
        while Instant::now() < until {
            if !server.counts.lock().unwrap().contains_key(request) {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            let screen = device.screenshot(name)?;
            let lines = matching_scanlines(&screen, |line| {
                line.filter(|p| color.iter().zip(*p).all(|(a, b)| a.abs_diff(*b) < 15))
                    .count()
                    >= 60
            })?;
            if lines == height * 3 {
                return Ok(screen);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Err(format!(
            "missing {color:?} in {name}: {:?}",
            server.counts.lock().unwrap()
        )
        .into())
    };
    let release = |path: &str| {
        server
            .counts
            .lock()
            .unwrap()
            .insert(format!("{path}/release"), 1);
    };
    wait("/fast", "extended-first.png", [255, 0, 0], 100)?;
    release("/held");
    // The marker appears in the revision that asks for the second photo.
    let path = "/redisplay/control/headers";
    let pending = wait(path, "extended-pending.png", [255, 0, 255], 10)?;
    let retained = presented_image_scanlines(&pending)?;
    release(path);
    let ready = wait(path, "extended-ready.png", [0, 120, 230], 100)?;
    device.stop(pid)?;
    device.delete()?;
    let counts = server.counts.lock().unwrap();
    eprintln!("pending red lines={retained}, requests={counts:?}");
    assert_eq!(retained, 300);
    assert_eq!(presented_image_scanlines(&ready)?, 0);
    assert_eq!((counts["/fast"], counts[path]), (1, 1));
    Ok(())
}

fn matching_scanlines(
    path: &std::path::Path,
    matches: impl Fn(std::slice::ChunksExact<'_, u8>) -> bool,
) -> Result<usize> {
    let file = fs::File::open(path).map_err(|error| error.to_string())?;
    let mut decoder = png::Decoder::new(BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|error| error.to_string())?;
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader
        .next_frame(&mut pixels)
        .map_err(|error| error.to_string())?;
    let channels = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        _ => return Err("the screenshot must have RGB pixels".into()),
    };
    Ok(pixels[..info.buffer_size()]
        .chunks_exact(info.line_size)
        .filter(|line| matches(line.chunks_exact(channels)))
        .count())
}

#[test]
#[ignore = "reads bundled paths and gradients from a release app on a 3x simulator"]
fn image_product_compares_bundled_svg_pixels() -> Result<()> {
    let source = tempfile::tempdir().unwrap();
    let dir = source.path();
    fs::create_dir_all(dir.join("assets/marks")).unwrap();
    for name in ["path.svg", "gradient.svg"] {
        fs::copy(
            root().join("apple/stamp/tests/marks").join(name),
            dir.join("assets/marks").join(name),
        )
        .unwrap();
    }
    copy_fixture(dir, "app.json");
    fs::write(
        dir.join("app.contract"),
        r#"component App:
  view:
    row padding=24 align-items="start" background-color="white":
      image "assets/marks/path.svg" alt="" width=28 height=28
      image "assets/marks/path.svg" alt=""
      image "assets/marks/gradient.svg" alt="" width=28 height=28
"#,
    )
    .unwrap();
    let product =
        build::build_app_core_from(simulator(false), "image-marks", &dir.join("app.contract"))?;
    let mut device = Simulator::named(&format!("image-marks-{}", std::process::id()))?;
    device.install(&product)?;
    fs::create_dir_all(root().join("target/skelios/evidence")).unwrap();
    let pid = device.start(&product, &[])?;
    let until = Instant::now() + Duration::from_secs(10);
    let mut rows = 0;
    while Instant::now() < until {
        let screen = device.screenshot("image-marks.png")?;
        rows = matching_scanlines(&screen, |line| {
            // The second mark takes its intrinsic width. Both paths fill only the left half.
            let pixel = |x: usize| line.clone().nth((24 + x) * 3).unwrap();
            let clay = |x| {
                pixel(x)[0].abs_diff(204) < 15 && pixel(x)[1].abs_diff(85) < 15 && pixel(x)[2] < 15
            };
            let white = |x| pixel(x)[..3].iter().all(|v| *v > 240);
            clay(7)
                && white(21)
                && clay(35)
                && white(49)
                && pixel(59)[0] > 210
                && pixel(59)[2] < 45
                && pixel(81)[0] < 45
                && pixel(81)[2] > 210
        })?;
        if rows == 84 {
            break;
        }
    }
    device.stop(pid)?;
    device.delete()?;
    assert_eq!(rows, 84, "presented rows with two paths and a gradient");
    Ok(())
}

/// The right half of every frame in `clip.mp4`.
const FILM: [u8; 3] = [239, 149, 7];

#[test]
#[ignore = "plays a video behind a bundled and a remote poster in a release app"]
fn image_product_shows_a_video_poster_until_the_film_plays() -> Result<()> {
    let server = network::Server::start();
    let source = tempfile::tempdir().unwrap();
    let dir = source.path();
    fs::create_dir_all(dir.join("assets")).unwrap();
    fs::write(dir.join("assets/cover.png"), network::png(40, 20)).unwrap();
    fs::write(
        dir.join("assets/clip.mp4"),
        include_bytes!("../../../../host/macos/tests/mail/clip.mp4"),
    )
    .unwrap();
    copy_fixture(dir, "app.json");
    let app = include_str!("poster.contract").replace("http://127.0.0.1:1", &server.base);
    fs::write(dir.join("app.contract"), app).unwrap();
    let product =
        build::build_app_core_from(simulator(false), "video-poster", &dir.join("app.contract"))?;
    let mut device = Simulator::named(&format!("fu-ios-poster-rest-{}", std::process::id()))?;
    device.install(&product)?;
    fs::create_dir_all(root().join("target/skelios/evidence")).unwrap();
    let pid = device.start(&product, &[])?;
    let wait = |name: &str, covered: bool| -> Result<()> {
        let until = Instant::now() + Duration::from_secs(20);
        let (mut rows, mut film) = (0, 0);
        while Instant::now() < until {
            let screen = device.screenshot(name)?;
            rows = presented_image_scanlines(&screen)?;
            film = matching_scanlines(&screen, |line| {
                line.filter(|p| FILM.iter().zip(*p).all(|(a, b)| a.abs_diff(*b) < 24))
                    .count()
                    >= 200
            })?;
            // Two boxes of 100 points at 3x. The film's rows blend at the edges of a box.
            if (rows, film) == (600, 0) && covered || rows == 0 && film > 560 && !covered {
                return Ok(());
            }
        }
        Err(format!("{name}: {rows} rows show a poster and {film} the film").into())
    };
    wait("video-poster.png", true)?;
    server
        .counts
        .lock()
        .unwrap()
        .insert("/held/release".into(), 1);
    wait("video-film.png", false)?;
    device.stop(pid)?;
    device.delete()
}

#[test]
#[ignore = "builds and presents the image product on a dedicated simulator"]
fn image_product_compares_uikit_data_replacement_retirement_and_cached_revision() -> Result<()> {
    crate::hourly::catalogue(true)?;
    let server = network::Server::start();
    let source = root().join("target/image-product-source");
    fs::create_dir_all(source.join("assets")).unwrap();
    let template = fs::read_to_string(root().join("apps/apple-images/app.contract")).unwrap();
    assert_eq!(
        template.matches("http://127.0.0.1:1").count(),
        4,
        "restore the fixture's four image/data endpoints"
    );
    fs::write(
        source.join("app.contract"),
        template.replace("http://127.0.0.1:1", &server.base),
    )
    .unwrap();
    copy_fixture(&source, "app.json");
    copy_fixture(&source, "assets/sample.png");
    let assets = source.join("assets");
    for (name, width) in [("reference-large.png", 4000), ("reference-small.png", 40)] {
        fs::write(assets.join(name), network::png(width, width / 2)).unwrap();
    }
    let cases = super::schema::product_cases();
    let schema = serde_json::to_vec(&cases).unwrap();
    fs::write(assets.join("image-schema.json"), schema).unwrap();
    let product = build::build_app_from(
        simulator(true),
        "apple-images",
        &source.join("app.contract"),
    )?;
    let mut device = Simulator::named(&format!("image-product-{}", std::process::id()))?;
    let result = (|| -> Result<()> {
        device.install(&product)?;
        let mut observations = vec![];
        for (seed, refusal) in [
            ("control", ""),
            ("image-retired-view", "retired-image-view"),
            ("image-stale-response", "product-stale-reply"),
            ("image-cache-over-budget", "decoded-cache-bound"),
        ] {
            let row = device.launch_once(
                &product,
                "image-product.json",
                &["--image-suite", "--applier-seed", seed],
            )?;
            let out = root().join("target/image-product");
            fs::create_dir_all(&out).unwrap();
            fs::write(out.join(format!("{seed}.json")), serde_json::to_vec_pretty(&serde_json::json!({"observation":row,"requests":*server.counts.lock().unwrap()})).unwrap()).unwrap();
            let failures = row["failures"]
                .as_array()
                .ok_or("product report has no failures array")?;
            if refusal.is_empty() {
                assert!(failures.is_empty(), "{row}");
                assert_eq!(row["comparisons"], 12);
                assert_eq!(row["schemaComparisons"], 2 * cases.len());
                assert_eq!(row["cached"]["configured"].as_array().unwrap().len(), 12);
                assert_eq!(row["refusal"], "", "{row}");
            } else {
                assert!(
                    failures
                        .iter()
                        .any(|f| f.as_str().is_some_and(|f| f.contains(refusal))),
                    "seed {seed} escaped: {row}"
                );
            }
            eprintln!(
                "image product {seed}: {} comparisons, failures {failures:?}, cached {} ms",
                row["comparisons"], row["cached"]["milliseconds"]
            );
            observations.push(serde_json::json!({"seed":seed,"observation":row}));
        }
        assert!(
            server
                .counts
                .lock()
                .unwrap()
                .get("/rows")
                .copied()
                .unwrap_or(0)
                > 0,
            "the product must receive real row data"
        );
        fs::create_dir_all(root().join("target/image-product")).unwrap();
        fs::write(
            root().join("target/image-product/readbacks.json"),
            serde_json::to_vec_pretty(&observations).unwrap(),
        )
        .unwrap();
        Ok(())
    })();
    let deleted = device.delete();
    result?;
    deleted
}
