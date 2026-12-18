//! Opt-in pre-scene `AppDelegate` background task registration hooks (`LLP 1266.003`).
//!
//! Apps declaring `background_tasks` in `app.json` get one typed `AppDelegate` launch hook
//! that registers every deduplicated physical iOS `BGTaskScheduler` slot before any scene
//! connects and exposes the logical task-to-handler binding table. Plain apps emit nothing
//! and retain zero `BackgroundTasks` symbols (`P9`).

use exact_apple_stamp::plist::{
    background_tasks_from_manifest, ios_background_slots, BackgroundTaskSpec,
};
use std::fmt::Write;

/// Validate and derive the sorted logical task table for `manifest`.
pub(in crate::build) fn prepare(
    bundle_id: &str,
    manifest: &contract::Manifest,
) -> crate::Result<Vec<BackgroundTaskSpec>> {
    background_tasks_from_manifest(bundle_id, manifest).map_err(|e| e.to_string().into())
}

/// Emit an opt-in `AppDelegate` `didFinishLaunchingWithOptions` extension registering every
/// installed physical slot via `BGTaskScheduler.shared.register` before any scene connects.
/// Emits nothing when `tasks` is empty (`P9`).
pub(super) fn emit_hooks(out: &mut String, tasks: &[BackgroundTaskSpec]) {
    if tasks.is_empty() {
        return;
    }
    let slots = ios_background_slots(tasks);
    let slot_entries = slots
        .iter()
        .map(|s| {
            format!(
                "(identifier: {:?}, processing: {}, requiresNetwork: {}, requiresExternalPower: {})",
                s.identifier, s.processing, s.requires_network, s.requires_external_power
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    let task_entries = tasks
        .iter()
        .map(|t| {
            format!(
                "(id: {:?}, handler: {:?}, slotIdentifier: {:?}, processing: {}, requiresNetwork: {}, requiresExternalPower: {})",
                t.id,
                t.handler,
                t.slot_identifier,
                t.processing,
                t.requires_network,
                t.requires_external_power
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    let _ = write!(
        out,
        "import BackgroundTasks\n\
         let exactBackgroundPhysicalSlots: [(identifier: String, processing: Bool, requiresNetwork: Bool, requiresExternalPower: Bool)] = [{slot_entries}]\n\
         let exactDeclaredBackgroundTasks: [(id: String, handler: String, slotIdentifier: String, processing: Bool, requiresNetwork: Bool, requiresExternalPower: Bool)] = [{task_entries}]\n\
         private func exactDispatchBackgroundSlotWake<T: BGTask>(slotIdentifier _: String, task: T) {{\n\
         \x20 task.setTaskCompleted(success: false)\n\
         }}\n\
         @MainActor private func exactRegisterBackgroundTasks(_ _: AppDelegate) {{\n\
         \x20 for slot in exactBackgroundPhysicalSlots {{\n\
         \x20   let slotId = slot.identifier\n\
         \x20   _ = BGTaskScheduler.shared.register(forTaskWithIdentifier: slotId, using: nil) {{ task in\n\
         \x20     exactDispatchBackgroundSlotWake(slotIdentifier: slotId, task: task)\n\
         \x20   }}\n\
         \x20 }}\n\
         }}\n\
         extension AppDelegate {{\n\
         \x20 func application(\n\
         \x20   _ application: UIApplication,\n\
         \x20   didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil\n\
         \x20 ) -> Bool {{\n\
         \x20   exactRegisterBackgroundTasks(self)\n\
         \x20   return true\n\
         \x20 }}\n\
         }}\n"
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::swift_hooks::SwiftHooks;

    #[test]
    fn plain_apps_emit_no_background_delegate_hooks() {
        let mut out = String::new();
        SwiftHooks::default().emit(&mut out);
        assert!(!out.contains("import BackgroundTasks"));
        assert!(!out.contains("didFinishLaunchingWithOptions"));
        assert!(!out.contains("exactDeclaredBackgroundTasks"));
        assert!(!out.contains("exactBackgroundPhysicalSlots"));
    }

    #[test]
    fn declared_tasks_deduplicate_physical_slots_and_emit_pre_scene_hook() {
        let mut manifest = contract::Manifest::default();
        manifest.json = serde_json::json!({
            "background_tasks": [
                { "id": "vehicle", "kind": "refresh", "handler": "refreshVehicle" },
                { "id": "weather", "kind": "refresh", "handler": "refreshWeather" },
                {
                    "id": "outbox",
                    "kind": "processing",
                    "handler": "drainOutbox",
                    "constraints": { "network": "connected", "ios": { "requiresExternalPower": true } }
                }
            ]
        });
        let tasks = prepare("com.example.dash", &manifest).unwrap();
        let mut out = String::new();
        SwiftHooks {
            background_tasks: tasks,
            ..SwiftHooks::default()
        }
        .emit(&mut out);
        assert!(out.contains("import BackgroundTasks"));
        assert!(out.contains(
            "BGTaskScheduler.shared.register(forTaskWithIdentifier: slotId, using: nil)"
        ));
        assert!(out.contains("extension AppDelegate {"));
        assert!(out.contains("didFinishLaunchingWithOptions"));
        assert!(out.contains(
            "(identifier: \"com.example.dash.processing.network-power\", processing: true, requiresNetwork: true, requiresExternalPower: true), (identifier: \"com.example.dash.refresh\", processing: false, requiresNetwork: true, requiresExternalPower: false)"
        ));
        assert!(out.contains("(id: \"vehicle\", handler: \"refreshVehicle\", slotIdentifier: \"com.example.dash.refresh\""));
        assert!(out.contains("(id: \"weather\", handler: \"refreshWeather\", slotIdentifier: \"com.example.dash.refresh\""));
        assert!(out.contains("(id: \"outbox\", handler: \"drainOutbox\", slotIdentifier: \"com.example.dash.processing.network-power\""));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn emitted_background_hook_typechecks_against_ios_simulator_sdk() {
        let mut manifest = contract::Manifest::default();
        manifest.json = serde_json::json!({
            "background_tasks": [
                { "id": "vehicle", "kind": "refresh", "handler": "refreshVehicle" },
                { "id": "outbox", "kind": "processing", "handler": "drainOutbox" }
            ]
        });
        let tasks = prepare("com.example.dash", &manifest).unwrap();
        let mut swift = String::from(
            "import UIKit\nfinal class AppDelegate: UIResponder, UIApplicationDelegate {}\n",
        );
        emit_hooks(&mut swift, &tasks);
        let dir = std::env::temp_dir().join(format!("exact-bg-hook-tc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Links.swift");
        std::fs::write(&file, &swift).unwrap();
        let out = std::process::Command::new("xcrun")
            .args([
                "--sdk",
                "iphonesimulator",
                "swiftc",
                "-target",
                "arm64-apple-ios17.0-simulator",
                "-swift-version",
                "6",
                "-warnings-as-errors",
                "-typecheck",
            ])
            .arg(&file)
            .output()
            .expect("invoke xcrun swiftc");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "emitted background hook failed iOS Simulator Swift 6 typecheck:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn invalid_duplicate_or_unsupported_constraints_are_refused() {
        let mut invalid = contract::Manifest::default();
        invalid.json = serde_json::json!({ "background_tasks": [{ "id": "bad id", "kind": "refresh", "handler": "run" }] });
        assert!(prepare("com.example.dash", &invalid).is_err());

        let mut dup = contract::Manifest::default();
        dup.json = serde_json::json!({
            "background_tasks": [
                { "id": "vehicle", "kind": "refresh", "handler": "a" },
                { "id": "vehicle", "kind": "refresh", "handler": "b" }
            ]
        });
        assert!(prepare("com.example.dash", &dup).is_err());

        let mut power_on_refresh = contract::Manifest::default();
        power_on_refresh.json = serde_json::json!({
            "background_tasks": [{
                "id": "vehicle",
                "kind": "refresh",
                "handler": "refreshVehicle",
                "constraints": { "ios": { "requiresExternalPower": true } }
            }]
        });
        assert!(prepare("com.example.dash", &power_on_refresh).is_err());
    }
}
