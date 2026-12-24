use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "37586355024d14020a76b2e2f559021b525eb9c4d30f79712ffc8e9b65499604",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "c50068172e3b3c5c46d18cfd5693adc28725f98c2afa27ca2d324ebe572257ee",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "e2d69fbd34d5d1728c1a41ad5f379fdac06b9e296b92e25f6094593003494ce7",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "3990ef958b67675544acffa1f6ccacfb4e49a531d0a33827112692b94630ac48",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "f0971609e1f2f68c71d338c6933b332186ec6c198098148377418361a5497484",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "914a50ca7fe577ee0dcd0af96a486d67ba355ab54daaedc0efd76fa5ab4c731c",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "63fb92d81d1e308e52af7eaef6671b2fc11cd3dce0a9c51dcc1961ff69538303",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "d010a2ab820bdaafca50266d38967416c5f8afa05ed7188f7325d95d4bc5ec74",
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
            "55ab58c0ce33db4b60cc0bdeca62b1206c09016f7f271fe04bd5939ecbbbc3ca",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "ce7407c236936a172f490af7ae86cbbff194b3a394c8745a3f0cd3d077637cbf",
        ),
        (
            "feOrder",
            "2e291f09c5860432fe8a1e6c2c3707fdde955c52328fa356f720ad5f2290315b",
        ),
        (
            "textX",
            "c8db6d7294ff9c4a8fa6c8643100fd18098f5d2cb6efcc9c858ade9cb8ccfe68",
        ),
        (
            "textY",
            "1fedaac6d894b7c654ec02ac5ff892f8a5c8b08fc8d7538ee761a2ff884fb0ea",
        ),
        (
            "textDx",
            "164c6797b2e154d703ede121f1c2a0b6514c6a9921111d0020cd740bf27aa74b",
        ),
        (
            "textDy",
            "d02b85709d05ad8eb572cf37c1d770cad4113f321fac80a2c1146338b351cfd3",
        ),
    ];
    let lights = [
        (
            "lightX",
            "a94d258e5dc0f9569bf4dffcd5acbae25a48429b33a5b14046a092e274d8cfbd",
        ),
        (
            "lightY",
            "9fca9faf7c7bd12bc8f6daaabac629fec35dd63691c3a32dc3dcad4b50af2144",
        ),
        (
            "lightZ",
            "0a72cd46b989c1428255dd41430b3d49210e0cdca8aed069eac27c4e52dea9f2",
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
