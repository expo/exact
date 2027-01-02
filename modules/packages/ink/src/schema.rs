use super::*;

pub const PACKAGE_ID: &str = "@exact/ink";
pub const WEB: &str = include_str!("../web/ink.mjs");
const REFUSAL: &str = "Remove ink-canvas on this host or build for iOS, macOS or the web.";

pub fn schema() -> ModuleSchema {
    let (interface, _) =
        parse::read(include_str!("../module.contract"), PACKAGE_ID).expect("Ink canvas interface");
    let mut schema = interface.schema;
    schema.kind = ModuleKind::FirstParty;
    schema.version = env!("CARGO_PKG_VERSION").into();
    schema.doc = "Transparent drawing with normalized stroke coordinates.".into();
    schema.enums = vec![
        EnumDecl {
            name: "InkTool".into(),
            members: ["pen", "marker", "pencil"].map(String::from).into(),
            doc: "The drawing tool.".into(),
        },
        EnumDecl {
            name: "InkPolicy".into(),
            members: ["anyInput", "pencilOnly"].map(String::from).into(),
            doc: "Accept all pointers or only a stylus.".into(),
        },
    ];
    let provider = &mut schema.providers[0];
    provider.default_for_targets = vec![Target::Ios, Target::Macos, Target::Web];
    provider.targets = Target::ALL
        .into_iter()
        .map(|target| {
            let binding = match target {
                Target::Ios => Some("PKCanvasView"),
                Target::Macos => Some("NSView"),
                Target::Web => Some("PointerEvent"),
                _ => None,
            };
            TargetSupport {
                target,
                supported: binding.is_some(),
                min_os: None,
                binding: binding.map(Into::into),
                refusal_reason: binding.is_none().then(|| REFUSAL.into()),
                predicates: vec![],
                receipt_class: ReceiptClass::Attended,
            }
        })
        .collect();
    let slice = &mut schema.slices[0];
    slice.link_unit = "exact_pkg_ink_core".into();
    for (target, file) in [(Target::Ios, "PencilPad"), (Target::Macos, "MousePad")] {
        slice
            .contributions
            .push(BundleContribution::AdapterSources {
                target,
                paths: vec!["swift/Ink.swift".into(), format!("swift/{file}.swift")],
            });
    }
    schema
}

pub fn provider(plan: &exact_plan::Plan, target: Target) -> Result<ModuleSchema, String> {
    if !matches!(target, Target::Ios | Target::Macos | Target::Web) {
        return Err(REFUSAL.into());
    }
    let declaration = include_bytes!("../../../registry/declarations/ink.json");
    if !standard_view(PACKAGE_ID).is_some_and(|v| v.placed(plan, declaration)) {
        return Err(format!(
            "Recompile the app with the installed {PACKAGE_ID} schema."
        ));
    }
    Ok(schema())
}
