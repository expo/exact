use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "39994558ad4fd544ea92cecc3780ef61a5e538365f78b66df62515cd6c0951f8",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "db39f836f64fb53f22d6687115f2ec2b0cf0e59b9b45af225b6882652bf32c36",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "5dc0a75ec13144dcb3cc5df361c6fd8a012341b32acb50edf414b184fe4532d3",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "c0bf84758b9a8fc60a010af4841f5611a26a3b01a686b224f24d5c0df53fe3fb",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "41d0d38fe45ad9851d66babe069e46ee2f03607265be220bf63a7b44bdf6c4e0",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "5eeda7b29984334bd80b2edccdf1209ab3a4f2789ebb3d61fd0e00af9cb59ec0",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "a2d33f5fd40891e76d2d2a3278cdb2d4f0e856836ed25da8079a5f2b458130df",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "1ed2eccd41a570c4ff86febdf14c389bb6f902af878d87536ffc80f9da1d65f3",
        ),
    ];
    for mapped in [false, true] {
        let outcomes: Vec<_> = legacy
            .iter()
            .filter_map(|(view, expected)| match lower(view, mapped) {
                Ok(plan) if sha(&plan) == *expected => None,
                Ok(plan) => Some(format!("{view}: {} != {expected}", sha(&plan))),
                Err(errors) => Some(format!("{view}: {errors:?}")),
            })
            .collect();
        assert!(outcomes.is_empty(), "{}", outcomes.join("\n"));
        refused(
            "button \"OK\" -exact-press-opacity-to=0.5",
            "`:active`",
            mapped,
        );
    }
}

#[test]
fn grouped_list_requires_list_style_directly() {
    for style in ["inset-grouped", "grouped", "plain"] {
        let view = format!("list listStyle=\"{style}\"");
        for mapped in [false, true] {
            let plan = lower(&view, mapped).unwrap();
            let row = plan
                .nodes
                .iter()
                .flat_map(|node| node.bindings.iter())
                .map(|id| plan.binding(id))
                .find(|row| row.kind == BindingKind::Prop && row.id == PropId::ListStyle as u16)
                .unwrap();
            assert!(row.written, "{view}");
        }
    }
}

#[test]
fn proposed_replacements_select_different_bindings() {
    for (old, new) in [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "image \"/icon.png\" accent-color=\"red\"",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "image \"symbol:add\" color=\"red\"",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "button \"OK\" accent-color=\"red\"",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "svg width=32 height=32 color=\"red\"",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "button \"OK\" appearance=\"none\"\n      :active\n        opacity=0.5",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "video \"/clip.mp4\" wakelock=\"screen\"",
        ),
    ] {
        for mapped in [false, true] {
            assert_ne!(digest(old, mapped), digest(new, mapped), "{old}\n{new}");
        }
    }
}

#[test]
fn tint_keeps_motion_and_the_shared_and_disabled_values() {
    let source = r#"keyframes Tint
  from -exact-tint-color="red"
  to -exact-tint-color="blue"

style Ink
  -exact-tint-color="red"

component App
  state muted = true
  view
    image "/icon.png" class=Ink disabled=muted transition="-exact-tint-color 1s" animation="Tint 1s"
      :disabled
        -exact-tint-color="gray"
"#;
    for mapped in [false, true] {
        assert_eq!(
            sha(&compile(source, mapped).unwrap()),
            "d61fd3975a7afccd7a0bc8545bcd7cb80c0257dd7fc09c8ee3ba99c319215dcc",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "852d5024ce23e9d3cc732030d85f13092a499b61cabbf1afcb895fa3ce3fa13e",
        ),
        (
            "feOrder",
            "088c005c44d6585e12d28a172b61da4555b09ed2771e5fa6852420f4f9fdfbd8",
        ),
        (
            "textX",
            "904482be585c79d7cc5265bfb88fecbf7b2fa7204f8157b7114e81eb610d2065",
        ),
        (
            "textY",
            "2e3a8b179708eb69331137677dcf2036a43ddc1fab0cd3cb19d4fe174806b2e6",
        ),
        (
            "textDx",
            "32643bbf0e572da9ff417ae5d7c7587c097b282e9ba2348a722ee01004a5744b",
        ),
        (
            "textDy",
            "0a3d0600fe46703a11d0ac89afbf75250fccb03264acf7d78a0c66efbf6c0a41",
        ),
    ];
    let lights = [
        (
            "lightX",
            "d9f993be06b5e24dd029a20d32fb4b9c0ec5613074c359285afe5d21cbfe2437",
        ),
        (
            "lightY",
            "aedffd55c85813276496fcd14159d5b131242f32907ec7653a0390e5bed8767f",
        ),
        (
            "lightZ",
            "365182e063e4254f2b51a663593b880594509af3f46dec11b1f2a11963a38b3d",
        ),
    ];
    for mapped in [false, true] {
        for (old, prior) in text {
            assert_eq!(
                digest(&format!("text \"Words\" {old}=\"2\""), mapped),
                prior,
                "{old}"
            );
        }
        for (old, prior) in lights {
            assert_eq!(digest(&svg("feOffset", old, "2"), mapped), prior, "{old}");
        }
    }
}
