use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "eeb4b0b515a0b9999d65a5655845ed90dd8c24c710fba7d8e1dc29c64bbd3b3a",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "4bcc6c606bdb593078949502695365ae452bbff3338ad4614ac1468cb6aecc2c",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "630410e45b91e5cfa99ee2a78efef9736ddbf2d3e37d00436a8ec92af9a177ad",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "d2eef460a2169682f0d73346f2cc3450a8faf84f32ab11d4924ceed5ac4f9ba8",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "7bb3e2a89060ceb3e9f11d45aac641d837df7d89290a89f1357198a1a4b0532c",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "9dfcb903e71385c08765966f21990d6982557310c9954dd95f10c8791011d7fc",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "314a891f2e8b48ff5a11c5c4b01266f920e747f9d7e149ff149ea38ef878b69f",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "68c4443fc931eb6d395e48e2f9de96123f221503e2d6f5342370f952fb715dde",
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
            "f9d4d80692c935afc7d5e6ef4333b97e23175b9f53c328703b43b11c8b853b71",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "97ecb66175a6407584db196836bdb40db43c32cd5b95943cd4eddd2f029e6a28",
        ),
        (
            "feOrder",
            "b912d984172e6d61a7e2a6653a671a8684d72d8f77249b7db64c8f4fefccb1bd",
        ),
        (
            "textX",
            "715c755e0572518e180069f733247ff324532d215c3a0340b77d55d4bdc817a1",
        ),
        (
            "textY",
            "db57dd1a74ba03ff6ee327b702f25794cfe7645c546cdfea16fa494a0a455b9e",
        ),
        (
            "textDx",
            "76a4c90f776e73dd5ef8e397d72a948506d01986577f396e1052bb35c226c620",
        ),
        (
            "textDy",
            "eb1f24829f6b4f337e759972871942b653bf4414547f6031a2a0ec7a0e501a13",
        ),
    ];
    let lights = [
        (
            "lightX",
            "76a39236b78b730769f5dbe16c607398f9781f3bd843c4ea349eae11c46f47a7",
        ),
        (
            "lightY",
            "2e2833438e528f5d51e13df3757b9f5a06bdcc6bc3733c031bb8a6b7c0f20935",
        ),
        (
            "lightZ",
            "968d7178f4c3818e1dd0b1fe9d2ee7cd73e1211ba09e5547d5d937c03840e160",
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
