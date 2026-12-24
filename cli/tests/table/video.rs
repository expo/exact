use super::{run, Envelope};

const BROWSER: &[&str] = &[
    r#"poster="https://example.com/cover.jpg""#,
    r#"preload="metadata""#,
    r#"crossorigin="anonymous""#,
    r#"controlslist="nodownload""#,
    "disableremoteplayback=true",
    "disablepictureinpicture=off",
    "preservesPitch=false",
    "playbackVisibilityThreshold=0.5",
];

const PLAYER: &[&str] = &[
    "preferredPeakBitRate=2000",
    "preferredForwardBufferDuration=2",
    "automaticallyWaitsToMinimizeStalling=false",
    "requiresLinearPlayback=true",
    "showsTimecodes=off",
    "allowsVideoFrameAnalysis=false",
    "exitsFullScreenWhenPlaybackEnds=true",
    "canStartPictureInPictureAutomaticallyFromInline=true",
    "preventsDisplaySleepDuringVideoPlayback=false",
];

fn check(host: &str, options: &[&str]) -> Envelope {
    let mut source = String::from("component App:\n  state off = false\n  view:\n    column:\n");
    for option in options {
        source.push_str(&format!(
            "      video src=\"https://example.com/movie.mp4\" controls=true width=320 height=180 {option}\n"
        ));
    }
    run(
        &format!("exact check {host} --strict"),
        &[
            ("app.contract", source.as_bytes()),
            (
                "app.json",
                br#"{"app":{"id":"org.example.player","name":"Player"}}"#,
            ),
        ],
    )
    .0
}

fn refused(host: &str, options: &[&str]) {
    let out = check(host, options);
    assert_eq!(out.exit_code, 1, "{host}: {:?}", out.findings);
    assert_eq!(
        out.findings.len(),
        options.len(),
        "{host}: {:?}",
        out.findings
    );
    for (index, option) in options.iter().enumerate() {
        let name = option.split_once('=').unwrap().0;
        let finding = out
            .findings
            .iter()
            .find(|f| f.message.contains(name))
            .unwrap_or_else(|| panic!("{host}: {name}: {:?}", out.findings));
        assert_eq!(
            finding.range.as_ref().unwrap().line,
            index + 5,
            "{finding:?}"
        );
        assert!(
            finding.message.contains("Remove")
                || finding.fixes.iter().any(|fix| fix.title.contains("Remove")),
            "{finding:?}"
        );
    }
}

#[test]
fn native_video_checks_every_unsupported_binding() {
    let options = [BROWSER, PLAYER].concat();
    for host in ["ios", "macos", "android"] {
        refused(host, &options);
        let playback = "muted=true loop=true playsinline=true autoplay=true paused=off volume=0.5 playbackRate=1.25 currentTime=2";
        let out = check(host, &[playback]);
        assert_eq!(out.exit_code, 0, "{host}: {:?}", out.findings);
    }
}

#[test]
fn apple_video_accepts_only_a_fixed_picture_in_picture_opt_out() {
    for host in ["ios", "macos"] {
        let out = check(host, &["disablepictureinpicture=true"]);
        assert_eq!(out.exit_code, 0, "{host}: {:?}", out.findings);
        refused(host, &["disablepictureinpicture=false"]);
    }
}

#[test]
fn web_video_checks_player_options_and_keeps_browser_attributes() {
    refused("web", PLAYER);
    let out = check("web", BROWSER);
    assert_eq!(out.exit_code, 0, "{:?}", out.findings);
}

const POSTER: super::Files = &[
    (
        "app.contract",
        br#"component App:
  view:
    video src="https://example.com/movie.mp4" poster="https://example.com/cover.jpg" controls=true width=320 height=180
"#,
    ),
    ("app.json", br#"{"app":{"id":"org.example.player","name":"Player"}}"#),
];

#[test]
fn ios_video_stamp_checks_the_player_on_both_templates() {
    for sdk in ["simulator", "device"] {
        let (plan, _) = run(&format!("exact build ios --sdk {sdk} --plan"), POSTER);
        assert_eq!(plan.exit_code, 0, "{:?}", plan.findings);
        assert_eq!(plan.result["stampable"], false, "{sdk}");
        let reasons = plan.result["native_reasons"].as_array().unwrap();
        assert!(
            reasons
                .iter()
                .any(|r| r["detail"].as_str().unwrap().contains("Remove `poster`")),
            "{reasons:?}"
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
fn macos_video_build_points_at_the_same_poster_as_check() {
    let (check, _) = run("exact check macos", POSTER);
    let (build, _) = run("exact build macos --unsigned", POSTER);
    assert_eq!(build.exit_code, 1, "{:?}", build.findings);
    let refused = super::finding(&build, "video.poster").unwrap();
    assert_eq!(refused.range, check.findings[0].range);
    assert_eq!(refused.message, check.findings[0].message);
}
