use super::*;

#[test]
fn phone_requires_a_target_and_the_device_signing_inputs() {
    let app = tempfile::tempdir().unwrap();
    fs::write(app.path().join("app.contract"), "").unwrap();
    for (args, expected) in [
        ("ios --phone", "--device"),
        ("web --phone", "dev ios"),
        ("ios --phone --sim probe", "--sim"),
        ("ios --phone --device probe", "--sign-identity"),
        (
            "ios --phone --device probe --sign-identity cert",
            "--provisioning-profile",
        ),
        ("ios --phone --device probe --sign-identity cert --provisioning-profile app --provisioning-profile widget", "one --provisioning-profile"),
        ("ios --device probe", "--phone"),
        ("ios --phone --once", "--once"),
    ] {
        let args = std::iter::once("dev")
            .chain(args.split_whitespace())
            .map(String::from)
            .collect::<Vec<_>>();
        let (_, request) = crate::parse::parse(&crate::grammar(), &args, app.path()).unwrap();
        let result = run(&request);
        assert!(
            result.findings.iter().any(|d| d.message.contains(expected)),
            "{args:?}: {:?}",
            result.findings
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "needs Xcode and a booted, disposable EXACT_PHONE_SIMULATOR"]
fn phone_saves_on_the_standalone_host() {
    let sim = std::env::var("EXACT_PHONE_SIMULATOR").unwrap();
    let simctl = |args: &[&str]| {
        let output = Command::new("xcrun")
            .arg("simctl")
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    let work = tempfile::tempdir().unwrap();
    let dir = work.path();
    let label = || {
        let file = dir.join("screen.png");
        simctl(&["io", &sim, "screenshot", file.to_str().unwrap()]);
        let data = fs::read(file).unwrap();
        let mut reader = png::Decoder::new(io::Cursor::new(data))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut pixels).unwrap();
        // Compare the text below the status bar independently of changes to the clock.
        let rows = frame.height as usize;
        exact_toolchain::digest(&pixels[rows / 16 * frame.line_size..rows / 4 * frame.line_size])
    };
    let app = dir.join("hello");
    fs::create_dir(&app).unwrap();
    fs::copy("../apps/hello/app.json", app.join("app.json")).unwrap();
    let source = fs::read_to_string("../apps/hello/app.contract").unwrap();
    let save = |label: &str| {
        fs::write(
            app.join("app.contract"),
            source.replace("Hello world", label),
        )
        .unwrap()
    };
    save("Hello world");
    let args = [
        "dev",
        "ios",
        "--phone",
        "--device",
        &sim,
        "--sign-identity",
        "cert",
        "--provisioning-profile",
        "profile",
    ]
    .map(String::from);
    let (_, request) = crate::parse::parse(&crate::grammar(), &args, &app).unwrap();
    check(&request).unwrap();
    let mut phone = Phone::build(&request, SdkTarget::Simulator, Ipv4Addr::LOCALHOST).unwrap();
    let product = &phone.first.product;
    let bundle = product.bundle.to_str().unwrap();
    simctl(&["install", &sim, bundle]);
    let launch = simctl(&["launch", &sim, &product.identifier]);
    let pid = launch.trim().split_once(": ").unwrap().1.parse().unwrap();
    eprintln!("launched {launch}");
    let deadline = || Instant::now() + Duration::from_secs(30);
    phone.pair.identity[0] ^= 1;
    let error = phone.pair.accept(deadline()).err().unwrap();
    assert!(error.to_string().contains("another launch"), "{error}");
    phone.pair.identity[0] ^= 1;
    phone.pair.key[0] ^= 1;
    let error = phone.pair.accept(deadline()).err().unwrap();
    assert!(
        error.to_string().contains("before proving its key"),
        "{error}"
    );
    phone.pair.key[0] ^= 1;
    drop(phone.pair.accept(deadline()).unwrap());
    let initial = label();
    save("Hello phone");
    phone.save(&request).unwrap();
    assert!(super::super::pid_alive(pid));
    let displayed = label();
    assert_ne!(initial, displayed);
    fs::write(
        app.join("app.contract"),
        source.replace("    text", "    column:\n      text"),
    )
    .unwrap();
    let error = phone.save(&request).unwrap_err().to_string();
    eprintln!("{error}");
    assert!(error.contains("rebuild"));
    assert!(super::super::pid_alive(pid));
    assert_eq!(label(), displayed);
    save("Still running");
    phone.save(&request).unwrap();
    assert!(super::super::pid_alive(pid));
    assert_ne!(label(), displayed);
    eprintln!("applied both saves under PID {pid}");
}
