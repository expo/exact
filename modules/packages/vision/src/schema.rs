//! Still image recognition on Apple hosts (LLP 1172.008.000 §3.5).
use super::*;

pub const PACKAGE_ID: &str = "@exact/vision";
pub(super) const CALLS: &[(&str, &[&str])] = &[
    ("barcodes", &["detectBarcodes"]),
    ("faces", &["detectFaces"]),
    ("text", &["detectText"]),
];

pub fn schema() -> ModuleSchema {
    let (interface, _) =
        parse::read(include_str!("../module.contract"), PACKAGE_ID).expect("vision interface");
    let mut schema = interface.schema;
    schema.doc = "Read barcodes and text and find faces in a still image.".into();
    apple_only(
        &mut schema,
        ("Vision", None),
        "Use @exact/vision on iOS or macOS. On other hosts, let a person enter the value or check the picture.",
    );
    let apple = [Target::Ios, Target::Macos];
    let core = schema.slices.pop().unwrap();
    for op in &mut schema.operations {
        let &(slice, _) = CALLS
            .iter()
            .find(|(_, names)| names.contains(&op.name.as_str()))
            .unwrap();
        op.slice = slice.into();
        let source = format!("swift/{}.swift", codegen::pascal_slug(slice));
        schema.slices.push(SliceDecl {
            name: slice.into(),
            link_unit: format!("exact_pkg_vision_{slice}"),
            contributions: apple
                .into_iter()
                .map(|target| BundleContribution::AdapterSources {
                    target,
                    paths: vec!["swift/Picture.swift".into(), source.clone()],
                })
                .collect(),
            ..core.clone()
        });
    }
    schema
}
