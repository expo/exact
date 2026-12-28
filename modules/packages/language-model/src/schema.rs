//! A read and a foreground stream over the system's local model (LLP 1133.016).
use super::*;

pub const PACKAGE_ID: &str = "@exact/language-model";
pub const STREAM: &str = "promptStreaming";
const STATUS: &str = "status";
const PROMPT: &str = "prompt";

pub fn schema() -> ModuleSchema {
    let (interface, _) = parse::read(include_str!("../module.contract"), PACKAGE_ID)
        .expect("language model interface");
    let mut schema = interface.schema;
    schema.doc =
        "Check the on-device model and stream one answer without a network fallback.".into();
    apple_only(
        &mut schema,
        ("FoundationModels", None),
        "Use @exact/language-model on iOS or macOS. On this host, omit local generation.",
    );
    schema.operations[0].slice = STATUS.into();
    schema.streams[0].slice = PROMPT.into();
    let core = schema.slices.pop().unwrap();
    for (slice, source) in [(STATUS, "Availability"), (PROMPT, "Prompt")] {
        schema.slices.push(SliceDecl {
            name: slice.into(),
            link_unit: format!("exact_pkg_language_model_{slice}"),
            contributions: [Target::Ios, Target::Macos]
                .map(|target| BundleContribution::AdapterSources {
                    target,
                    paths: vec!["swift/Model.swift".into(), format!("swift/{source}.swift")],
                })
                .into(),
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
        &[(STATUS, &["availability"]), (PROMPT, &[STREAM])],
        include_bytes!("../../../registry/declarations/language-model.json"),
    )
}
