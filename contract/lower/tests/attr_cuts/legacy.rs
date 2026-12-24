use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "8a59536930a944cfac5ffac7e5504749e81866fb2ae7d1260f4531b18d8836e6",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "525e5e54b7ce8c536ee99b12305db2df00d08fd3da06d6f2079776fe2c35e299",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "0ce4f42aa6e3e92812a6870f91e32153855a4383c0a79fede62032b4fcf499b4",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "1fdbbc6cc826f47231de5c9e05475c67eb3e0ccee96b61440d2bc05db92b280e",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "c5beca7330842001f451b6abf5887d73899abdc2ee56270953469f30e1577d7f",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "c615b684173a8616b1925b110ac6d1473c9182e54646d024b7cd7c17ffe84111",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "d788e857e56b07db491a4943853255191c23d1a9624d16a7679ad2cb0b8890b0",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "543b6257f61d29fed6a5e38e052cf8384dc2b2f9eb82fc70fd5042f9044461c3",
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
            "78d0a3468a575a566e5b005f06a3fac7f7a3d951ec2589dc3d16d52dbc1ddeef",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "c8ab20216a23cbf64e64d1e3e0b42db43eb21a8b37cdaceb53b0c0ac2f5fc22c",
        ),
        (
            "feOrder",
            "fb28ab84f3608793929d224dcc7478fe63d45641434761680d265dad560ec34d",
        ),
        (
            "textX",
            "d3982a3841d291c324416b10c9a3487f837863fc67b7db7a2cd40af82929c02a",
        ),
        (
            "textY",
            "d7c6585882233cbbd730dd111e7ec27c5da814802e77cc70325257218ebea1f5",
        ),
        (
            "textDx",
            "eed62f3a3d82952b0f7089663e8cbf2df3935a7df51989fda9957725192a002d",
        ),
        (
            "textDy",
            "0af44e2641795e6231741b4c209c465f029d9a73677232e6271c1837c9161016",
        ),
    ];
    let lights = [
        (
            "lightX",
            "f3bdd818ae72c9f7a45eee0f62ea03592e3859796fbaa9c156e1ed7c4bf324c5",
        ),
        (
            "lightY",
            "110953bc5bf87fd43f221b67e467513d8b87e1477ba20e1ebb5939c4fc8fe66a",
        ),
        (
            "lightZ",
            "57073ae796c16fffe979079cf70eee18180affbada26b948dacf4f9ac1752a3c",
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
