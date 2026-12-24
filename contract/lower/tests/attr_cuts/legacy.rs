use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "7940454d7da4efedbd0a4300e0e0968272ac04625cdee7c89a3020295c33e8fc",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "7d25367a36967af86195a7488b0fab7fdcba3c2cf3bd343be70538668f2f5e97",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "f1b6f027982fe268764864f0ccf9b2af5a451c41e5860f0b88cd2b3c42214434",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "5bacc15c7a3eb3fe1599f6a5c47c93289d8fe4930f3946619ef9cdf9122afa08",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "366f6d85945ef5daf8ef7d9ca75986e829304a666427e5cf4173b3c4ae105210",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "f162ba3c4c5801ac4023ca9e8197cd20074be908a09b84487f848850c87b6ac1",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "c389b4c9e4dacec81da17eb8cd529a56a2b7baab3b538ccefcb0fda2fb561bff",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "cddeb0f53fdd4a9638f9b31000b9e8be3202841f9f612eecd9efa56eb11a87a7",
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
            "fe70807fcdb8b1ed9ea77871f71303c14bd804aec9b7b82c449a5c7cef4882dd",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "7e406022c51e0704321333ab0ca10daa0286764f9a2c0dd364d7ea85fd4002b9",
        ),
        (
            "feOrder",
            "36456a644b04474755f56ebb17e0db0a3cf51b606c7f19f67f500cbdc1c395fb",
        ),
        (
            "textX",
            "f8fa72a47394c64bf043f08eb79311aee55cd9ba8dd2bd6a71463f729f0e0bc2",
        ),
        (
            "textY",
            "b7083518b3935453583d3a1187bedace32b90082549b1a23959469b874366b5b",
        ),
        (
            "textDx",
            "1117435e734c2127e160f96754856426c3a07edf290c5544ef40dc64f4c01b80",
        ),
        (
            "textDy",
            "565aac26af4c4b7633285e5532715a023a9f00366495dea5a37b3058df758c06",
        ),
    ];
    let lights = [
        (
            "lightX",
            "1e0fa63fd9e79df434f921024594114578fb01bfbc533dfdfab0822bf30f6529",
        ),
        (
            "lightY",
            "66c9e4009ee1546185c3be5b622fb121df51711f20c87f433c07d8362748a818",
        ),
        (
            "lightZ",
            "48f766a3de00eff3f8e8a71188292d783cc4938c4a62c5e87c57f2c3357a448c",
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
