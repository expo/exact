use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "8d56a0d22f7b2a9fa1c7fd871b47ddf766af483d0ac4086555db9df79190c234",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "4adb2201a6e799595c0fcb7746a443633502687038321cc91e4b02ebf2b35ce8",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "9fafd259455fc933cafae3d2baf783a8a614e6f155e76d84060f071453d9df12",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "ec94efbdd098c06ea1d13c5551880ae19882681d8398879b3623035dc1d8210e",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "a8b462b3cda61f15670ea1f35af4c8042e334ee6c4cb973d46c07b1ba8fbbdbf",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "a2592b6b9f53f84da7210a0cfc7d8f53a5402d88a81915397780e84ab5ee3d3f",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "2f675c40c9e6252f3aba3702ac3dea7f53b42cc031f9ca47b1e35111f459dc94",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "78c7b66a186b99f642343a866873858660703547608f9d0cba2d6be0b75349cb",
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
            "af0ec16f3a3826e67722416bc4f9370df5ca8eb7c788cb8b45716a1858a8693c",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "5bfb65dc301df2132a321b9c152098e0bfcc4270d92545987950d7dd7a95b13e",
        ),
        (
            "feOrder",
            "8a7a47d72b47c369edc7dd82b94d3a86de2fcbc571cf38527c50caff6b16b7ec",
        ),
        (
            "textX",
            "a5ded86ab91d5bddb632a4b7a74efb3d082504214eab860df311a03b71704aad",
        ),
        (
            "textY",
            "bd40c165390f995def946039d2fa013367660964822e9610876fa0ab96872620",
        ),
        (
            "textDx",
            "2ec44aabb81399f24cfb327101ce26d084e64fbc0460a52580152952cb19f7cb",
        ),
        (
            "textDy",
            "b67fd993864db67cf54fdd457b09377eccbf8e430ecf5b0caf05a35df6a02d12",
        ),
    ];
    let lights = [
        (
            "lightX",
            "4d57090593cdf4d927d74f62c3d5d5a91ba341da3a40a68309fa0791b4445c29",
        ),
        (
            "lightY",
            "175aa86cb9ab1dbc93a20496b9b5132791aa064e1243ec44de02b815f5887713",
        ),
        (
            "lightZ",
            "273d1787b2097259a0339d99137370ab0a9ef5676b7389954a9d426b37b12542",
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
