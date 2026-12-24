use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "861e74c429129b382fdf385405eae26ebb0bcbda71db8b70b91b361de983951e",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "4044c76757301fcde5659064afa787761e113b586b18ab71d056fbe7c26c4685",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "58b059c33f1ab6c65255204757a4e235d683a1d8b5f5e44b485ef2bcf1c0e577",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "545908a68f1731044636061e60b6e568707e16d3e695b3a9b837a1a75fd77834",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "8f508955408880457b37089de395e84c688215aab87d743bd8ad1df3fe90bc5f",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "ed7740eafb383910619eb15b53571c43024486173030bb13f2da1f2041eeffac",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "128d22c462e72551168787ef5b66f2e25ca3b8418e20590dee250024010dd377",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "2e7e1883f0b734a61d4dcbeef42abef8367d13492edfa98b2a3ec7b794fd8fa0",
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
            "f9aff1f2c0d9f2df2d94025173a60a8bafb5251de171fb57f41e685f4e662f0d",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "f7b112f4bf9f807e97be2eb8a878146392db7984654e3119b2c5ae207c2635d7",
        ),
        (
            "feOrder",
            "e038f16d99d6e5d811135133e31f37fc011907ceb3980d6f2f60099b06fe4dbb",
        ),
        (
            "textX",
            "f471160104eed05944876bfab9859a45e90af0e3ed33bda6ed310103e9851bff",
        ),
        (
            "textY",
            "1e6bb32d3ffd0a0aca8648c8c1aa2289fdd367fb09f6cc58200550bed50ceb5f",
        ),
        (
            "textDx",
            "5a2872a46c2410c02b9010aae4d1dff96897bbe810f3011af98f236971568c8c",
        ),
        (
            "textDy",
            "64baa567a3cf813b39344396729e697fdce0b33235616831e6d2ee8a00944570",
        ),
    ];
    let lights = [
        (
            "lightX",
            "b80294750f06566637cc869bcbbd0ba97c1ac15c1fca50374bcd8a389f2723f2",
        ),
        (
            "lightY",
            "b356dfa826a17985e6c4d28400618d3829c8e13c6d4a484ca8f30aae7723ca4f",
        ),
        (
            "lightZ",
            "69d3fd55c8ffad2cdec5a320f41874ece186fb16d4068b36b6f2c0f3039306c4",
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
