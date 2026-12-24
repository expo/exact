use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "8055d4dbd4d7f9a9be796a3e91a19e545bebf7889699ec74a20d6d6b3b373c31",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "532c9d9f38a077d8f951dc6d822b82e94905b1db830423b872a71ab8880ba2ea",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "2e4b1a5a07d0c6537319a8f098425d298b2cd95ffb9cd5fdfed0ebfd1fa70143",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "7d0e7c94f97d7840ecbdc9c321abdb99f49d371423e34859bb0ee5dd4c876c32",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "f3605fefb4db927695b3943051149ca3818cc10edfa2f9eef6feca2dd56d2c1e",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "e7ef0f86ea36afde4b413ccdb390b76168ac668ecee46e196d8eb6cb3be66555",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "6b10c49ef01be61bda601092b14c61b3e06ffc2a7760220ad59e7ec2bcb84bc6",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "7c5a3c28c9debd031dd9369336991dbdca2fc6f17a533d4441e8a284e5c88958",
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
            "13416b6119de16849006a2c542fb31dbd77b9dc10ac681ea5cac135d628bced8",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "5a72323c65e9d935d29913e1d9561241476f5bb55f448654bdad61a2e4e4131d",
        ),
        (
            "feOrder",
            "627a5eeabb1a8f59076a02583a9b8a591e0ae9fddb0c9ca2a5a2b58ccad61716",
        ),
        (
            "textX",
            "215c056746266892cc8556949d9159f3ac0c9cc86cf08121cdc65e75e5e94e8c",
        ),
        (
            "textY",
            "ca5c3b2906306d9a959662613dc72a6a0c75c4d2a626993222c8d3b00dc02fec",
        ),
        (
            "textDx",
            "5b6390c359e46692b0a79cb3068439134a952dffdf29bec909f5b19c3e7a3a14",
        ),
        (
            "textDy",
            "75d8ca10d1c66d1b2f0d4ff2e340f91829b98d1582d6361d03bbb2a6cee52d46",
        ),
    ];
    let lights = [
        (
            "lightX",
            "d173129a5dff6533afc17d4cbff60d04c90bedc8aeedd7f1a2a5d73092b09aba",
        ),
        (
            "lightY",
            "7feda289b27501b88bdc638d024b2b0e00da5be53792f2ad10c23788f01c0abd",
        ),
        (
            "lightZ",
            "01f22cf6971c4933bbf8f2e17f751c2c845ab14ceaff20906a28da0b53c3decd",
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
