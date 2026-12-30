//! What each host checks of a local reminder before it goes to the system.
use super::*;

pub(super) fn validate(args: &Fields, destinations: Option<&Plan>) -> Result<(), String> {
    if let Some(path) = args.get("tapUrl").and_then(Json::as_str) {
        if !exact_linux_api::origin::reminder_path(path)
            || !destinations.is_some_and(|plan| crate::navigation::check_path(plan, path).is_ok())
        {
            return Err("Use a declared application path such as /notes/1 for tapUrl.".into());
        }
    }
    if args
        .get("id")
        .and_then(Json::as_str)
        .is_some_and(|id| id.trim().is_empty())
        || args
            .values()
            .filter_map(Json::as_str)
            .any(|s| s.contains('\0'))
    {
        return Err("Use a nonempty reminder id and text without null characters".into());
    }
    Ok(())
}

/// Brings the app back from a reminder that the system shows, also after its call has ended.
#[cfg(feature = "reminder-clicks")]
#[derive(Clone)]
pub struct Opener(pub(super) std::sync::Weak<crate::answer::Mailbox>);

#[cfg(feature = "reminder-clicks")]
impl Opener {
    /// Show the window, at `path` if the reminder has one.
    pub fn open(&self, path: Option<String>) {
        if let Some(mailbox) = self.0.upgrade() {
            mailbox.put(crate::answer::Mail::Reminder(path));
        }
    }
}
