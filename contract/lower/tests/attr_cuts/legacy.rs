use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "921c2c3f6fb12351b681d2fd70019e4008699ea010f3a49412ec931704092ae0",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "ababaa4308f0f1788afed70f4f39cef52ca002793a912163c1ad2ef1421792b0",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "bfe1421b7bd93744836c05469c1d1d3e21638f3862e72fd21ff7cd0cbf6d6708",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "b8b3c77d3e431fe00d12b076b3ea0bf11e2e514741184fe739ba918b0ba54114",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "1c592acb6336a9180a839ea25c31a7835b4621f77a5905864848be06cc0156c0",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "53e4301c0c736bc37a894af149e897138d0fea22d350fd0b9deb92a1eb920d3b",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "6d3afadf8d1839ccccd1dd182002edbb229dab168c655ccd865d78eb9dda89c0",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "1d020750ee4463da54929cc904ff99f4089badcc8cad1788f23fbf08bae1c549",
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
            "7b70ef83aa7f65c3c314e0f20abe64197f08056a6ea597b8bccbeb5eeb5e56b0",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "0bf77de4a3531ff4acafdc1731b98836a5f94a53b808c5a8767522f47f2b8c18",
        ),
        (
            "feOrder",
            "28f2b8af5a39928e987833e4b02a2c0168e1e4576c847aaad4f49781e9e89bbd",
        ),
        (
            "textX",
            "94c5f35f1baa71ffd38fc612d4888ba5cf6855dbe5095ef651e5f321d1bb1e6b",
        ),
        (
            "textY",
            "abb9c32a0a72b58722005e0982fbccb131322b2cdff54f6d6f5103e4aa4a577f",
        ),
        (
            "textDx",
            "905a5f4a5ee74ae34794bd001e62c8479e2a9b46efa4a419a34e1c82f5d80763",
        ),
        (
            "textDy",
            "34460df5fd0e68be22552de21b862c6c3e98bd53a6b407c05949b714d8ddb16c",
        ),
    ];
    let lights = [
        (
            "lightX",
            "03c90d280aeba0984f04d19a1cd365efde109fdb4d8b6901b872efc566210353",
        ),
        (
            "lightY",
            "145d976d6bb0ac233b8626c8afb3b5d73bd591635c906151a1ff3b0463a8df8f",
        ),
        (
            "lightZ",
            "617719f8e098c89ff3b29746bd820a00c21199152c39d3d9107bc8175d6d5f5a",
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
