use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "acff6df69f642cbf1fcca44b3027e8abb9dd09122626b2a7bfc81c3a6aeea7e3",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "d3751360461707f70e1926c5a08a06ff41117a5f4b52e6d77c2a091fdae6f4aa",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "127e31f8cf79b528e094ab32318324aadcbdfa91ffdb39100153746dec2fa594",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "b165158e41cb6b0dc883d706dd2b1dd01f710b0d879da6d3a2c88e7b52c00967",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "513031ebad6c3a738ce9249c9404a54b131744fe5b8b32b543be5b8232e0646c",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "8de7eb4815bc7be4cccf6ca35018a3dd44ff67eeb586e7b64062389e3d9935fd",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "fbb42d3caf8e514efde2bd67359d066cc22803fb80f25dea9829a085a98d999a",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "1002f1850d4831579f3257aaabd14b07ee0c921c28b30efe36f4e1b772d06644",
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
            "93f351a51d651e1528acce6b4902ad50414214ca49d8fe7d87466ea55b484c06",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "98f2508bf9cb00eb362a08ae3caab59278112c78e0f5fe62140694a89a4917df",
        ),
        (
            "feOrder",
            "cd9eb0f55b363095878aec501d2729a6590e57ad06c9b4439f118f1a6d38bc05",
        ),
        (
            "textX",
            "8fa672a996f3d6bc09ae72a22e8b1982ffc21e4a4983810b921889575039cc9d",
        ),
        (
            "textY",
            "6560af865ec6590b88792c2b22a1b4ac239b4ccfbc56c46df847fe25121355aa",
        ),
        (
            "textDx",
            "882165c1644f169c3c5afdc07be98f3962197f831d0109f0b12530be591bac67",
        ),
        (
            "textDy",
            "7a21ba4f1b7087b259684ec19bc93a4c688453df728fcaf8dfc5576900fc331a",
        ),
    ];
    let lights = [
        (
            "lightX",
            "bdc573020d97937d90e2041dc55b6f7708a5fe71ca3f413f85d17ec6fed94e35",
        ),
        (
            "lightY",
            "afd22d0c79fde3a51fda461ffc4bf768e30c2f93e1fc672dbd2f8e296c64ea0d",
        ),
        (
            "lightZ",
            "b7e397ee7c153a3a592688d1b4b6ab5a651b14ac471276c26be0171d5d344f19",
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
