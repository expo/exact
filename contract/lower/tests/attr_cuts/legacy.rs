use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "6631915f3b4e448cde9b22b979d88e6068883ad16a1fad868234a9dc085db68e",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "f6f04e5922347fb36d9e5a3fb366c31db74dfec5e03d228619373ccde02f9fe9",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "b5f91a0e8dddc693c2e9129ab4389dbb019b2b018a3142133f4f0dc260dcda5b",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "ae637d8ad282d1105352f6649d4c3b7956d9c5f47e1fce33cbf7c83659c663dc",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "8c68f8f6ee5e821a10962aaaff4eec9d68e7e86b2a6fd233c66d4c02a262aec4",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "ce17efb74fc84902e621f6fc7fd03aaedecb442e4a2d77cac737a59184396d0d",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "4e16eafe424368c54169c097bc8643ad6be7886330651507844707b99adf1625",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "78bf149ed998aa554f072b82bba1dddf3061e0f34e482ea280ab49ab1c5a0ffc",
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
            "7dc5d4f2cd9fccfbfc7e985c3381bdbb948f8bd0f50df557e8b3c6a758f8f75d",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "6710730268344ae76265601a765755e7425303c0e370b14ce82e4fd3f2c423e3",
        ),
        (
            "feOrder",
            "93e510a40bf893b8e98a33142c6a30e9adfb8b2f502be9ba798b0fd3c409475b",
        ),
        (
            "textX",
            "e42a817f6bd879c3cb89cf11c9366739f9f6fae3f54767f85814b264874672f3",
        ),
        (
            "textY",
            "eca2280948e76694d303a6479477d38784486282a365d914df11b919cd168358",
        ),
        (
            "textDx",
            "b1bfee8380ec77878806101b04dffc9e6dc348be384d321c9021724c94f35f31",
        ),
        (
            "textDy",
            "d0ef818bfa9dd974f49f6ba1e6919023b912f313dea09f51c9c12985251aaad4",
        ),
    ];
    let lights = [
        (
            "lightX",
            "90dcdd13233658b2d8507402cff66780c5b811b0f94ca78eee62dbe63c9d0e4e",
        ),
        (
            "lightY",
            "061d104c439095b48be4f22fbd1904b9954b8072413df709117e341a6ec0abbc",
        ),
        (
            "lightZ",
            "4a22d97a638e51c3458e76ad8c3e85fd908f7730a971d6d5b43f79f778ba468f",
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
