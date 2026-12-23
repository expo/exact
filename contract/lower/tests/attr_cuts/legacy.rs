use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "923ec3b6ded45532f512046277935200c7c6b5bdc3e9928ea19915add4453555",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "8769fdfab042fbd267065045eee5a0eafe38c3cc67738204394a277099521154",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "f2878938993d2b8b836800db44c53447c40fec4a93a9d7abdeae48e13db55080",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "db40fa34c115b9659cb951e5a4799ed7c34445eb3d140dd7c007c089ebdcc13c",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "2c69deb524ecfe69d1291c434337f3c29918f92cf1b4a276eafdb0112c88ba12",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "66141bf1cd97c23c8400b46d5322b751e92cf9af1cda5dec4185e95450873f9f",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "fd071be9e66315c47985ec0e8a0d1fa1fb5f666dc8fca500e45b26a803689ac3",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "010d1fb82e3e4c1b41c61569fc65cbacb4530b42250401524a37b1fbf970e1d4",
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
            "6cc79fca554385f7c51d3d88476c16985e09f6fd9f0972a0fcbe6daab85e669f",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "401ab27bdc1f58e7d228f280957626c51d9d851cfe77bef054a20578d7026cae",
        ),
        (
            "feOrder",
            "43abb1599408fb56f65fc648a40ab0fe45a4384217902733881040bfdf134a35",
        ),
        (
            "textX",
            "446f046fc92e4fb75c357943f9cc0b27872e92dd36b554978017eae7ab2554ee",
        ),
        (
            "textY",
            "ee111e1fca5f658f4081c65cb8a69c7c6e2c321aab04c8b528922e4a938c0027",
        ),
        (
            "textDx",
            "2d3102e9a630eb8fbf19285ea011dc12255b41d48afede020375e70e938d9cf8",
        ),
        (
            "textDy",
            "02d8c3dc316c4216062212189821f5a82e96be9868b546ac8b771ebcfed12a45",
        ),
    ];
    let lights = [
        (
            "lightX",
            "3e19552da7c84e21c20b2152049ecfaf834639fce0568d911d30a7722c3e5b7c",
        ),
        (
            "lightY",
            "adf3f22ef6046ec137a30865d3fb160be7d39436e5a3a24d656b1e749623f652",
        ),
        (
            "lightZ",
            "283f5770eed4fb4559e7ec9394c0c2a405f4721b1b3ed8aa3e530f9221d49a1e",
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
