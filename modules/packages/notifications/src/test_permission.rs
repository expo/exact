//! A hostless test answers the prompt for the operations it imported, and shows the reminders
//! they post.
use super::{CANCEL, SCHEDULE};
use exact_plan::{Plan, Value};

/// Only the declared operations use this permission. An app-owned operation with the same
/// spelling must still provide its own reply.
pub struct Permission {
    /// The source of each call, and whether it fails without the permission.
    pub calls: Vec<(String, bool)>,
    pub name: &'static str,
    pub denial: &'static str,
}

pub fn permission(plan: &Plan) -> Option<Permission> {
    let rows = plan
        .modules
        .iter()
        .filter(|row| super::provider_interface(plan.str(row.package)) == "@exact/notifications");
    let calls: Vec<_> = rows
        .filter_map(|row| {
            let fails = match plan.str(row.declared) {
                "scheduleLocal" | "setAppBadge" => true,
                "clearAppBadge" => false,
                _ => return None,
            };
            Some((plan.str(plan.source(row.source).name).to_owned(), fails))
        })
        .collect();
    (!calls.is_empty()).then_some(Permission {
        calls,
        name: "permission.notifications",
        denial: "PermissionDenied",
    })
}

/// What an answered call does to the reminders that wait.
pub enum Posting {
    Reminder {
        id: String,
        /// The fields of the `NotificationEvent` in the plan's order, as JSON text.
        event: String,
        /// Epoch milliseconds. A reminder without it appears at once.
        at: Option<f64>,
    },
    Cancelled(String),
}

/// `None` for any other call, and in an app that does not hear `notificationshow`. A test shows
/// no `daily` reminder, which still takes the place of the one with its id.
pub fn posting(plan: &Plan, source: &str, args: &[u8]) -> Option<Posting> {
    let heard = super::hears_reminders(plan)?;
    let row = plan.module_named(source)?;
    if super::provider_interface(plan.str(row.package)) != super::NOTIFICATIONS {
        return None;
    }
    let Ok(Value::List(args)) = Value::from_bytes(args) else {
        return None;
    };
    // A call sends its options as one record.
    let param = plan.source(row.source).params.iter().next()?;
    let ty = plan.source_params[param.0 as usize].ty;
    let Some(Value::Record(options)) = args.first() else {
        return None;
    };
    let given = |name: &str| {
        let mut value = options.get(plan.field_index(ty, name)?)?;
        while let Value::Option(inner) = value {
            value = inner.as_deref()?;
        }
        Some(value)
    };
    let text = |name| given(name).and_then(Value::as_str).unwrap_or_default();
    let id = text("id").to_owned();
    match plan.str(row.declared) {
        CANCEL => Some(Posting::Cancelled(id)),
        SCHEDULE if given("daily").is_some() => Some(Posting::Cancelled(id)),
        SCHEDULE => {
            // An action can leave out the event.
            let param = plan.action(heard.action).params.iter().next();
            let fields = param.map(|p| plan.type_(plan.param(p).ty).fields.iter());
            let fields = fields.into_iter().flatten();
            let event = fields.map(|f| match plan.str(plan.field(f).name) {
                "data" => "{}",
                "action" | "reply" => "",
                name => text(name),
            });
            let event = serde_json::json!(event.collect::<Vec<_>>());
            let at = given("at").and_then(Value::as_number);
            Some(Posting::Reminder {
                id,
                event: event.to_string(),
                at,
            })
        }
        _ => None,
    }
}
