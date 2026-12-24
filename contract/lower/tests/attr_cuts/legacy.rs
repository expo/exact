use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "2ca588e941dda418d10092efd6ed01476396af0c1c397747cbe8f5cf28266bf4",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "dbe7e2b41b1f415e39ae3898e0d9fd6dfbd521c504b9e77b47dfdab34eab0347",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "2d1f206e5770e63e7a1e13c32682fe1ede64dfb70fca3209fc90bbb9d2b6c3cd",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "b4eee1ee562c73cae71de2509a953dc5ab68a7e72f2b21b5fe54a90b988a4b3e",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "78cc57e5cc509fa7f252231fe58aba7e41a12fe4073f9de075605f878722568d",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "aa8584abb18c61ca152403d52b91bb2284f07b912754e5b93d954f0171cfb4a4",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "412248af37a16ab52bbaf19ab01915ba43895b15a75c6082af3c532fcb4a5378",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "441be2c152ba2df04e3c1a31760d63fe33c0793e1634a4110eb44368dc1f1272",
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
            "a3025d01f4f920f080341dc1d36efb307dc4a99bf14d5e9fd06512151ac683ce",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "47b47f93527b40b029dbb65ae33aff711384a500106f2113df59273e410e99a6",
        ),
        (
            "feOrder",
            "8ce8c0fa6c31df65b8306bc0a14f161dcf7bcb58a8e0cbf9f89d5d84bcc36952",
        ),
        (
            "textX",
            "8bb7a2ec06723549580f2b87e9799a98765eec5fb1df8b6b69f111c5b11dd1f3",
        ),
        (
            "textY",
            "4ada404de47b48f53677ee799f2b311464c834b619fb71507f692c90732ff9a5",
        ),
        (
            "textDx",
            "02dfc920f004d2db73fa92e20b177398da7ae34d067d7776e6cc147a3b81a9dc",
        ),
        (
            "textDy",
            "f8e63585713f903bfafa8cfa94a2075fcfafb01575a9d862c5f27c0cb1adef30",
        ),
    ];
    let lights = [
        (
            "lightX",
            "eb7eba87c8434084f3a94afadde90f262333643a10a52a7c47962800cc72fff8",
        ),
        (
            "lightY",
            "bb8b51b09ca8554b76a123e1eb8c79a8cf396a8c90c3d541de730559317a9425",
        ),
        (
            "lightZ",
            "88b5140d18c09a49e61a9e1fd918291f70ef4ac1e6009c5b78c08fe856b795ab",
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
