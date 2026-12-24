use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "7ab8d9cd1f66382b59a4c705914d49dc9d3a44852918763ab49d384977f9ac09",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "810d348ab054857c107debdfd1a99c7bc268f4782c8f7c88803462e57f18792b",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "311e40d7e5fde8f7e2795ea9831e214ac5207aa79d5416f760c2f0d6307962b8",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "ef57057179aebb795a1e51142b128c2b85966333e63c5fe8ba0fc18c86c5290b",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "92dcb1b1f9148cd399284237feef543cfa665855e6915e47005deb9782fc8b35",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "1a3609e1efec86f5cb656f4079f02d0202709ad008ae1f64b87f559d95873c0f",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "0a653084e7be6f2b5e2fdea804266650c84540b0f2beb2adcdbf8494918e7f1a",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "93755c2504ff6695af3a86d3a104d8bcd6e14ae4c5f0911dc71a71eae528f437",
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
            "2724d842010237dd03921ca7b5fa08031d74ea6b2e52ff05a300127e61f07d94",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "429de88150b5c73d62426b8f541de6de5efef97c6fa6ffbcc62b45998d58b532",
        ),
        (
            "feOrder",
            "e3a2637b7446fb42d6b4093377a7ce19464a3cfd5da0a5f14b807f46039a7393",
        ),
        (
            "textX",
            "33d90ca406b7e09e94977f44400c6a318a3165302594a73d32673a01e0553a6b",
        ),
        (
            "textY",
            "cee0fe96ae2cb323cc60f1d65d9545754fc4de5a78f9933ab97ddca37ca3c3e9",
        ),
        (
            "textDx",
            "d5f7a46b7441d00ceb01128dc5b774e28947f206d70bc6b1f394d3076eab5da6",
        ),
        (
            "textDy",
            "6aec0883eb32970f8fc1cde1d0bf176213722b5021ca9bc3cf233f2ca279b24c",
        ),
    ];
    let lights = [
        (
            "lightX",
            "6a18849809e4e357691b385f86758fdc021375ff8ca03b330d002da5daaae875",
        ),
        (
            "lightY",
            "8f7495a31dd1bd7ec5d0fc6db8297fdb097bd5f502b1aa0a6810c44f34d6173b",
        ),
        (
            "lightZ",
            "63b16e5605f54705d483fcbcdceb10d82a1780dcc1fa00b536a3b745a59ca929",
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
