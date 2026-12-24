use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "1774b1274b001d3e6335cc04266c374b9c21f6cf1b1c040c09a8f262714b18a8",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "dd7c9dcf2c99cca4a42dac45b2880af99dfb82a77faa9c53bde4d47635e1fdb0",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "ca58280114ee5f61cc67dfe397aaa88c44bfc463fe55623e8d878f225da23cc1",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "186b94c3cd4e75bb417f5515c53a7c6fc4b2d760b8083a4f2cdf2d2f56e25bca",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "5088446f729da37fd0755e26133519fd96a462e8e8130aebad428bff1be0bd80",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "6b1b7ea821668786c07409940eff6821f67588980de70e04e3c70e406b834533",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "f1034ef33d08396e28fe44b9ce46617c03a306130b3ec0bbbca8618f448e049a",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "e401ed8cc4c92a40e86d7bac78ee48a6e6303bde5e4d8fb56bab591055d9d18c",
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
            "98f2f7575661a5ff5a5a7d99f34a3bb27871f2af664b3fc9bd8297333eac0d81",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "193ff929f615f7a1dfeba3c22f84a6b46a491dd694211e961ad82146428ec011",
        ),
        (
            "feOrder",
            "342737624ee3037da44a45b216aabf8889c036dbfbdd3a7b9e390c9520566d95",
        ),
        (
            "textX",
            "378d57abb047bb929347202cad92ec22c69e985329f8f889e81a8ee3a4532d23",
        ),
        (
            "textY",
            "088be88c8f0d006c0320ec1ee5704cac93ea1219b40064505953b123752fccea",
        ),
        (
            "textDx",
            "8d1f61ad46340330ef529457ee58af0fd42a3ea9236fea9892d313fae10a65e1",
        ),
        (
            "textDy",
            "b4c6a463abbf4a3683eb3a55edff5a9f1c19ce4cd579f2b87607fce7ee6ca9d0",
        ),
    ];
    let lights = [
        (
            "lightX",
            "d1687efb18356c32b6d0416fe1d7fbea9b396afd8d33af79917824227de22b81",
        ),
        (
            "lightY",
            "6fd4b42abe8d1fe44beb158b4ab748e56f6c53a8f0f444a25e207a9c85a774dc",
        ),
        (
            "lightZ",
            "332109d8a3cadd961e661d24103ae5d8d979dd2f80fddbfa36ac2a1f4a52bdf5",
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
