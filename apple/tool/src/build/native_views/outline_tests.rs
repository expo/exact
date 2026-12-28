use super::*;

const APP_DIR: &str = "apps/apple-list/outline";

#[test]
#[ignore = "runs a UIKit list on a simulator"]
fn folder_outline_ios() -> crate::Result<()> {
    let out = tempfile::tempdir()?;
    let selected = packages_for(&root().join(APP_DIR), "ios");
    let probe = build_view_for(
        out.path(),
        &selected,
        Some("FolderOutline.swift"),
        Some("arm64-apple-ios16.0-simulator"),
    );
    let mut device = crate::simulator::Simulator::named("b-outline")?;
    let result = device.run_probe(Path::new(probe.get_program()))?;
    device.delete()?;
    assert!(
        result.status.success() && result.stdout.starts_with(b"passed"),
        "{result:?}"
    );
    Ok(())
}
