use super::*;

pub const PACKAGE_ID: &str = "@exact/login-item";

pub fn schema() -> ModuleSchema {
    let (interface, _) =
        parse::read(include_str!("../module.contract"), PACKAGE_ID).expect("login item interface");
    let mut schema = interface.schema;
    schema.doc = "Read and change whether the system opens the app at login.".into();
    native_targets(
        &mut schema,
        |target| match target {
            Target::Macos => Some(("SMAppService.mainApp", Some("13.0"))),
            Target::Windows => Some(("Current user Run key", None)),
            _ => None,
        },
        "Use @exact/login-item on Windows or macOS 13 or later. Omit the login setting on this host.",
    );
    let core = &mut schema.slices[0];
    core.link_unit = "exact_pkg_login_item".into();
    core.contributions = vec![BundleContribution::AdapterSources {
        target: Target::Macos,
        paths: vec!["swift/LoginItem.swift".into()],
    }];
    schema
}

pub fn provider(plan: &exact_plan::Plan, id: &str) -> Result<ModuleSchema, String> {
    linked_slice(
        plan,
        id,
        schema(),
        &[(
            "core",
            &["loginItem", "setLoginItem", "openLoginItemSettings"],
        )],
        include_bytes!("../../../registry/declarations/login-item.json"),
    )
}
