use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "f0e72324447e73615b12d31fbb40138006966dd3f787d7d0410e7907d268b61f",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "2bee5b04e62382c4db89feef15847169555aebdd8617d1897eede78ae21a0cd1",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "fbac369ebba7660f2cd62d70c4d36fafa3b21ff198505158f21a668517fc8f7f",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "f01dbae11dc2655f79a421ef77bef438a91718f1f478958e053f95876392ee61",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "0818808ef9bbd6f330db8ba14c0546c7afa683ff98a3b65f6c58c5bf97d4fed9",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "177605a0ed1e47c36bd4a800ca27f50cb5ed496f867d48f294b829b59ddb3329",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "bd9eb373b232d335cc8f9f635e8d06e19b0a9feadac37348a299fb7adca6bb5a",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "0df66f12f23cfb23d41f55789d4b4514cde56b1c6561b3860608c07c3198d068",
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
            "9a1c2ddb8dcf7fefb8808e942b0434d83ab0198013d13b2de1fa349f64a717e6",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "151fd6dd41598d12a97758984e4e5f0f3f6501a5cd8b8c0b19c81562cc620e59",
        ),
        (
            "feOrder",
            "6ce2340c86166dc8a8d78b9e8dfe5265a572704b5d5641c413de2f22c41e0e67",
        ),
        (
            "textX",
            "9d967d40b4e887724cb0f3632824230f85cb681d99de516d45bc44a810a6b188",
        ),
        (
            "textY",
            "6c90a92804f99e7235c96abcdd2a9d704b1ee578e9da6b17fc8fa50b512ffa55",
        ),
        (
            "textDx",
            "dffcbe6d07d62ef25db2d3ef2da781eac78e6f8237c10d82afc6a21e96529b97",
        ),
        (
            "textDy",
            "5774e8ec6deeeea1ff0bfa7147fd2cdebcb3d94f9adea0c34a1ce6bd80f02918",
        ),
    ];
    let lights = [
        (
            "lightX",
            "8fbf5c07878d9424881f89f6452b8d7fe6b490ccb444b22155abf8e77399cf66",
        ),
        (
            "lightY",
            "3ed0280a83508927a0c04b6904f37f3e9b03c967ac5ce410414875c20ee90ed2",
        ),
        (
            "lightZ",
            "2bd938f9b407edd7440bbbebf20b18b4791917b57432a379c64d77852a5842bf",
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
