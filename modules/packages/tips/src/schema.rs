use super::*;

pub const PACKAGE_ID: &str = "@exact/tips";

const REFUSAL: &str = "Use inline-tip on iOS and macOS. Omit it on this host.";

pub fn schema() -> ModuleSchema {
    let (interface, _) =
        parse::read(include_str!("../module.contract"), PACKAGE_ID).expect("Inline tip interface");
    let mut schema = interface.schema;
    schema.kind = ModuleKind::FirstParty;
    schema.version = env!("CARGO_PKG_VERSION").into();
    schema.doc = "Inline TipKit lessons.".into();
    let provider = &mut schema.providers[0];
    provider.default_for_targets = vec![Target::Ios, Target::Macos];
    provider.targets = Target::ALL
        .into_iter()
        .map(|target| TargetSupport {
            target,
            supported: matches!(target, Target::Ios | Target::Macos),
            min_os: match target {
                Target::Ios => Some("17.0".into()),
                Target::Macos => Some("14.0".into()),
                _ => None,
            },
            binding: (matches!(target, Target::Ios | Target::Macos)).then(|| "TipKit".into()),
            refusal_reason: (!matches!(target, Target::Ios | Target::Macos))
                .then(|| REFUSAL.into()),
            predicates: vec![],
            receipt_class: ReceiptClass::Attended,
        })
        .collect();
    let slice = &mut schema.slices[0];
    slice.link_unit = "exact_pkg_tips_core".into();
    for (target, view) in [(Target::Ios, "UIKit"), (Target::Macos, "AppKit")] {
        slice
            .contributions
            .push(BundleContribution::AdapterSources {
                target,
                paths: vec!["swift/Lesson.swift".into(), format!("swift/{view}.swift")],
            });
    }
    schema
}

pub(super) fn provider(plan: &exact_plan::Plan, target: Target) -> Result<ModuleSchema, String> {
    if !matches!(target, Target::Ios | Target::Macos) {
        return Err(REFUSAL.into());
    }
    let declaration = include_bytes!("../../../registry/declarations/tips.json");
    if !standard_view(PACKAGE_ID).is_some_and(|v| v.placed(plan, declaration)) {
        return Err(format!(
            "Recompile the app with the installed {PACKAGE_ID} schema."
        ));
    }
    Ok(schema())
}
