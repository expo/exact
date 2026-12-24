use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "b890bb207b7e6191cdf0f09dfa47eb95d8a5806c8675ac4edb43f4cacbaff7bd",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "c8c8b403d237b2580125781c6730050c1accb17d264aa0178474765e3a4f0712",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "d6379b1c81daa2cb323c48b70df14af6c945f17b8667d8b3416195bdee3c2c47",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "f0cc65bc7f852289c0d70d882a681672ecf2ffeb1f5dab54bffd3c3716a84ca4",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "2ecde2f008e2c266b22c89f03da4f05507c8475ff49e4eb8e89a40270fa15c41",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "62cfc33ec9f5403124c89fd2a38511c9dcd5c1ac84e3c00139bbb9f088a25c73",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "124b86b9ef45a7ccbf0eb7694c3b048f5890e66e86b6b71fa2c89cb87b130326",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "86d12111ac050f77bd8642455c50d4e0f46534cd519299d303c43dd5c62b3548",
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
            "f4e5225861c6788e5057ed6954103629e9bd7ff6d76ed06f2284c4a42f728a0a",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "2aa0585ab6180fc744df7897ada58d02c215728de1787ab0a7b77f899f2b7ac2",
        ),
        (
            "feOrder",
            "e93110565d98594ba511bd45642fe1cbdee0a6980cba53d28f8e367f34ff7d40",
        ),
        (
            "textX",
            "ac2bff6abd7db47df5312a624e64dda91c2a6fed14c7d63ad7a384c225a7a1ba",
        ),
        (
            "textY",
            "3b9834cecd8ad09f7aba506c986dd4aea37b13c2aef76a38ffc964f918e26013",
        ),
        (
            "textDx",
            "ae5954b29fa589b0472fa936d4a1248a202dda0070ba5b2b9fc45b4fde01d529",
        ),
        (
            "textDy",
            "1eee1f2b32f983ab8b4518203c17f0fa55947d2372c19a9d684a2cad4a170cfa",
        ),
    ];
    let lights = [
        (
            "lightX",
            "e16d7846a104eff4263b3e19aacb378db78abda5fb4d257bb73a7a7d0ae14a41",
        ),
        (
            "lightY",
            "eb167f70e9ae03f779dba7df02b9808e0780ad28d4e63dc412a71c0a6bd6d40a",
        ),
        (
            "lightZ",
            "11f8150d0353117e5ed9547d55887ba8ada5b16b48f49199eede55e0ea23d536",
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
