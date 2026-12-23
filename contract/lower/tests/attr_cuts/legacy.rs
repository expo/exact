use super::{compile, digest, lower, refused, sha, svg};
use exact_kernel_style::PropId;
use exact_plan::BindingKind;

#[test]
fn incompatible_replacements_keep_the_legacy_plan() {
    // These are the legacy digests for spellings whose semantics remain distinct.
    let legacy = [
        (
            "image \"/icon.png\" -exact-tint-color=\"red\"",
            "7270f8f791d978d66c7e1529b15ac0382d20c53352ea1fb3d34957ce63f8ff8c",
        ),
        (
            "image \"/icon.png\" accent-color=\"red\"",
            "9da080a611aaf36e9745831f4ad4244c399e0883f59767c7458b9a820fd873e7",
        ),
        (
            "image \"/icon.png\" accent-color=\"auto\"",
            "fa9f8b5ccdef13e2c2569eec71fe014866ce974088f34b7fcb8ecaa76a34446c",
        ),
        (
            "image \"symbol:add\" -exact-tint-color=\"red\"",
            "2afab9bda172306f3c9be63564489a88ee85335726fcd0095eef765ff8f49a40",
        ),
        (
            "button \"OK\" -exact-tint-color=\"red\"",
            "b45710cb88b53dabe64d074717be1181605810fe2796ec0ed7d5cf24a2ae9dca",
        ),
        (
            "svg width=32 height=32 -exact-tint-color=\"red\"",
            "dacc0ed5719b8fb6150bce0e28043389e86dfb0d4df4edd660922a791d04b848",
        ),
        (
            "button \"OK\" appearance=\"none\" -exact-press-opacity=0.5",
            "4afefc4019dfbb1f25d7ee6dc91169ae8a44560173736e8adbbe025eaedf024a",
        ),
        (
            "video \"/clip.mp4\" preventsDisplaySleepDuringVideoPlayback=true",
            "ab958a6bc48824ba2b442068d30584c674f611e8a629add20a19d23c4f57b283",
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
            "ec7c03a01cd81dadd1ebca426f9963ce4bd2a376af02f75132692893e12efc7e",
        );
    }
}

#[test]
fn svg_names_keep_their_legacy_rows_elsewhere() {
    let text = [
        (
            "feRadius",
            "7bf47c397eae1404f9fc5395e37f4c4a439e69bb35e460d6043a69a079630339",
        ),
        (
            "feOrder",
            "bf9f1745abeba6035e65a69cf75463ab435e784beb1370723ee4f243980b5aa0",
        ),
        (
            "textX",
            "4c3f8191c23bddbefec75de1ec2b10219c5334b14d351061b53ae085b158518c",
        ),
        (
            "textY",
            "fe644d3b9e41312b81920594df00e6c922acf8dc7351a033336b6d2055feb070",
        ),
        (
            "textDx",
            "4d2ff93ade544137f28dda125891e4189f0363ca8ce90e30b4fa18e1f5810de2",
        ),
        (
            "textDy",
            "c2e7b46d4cf04f78e6da3cdaf4696ae3cb7844e71388504ce49d9e684e1e69d6",
        ),
    ];
    let lights = [
        (
            "lightX",
            "e0e9d607ed96b8adf92e292e7d6c0268abd37a1be8292faa1641f1b0d2f274b8",
        ),
        (
            "lightY",
            "8c5d94f1687a6d8b916578b195b5f917405d75001ea48bce9c7a1498e3f1ba03",
        ),
        (
            "lightZ",
            "fa3cdb4599f76dc5733243d5eaf361d5e9495b9fd859989f40922dfb4639c42b",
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
