use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "481979a362e069e53d9322e2e1101e0e6c25ff9cc002b6056592586133483d20",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "3a38fe7487c2099654c64ad7a48be88b57a40a5e3c8eafd2d81e71cad7711c27",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "8862da0083a00daaa2d94a84cb82f8fbeca97e77635e9cc2780735f4077a3451",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "a955a8ca3196f3a412e3a9efd9336b3ebd94a8caf709ae4ec0ced1cc8e912f4f",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "090d2d374f4b7c9a7ccd73db600f1ee84dabf2cfe1ff6f86c2eb81954557f6ae",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "df4aeb17f526fe4505f078387d13714cbf83bec750b18b658489145552355a44",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "ab4cc9e433975915372c004127b5cc648c9d41938669e27ee22af5d6629ad6d1",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "df4f52ed07523c9631986a8ef0fc2b9a2d7ac39f4719344994c12b7faeba5ddf",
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
            "51a30641275d7d66dea827caf02991626cdb751ab252ea0ce00260b3ec288f0d",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "1165d11f3df5a8582f8a10d55484a3e7a13baa8681f534ddc819b210ca757398",
        ),
        (
            "feOrder",
            "0ab052f389c8ecc81800da408da42ea94a50221507b964621dee6362b1f31f09",
        ),
        (
            "textX",
            "138883657b4c171ea988cdac337db273291cb5f2f142c31036d62d72c4007b3e",
        ),
        (
            "textY",
            "5efe4b4c9af5622c5362bc4dbcf030e72ebcbfb750755871f00d724769bed033",
        ),
        (
            "textDx",
            "86323f6ea60590bf8373a83e05a31c4e91faa3ff0cbf1d5427c7bdf5573d662d",
        ),
        (
            "textDy",
            "f7c6ba4b0333c5bf29702a6a675ae3be1f5d45b2961ac047734d0a1aeb8a8fd3",
        ),
    ];
    let lights = [
        (
            "lightX",
            "ec00f235574fffe8a182820038a079cd352c75a6c58f39674cddaa969032d7bc",
        ),
        (
            "lightY",
            "d6998c736cd58866120d2afeac48d74d8e0882cf16687686fe16adee89b9c2d4",
        ),
        (
            "lightZ",
            "0220a5edfb6bb18b3ba4b9b2c51e80b29ab5fc3cb04180baf62d930af0b1b2cb",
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
