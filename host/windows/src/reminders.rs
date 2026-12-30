//! Local reminders as Windows toasts (LLP 1271.008 D14).
use crate::modules::{Context, Fields, Json, Service};
use sha2::{Digest, Sha256};

#[cfg(windows)]
mod toasts;
#[cfg(windows)]
pub use toasts::Toasts;

/// Runs once, when the person clicks the toast.
pub type Click = Box<dyn FnOnce() + Send>;

/// The part of the system that shows toasts. A tag names one toast of the app.
pub trait Notifier: Send {
    /// Show the toast in place of the one with the same tag.
    fn show(&mut self, context: &Context, tag: &str, xml: &str, click: Click)
        -> Result<(), String>;
    fn remove(&mut self, tag: &str) -> Result<(), String>;
}

/// Answers `scheduleLocal` and `cancelLocal`. The host has checked their arguments.
pub struct Reminders<N>(pub N);

impl<N: Notifier> Service for Reminders<N> {
    fn invoke(
        &mut self,
        context: &Context,
        operation: &str,
        args: &Fields,
    ) -> Result<Json, String> {
        let text = |name| args.get(name).and_then(Json::as_str);
        let tag = tag(text("id").ok_or("Missing reminder id")?);
        if operation == "cancelLocal" {
            return self.0.remove(&tag).map(|()| Json::Null);
        }
        let title = text("title").ok_or("Missing reminder title")?;
        let xml = xml(title, text("body"));
        let (opener, path) = (context.opener()?, text("tapUrl").map(str::to_owned));
        if context.cancelled() {
            return Err("Cancelled".into());
        }
        let click = Box::new(move || opener.open(path));
        self.0.show(context, &tag, &xml, click)?;
        Ok(Json::Null)
    }
}

/// A [tag](https://learn.microsoft.com/en-us/uwp/api/windows.ui.notifications.toastnotification.tag)
/// has at most 64 characters, and an id can be longer.
fn tag(id: &str) -> String {
    if id.encode_utf16().count() <= 64 {
        return id.into();
    }
    let digest = Sha256::digest(id);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn xml(title: &str, body: Option<&str>) -> String {
    let mut out = String::from("<toast><visual><binding template=\"ToastGeneric\">");
    for text in [Some(title), body].into_iter().flatten() {
        out.push_str("<text>");
        for c in text.chars() {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '\t' | '\n' | '\r' => out.push(c),
                // XML 1.0 cannot hold these, even as a reference.
                '\0'..='\x1f' | '\u{fffe}' | '\u{ffff}' => out.push(' '),
                _ => out.push(c),
            }
        }
        out.push_str("</text>");
    }
    out + "</binding></visual></toast>"
}

#[test]
fn seeded_text_of_a_reminder_stays_text() {
    let shown = xml("Tea & <b>milk</b>\u{1}", Some("at 5\nor 6"));
    assert!(
        shown.contains(
            "<text>Tea &amp; &lt;b&gt;milk&lt;/b&gt; </text><text>at 5\nor 6</text></binding>"
        ),
        "{shown}"
    );
    assert_eq!(xml("Tea", None).matches("<text>").count(), 1);
}

#[test]
fn seeded_long_ids_keep_tags_of_their_own() {
    assert_eq!(tag("review 42"), "review 42");
    let long = |end: &str| tag(&("n".repeat(100) + end));
    assert_ne!(long("1"), long("2"));
    assert_eq!(long("1").len(), 64);
}
