use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "3e6bf8c44766aafb96aee88314fbed67818247811c91954a53339a19318f0b14",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "b4200b7412147e6dcfe3c9c0f19a486373915f41da865b407031804b76b49a66",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "c32e327c8aede125f1111327acd3fdca5067a8ff27233aa43c801f5603b6b5e2",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "0dde538cdd6b6472c477fe60c0e5b4134ecc39bf086721aad2a800e25ad65e8f",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "27049d6bb000de62709a005f29e49447166e4ca19511b6772fe20cab25689f21",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "dcd5f407579d089bdd3a6e3399427f4eec67f62d4d6d3c46f09abde105403f1c",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "becfd3e5d3a17eb889db2194cdca77a5682e2627f9f430766b130684cb93f6bd",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "0fc95844037c3b5d18709a64452a839dfd61c170301f1bb983a7a425ba7fa9a1",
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
            "53627d06814cb0137cf25ffb20f0da45111a4b9ae3133415ffcf223a115707d8",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "39afef86f3d2812ec0bcd868467b408fbd79f86add0567bb3c6b316dc8a02492",
        ),
        (
            "feOrder",
            "40ada2252189db46e5d920a4fce2ea2d3538e69dabd364c864acba0f27e97277",
        ),
        (
            "textX",
            "1a894ba6438de02865b99b99e00388f249b7dec8b2767d29bb83a7c5bf6ef5a2",
        ),
        (
            "textY",
            "240e8e9f20f58050c96f0c6a9bea888c768fa0a62e610354100cdec36212a6e4",
        ),
        (
            "textDx",
            "a01aacee21b60b3003e8ffccf7402e8024dd21c07b9655fe058c57858bbf343d",
        ),
        (
            "textDy",
            "a2ba82d2faa0fa8f1f0ef6dfef28e81491e360d2ea093ba9aaa297d43ab06802",
        ),
    ];
    let lights = [
        (
            "lightX",
            "9fcce68b684248a5fa1c89d5e94d6b98c1ffe161b7d2f2d9d9b0ab5e44a1e8cf",
        ),
        (
            "lightY",
            "3af4df8152cc3b6d69a8dff91abe8a43b965e082c135de4ca3ddbd7244805064",
        ),
        (
            "lightZ",
            "b7105e57f82335d08c29344ed933cd90f00a877919ea37aa6edc1c58f2c3fa69",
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
