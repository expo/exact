use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "a33366240b81a31fde6a9d98590ff2966a0cabf425a0c06ee3fb3942854eb7e9",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "e4a4f46bacd2b974a3a87a59a8782e7e7399fa6bb04ccd225f8c779e752f19f6",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "58771bf42d03b576792e6906eff4ded5fa2eb7fbb45c3734410defc8116ab191",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "64acde65e83d8bb945bbbcba501508ea87000b3474e63bd6270d2dd05e9f11d9",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "a2287d08c611905c7bda4f4f24150ba3f74dde4d70d9712b164b6d85e282213a",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "ca35374ec55ac313f8a7ea875d0a7d4a9432594c744b71345ac40dce525c28e2",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "05f0e60a219cf6fe64a1db5f3197e4d74f7727b0ecf1a7358bf3c23f07b13a2e",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "e9a682e67beec3d37809ae0349bd4d71608a7f2cc08ecec661fbfdcf3fdb0c8d",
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
            "ad4a7d9af049856e32857acb7add9991be7d5327435c237ffa036f7d6bdb3a50",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "3924f817bb429cdfdcd300a328b834f236fe0a4e55c64a0a9fff34ab54e9c426",
        ),
        (
            "feOrder",
            "a572011df16e2e639edb9ef9177dadd1e61e546333bbfd72bc7cd63508edfc38",
        ),
        (
            "textX",
            "4b96ca11d9f63e57cd0cf04d6152c69bf7a2377588fcf8759e8595ed53bccdce",
        ),
        (
            "textY",
            "cc18b43c3f11c3dca75289fac6aae34e7be003f30214ffc97e7c7d627972ebbd",
        ),
        (
            "textDx",
            "f409818ea070a2bb4959ab04828291ce42713e27ce8d6dd51471aea6ccd3e5dc",
        ),
        (
            "textDy",
            "17be5458129d94421115109e1dda429faccd94993fa8166f79e9a3dd242aead9",
        ),
    ];
    let lights = [
        (
            "lightX",
            "658c4e7868f6610ab2054ed25956a105cc947ca3360ba1747ec770ff1210e209",
        ),
        (
            "lightY",
            "5063fdbc403b3d5d1240a58121410892adde19d488e383b68231cf484f869e97",
        ),
        (
            "lightZ",
            "61ba0f27be836b656fc0db3e62b7cd49d81b569c0db1fb3d1a5b06181d08bf1b",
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
