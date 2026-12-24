use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "4758d88fb37b117286408b434fcbd7cfa82e56f5a3d597c094c8f9843514930f",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "4a9b3500b6ccbdfd23d61a479ad729e169cb33c8546e553f54638775396914a9",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "2dd80d2397dec8b40d1b9f29d53fff7c504f01b325113e0c4b1076ca314473fa",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "d8ca513de61deb6cf054df93923bcd1e3562118dd3b70202e81a18306bfe787b",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "8713967496a99b5fa8bc6218128bdd1029cca6b7fe7d814b88d2eae520a14684",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "5b38778e8df58d5da1ba24a020cd4be6abdd6f2e207b6a9da20a755e445a2564",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "69ce43def08d97da97ea25b2931036c94aad3582d2691aab00ab8af4acbceb20",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "3ece5963ff53525af22cb8765cb4cb146fdcd6aa7fae7c0cd59f8b5f9ce2d27d",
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
            "d38e770e044cbdde51f0c741c0b7bdd3dfd70aa0648d57a2f0c613d002f1822c",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "64678621d684c263791d891cccc84179e3aafec1b60172f87ef19f3da7bb3729",
        ),
        (
            "feOrder",
            "18a8eefdf9033d3b0907ec4830558e0abb4e3ffe5c31ca0a9332295e859df7f0",
        ),
        (
            "textX",
            "410a00782d51fa1dcdc3fa0d537d8aa4fab2204b3c87ad01c1265d95ca386bef",
        ),
        (
            "textY",
            "91c43781514d565f607de4fc11c50c149298bfc9ee43de04068546cea86a2485",
        ),
        (
            "textDx",
            "43f235eead4d440cc1e2d867187fb2e4a859ea3e01d24e341b975f588472c8ca",
        ),
        (
            "textDy",
            "45b22865130915b05c5d6675565b5ed21c067c60ffffebfdfe2d5e403861f1f0",
        ),
    ];
    let lights = [
        (
            "lightX",
            "7e6033d42b7b16ddf011df7d830e403299f4cfb917c3f81f25ef596b39fba139",
        ),
        (
            "lightY",
            "d9d253ecc8f48ede2cd217407f8141444e9f113ad6eb9594f777568b348b865d",
        ),
        (
            "lightZ",
            "6acb80cfeb61a14628f063b7a7a88c7ad7cdc3b28aaeb7643a78e8b3df0b6e71",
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
