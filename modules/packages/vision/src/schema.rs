//! Still image recognition (LLP 1172.008.000 §3.5).
use super::*;

pub const PACKAGE_ID: &str = "@exact/vision";
pub(super) const CALLS: &[(&str, &[&str])] = &[
    ("barcodes", &["detectBarcodes"]),
    ("crop", &["cropImage"]),
    ("faces", &["detectFaces"]),
    ("text", &["detectText"]),
];

pub fn schema() -> ModuleSchema {
    let (interface, _) =
        parse::read(include_str!("../module.contract"), PACKAGE_ID).expect("vision interface");
    let mut schema = interface.schema;
    schema.doc = "Crop a still image, read barcodes and text, or find faces.".into();
    native_targets(
        &mut schema,
        |target| match target {
            Target::Ios | Target::Macos => Some(("Vision", None)),
            Target::Android => Some(("com.google.mlkit.vision.face.FaceDetection", None)),
            Target::Web => Some(("createImageBitmap", None)),
            _ => None,
        },
        "Use @exact/vision on iOS or macOS, detectFaces or cropImage on Android or cropImage on the web.",
    );
    for row in &mut schema.providers[0].targets {
        let (slices, remedy) = match row.target {
            Target::Android => (
                vec!["faces".into(), "crop".into()],
                "Android supports detectFaces and cropImage. Use detectBarcodes and detectText on iOS or macOS.",
            ),
            Target::Web => (
                vec!["crop".into()],
                "The web supports cropImage. Use detectBarcodes and detectText on iOS or macOS, and detectFaces on iOS, macOS or Android.",
            ),
            _ => continue,
        };
        row.predicates.push(SupportPredicate {
            field: SLICE_PREDICATE.into(),
            allowed_values: slices,
        });
        row.refusal_reason = Some(remedy.into());
    }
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
                .chain(matches!(slice, "faces" | "crop").then(|| {
                    BundleContribution::AdapterSources {
                        target: Target::Android,
                        paths: vec![
                            "android/Picture.kt".into(),
                            format!("android/{}.kt", codegen::pascal_slug(slice)),
                        ],
                    }
                }))
                .chain(
                    (slice == "crop").then(|| BundleContribution::AdapterSources {
                        target: Target::Web,
                        paths: vec!["web/vision.mjs".into()],
                    }),
                )
                .collect(),
            ..core.clone()
        });
    }
    schema
}

pub fn linked(plan: &exact_plan::Plan, id: &str) -> Result<ModuleSchema, String> {
    linked_slice(
        plan,
        id,
        schema(),
        CALLS,
        include_bytes!("../../../registry/declarations/vision.json"),
    )
}

pub fn folders(app: &Path) -> Result<BTreeSet<String>, String> {
    let mut folders = BTreeSet::new();
    use exact_grants::{Grant, GrantSet};
    let manifest = release::read_manifest(app)?;
    for line in grant_lines(&manifest).filter(|line| !line.contains(['\r', '\n'])) {
        let Ok(set) = GrantSet::parse(line) else {
            continue;
        };
        for grant in set.iter() {
            let Grant::FsRead(prefix) = grant else {
                continue;
            };
            let parts = prefix.components();
            if parts[0] == "app:" {
                folders.insert(parts.join("/"));
            }
        }
    }
    Ok(folders)
}
