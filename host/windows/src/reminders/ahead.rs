//! Reminders with a time, which Windows also shows after the app has closed.
use super::{tag, xml};
use crate::modules::{schedule::System, Context, Fields, Json};

/// How long Windows gives a running app to show its own toast first.
const LATE: i64 = 5_000;
/// [Windows drops](https://learn.microsoft.com/en-us/windows/apps/develop/notifications/app-notifications/app-notifications-scheduled)
/// a toast if the computer was off for this long after its time.
const DROPPED: i64 = 5 * 60_000;
/// Days of a daily reminder that Windows holds. It holds 4096 toasts of an app, and 128
/// reminders can wait.
const DAYS: usize = 30;

/// The part of the system that keeps toasts until their time. Times are epoch milliseconds.
pub trait Scheduler: Send {
    #[cfg(feature = "toast-activation")]
    fn scheduled_activation(&self) -> Option<super::Activation> {
        None
    }
    fn add(&mut self, context: &Context, tag: &str, at: i64, xml: &str) -> Result<(), String>;
    /// Remove what waits under the tag, and return its times.
    fn clear(&mut self, tag: &str) -> Result<Vec<i64>, String>;
    /// The document of the toast that the person can still see.
    fn showing(&mut self, tag: &str) -> Option<String>;
    /// When the person signed in.
    fn signed_in(&self) -> i64;
}

pub struct Ahead<S>(pub S);

fn mark(at: i64) -> String {
    format!(r#"<toast launch="{at}""#)
}

impl<S: Scheduler> System for Ahead<S> {
    fn ahead(&self) -> usize {
        DAYS
    }

    fn set(
        &mut self,
        context: &Context,
        id: &str,
        args: &Fields,
        times: &[i64],
    ) -> Result<(), String> {
        let tag = tag(id);
        let text = |name| args.get(name).and_then(Json::as_str);
        let title = if times.is_empty() {
            ""
        } else {
            text("title").ok_or("Missing reminder title")?
        };
        #[cfg(feature = "toast-activation")]
        let active = self.0.scheduled_activation();
        #[cfg(feature = "toast-activation")]
        let visible = if active.is_some() && context.call.request_id == 0 {
            self.0.showing(&tag)
        } else {
            None
        };
        let mut set = |keys: &[String]| {
            self.0.clear(&tag)?;
            for (i, &at) in times.iter().enumerate() {
                let key = keys.get(i).cloned().unwrap_or_else(|| at.to_string());
                let shown = xml(title, text("body"), &[], &key);
                if let Err(e) = self.0.add(context, &tag, at + LATE, &shown) {
                    let _ = self.0.clear(&tag);
                    return Err(e);
                }
            }
            Ok(())
        };
        #[cfg(feature = "toast-activation")]
        if let Some(active) = active {
            let post = (!times.is_empty())
                .then(|| super::Post::new(context, id, title, text("body"), text("tapUrl")));
            return active.replace(&tag, post, Some((times, visible)), set);
        }
        set(&[])
    }

    fn take(&mut self, _: &Context, id: &str, at: i64, now: i64, watched: bool) -> bool {
        let tag = tag(id);
        let waiting = self.0.clear(&tag).unwrap_or_default();
        if waiting.contains(&(at + LATE)) {
            return true;
        }
        let shown = self.0.showing(&tag);
        if shown.is_some_and(|xml| {
            xml.contains(&mark(at)) || xml.contains(&format!(r#"<toast launch="{at}."#))
        }) {
            return false;
        }
        // The person has removed it, unless Windows dropped it before the computer was back.
        let back = if watched { now } else { self.0.signed_in() };
        back > at + LATE + DROPPED
    }
}
