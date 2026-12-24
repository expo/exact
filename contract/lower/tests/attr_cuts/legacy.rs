use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "e226863d5885dbf6a33f59b2518ae9b760a7f8c0c563bb5c36cc87aae49dc952",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "dca8f327d3c5a74132b09666184d16c8e8c441a7698f65c20584b591b6ebf8b3",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "37829303a5ff6a88c9c23211de4b86af5dc250e8c85a3f3ac960f4318e566099",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "95b7a498c7a7b15b49145cead49186eef77fd668f373c3d79d102170ca6537b5",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "1b72675d1b64ec22b7ab8a18f7e6b27b6f10e746ac6db55891bbb8dae26f859b",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "868a5097fbc3c7a7a09735a11cbf5e36241bd3adbc1b14044fe49b6312a4eef6",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "bdb55d9f41185367b4eea8e19157d637ec3349454866ec13d46f874a110de730",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "bd6d9202de0631ab1e7c31efa387ed470714f1612b3f8fc31c6c9c54c0b9843c",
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
            "2e2f57b03506eaa1c212af664568f7ab20229b818edc68510307af3bd052628f",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "9c482529c719f70c94261445d98fe030d2b1142a5ceeab407a295b29a90bbca2",
        ),
        (
            "feOrder",
            "3255219e806698393c7894aa31d9263511385a4a7d13197b363138d950bfe19b",
        ),
        (
            "textX",
            "d0f603da1df2865b5eea4b6709637b87e1f338c92fc5b65b0dfe81e6db4b9b54",
        ),
        (
            "textY",
            "660a45756710d1c2f90cc66d6f90d840af84ee0f0e9b9dc24880d4348c655069",
        ),
        (
            "textDx",
            "0e12dcb170c91ea5689fe0dc9f8521d09189e7f816a6936df864884b7f936e46",
        ),
        (
            "textDy",
            "10740fac3f74cc5bba786daa7d8e2ac6790853060a4786f0757efc857fc41a6d",
        ),
    ];
    let lights = [
        (
            "lightX",
            "c48c334696bf8d2ac258347a58e5c98b54f0517c22533c9a956ddcc95fe83bc8",
        ),
        (
            "lightY",
            "e4a7c1629e38c68094d6d71afbe8a1ac9be41a47334dd1393303ca009560a68f",
        ),
        (
            "lightZ",
            "e299c0fb6cf936d9c59ce8f4ba89d8185ebea35d8c6249fb82e23f167be9b18b",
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
