use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "812a4f345ba4f821c99d7092ba887bb7351f03b1a28b4a35b4642dbb025854e7",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "cf266a71f2f5da6d99b11c8a986d37a1b48006e4987f6ac35509c82b522cc04f",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "3b5ca41407e863a749216451cd02a53b8dee2af27f3691d9c44ade97cfa19a01",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "07fcccc48447d7a6e945f2ef672d1953c78ef7dc445212b7d0c1e17d304df3d5",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "3da26dfe4679f22aad6ae52f2ab49e4be3485153f5722fe4846e8dc394f06c77",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "919bd8a01cc3c51e012b9092a916dec134db7f2fdcdcde692033f519868e50cb",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "7238f4a6f6cb7149277fe4365008a90aa54e1e16d74a7263fc0cbccddb122a21",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "6a867aa357b229a7c06e66ac04a7b28abc32be64245fcbc5abdb151543ca0e0d",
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
            "4f38c582391d639fd62f74394bd14de9eda62e924712735c41ca34c46f4ce6bb",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "50a2a23cc0d6cc7afa1c0c0d72e49174dd98b903b4de239a0afca079785faa63",
        ),
        (
            "feOrder",
            "4ae9b72efe4507d7498a511185be0250e17e2463294aa6823d3e255aa63c745f",
        ),
        (
            "textX",
            "bdd6e09111ae2c1f453d3767f5c1028d2bd54ebc5988b7512ea04e73785d2ed9",
        ),
        (
            "textY",
            "81ce4ff5171459cb8edba8fc34ae2e5db53e26d1e07c109d47b22e8cf8f39a56",
        ),
        (
            "textDx",
            "0fc96bc5701ee1a742c0dcfe6c3b8d516eb7e0e71d6229701b7868c50616b696",
        ),
        (
            "textDy",
            "058ed8da3f47f6290b5d6862500852fd6f482264767602ddaec261014b9a27e4",
        ),
    ];
    let lights = [
        (
            "lightX",
            "eedaad984c8ebca579bb5aa5215fe55c02e768c47d55433e93c18a4841f8b8bf",
        ),
        (
            "lightY",
            "a5d2b0b22c9d026537ae539fe4e189e109003abcfaa2640e9946f7a6a9c10d8c",
        ),
        (
            "lightZ",
            "c2a2dddd7c3a6f686f1d48dff2e140602f3a5906c88f8b97d5b0ee3b160cac1b",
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
