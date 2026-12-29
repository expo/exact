use super::{root, Packages, PathBuf, Plan, Write};

impl Packages {
    pub(in crate::build) fn link_notifications(
        &self,
        sandbox: bool,
        plan: &Plan,
        quiet: bool,
        window_host: bool,
        registry: &mut String,
        sources: &mut Vec<PathBuf>,
    ) {
        let folder = root().join("modules/packages/notifications/swift");
        if self.push_registration() {
            let environment = if sandbox { "sandbox" } else { "production" };
            writeln!(registry, "let exactPushEnvironment = {environment:?}").unwrap();
            sources.push(folder.join("PushDelegate.swift"));
        }
        if self.push_notifications() {
            sources.push(folder.join("PushPresentation.swift"));
            let group = if window_host {
                "view.modals.group(of: controller)"
            } else {
                "nil"
            };
            writeln!(registry, "@MainActor func pushModalGroup(_ view: SessionView, _ controller: UIViewController) -> UInt32? {{ {group} }}").unwrap();
            writeln!(registry, "let exactQuietPushWhenShown = {quiet}").unwrap();
            let fallback = plan
                .routes
                .iter()
                .position(|r| r.notfound)
                .map_or_else(|| "nil".into(), |i| (i + 1).to_string());
            writeln!(registry, "let exactPushRoutes = {}", plan.router.is_some()).unwrap();
            writeln!(registry, "let exactPushNotFound: UInt32? = {fallback}").unwrap();
        }
        if self.notification_clicks {
            sources.push(folder.join("NotificationClicks.swift"));
        }
        if self.reminder_paths {
            sources.push(folder.join("ReminderTap.swift"));
            // `ModuleLaunch.swift` has the one launch method of the app delegate.
            if !self.launches() {
                sources.push(folder.join("ReminderLaunch.swift"));
            }
        }
    }

    pub(super) fn push_registration(&self) -> bool {
        self.push_notifications() || !self.push_handlers.is_empty()
    }

    pub(in crate::build) fn push_notifications(&self) -> bool {
        self.operations
            .iter()
            .any(|op| op.module == "ExactNotifications" && op.name == "subscribePush")
    }
}
