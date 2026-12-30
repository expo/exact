//! Refuse a reminder that a host would refuse when the call runs.

use crate::{modules::calls, CompileError, Manifest};
use contract_syntax::{Expr, File, Span, TemplatePart};
use exact_module_schema::local::{provider_interface, NOTIFICATIONS};

/// The channel that a reminder without `channelId` posts on.
const DEFAULT: &str = "default";

pub(super) fn check_manifest(file: &File, manifest: &Manifest) -> Result<(), Vec<CompileError>> {
    let mut errors = Vec::new();
    calls(file, &mut |name, args, _| {
        let reminds = file
            .modules
            .iter()
            .any(|m| m.name == name && provider_interface(&m.package) == NOTIFICATIONS);
        // The compiler has made one record of the call's options.
        let [Expr::Call(_, options, _)] = args else {
            return;
        };
        if !reminds {
            return;
        }
        let mut refuse = |id: &str, span, message| {
            errors.push(CompileError {
                pass: "bake",
                id: id.into(),
                message,
                span,
                file: None,
                related: Box::new([]),
            });
        };
        if let (Some(summary), None) = (written(options, "groupSummary"), written(options, "group"))
        {
            refuse(
                "contract-module-argument",
                summary.span(),
                "Pass `group` with `groupSummary`: a summary stands for the reminders of its group."
                    .into(),
            );
        }
        if let Some(actions) = written(options, "actions") {
            if let Some(fix) = action_error(actions) {
                refuse("contract-module-argument", actions.span(), fix.into());
            }
            if ["at", "daily", "tapUrl"]
                .iter()
                .any(|key| written(options, key).is_some())
            {
                refuse(
                    "contract-module-argument",
                    actions.span(),
                    "Omit at, daily and tapUrl for an immediate reminder with actions.".into(),
                );
            }
        }
        let daily = written(options, "daily");
        if let (Some(_), Some(daily)) = (written(options, "at"), daily) {
            refuse(
                "contract-module-argument",
                daily.span(),
                "Pass `at` for one time or `daily` for every day, not both.".into(),
            );
        }
        if let Some((time, span)) = daily.and_then(literal).filter(|(time, _)| !is_time(time)) {
            refuse(
                "contract-module-argument",
                span,
                format!("Write `daily` as hours and minutes from \"00:00\" to \"23:59\", as in \"08:30\", not \"{time}\"."),
            );
        }
        let Some((id, span)) = written(options, "channelId").and_then(literal) else {
            return;
        };
        if id != DEFAULT && !manifest.channel_ids().any(|declared| declared == id) {
            refuse(
                "contract-module-declared",
                span,
                format!("Declare the channel `{id}` in `host.android.notificationChannels` of app.json, or pass the id of a declared channel."),
            );
        }
    });
    errors.is_empty().then_some(()).ok_or(errors)
}

/// Whether the text is a time of day as a time field gives it, without seconds.
// The system keeps each distinct category. Bound the set by the calls in the app.
fn action_error(actions: &Expr) -> Option<&'static str> {
    let Some(serde_json::Value::Array(buttons)) = crate::modules::written_out(actions) else {
        return Some("Write actions as a list of ReminderAction records with literal fields.");
    };
    let mut ids = std::collections::BTreeSet::new();
    for button in &buttons {
        let id = button["action"].as_str()?;
        if id.is_empty() || !ids.insert(id) || button["title"].as_str()?.trim().is_empty() {
            return Some("Give each reminder button a title and a distinct, nonempty action.");
        }
        if let Some(title) = button["textInputButtonTitle"].as_str() {
            if title.trim().is_empty() || button["placeholder"].is_null() {
                return Some("Use a nonblank textInputButtonTitle with a placeholder, or set textInputButtonTitle=none.");
            }
        }
    }
    None
}

fn is_time(text: &str) -> bool {
    matches!(text.as_bytes(), [h1, h2, b':', m1, m2]
        if [h1, h2, m1, m2].iter().all(|digit| digit.is_ascii_digit())
            && &text[..2] < "24" && *m1 < b'6')
}

/// The value that the call passes for an option.
pub(super) fn written<'a>(options: &'a [Expr], option: &str) -> Option<&'a Expr> {
    options.iter().find_map(|arg| match arg {
        Expr::NamedArg(name, value, _) if name == option => match &**value {
            Expr::Some(value, _) => Some(&**value),
            _ => None,
        },
        _ => None,
    })
}

pub(super) fn literal(value: &Expr) -> Option<(&str, Span)> {
    match value {
        Expr::Str(text, span) => Some((text, *span)),
        Expr::Template(parts, span) => match parts.as_slice() {
            [TemplatePart::Text(text)] => Some((text, *span)),
            _ => None,
        },
        _ => None,
    }
}
