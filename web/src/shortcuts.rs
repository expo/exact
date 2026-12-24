use crate::{plan::Plan, projection::Page};
use exact_kernel_style::PropId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Policy {
    in_editors: Vec<String>,
    repeat: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    when_hidden: Vec<String>,
}

pub(crate) fn read(manifest: &serde_json::Value, plan: &Plan) -> Result<Option<Policy>, String> {
    let Some(value) = manifest.get("web_shortcuts") else {
        return Ok(None);
    };
    let policy: Policy = serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
    let uses = crate::plan::has_prop(plan.view_bindings(), PropId::AccessibilityKeyShortcuts);
    Ok(uses.then_some(policy))
}

const APPLE: &str =
    "/^(Mac|iPhone|iPad|iPod)/i.test(navigator.userAgentData?.platform??navigator.platform)";

fn alternatives(text: &str) -> [String; 2] {
    let valid = text
        .split_whitespace()
        .filter(|chord| contract::split_chord(chord, "Mod").is_ok())
        .collect::<Vec<_>>()
        .join(" ");
    ["Control+", "Meta+"].map(|key| valid.replace("Mod+", key))
}

pub(crate) fn markup(plan: &Plan, text: &str) -> String {
    plan.facts.command_key.set(true);
    let choices = serde_json::to_string(&alternatives(text)).unwrap();
    crate::projection::props::html_attribute("data-exact-keys", &choices)
}

pub(crate) fn live(
    plan: &Plan,
    code: exact_plan::Code,
    scope: &crate::expr::Scope,
    value: &str,
) -> Option<String> {
    use crate::resource::quote;
    let mut portable = false;
    let choices = crate::expr::finite(plan, code, scope, &mut |v| {
        let text = v
            .as_str()
            .ok_or("shortcuts need text")?
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !text.contains("Mod+") {
            return Ok(quote(&text));
        }
        portable = true;
        let [control, meta] = alternatives(&text);
        Ok(format!("({APPLE}?{}:{})", quote(&meta), quote(&control)))
    });
    if let Ok((expr, _)) = choices {
        return portable.then_some(expr);
    }
    // A computed list can mix valid chords with an invalid one.
    Some(format!(
        r#"String({value}).trim().split(/\s+/)
        .filter(c=>!/\bMod\+/.test(c)||!/(^|\+)(Control|Meta)\+/.test(c))
        .map(c=>c.replace(/(^|\+)Mod(?=\+)/g,{APPLE}?'$1Meta':'$1Control')).join(' ')"#
    ))
}

pub(crate) fn publish(plan: &Plan, page: &mut Page) {
    if plan.facts.command_key.get() {
        page.run_once(&format!(r#"{{
            const i=+{APPLE};
            for(const n of document.currentScript.parentElement.querySelectorAll('[data-exact-keys]')){{
                n.setAttribute('aria-keyshortcuts',JSON.parse(n.dataset.exactKeys)[i]);
                delete n.dataset.exactKeys
            }}
        }}"#));
    }
    let Some(policy) = &plan.facts.shortcuts else {
        return;
    };
    let flags = |key| {
        let mut policy = policy.clone();
        for chord in policy.in_editors.iter_mut().chain(&mut policy.repeat) {
            *chord = chord.replace("Mod+", key);
        }
        crate::sanitize::escape_inline_script(&serde_json::to_string(&policy).unwrap())
    };
    let control = flags("Control+");
    let meta = flags("Meta+");
    let flags = if meta == control {
        control
    } else {
        format!("{APPLE}?{meta}:{control}")
    };
    let links = plan.view_nodes().any(|(site, _)| {
        use crate::projection::props::{direct, has_prop};
        let keys = PropId::AccessibilityKeyShortcuts;
        has_prop(plan, site, PropId::Href)
            && has_prop(plan, site, keys)
            && direct(plan, site, keys).is_none_or(|text| text.contains("Mod+"))
    });
    let source = crate::routes::select_template(include_str!("shortcuts.js"), "links", links);
    let source =
        crate::routes::select_template(&source, "modal-keys", crate::events::modal_keys(plan));
    page.run_once(&format!("{{const policy={flags};{source}}}"));
}
