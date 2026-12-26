//! Refuse a reminder that Android would refuse when the call runs.

use crate::{modules::calls, CompileError, Manifest};
use contract_syntax::{Expr, File, Span, TemplatePart};
use exact_module_schema::local::{provider_interface, NOTIFICATIONS};

/// The channel that a reminder without `channelId` posts on.
const DEFAULT: &str = "default";

pub(super) fn check_manifest(file: &File, manifest: &Manifest) -> Result<(), Vec<CompileError>> {
    let mut errors = Vec::new();
    calls(file, &mut |name, args| {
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

/// The value that the call passes for an option.
fn written<'a>(options: &'a [Expr], option: &str) -> Option<&'a Expr> {
    options.iter().find_map(|arg| match arg {
        Expr::NamedArg(name, value, _) if name == option => match &**value {
            Expr::Some(value, _) => Some(&**value),
            _ => None,
        },
        _ => None,
    })
}

fn literal(value: &Expr) -> Option<(&str, Span)> {
    match value {
        Expr::Str(text, span) => Some((text, *span)),
        Expr::Template(parts, span) => match parts.as_slice() {
            [TemplatePart::Text(text)] => Some((text, *span)),
            _ => None,
        },
        _ => None,
    }
}
