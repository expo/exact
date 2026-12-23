use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "862287a046f8b2a5ccde873615c88f6cd8b7a8cd5b9ca228d0466c4c57ded4ad",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "b4663316fe3ad477445b4a812636b2f92d180effb5e8b967279b36cd35915b5f",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "b7379cba5952aecae4079ee88675da6062745517db118649fd8ecb6f1a64cfdc",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "52527cc93d0b94f01e8f4cd4dde511b613aab89bca76fd6b196c4fac5a82ad6a",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "a9cd898c31cbdfa90798210c63c2f3d9f7a6a190f598fd88641d7160e9149cdc",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "6a4bad8805868de2c6a81353317179b0a8054d7036aeefb211549cd0ccb37560",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "66264c5b85245e6facbb007bb4446d41e88c83e5920da8b59081aafdf983edc9",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "042d8c41d267ae35203ddfce5b08dea0a3e59a017a8d4397237e59bdda269abe",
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
            "7fd3fe354c9a036e7bfacf9a8d096e9d2d811768c350afad82af92dbaed915aa",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "f299968fd967011f2623cc8f9b406ce4389094aecf23e4bf9c19c7d4cd3dc711",
        ),
        (
            "feOrder",
            "737ebdafb368a6f94b6ddad5fee88962f7d9dfe94e9acde1ba12e342cde7a4f4",
        ),
        (
            "textX",
            "e9c6b17b88da75e53812947310fda279a724f5ada7ff4cf1d9b1ec7bdecaf74e",
        ),
        (
            "textY",
            "845923b3569bb6dc9fc1252967639cb784754e9003dcd349f55ab4e43e9beab6",
        ),
        (
            "textDx",
            "71ae02dd14281e4527e2171a25bd8708c2efe65ca1492da21a397ae543abbeb3",
        ),
        (
            "textDy",
            "5f0695bdbd67192cbe338772a1f138644fd6455c43efe7fef10f226122d61bb0",
        ),
    ];
    let lights = [
        (
            "lightX",
            "97dd7733a5b9520e21b471213472fd41fd91ca0dfe38454ee03b6302fe011144",
        ),
        (
            "lightY",
            "eb737981d8cb574517e3ce32f5270d61b650908cf889c7400e9a3c0996941eb7",
        ),
        (
            "lightZ",
            "30ec853dd919d1d87996b71cbdef04aa27e44cc935115500eb76abbbf50fff12",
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
