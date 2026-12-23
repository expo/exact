use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "40211e118e6010ceda38ebd7fc1cec47ed49b544a0d8f93aa7b1f96adcb0ed90",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "7c6c9dd3c6325644e05a348e5d37361e3cc2e0ab991a7c97d6636c41ea0521a0",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "b0f6d9f9f21cbaf6f6553b27336514e154a5e200f292e68fd061bb978ae22dfc",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "1e488bb9fb9b32dc884e057fc6e1dd95f9adba67b1d6460f1a0e8fba983c8b61",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "5048f5f04b136fc54b89cead118541affe765539eaf2cd51c93878354b497bd9",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "966f461e40ca04e79dc4b181a2ab4e0b5d07f1495c254db5692ce691a8e74b5c",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "4b4f7e16d0da4e2f93d73770d6505757fa80544805f6eacc4138b404a9c294c3",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "1e1ba97edb2de2f2b025cc0222e69727c0c6042b42bd709ea5129197c0a43bf4",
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
            "5b8e6395bd5a2793484442b79a58809e4fc25be72fc4e3290ae46e6052deb960",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "146d3d7e45bb36e62c15e021411fa439097585ab40b537b463ec85b695e501a1",
        ),
        (
            "feOrder",
            "51cf674525ca7e0712c7fc150681759bf8e2b5082bd8f13f78649184575c91ac",
        ),
        (
            "textX",
            "ccd07c848c0527c4dedc5206038f2b5255257b26c832f794856a98313219ee63",
        ),
        (
            "textY",
            "6bd31443f9d7e2bd6193e9dd118d8d1642e8c0621aa3b26b38f35ab6535b54ab",
        ),
        (
            "textDx",
            "88b373e5a9d4392f20d978307d1363736271969027c335b5aa97182e6e07e93a",
        ),
        (
            "textDy",
            "696d93726cbbc221100b3bd93eef456dc783419c2cb8f194e8fcf92ecc1cc246",
        ),
    ];
    let lights = [
        (
            "lightX",
            "a4470ba5e9d4da79614b2cd389e76ea63c5c678de377336186da381b817facd9",
        ),
        (
            "lightY",
            "dfff8e05bc97fabde2fab69d8216879573c4c2cd8a8d0b0fbcf3448575e193c6",
        ),
        (
            "lightZ",
            "30d4b7e255b1cb1244dca9ebb99b2d60fdd843a4adb4c27bae46d3a4935514d4",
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
