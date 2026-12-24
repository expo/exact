use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "d1eb5dac27b149097bd55e3b952e13cb18be0bd70188c774962144250b336ff1",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "816f4ff5c2d3861c5018fb7224b30925c81c5de72b62920bb8e62893c0ae5b74",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "43c4bedce107f907ed1f2d503744133055e91fd97234008c9384cd1b8f65e0e3",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "6d4ae1870e2e876ef17495abd72de1ab437e25e1232b4be36844590f9f130201",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "42d09aefeb241b489074bbd183506f01fc42a2d9f9b12be8bbb0abc5bee5dfee",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "c8f8389a2d6c431b994a8aeee725325fdc6b0614aea8d40149097577f5cf34e3",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "9439166af1f21ef1828ea4aa563761c3524ab56eef556c1edea76803824913e0",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "c234d05a7d0c54fd15277c292ec188b3c1b7c179c9c40d9ad87b0fb226947cc7",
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
            "cd595bdd177ea36bcd28ecfea4380f332435da127f15945f2702f47f80379027",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "299bb4c17a8ab3ebeedccc204ffc46d2fd803b96dac9e61ac37c3ff52671a646",
        ),
        (
            "feOrder",
            "5d02c7b8b04ad9e8754099e36ca5f6cc5fd0ac622c53895fcfcdb3072d67ec63",
        ),
        (
            "textX",
            "9d518d0656b858af70e764463b48451e92ca788b2aed1add7c733feb8ab19c1d",
        ),
        (
            "textY",
            "4d3b47c5ee92a0410034ae3fb7fcedcb762627cea604b80e217c40f806e52bf9",
        ),
        (
            "textDx",
            "bd41015a21aae56d0f46acdcf9b17b802c90b49a5ede1979b010484ef54cd8ce",
        ),
        (
            "textDy",
            "60fd9ddf0c2aa4a0a8e090c7a76e4d12e5b78538f9468efb0a6b26ce54dfbb33",
        ),
    ];
    let lights = [
        (
            "lightX",
            "d89186c70b24e29e88767f9cfd18c31a2f7f7de21ce44a195c251ea683be41bd",
        ),
        (
            "lightY",
            "b4dac1b44ea61cdec3bf22154794bbe979db1a276421932ca2204ead942a5b30",
        ),
        (
            "lightZ",
            "c0e6137c644781b8bf408866bc2e6e9c8b5a910d97c4438083b803c5e35e6535",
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
