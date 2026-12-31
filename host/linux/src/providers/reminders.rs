//! What each host checks of a local reminder before it goes to the system.
use super::*;
use exact_module_schema::local;

pub(super) struct Delivery {
    destinations: Option<Box<Plan>>,
    buttons: Option<Shape>,
    pub clicks: bool,
}

impl Delivery {
    pub fn link(plan: &Plan) -> Result<Option<Box<Self>>, String> {
        let mut calls = plan
            .modules
            .iter()
            .filter(|m| provider_interface(plan.str(m.package)) == NOTIFICATIONS)
            .peekable();
        if calls.peek().is_none() {
            return Ok(None);
        }
        // A list of buttons has nested records. The top-level names alone cannot decode it.
        let buttons = if local::reminds_with(plan, local::REMINDER_ACTIONS) {
            let param = calls
                .find(|m| plan.str(m.declared) == local::SCHEDULE)
                .and_then(|m| plan.source(m.source).params.iter().next())
                .ok_or("Missing reminder options")?;
            Some(Shape::from_plan(
                plan,
                plan.source_params[param.0 as usize].ty,
            )?)
        } else {
            None
        };
        Ok(Some(Box::new(Self {
            destinations: local::routed_reminders(plan).then(|| Box::new(plan.clone())),
            clicks: local::notification_clicks(plan),
            buttons,
        })))
    }

    pub fn arguments(&self, export: &Export, args: &[Value]) -> Result<Fields, String> {
        let fields = match (&self.buttons, export.operation.as_str(), args) {
            (Some(shape), local::SCHEDULE, [options]) => {
                let Json::Object(fields) = exact_js_value::to_json(options, shape)? else {
                    return Err("Expected a record of reminder options".into());
                };
                fields.into_iter().collect()
            }
            _ => export.arguments(args)?,
        };
        validate(&fields, self.destinations.as_deref())?;
        Ok(fields)
    }
}

fn asks_permission(operation: &str) -> bool {
    matches!(operation, local::STATUS | local::REQUEST_PERMISSION)
}

/// The portal can acknowledge a post before the desktop assigns it an id. Send only
/// the last valid call per id in a turn. The badge calls share the absent id. A question
/// about permission needs its own answer and replaces nothing.
pub(super) fn queue(jobs: &mut Vec<Job>, job: Job) {
    if !asks_permission(&job.operation) {
        for prior in &mut *jobs {
            if !asks_permission(&prior.operation)
                && prior.arguments.get("id") == job.arguments.get("id")
            {
                prior.superseded = true;
            }
        }
    }
    jobs.push(job);
}

/// Answers both permission calls with what `read` finds. These desktops have no prompt.
struct Permission<F> {
    read: F,
    reminders: Box<dyn Service>,
}

impl<F: Fn(&Context) -> Option<bool> + Send> Service for Permission<F> {
    fn invoke(&mut self, ctx: &Context, operation: &str, args: &Fields) -> Result<Json, String> {
        if !asks_permission(operation) {
            return self.reminders.invoke(ctx, operation, args);
        }
        let shows = (self.read)(ctx);
        let state = match shows {
            Some(true) => "granted",
            _ => "denied",
        };
        Ok(serde_json::json!({"available": shows.is_some(), "state": state}))
    }
}

impl Package {
    /// Only an app that asks for permission links this. `read` says whether the system shows
    /// the app's reminders, and `None` where nothing shows any.
    pub fn with_permission(self, read: impl Fn(&Context) -> Option<bool> + Send + 'static) -> Self {
        let open = self.open;
        Self {
            open: Box::new(move || {
                Box::new(Permission {
                    read,
                    reminders: open(),
                })
            }),
            ..self
        }
    }
}

impl Context {
    /// The event for a local reminder without a destination.
    pub fn reminder_event(&self, id: &str, title: &str, body: Option<&str>) -> Option<Json> {
        self.clicks.then(|| {
            serde_json::json!({
                "id": id, "title": title, "body": body.unwrap_or_default(),
                "action": "", "reply": "", "data": "{}",
            })
        })
    }
}

/// Run the root's `notificationclick` as an action of the person.
#[cfg(any(feature = "notifications", feature = "reminder-clicks"))]
pub(crate) fn run(
    event: &serde_json::Value,
    activate: impl FnOnce(
        &str,
        &str,
        &dyn Fn(&exact_plan::Plan, exact_plan::TypesId) -> Option<Value>,
    ) -> exact_engine_api::Verdict,
) {
    let decode = |plan: &exact_plan::Plan, ty| {
        let shape = exact_js_value::Shape::from_plan(plan, ty).ok()?;
        exact_js_value::from_json(event, &shape).ok()
    };
    let verdict = activate(NOTIFICATIONS, local::NOTIFICATION_CLICK, &decode);
    if verdict != exact_engine_api::Verdict::Accepted {
        eprintln!("Could not run notificationclick: {verdict:?}");
    }
}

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

    /// Deliver a button or a click on the body to this window's root.
    pub fn activate(&self, event: Json) {
        if let Some(mailbox) = self.0.upgrade() {
            mailbox.put(crate::answer::Mail::ReminderClick(Box::new(event)));
        }
    }
}
