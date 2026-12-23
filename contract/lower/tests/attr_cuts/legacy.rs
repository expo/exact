use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "5cebbc4619ccf9d71a49923052b753cbe2c92d9ccb300840f009d5d9ecfbae01",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "a2b0717587367662dc97858f18c772214d67ed3c84eeab46ddb716da10f8cbf1",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "2de2b9ca1eb8568ae1c620d419236e003ef410f462a82e71ffaa6e980617e27c",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "389b21a4bf4e6fd3aa9c2caa2cc5572bf11718ad2e99347057da7c460c4b0eaa",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "33394909f82e3e2964c42aa5b91a57166a128d38d422d577ae3ff0e559aad5b4",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "1e5a817b8391ce6884a7f1d2ce26ca748267ed1e8bcbafa399bf1e34a237ccd8",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "36b7ff2cc44b5298c7ad448d545c0de12eec0c2e362f5c2de062bf69095c83a6",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "32c2354b6eebef1a60aa7a39d305639542c32c4cf58870c842bc336644394967",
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
            "681cdd45cdd2f6a94c02133349fac1f4175916a6c9ad6b1b747d3049f6678405",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "e818054341cdd00705217a52636025f0f09b0869bd72f583625cef9037bebe74",
        ),
        (
            "feOrder",
            "6c336c83cab3a9a9a1c46336c5d5e02505dc3caf8f0999e88c6eed4212a3a55d",
        ),
        (
            "textX",
            "f355504c3208708c9fa0fcd9245538f98546b3a4095000830f81142f6f900faf",
        ),
        (
            "textY",
            "030feee7429d635242767c2e33ea43d81b7b72513f7651f208a5861c43c04ff1",
        ),
        (
            "textDx",
            "c9cf1808d4ebf192513d3cff909a48ec99245771d4b79c853f252a2437992f90",
        ),
        (
            "textDy",
            "49e46787adb92af2604b261be24b683138ee7eef8eddba09e2969021fa9af5d4",
        ),
    ];
    let lights = [
        (
            "lightX",
            "417c13c2a1f8832b512c74194e4dcc6956410543ff1b5231ce866309a1edaf4c",
        ),
        (
            "lightY",
            "d0f0ea2f0092700e4fa8f1611c13d637a71fc240f7cbc11b8fc4d1fad0cabb68",
        ),
        (
            "lightZ",
            "aadc34ddfbf2d5cf1a6de0fb525f5f4f623f597cc8423bdaea76c03d5af497be",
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
