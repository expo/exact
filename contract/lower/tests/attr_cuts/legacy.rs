use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "2cb752aa9dfce766926ef6493e7dd933d430422c4fa2b9b97ec592b955ba9b1c",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "512339b565d9467e6eb0579bfab18b4fc9beb638a593047434cce79eb60527b4",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "696558ca2ced57bf8a4bb2f58af7f813224f9205fd27d2c177632269d3201852",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "ac203ce25cad19b4e4f388af2b9d12a3dd8cb86bd24cfe2acae4a47e8b396d47",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "7fffa431949af671a2d7359aae0bc12e991c77e1ea3c54f2ba76e3c3941bca47",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "8272b2d28d27dd1735ba62e6feae358fc36634666cf61136fa615b798fbbcdd2",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "a002941de12574400e278085339c5fc72047d25ab97e6c772f6ede9eec9b8b30",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "e58709889a673bdd41b963a3263b14cfea8a3559720e5cca8eb7b2ddf30b9172",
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
            "c567ab43e65307fa4d324a52f445eb00a78b0ffa208413325f02e721a22de40f",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "9e7df829390137b08e66cb23a1b63765846a7249abc6c613ff3bc8392799ee16",
        ),
        (
            "feOrder",
            "791bc3b8973c688617d399a63556371545842d5ab3fc7ee6f2ea204d9879eafd",
        ),
        (
            "textX",
            "6594151931fa408c16efb9cda3d24b8613c2907e43bc0612e4a276728d4859d1",
        ),
        (
            "textY",
            "872d8e3064d8cb2a7dedda0332bd561d47e955bbf376f8c944d05600278ae576",
        ),
        (
            "textDx",
            "6bcb5be226aefd54d6994f7aef6743948d9e3559174a2b15aaf214d153c6134d",
        ),
        (
            "textDy",
            "5bfc064e3c559527e89241b5e4caf9a910d49e0c7a31cb14964c485effa622f8",
        ),
    ];
    let lights = [
        (
            "lightX",
            "67cab632d6335d4e22f1428adbb0b86d1f334eccef114be32cfafc06b58a50e6",
        ),
        (
            "lightY",
            "069f4f66d0962c3d0b0f1dfd0b5f391f705302d887021d37cd2b579fba9b0732",
        ),
        (
            "lightZ",
            "3daf3ea1ad8fb9253fb84fa01a206c655f376a5574e038e6ec56a73177d4a867",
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
