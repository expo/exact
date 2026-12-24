//! A linked presenter accepts only its own app and provider inputs (LLP 1231.000 D29).
use super::*;
use exact_module_schema::local::{provider_interface, NOTIFICATIONS};

pub fn reminders(plan: &Plan) -> bool {
    plan.modules
        .iter()
        .any(|m| provider_interface(plan.str(m.package)) == NOTIFICATIONS)
}

pub fn describe(root: &Path, p: &Plan, dev: bool, input: [u8; 32]) -> Result<App, String> {
    Linked {
        input,
        ..Default::default()
    }
    .describe(root, p, dev)
}

#[derive(Clone, Debug, Default)]
pub struct Linked {
    pub input: [u8; 32],
    pub collection: Option<Vec<u8>>,
    pub module: Option<Vec<u8>>,
}

impl Linked {
    pub fn describe(self, root: &Path, plan: &Plan, dev: bool) -> Result<App, String> {
        describe_inner(root, plan, dev, Some(Payload::Providers(self)))
    }

    pub fn envelope(&self) -> Result<Option<exact_plan::collection::CollectionPlan>, String> {
        self.collection
            .as_deref()
            .map(|bytes| origin::validated(bytes, self.module.is_some(), true))
            .transpose()
    }

    pub(super) fn encode(&self, body: &mut Vec<u8>, plan: &Plan) {
        body.extend_from_slice(&self.input);
        body.push(self.collection.is_some() as u8);
        let module = self.module.as_deref().unwrap_or_default();
        body.extend_from_slice(&(module.len() as u64).to_le_bytes());
        body.extend_from_slice(module);
        if let Some(bytes) = &self.collection {
            body.extend_from_slice(bytes);
        } else {
            body.extend_from_slice(&plan.encode());
        }
    }
}

pub(super) fn collection(app: &App) -> bool {
    matches!(&app.payload, Some(Payload::Providers(data)) if data.collection.is_some())
}

pub(super) fn validate(app: &App, plan: &Plan) -> Result<(), String> {
    let Some(Payload::Providers(data)) = &app.payload else {
        return Err("Missing Linux module binding".into());
    };
    if app.provider(plan) != Provider::Providers
        || (plan.modules.is_empty()
            && plan.views.is_empty()
            && !exact_core_plan::clipboard_writer_required(plan))
        || plan
            .views
            .iter()
            .any(|v| !plan.str(v.package).starts_with("local/"))
        || app.workspace.is_some()
        || plan.modules.iter().any(|m| {
            if provider_interface(plan.str(m.package)) == NOTIFICATIONS {
                return !plan.str(m.package).starts_with("local/")
                    || m.live
                    || !m.send
                    || match plan.str(m.declared) {
                        "scheduleLocal" => !plan.str(m.request).starts_with("schema:local:"),
                        "cancelLocal" => !plan.str(m.request).starts_with("schema:dismiss:"),
                        _ => true,
                    };
            }
            m.live
                || !(plan.str(m.package).starts_with("local/")
                    || exact_core_plan::clipboard_module(plan, m))
                || !plan.str(m.request).starts_with("schema:core:")
        })
    {
        return Err(
            "Use Linux providers for local operations, views, reminders or clipboard writes without streams.".into(),
        );
    }
    if data.collection.is_some() && exact_core_plan::clipboard_writer_required(plan) {
        return Err("Remove copyText from the Linux collection to use local reminders.".into());
    }
    if data.collection.is_some() || data.module.is_some() {
        if !reminders(plan)
            || !plan.views.is_empty()
            || app.images.remote()
            || plan
                .modules
                .iter()
                .any(|m| provider_interface(plan.str(m.package)) != NOTIFICATIONS)
        {
            return Err("Use only local reminders with Linux collections or app.ts.".into());
        }
        if let Some(module) = &data.module {
            #[cfg(feature = "script")]
            if data.collection.is_some() {
                script::IbexAppCarrier::verify_plan_exports(plan, module)?;
            } else {
                script::validate(app, plan, module, &[])?;
            }
            #[cfg(not(feature = "script"))]
            return Err("Use a Linux provider linked with app.ts.".into());
        }
        return Ok(());
    }
    network(app, plan)
}

pub fn links(plan: &Plan) -> exact_core_plan::Links {
    exact_core_plan::Links {
        clipboard: Some(exact_core_plan::admit_clipboard::<true>),
        ..desktop_links()
    }
    .with_clipboard_writer(exact_core_plan::clipboard_writer_required(plan))
}

#[derive(Clone, Copy)]
pub enum Transport {
    Offline,
    Reads,
    Sends,
}

pub fn transport(app: &App, plan: &Plan) -> Transport {
    if plan.fetches.iter().any(|f| plan.str(f.method) != "GET") {
        Transport::Sends
    } else if app.images.remote() || !plan.fetches.is_empty() {
        Transport::Reads
    } else {
        Transport::Offline
    }
}

pub fn decode(bytes: &[u8], expected: [u8; 32]) -> Result<(App, Plan), String> {
    if Sha256::digest(bytes)[..] != expected {
        return Err("Linux executable and application come from different builds".into());
    }
    let (mut header, payload) = unpack(bytes)?;
    let (input, rest) = payload
        .split_first_chunk::<32>()
        .ok_or("missing Linux module identity")?;
    let (&collection, rest) = rest
        .split_first()
        .filter(|(flag, _)| **flag <= 1)
        .ok_or("invalid Linux provider payload")?;
    let (size, rest) = rest
        .split_first_chunk::<8>()
        .ok_or("missing Linux module size")?;
    let (code, bytes) = rest
        .split_at_checked(u64::from_le_bytes(*size) as usize)
        .ok_or("truncated Linux module")?;
    let linked = Linked {
        input: *input,
        module: (!code.is_empty()).then(|| code.to_vec()),
        collection: (collection == 1).then(|| bytes.to_vec()),
    };
    let plan = match linked.envelope()? {
        Some(envelope) => envelope.into_plan(),
        None => Plan::decode(bytes).map_err(|e| format!("{e:?}"))?,
    };
    header.app.payload = Some(Payload::Providers(linked));
    Ok((validate_header::<false, true>(header, &plan)?, plan))
}
