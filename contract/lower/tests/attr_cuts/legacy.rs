use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "409b8afe94cdec108ea68709a15ae8234d7da280300b62c1a3b0332f5a7bc9eb",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "c1d4a8d830b96f83ee0134c46b7fa804798898aba1da3727f2642c7f367ec443",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "37162b51f1db194319ab95dbba9777a45054a5e8ba8df2a1ff60e997cba8dc53",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "f6d4bfb49bb537803632581854724bc0d42dd06ba91945ecd26fdd1110e55609",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "16beecd2f7eb48ba0468e89b33709a813507f1bd60afa4acda8c1e0a9bdeccdf",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "b7fb083cd3c9d4e5dd490fe02c0bb35833da9330de98c1a030e505e6fc85d87e",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "b5c44f933ab2826436ce2c9b49c70130defcc040f9002148bc2260ce56a6daeb",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "f71a40de5670abe3658c0b40e2bda136039c1531db795d351cf1e4867c16b281",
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
            "8557bbf15bf547803735979292f2996e0aabc878d9581b531ee029575b599fd0",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "b165193f8ed8380b9027628f1061b590d0edc235738786618051f7296c90fa3c",
        ),
        (
            "feOrder",
            "3556f04f7456e47b00f2ad9cf80c428eccb3c3bf9a58eaeab91cf84dae3149fc",
        ),
        (
            "textX",
            "0eae6553483b4391a60c02c0c900f72b2e0ee5da9c2f30c6c5dd411df5936d13",
        ),
        (
            "textY",
            "ba5d2489fad4baeec45d2104161383d05bcd143e657286b1f885def0694479da",
        ),
        (
            "textDx",
            "00100d3e69dfbdea94bf94a5592060d5920f3ea4b8949bd5f11a191184e22690",
        ),
        (
            "textDy",
            "72af14d23d421fffc9e474660ebdca3a1a5c72c1200803ddb2193fec0f7a5d5c",
        ),
    ];
    let lights = [
        (
            "lightX",
            "cf6165fc47cf2a6686e4be5e8799a34596604eac63b4fa249e75437279f462f7",
        ),
        (
            "lightY",
            "2dfea0dedf02ed17f8fab556a1c41e9ffa11431488398764387b24ae519e25dc",
        ),
        (
            "lightZ",
            "da65b6f332b084b03983e751eadeaebfc68648ade4a021650ab3f916163b1bed",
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
