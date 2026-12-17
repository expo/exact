use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "b57481f61384d7509f6b13e49232d8bb49962bd889a896ce6b9c4213bc2e7ea6",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "557e9674c3a4bed4c62d9372d6f0ddcb309bea64c676ecb7d564e88a95b34fef",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "d5042451280c98a0ecfdf60c9d8d7bfc002e6fa7d0066383a25e44b1a9850460",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "9a38157393cad9ed1cbe2b40110ef85ebe4c5c5e2c653c9d483607c4f19c6c3c",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "144e77bb705f18ad55130f4916fe1b1372334eb63c3185d132161c2cc3f7304d",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "9887485e33f335138367f1c3a9f85b67ad474f4d9d84ae83fcba2c402e2d8f0d",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "b052e79ed6a4780a918454739cc3852d1586269a4909ea68b9d96e44c26ae3c5",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "8d7b0da613e478930928404357bf5a53a6d36cbf2b3557f02b8bf1fe49189126",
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
            "5f5c2774808e442177ff642e8f3b5cab7a11b91b6fb2e6f522be5df341c5777c",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "ad69b5083e11c47817ec257071477037e5c9935e4b1160026c90c341cd76bb9a",
        ),
        (
            "feOrder",
            "ef9cffdcc105c315f8dc100adc535253193dbcb3e2987f83c8b081decb3f1588",
        ),
        (
            "textX",
            "05b7eb602f7adc8105200b9ee02360a2d2eac5e8834f3ef7b787709d47b92212",
        ),
        (
            "textY",
            "45942405355be4363fce70ef1a49ab319f6f1beee679d6b4e59cdd0d422f6958",
        ),
        (
            "textDx",
            "df73d3ba223f626d838be36cd026f4d52ae736baa9081c97370c8e7af1aeacdd",
        ),
        (
            "textDy",
            "0e7cf4f18085bf2028e7e26e721dd52ffd407499c50b2e1a2dce89be11136905",
        ),
    ];
    let lights = [
        (
            "lightX",
            "d9e975a0a5ebb66964f4fb94379d0e1901840a110cb9471fd3b9164722c139ec",
        ),
        (
            "lightY",
            "d06774817dd3230693f43e3f2a17ea86c4aabe324147d098c3461a13bc53b82f",
        ),
        (
            "lightZ",
            "132bcbeb8647e8aa75053cb8ada7efb687987ae3aa9bb79b402a5cf6444a962b",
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
