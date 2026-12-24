use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "9a83766ba8104e60d83966f3343509f6f5090219e5f8c00b7d951b948df24f3c",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "a13ac1a23cc203c14135da9794ca58e0885ac4d097c5db918e3e66a066921bcc",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "46cd9c7bac1b6405ce8b6c396501781374f6bbc7b771cd1aa0306f7aef850f0c",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "8b50eeab7d2489412e248e3b5c585bb596a393c8d257a5b45671a9b1772c0b81",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "9db240ffc808b1bdc598588e35420ef9b3b26b6b9ab772ad852da6a9dc0916e5",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "88f814e4e0654422317630be3a5154621625731fa167454fb25cd4a85e80d933",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "a7c2d64d62a65f9f59ec448841c6c2e61f81e9100bde2f8d60d8e1962e579d30",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "8e060e989b6ea4aaceacb400c346ab7672de4c30f220867228c89bd11922b9f5",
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
            "a6936d30e5de1851f128a7d0fc6ec6b89e5d82f8f90bab3caada8e0ebada92a6",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "17040d9cd63458ab0d618e29cae6a7968ce49a27c9208ec652d5ee75d464bb1a",
        ),
        (
            "feOrder",
            "cd3d7a6e138e4e18a401ac12d0275196e29c78e640668045b1ecf95853a44f63",
        ),
        (
            "textX",
            "3baa1674662d7d59a4d6b22d5692e6bf024f5612d4991a17dc4a846da9129115",
        ),
        (
            "textY",
            "6d89d49f7ffe61f44f9a2aa9f8a7e9d7a0cbf4519279b66920a112f4cf3d8345",
        ),
        (
            "textDx",
            "db8772ba21c0c0b0812eb728935be76b4d43e0f2e668ef9e396a05dfbc10ca0c",
        ),
        (
            "textDy",
            "17bac18ead7147487a8a1c6c4d63c31efee2379fb9e9ac0ba544e321e687ac65",
        ),
    ];
    let lights = [
        (
            "lightX",
            "ae3368091ff52400bc9254b96f991399d9996fe5dc813498cae93244024c916a",
        ),
        (
            "lightY",
            "ca707fac747c447017a35e7ef39356d5f88a91b926f20f32e228ef7be0fc388f",
        ),
        (
            "lightZ",
            "b21e0a5fa80e068fa25d925536cc83b5acda8b2fc8a62bf175f22aa0ad1df5a7",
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
