use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "afe44981f258d6873acc256cf4d8e4fab72b718f08249f16a7524f0fe46ab430",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "eced715546ff39671b5fe6c55eb88480fc4569dbc0733287405ada190090a580",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "46a6286a9be940d49938a3eb84d4f0157a517e2ef2993f9cca5f104f95d25f11",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "0012156ad345267a282a7763fb309efe4834d99caaad493fcc5a0a512200b8d4",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "73838b043076be3311e3ca6e35c7295a3dc7d3324ecccc51b90e1d0cb84e6923",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "b6d8784602eddc02d5c43680f1813cb8ab0f5eb61a63561a6b39b9126aa1d968",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "d2f927151e055cbf510985123c4328859ddf4510f5d49ccde3fc4c6b9638afac",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "ba5d5b6a73594aa63e852b08073c5b41211d2c914badf2bf633a7aba095c31a2",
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
            "194e91cc498974c33ef9e86e048c0740209d352cce3f3bfb78a065fe20ed8c06",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "3e8477c57a1938dc93c5b3f0aab35d59cac6f285895437414d7ec9c0ad1731e3",
        ),
        (
            "feOrder",
            "3c88830f218fe242d2bc86a18eb7b1a539b81a0a28352c81a5417c652a8128ad",
        ),
        (
            "textX",
            "01846925bce805704c899a96bc6e017812a3ab40df2de44740d6f3f64e1d1019",
        ),
        (
            "textY",
            "b78895bbc2a104f4f695d42c917a4f0a7093e61c8c6c8acc97afd4e2a097a78d",
        ),
        (
            "textDx",
            "c299f5e38e7961769cc122cf5fa3a7b75688fc4bb93e7707248346530215f2e9",
        ),
        (
            "textDy",
            "a49614b99cec769e3190241ec6302db938dd0015bd8a6048c199c75bb5b1e3ca",
        ),
    ];
    let lights = [
        (
            "lightX",
            "0eb2b03393fd72bcef16139daf661ee69de3d9607b7fa11d5e20a1bbc4e8f826",
        ),
        (
            "lightY",
            "d9e1948b44ffce664f27265f6e31b069095d8d8e7f2441461b74e1039c15007d",
        ),
        (
            "lightZ",
            "f56dcd8a23fe58bd561adee1d2fb4c14997cbf53821244cee3cc62b20f20bd6f",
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
