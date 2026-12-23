use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "cf354bf163affeeb39dccd2b4a8037ec335a3492ff05c664d4400150be66a5b1",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "bea85c735b37e5f2aa51093bf89528bffaaa125f04602e3fd4831c0d8d4fa40d",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "c42da6213ba6bcf46ca8433f5d2a3e68236b0baeac5a28522255b386e102530d",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "9c2701c91dadc58d96127cbfc62308b901dac6f7b510e244f1897638e94292ad",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "38fc87dacc08546e48841dd525664697df84793f23e045fa6e2879d7dc4ac2b4",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "0b8124afdc061ad9530d43aef901e320f039fa718dbc52b1e1f7b3521b3864ee",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "e05f961b607aa7b2dbe87720ae73e55a75ef95ab0eaeea49b756939d36dc6d6e",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "96e09560a639548ac9f1727c707438d3e9ea37007baab12dabc307f24e6b6a81",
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
            "7d05b711ad6b042dacc88ce0d0688b0bf61431750dd1272999d3f91b51d5b9c8",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "4c54a389993630752f167388e563722c73b388da88b6de3c6a4814743866f505",
        ),
        (
            "feOrder",
            "041e7d893b068da2a551f2778032a0ca98bda0367d3849e07e10c1f54edecda2",
        ),
        (
            "textX",
            "f2eaec472c40ca8adae2dfe7efe6fcbc5cfb2e7dc86c38f4751b85b335e8eec9",
        ),
        (
            "textY",
            "3a33b3ed9ceab3805a212e62a802193ff9af3f034960e565922694a4642e0320",
        ),
        (
            "textDx",
            "689c8601250ae267dc1d256fdc6587942d399f277e4d6b09c6e63f05e7358d59",
        ),
        (
            "textDy",
            "56aa6288574cc9cbd1bb75b05bfa776fb533ea8b1bc7c052a32e42b7c68eed96",
        ),
    ];
    let lights = [
        (
            "lightX",
            "a21a085ef72a90bcadd1c2a1aa92ae84e9d63e791362157cfb07cdbbcaab763f",
        ),
        (
            "lightY",
            "8ad5c78b6abc8f3951df7326d1129be5b2651ea3e8016d0b0f0b89baf4d6372c",
        ),
        (
            "lightZ",
            "b3d576298bcdf637fe6bc80bb6827d9167a33fec78c6d978b4dad7d4ba83399f",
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
