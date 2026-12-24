//! Native form owners for single-line submit actions.
use crate::{active::events, control_emission::choose, plan::Plan, projection::props};
use exact_kernel_style::{NodeType, PropId};
use exact_plan::EventKind;
use std::collections::BTreeMap;

// The two inputs must mount together. A username with its own submit action
// already has an owner. Never move it or pair across branches or containers.
fn logins<'a>(plan: &'a Plan) -> &'a BTreeMap<usize, usize> {
    plan.facts.login_forms.get_or_init(|| {
        let mut pairs = BTreeMap::new();
        if !plan.handlers.iter().any(|h| h.event == EventKind::Submit) {
            return pairs;
        }
        let mut pending = BTreeMap::new();
        for (site, node) in plan.view_nodes() {
            if node.node_type != NodeType::TextInput as u8 {
                continue;
            }
            let group = (node.parent, node.arm);
            let previous = pending.remove(&group);
            let Some(tokens) = props::direct(plan, site, PropId::Autocomplete) else {
                continue;
            };
            let mut tokens = tokens.split_ascii_whitespace();
            let Some(field) = tokens.rfind(|t| !t.eq_ignore_ascii_case("webauthn")) else {
                continue;
            };
            let section = tokens.map(str::to_ascii_lowercase).collect::<Vec<_>>();
            if field.eq_ignore_ascii_case("username")
                && !events::form(plan, &node)
                && !super::textarea(plan, &node)
            {
                pending.insert(group, (site, section));
            } else if field.eq_ignore_ascii_case("current-password")
                && props::direct(plan, site, PropId::Type)
                    .is_some_and(|s| s.eq_ignore_ascii_case("password"))
                && events::form(plan, &node)
            {
                if let Some((user, _)) = previous.filter(|(_, scope)| *scope == section) {
                    pairs.insert(user, site);
                    pairs.insert(site, site);
                }
            }
        }
        pairs
    })
}

pub(crate) fn owner(plan: &Plan, site: usize, fragment: Option<&str>) -> Option<String> {
    let password = logins(plan).get(&site)?;
    Some(format!(
        "_exact_login_{}@{password}",
        fragment.unwrap_or_default()
    ))
}

fn scoped(plan: &Plan, site: usize) -> bool {
    !plan.component_defs.is_empty() || props::idref::repeated_site(plan, site)
}

pub(crate) fn repeated(plan: &Plan) -> bool {
    logins(plan).keys().any(|&site| scoped(plan, site))
}

pub(crate) fn needed(plan: &Plan) -> bool {
    logins(plan)
        .keys()
        .any(|&site| crate::focus::reachable(plan, site))
}

// A form with two text fields needs a default button for implicit submission.
// Keep its synthetic click out of authored presses and allow the default only
// when the password inside the form has focus. The username is outside.
pub(crate) fn install(embedded: bool) -> String {
    let options = choose(
        embedded,
        "{capture:true,signal:routeEmbedAc.signal}",
        "true",
    );
    let listener = crate::events::compact_script(include_str!("login-click.js"));
    format!("r.addEventListener('click',{listener},{options});")
}

pub(crate) fn split_guard(plan: &Plan) -> String {
    crate::control_emission::optional(needed(plan), || {
        let listener = install(false);
        format!("if(!r._login){{r._login=1;{listener}}}")
    })
}

pub(crate) fn document(plan: &Plan, page: &mut crate::projection::Page) {
    if !plan.facts.tx_split {
        page.cold.login = needed(plan);
        return;
    }
    // A deferred route drops its early recorder. Keep the guard ahead of
    // the fields and let later route templates share it on this root.
    let guard = split_guard(plan);
    if !guard.is_empty() {
        let script = format!(
            "<script>{{const s=document.currentScript,r=s.parentNode;{guard}s.remove()}}</script>"
        );
        page.html.insert_str(0, &script);
    }
}

pub(crate) fn open(html: &mut String, pane: Option<String>, login: Option<&str>, key: String) {
    let mut wrapper = pane
        .filter(|a| !a.is_empty())
        .unwrap_or_else(|| format!(" style=\"{}\"", crate::projection::SUBMIT_FORM_STYLE));
    if let Some(id) = login {
        wrapper.push_str(&format!(" id=\"{id}\""));
    }
    html.push_str(&format!("<form novalidate{wrapper}{key}>"));
}

pub(crate) fn live(
    plan: &Plan,
    site: usize,
    fragment: Option<&str>,
    attrs: &mut Vec<String>,
) -> Option<String> {
    let base = owner(plan, site, fragment)?;
    let id = if scoped(plan, site) {
        format!("'{base}'+encodeURIComponent(k)")
    } else {
        format!("'{base}'")
    };
    if logins(plan)[&site] == site {
        Some(id)
    } else {
        attrs.push(format!("form:{id}"));
        None
    }
}

pub(crate) fn form_row(
    id: usize,
    row: String,
    pane: Option<Vec<String>>,
    inert: &str,
    login: Option<String>,
) -> String {
    let mut attrs = pane.map_or_else(
        || format!("style:'{}'", crate::projection::SUBMIT_FORM_STYLE),
        |attrs| attrs.join(","),
    );
    let mut children = row;
    if let Some(owner) = login {
        attrs.push_str(&format!(",id:{owner}"));
        children
            .push_str(",{tag:'button',key:'submit',attrs:{type:'submit',hidden:''},children:[]}");
    }
    format!(
        "{{tag:'form',key:'f{id}'+k,attrs:{{novalidate:'',{attrs}}}{inert},children:[{children}]}}"
    )
}
