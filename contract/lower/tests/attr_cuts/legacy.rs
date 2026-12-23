use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "b4124c9f850224d61175a77dcca13d88c2038f42ee46ba95ef1d0f3412541b02",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "1ac73ffd81384af05c13ad1f792cc6318ff1866b414552f592909294aa066ff9",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "13610e4f6a9af4c4d16ad516aaa2e9ff4cb73e9056ed9d3fcb4397f5927a8e07",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "0dec7d4a2d030f81d7e057265c84ff2c07cda7480f145c9472ae4668773a7536",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "c97be3cafb1fbcb03fa33804fae422add5cd08fe32d8976622d6a81761893022",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "3adda55d3f208909fbab89eab7e6337c0bff2eab49e2703b58aa10dd160e9b7f",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "ca2022e411a53f086c9016a9f7adad731f86946f4b909553e8fbd3bb5977af51",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "c789a44e997e8448fa38befd425f39b4791406212405e8a79506cfe3b8fe1342",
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
            "66a25c67fcb873add26b438917ca880afc94d0d0ab20478e8cf09cd0cd13cea8",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "344fa1231195a576d8db609d499e8b2a8c38cb5045024e2451506732f9e8ec9c",
        ),
        (
            "feOrder",
            "fb646ba72d7458936668e904eb56ff20a5b967b5ae1e60891c07d4fe5d6bff89",
        ),
        (
            "textX",
            "374ecd117eb523795e2bb98c178b5b43a8c3758859e84bdc44997669de157df2",
        ),
        (
            "textY",
            "fb7feb44ec9d009c04197eafa3cef9dbded27148f8772e039bff35eb7676c467",
        ),
        (
            "textDx",
            "b279b10ddcecc195b65049a5483402490c574e03f6b5d93da4decd1fbe12e21c",
        ),
        (
            "textDy",
            "d9ce2b872fb4ac8c8fef36cfdb16ac1e510c5f4d963acc167a13380a09b92059",
        ),
    ];
    let lights = [
        (
            "lightX",
            "de82d745d803e81cb376bef1cd5edf11f797ba330dab3499166a0952603b153d",
        ),
        (
            "lightY",
            "d3c64b4d49123a7468fbc330425698a9559d658f2d25dacf98879685b9e633b3",
        ),
        (
            "lightZ",
            "d12a15b36290a7110014aeffe00961d6e3bdf9cdd7b7fa1eb4bad634f9c5ff03",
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
