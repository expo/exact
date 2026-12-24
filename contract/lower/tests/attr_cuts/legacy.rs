use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "1ac7a87febd922ce08813b908741092b6d7ab442ecb21cb109b0416501aeef26",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "5b685390e3f87036cfd5542aac3c1d1f0de9c17510f7938ba171e63e2af206cd",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "831a16f39eaee58031e8f4f645d73d32bb80b864ccb29834c65d3746546d7f17",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "459595e30e61f9bec280a5a92d2886e49291ef0e969c3b38506b9876c1b6efcb",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "8a4632326d45abdab18ce8a391c87806a06487a072dea996d5b84ed04612c575",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "926551bd6925ce93178fb4d1b3e5ff2296739407025f76960690926fefed51e0",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "85d7c93dbca65957081025976c66a058b9cb05122aed549d9fbe78e5d86498ce",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "5a5a4e230d6ffdb05b630076ea159e2bee00422118ec97a8d358b8b14a98b7f3",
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
            "18ef366f81b1db8eae205673680d847355a4445d508b17aaaf8c9224025e3687",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "dc4424f113ab456b64c48a08cf11cc0bc41e8d33d72b9bd533134b2b51e8025b",
        ),
        (
            "feOrder",
            "578614d0a9e1c211651b3d46424f2ac5a0b01d9399bd0563e4c95dbef15a927d",
        ),
        (
            "textX",
            "ace7a20f3736fdbc05f0f4cdfaa70b510ee604d499aacd0ea1e6075cbefa71a3",
        ),
        (
            "textY",
            "5d66aa706cd56e29f77a444c3963c759b339c323575bb58d8236ed4d74a8a5f2",
        ),
        (
            "textDx",
            "36d9828a8de527a925e7add7b52075b6234751bd72838f44e3a47a42b854f549",
        ),
        (
            "textDy",
            "64973ecd95c9eb862e290418d5d16e2b42db3b58fdb32b0554088651a1bcaf6d",
        ),
    ];
    let lights = [
        (
            "lightX",
            "28f06ab49854cee6b760cdd148a29055ca3d2ee36713698188ba9fcf0a9b156a",
        ),
        (
            "lightY",
            "b17f48fad54176af0778116cc6ec83b82566cb9ee3f4eb217fb9af0b0d0d7ac6",
        ),
        (
            "lightZ",
            "9a3c8806211f9ecc622f10d4d8295b8f8ffb52bbce56a44ae7e8c1f08738e866",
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
