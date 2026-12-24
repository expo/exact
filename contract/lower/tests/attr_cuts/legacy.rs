use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "f69bfcbe07f0f93eb9587699d06b724c74599aa6c643e525e34285abcdc81d32",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "71fa56251db600ffe635e8a36e1aad6e093b10deef299178eb1ef94b16664de4",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "d71cb64c781b56f5a90aed4ff08f247fc1e302176b4244b94eece9566968b940",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "4497e02e5b7e8ec5b458ed2ee2ec998d203810138d53e2bfe4f6418cbf97dc8b",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "e5186aa044a96f3ae935356d375e3df23b6dd9c5dfeabc8b3c42a590ed5d1706",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "57fd2d6fd35e9272b570841957f5e0ff540a0895ff0ab988d55af46f55a80129",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "7c6c05b1f0f62ba001d88be9634dfb43eca5be1f574cc36431d18ff12bbfe32b",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "5dcc2ea5d0c99b5d05bfa360834b2296293ee3296e7934d868ecceb0e93ef6f7",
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
            "ed7ce106776cca03e02d58375a4d9d85aadb9dd40b08bcbaeb3e50f8fbdef263",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "dedcbbddfbaf4bea51600a43c43d2ff8aca15fe44774e231fd6c36a10c1861ab",
        ),
        (
            "feOrder",
            "ce9726e657cf87ec55c2e3b115138e3da1b416d49316c6abd3feead689e5dac3",
        ),
        (
            "textX",
            "62741b096397d8a4d307c91c0b59042fdec1122a907aa0c16aa6c59c2b99b085",
        ),
        (
            "textY",
            "5d3dde0c53be92577800c42a0c478a01e87c37595cdd34c9bdad5d141fd912ba",
        ),
        (
            "textDx",
            "7d97018af40360611beb88b29bc8d662c4ba7020f4136aca33892d2abf6dfcd9",
        ),
        (
            "textDy",
            "ee42a039153096aa4b1588dc359941f321519c1425184cac5a83bcf11ea7bb5d",
        ),
    ];
    let lights = [
        (
            "lightX",
            "37a5cd1a7b5581e7b4d7c976dbd50e390ed89e37c3a5c545a14ba119ad2893e1",
        ),
        (
            "lightY",
            "c7c512eb8a2b5b3b6c0ea693931a1bce8217586c5d7cd7f6075d4923bf5c601e",
        ),
        (
            "lightZ",
            "f078bb10929b1e5169c8675f4d53c5a84b2e9baaf09ac5e00fe4b16db26ae3bb",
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
