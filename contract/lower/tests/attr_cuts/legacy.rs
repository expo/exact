use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "c31887d7b9fc66ee0e8bb21d7cd18abcef7eef402159b1d54fe2377d5f1df8f3",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "e228570c3a39284937503acef933cff3287b441acb5803a5b7348572fd4d7e63",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "6219b0c589d897cd962ceae406c33511973b2fc1739162c8a9afcc2da3d3e455",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "0e1f290d8af95d7eb2735c2715f1e24f68010927a91ecca3dd157ca4bd481c6e",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "ba0ddf08bae52bd32a00effd8be82978565ab71f2aab94c7749fa02d8f836eb6",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "63bad6bcd4f861a22e0b63801d30ed2808c263466843ee531e32300ef59819a4",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "1f3c3feebfe798e8473aa2cb007145a89ccc04f80f35fee35423c61a45add272",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "0a6ba9b45734b5809a569156504f2e537e9a3af33d695b358a334ed8f367e35a",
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
            "8b38bd0b60935930262d89cbc626bada4c847b54c1e8540604231d2bf86873c2",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "d9a81587c391dae34253ce393b1b422e9a8bf97ae9d6902d27533b1200d24943",
        ),
        (
            "feOrder",
            "411a46f42c5528124ea91812f802c211bf4c8daf9c459f4a5b3a18e6bd7d92d7",
        ),
        (
            "textX",
            "ce44e90cb2bc86448c1393d23cf3f5d449b03947b6eed7cf902f28e87f3565ef",
        ),
        (
            "textY",
            "dcc6a9fa1db57214199d41528eab3e37a7270671cbc92add5e1d351a68acdd6b",
        ),
        (
            "textDx",
            "70c404f1c7652a57d09a425671fb8800ad1e8fd2a86f7727422885b0b3ff84c7",
        ),
        (
            "textDy",
            "1f660b282afa21ec006242915f227f416568a4d70f34aa38bda71b359854013f",
        ),
    ];
    let lights = [
        (
            "lightX",
            "ede23eb08b82e28fbff9386b0c25bf1bbfe7d1aa8d003c9e584f4b5f8e7e5574",
        ),
        (
            "lightY",
            "795299cf4bdaa4bafdc68c391c5717e4e35e2a61803e77f569cc477f98a0753f",
        ),
        (
            "lightZ",
            "4b560ddbcd13110e125edfa9f3e8cc37406216f3a8f781a3c63f0e267d85f80e",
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
