use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "74af4ce37195e4d1237b366bd9f6905f18566ac7b5c9bd60d5f0cceb169e399b",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "715238ef0919f6fad436929202db51eedc17b5127bd02aceec64a018b488300e",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "ce97dc6c28ac7469a4e5bb194dcb026278977f44c36ccd697127efd848f2b9c7",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "8b49628c01b90ab297a472842ead740e7e1d8c3dc321abb69bace39551760e3c",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "9276995b0db3fac6e518ebd4c9d568adc703780f11409edb78ca68f8589a0cb5",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "ec1d064f35ca1842718f4b6dc7608eb458edd7a2328d171c349825cb08f37816",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "e910aa5df78d505e6a4e87e22325ce5b46610ad06aa326ce379262fd5b4c9bdc",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "2cbbde74496277725cfddf31a02a74c368ec3cc9559941372ae8e5a3bc776ce0",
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
            "c629b6966fef626130c00a4ab33b4189a859cdd1859d7d048fdfef65d0d91539",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "1628a6919eb3b5a49defe6fbd6079be74f500cadd7bf7dfbbb35430ae94f2563",
        ),
        (
            "feOrder",
            "cd6def4b6be1f3f009a00baa9bd276567f8831add84828a901b099b6ee9fb4e1",
        ),
        (
            "textX",
            "5637a2601d55e350a571d9b47c81f8a74080c3ac84b1f47130e5695c0d23b0ed",
        ),
        (
            "textY",
            "5327ac705d7cb03a1df96e65f191e98267dde622cf2464aa5c3234b51eb3c93f",
        ),
        (
            "textDx",
            "966bcc2de31ba06690041c9f53413c9e7c93cd103323b6a6e80e51484c737cf6",
        ),
        (
            "textDy",
            "3238c62efa73a7fc80e7d10edc7b68247d35a81e8265c38ff2b36fba7ff4ed69",
        ),
    ];
    let lights = [
        (
            "lightX",
            "9d395fd90c73ec54fe7d1426e2a1ec993764e8354e09812b71411779b0e3d121",
        ),
        (
            "lightY",
            "b3acb1b14a2ecba5d5848b53bff88fd664447d7e783beb7a77dab6d0a61a1a29",
        ),
        (
            "lightZ",
            "6c81f49391adaafa55a00d15f7a9439eaba88fb99b6651091ea9e54508bd744b",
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
