use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "4f96b205497c0658be6957017b46d1c6b9493c28da0bf57adbf0ac46a3c55a4d",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "66e54e826d864ec78e7bab0a6d8d21087eb1526fcefabcde42ecc65000de8faf",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "64f93b583d1ca61549c0b4da2c2fa4247b3694eb29126ccb705242d117eaea13",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "087391aa03ad121334a81a8b5e2a0ce36770be35a264f758a2067624b326322d",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "93648844201c300849858031a4a695364cea229f86169a89dc1fd2ee1ea0a291",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "d0530bb45282dd3001171f7fa003fb72206e3e762f25a651a020e0af13b8b802",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "e601a8c2cc117c3e5bcb0935f33d652b7d8258929a1cc6727622f1bead5573f3",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "960e2cc8ffb5f99d57c661d031502614f69c79ed109f7ca083a745f7d4af6991",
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
            "46cd6ae3cc3a4a347e58242c22ef8c80ec229caabc09a70e5e35b3bf5d356e34",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "e5cbe3f285544ea514aa1d97a4c9e4e213447faabac8560d08ce735f8380a7d8",
        ),
        (
            "feOrder",
            "aec7094e1ac05822bd05f16cfb85d4eb385e438002e5fd72e2a1ef47bb178886",
        ),
        (
            "textX",
            "09776e4627b72749ed0dde6e7e3a7a5c0c28734d30007fd88167bbc10e5e806c",
        ),
        (
            "textY",
            "73eb34d053ba0eb62e5f7b0a7f01bf12b388212b497a575a4098555185c31f0b",
        ),
        (
            "textDx",
            "1cbc349c6b3805b8385bf8bdaadc93fc5edfe418d5caf769f2afbc4fa51340b4",
        ),
        (
            "textDy",
            "7ba7b462a30a619a22275a0d7568ac6fc7781bdebb4fe4891504329fa4bb258f",
        ),
    ];
    let lights = [
        (
            "lightX",
            "c6a3693d611726d8d729e2d5436f93f9ad5f4b9628ff2cd24ef9c4e86acfd192",
        ),
        (
            "lightY",
            "994da9b88e4accd9523c9d479a965ff17a7542655f4e1a4eb24d9c5be44b346c",
        ),
        (
            "lightZ",
            "53319d0bfe6691cb05b3ca496cb060eb86643e0e78faae6d57520bd7d4b1c348",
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
