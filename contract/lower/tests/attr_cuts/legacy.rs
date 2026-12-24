use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "b27c6d5ffca76c862cca04f4900a131d36ebaf51bf3c4e7d0ee31fcb2462ddea",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "b5328be13d6c4335863968a97778861d62f1fda7c46ccb4e74888c87de8896eb",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "b33bfeb7848fff572cf38412415d8b7f26c18cebd610b4d525ff362e55a0f8c9",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "ab2e19103c1ce910efca105c325251444062df6ee1feb280cf473d832a5b3d05",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "94c812e4101b251b827fb111a0e9d77ea621d279d120a942613ae3a8d8fcb1d2",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "89471bcd8f529e40b8729914bb279eff72c8a619d8f8a2041e9346932970e75b",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "d6a40933a7ca538c7abea656dc4996b51db0b951e434c0e367176e01d416dbc4",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "af721e208f372e49f218b982fe17f0fa68180c8870c182be9152f77b530c3ca0",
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
            "ae86caa06fedcf2c005dd9bfc2d4ac45dadf54ccb2d734d2e3286eb7fe79b70f",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "423f04558f1c494d8142dfe8413bb8e7ac22b22eb4b6b87e6f85af4cbeb0225c",
        ),
        (
            "feOrder",
            "0c70dd1d84c8bdb05caf37aa01c6ddd812f008a0866a62daa412acb2feeb28a3",
        ),
        (
            "textX",
            "135c321dd659e35526c9cb83bffd56568e8a9633fee462e92d616639e02a3d30",
        ),
        (
            "textY",
            "b8576bda05f57c1470613970c3e19e581a4cd08ba8daac1a3a01d6de8f1d173d",
        ),
        (
            "textDx",
            "1d68765d9b561f641c9d45bfb365ba6bcec942e0e6bf157d6d5a7c071d802a90",
        ),
        (
            "textDy",
            "4ddbcec2aff11136c5260f0b94c7898cb4af9b2fef32afb08897ba7ad692c9ab",
        ),
    ];
    let lights = [
        (
            "lightX",
            "ec62154e4be1dd81e52109e2392d04f263aa06ed5e2ab9d84b8e3afd4387fe4c",
        ),
        (
            "lightY",
            "6bf4f2a0d75f1f171ffcabdf530505b8b6ba137d10871966f302ec2a4f3e7282",
        ),
        (
            "lightZ",
            "3a3af1b6bca52d14bb2934d1c5008f0010fd4ace5a9aa263e9cf88e711807045",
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
