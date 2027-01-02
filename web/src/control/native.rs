//! Native commands that can finish while a page waits for its script.
use crate::{plan::Plan, projection::props};
use exact_kernel_style::PropId;
use exact_plan::{EventKind, NodesId, NodesRow};
use std::collections::BTreeSet;

pub fn invoker(plan: &Plan, site: usize, _: &NodesRow) -> bool {
    props::has_prop(plan, site, PropId::Commandfor)
        || props::has_prop(plan, site, PropId::Popovertarget)
}

/// A command without an action can change a panel before its listeners attach.
pub(crate) fn panels(plan: &Plan) -> bool {
    plan.sites("invokers", invoker).iter().any(|&site| {
        !plan
            .events(&plan.node(NodesId(site)))
            .any(|event| event == EventKind::Press)
    })
}

/// Inline recorders normally deliver just the action. Cancel a command only on a
/// button whose action the page keeps, then let one click deliver both.
pub fn hold(plan: &Plan, cold: super::ColdControls) -> String {
    if !cold.invokes {
        return String::new();
    }
    let sites = plan.sites("invokers", invoker);
    let mut both = Vec::new();
    for &site in sites.iter() {
        let node = plan.node(NodesId(site));
        if plan.events(&node).any(|kind| kind == EventKind::Press)
            && (!cold.queued
                || super::large_presses::presses(plan)
                    .kept
                    .contains(&(site as usize)))
        {
            both.push(site.to_string());
        }
    }
    let sites = both.join("|");
    let click = crate::active::events::replay_click(
        plan.takes_mouse_record(),
        plan.uses_mouse_offsets(),
        crate::active::events::reads_click_source(plan),
    );
    format!("const b=e.target.closest('button:enabled');if(b&&/^n?({sites})(?!\\d)/.test(b.dataset.k??b.dataset.x)){{e.preventDefault();e._invoke=()=>b.{click};}}")
}

#[derive(Default)]
pub(crate) struct Commands {
    pub selector: String,
    /// Only a page with both kinds of invoker needs to keep keys when it strips them.
    pub marked: BTreeSet<u32>,
}

impl Commands {
    /// The cold key starts with the place in the source, also on a repeated button.
    /// An answer can add buttons absent from the published fallback.
    pub fn new(plan: &Plan, markup: &str, request: bool) -> Self {
        let sites = plan.sites("invokers", invoker);
        if sites.is_empty() {
            return Self::default();
        }
        let mut plain = BTreeSet::new();
        let mut both = BTreeSet::new();
        let mut include = |site| {
            let node = plan.node(NodesId(site));
            if plan.events(&node).any(|event| event == EventKind::Press) {
                both.insert(site);
            } else {
                plain.insert(site);
            }
        };
        if request {
            sites.iter().copied().for_each(include);
        } else {
            for tag in markup.split("<button data-k=\"n").skip(1) {
                let digits = tag.bytes().take_while(u8::is_ascii_digit).count();
                if let Ok(site) = tag[..digits].parse() {
                    if sites.binary_search(&site).is_ok() {
                        include(site);
                    }
                }
            }
        }
        if plain.is_empty() {
            return Self::default();
        }
        let uses = |id| plain.iter().any(|&s| props::has_prop(plan, s as usize, id));
        let mut selector = match (uses(PropId::Commandfor), uses(PropId::Popovertarget)) {
            (true, true) => "[commandfor],[popovertarget]",
            (true, false) => "[commandfor]",
            _ => "[popovertarget]",
        }
        .to_owned();
        if both.is_empty() {
            return Self {
                selector,
                ..Self::default()
            };
        }
        // The document already marks these sites with data-k. Name the smaller group.
        let exclude = both.len() < plain.len();
        let marked = if exclude { both } else { plain };
        let keys = crate::resource::comma(marked.iter().map(|&site| {
            let key = format!("[data-k=n{site}]");
            if request || plan.node(NodesId(site)).arm.is_some() {
                format!("{key},[data-k^=\"n{site}:\"],[data-k^=\"n{site}r\"]")
            } else {
                key
            }
        }));
        if exclude {
            if selector.contains(',') {
                selector = format!(":is({selector})");
            }
            selector.push_str(&format!(":not({keys})"));
        } else {
            selector = keys;
        }
        Self { selector, marked }
    }

    pub fn except(&self, blocked: &str) -> String {
        if self.selector.is_empty() {
            blocked.to_owned()
        } else {
            format!("{blocked},{}", self.selector)
        }
    }
}

/// Events and field values a document keeps while its route modules load.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct ModuleControls {
    pub summary: bool,
    pub audio: bool,
    pub video: bool,
    pub click: bool,
    pub submit: bool,
    pub input: bool,
    pub select: bool,
    pub textarea: bool,
}

impl ModuleControls {
    pub fn observe(&mut self, plan: &Plan, node: &exact_plan::NodesRow) {
        use EventKind::{Change, Input, Press, Submit};
        for event in plan.events(node) {
            match event {
                Press | Change | Input => self.click = true,
                Submit => self.submit = true,
                _ => {}
            }
        }
    }

    pub fn include(&mut self, tag: &[u8]) {
        match tag {
            b"summary" => self.summary = true,
            b"audio" => self.audio = true,
            b"video" => self.video = true,
            b"input" => self.input = true,
            b"select" => self.select = true,
            b"textarea" => self.textarea = true,
            _ => {}
        }
    }
}
