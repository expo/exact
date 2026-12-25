//! Declared, opt-in web replies (LLP 1016.000 and 1264.002 D4).
use crate::events::Template;
use crate::projection::{nodes, props};
use crate::{census::Census, plan::Plan};
use base64::Engine;
use exact_kernel_style::PropId;
use exact_plan::{ActionsId, Code, Opcode, ResourcesId, StrId};
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[cfg(test)]
pub(crate) const AUTHOR_OPTIONS: [&str; 6] = [
    "links",
    "paragraphs",
    "preview",
    "source",
    "source-selection",
    "tables",
];

#[derive(Default, Clone)]
pub(crate) struct Replies {
    pub live: bool,
    pub editor: bool,
    styled: bool,
    pub handle_sites: BTreeSet<usize>,
    pub atoms: bool,
    pub markdown_editor: bool,
    pub sites: BTreeSet<usize>,
    reader_inputs: HashSet<Code>,
    // Baking an earlier app resource can change the request index of a stream.
    streams: BTreeMap<StrId, Stream>,
    sends: bool,
}
#[derive(Clone)]
struct Stream {
    socket: bool,
    callbacks: [Option<ActionsId>; 3],
    idle: u64,
}

impl Replies {
    fn handles(&self) -> bool {
        !self.handle_sites.is_empty()
    }

    pub fn upgrades(&self) -> bool {
        self.atoms || self.handles()
    }

    pub fn upgrade_row(&self) -> &'static str {
        match (self.atoms, self.handles()) {
            (true, true) => "(row.atoms||row.handles)",
            (_, true) => "row.handles",
            _ => "row.atoms",
        }
    }

    // Parse only after reconciliation has identified the current keyed element.
    pub fn patch(&self, mut dom: String, cold_patch: bool) -> Result<String, String> {
        let anchor = "if(row.text!==undefined){";
        let create = "document.createElement(row.tag)";
        if self.upgrades() {
            dom.before(create, &format!("{}?styledEditor():", self.upgrade_row()))?;
        }
        for (used, project) in [
            (self.atoms, "if(row.atoms)syncAtoms(node,row);else "),
            (self.handles(), "if(row.handles)node._styled?.sync();else "),
        ] {
            if used {
                dom.before(anchor, project)?;
                if cold_patch {
                    // The editor owns its spans even during adoption by position.
                    dom.before("if(row.text===undefined", project)?;
                }
            }
        }
        if self.styled {
            dom.before(
                create,
                "row.tag==='textarea'&&'data-exact-editor' in row.attrs?styledEditor():",
            )?;
            dom.before(anchor, "if(node._styled)node._styled.sync();else ")?;
        }
        if !self.sites.is_empty() {
            dom.before(anchor, "if(row.reader)patchMarkdown(node,row);else ")?;
        }
        Ok(dom)
    }

    pub fn style(&self, css: &mut String) {
        css.push_if(self.atoms, "[data-exact-editor] [data-exact-atom]{display:inline-block;white-space:pre;border-radius:1em;padding-inline:.35em;background:color-mix(in srgb,currentColor 14%,transparent)}");
        css.push_if(self.handles(), "@media (any-hover:hover){:where([data-exact-block-handles][contenteditable=plaintext-only]){\
            box-sizing:border-box;padding-inline-start:28px;--exact-padding-inline-start:28px;\
            &:dir(ltr){--exact-padding-left:28px}&:dir(rtl){--exact-padding-right:28px}}}");
        css.push_if(self.styled || self.upgrades(), "[data-exact-editor][contenteditable]{white-space:pre-wrap;overflow-wrap:anywhere}[data-exact-editor][contenteditable]:empty::before{content:attr(placeholder);color:GrayText;pointer-events:none}");
    }

    pub fn select_reader(&mut self, site: usize, text: Code) {
        self.sites.insert(site);
        self.reader_inputs.insert(text);
    }

    pub fn reads_live_markdown(&self, codes: &[Code]) -> bool {
        !self.reader_inputs.is_empty() && codes.iter().any(|code| self.reader_inputs.contains(code))
    }

    pub fn enabled(&self) -> bool {
        self.editor || !self.streams.is_empty() || !self.sites.is_empty()
    }
    pub fn socket(&self, name: StrId) -> bool {
        self.streams.get(&name).is_some_and(|s| s.socket)
    }
    // Keyed readers and editors follow the current document. Streams still
    // require a standalone entry with a single subscription lifetime.
    pub fn has_streams(&self) -> bool {
        !self.streams.is_empty()
    }
    pub fn actions(&self) -> impl Iterator<Item = ActionsId> + '_ {
        self.streams
            .values()
            .flat_map(|s| s.callbacks.into_iter().flatten())
    }
    pub fn read(
        manifest: &serde_json::Value,
        plan: &Plan,
        map: &contract::SourceMap,
        development: bool,
    ) -> Result<Self, String> {
        let mut result = Self::default();
        if let Some(value) = manifest.get("web_live_markdown") {
            result.live = value
                .as_bool()
                .ok_or("web_live_markdown must be a boolean")?;
        }
        for (i, node) in plan.nodes.iter().enumerate() {
            let area = nodes::textarea(plan, &node);
            let markdown = props::has_prop(plan, i, PropId::Markup);
            result.markdown_editor |= area && markdown;
            if area && markdown && crate::expr::dataset::block_handles(plan, i)? {
                result.handle_sites.insert(i);
            }
            let Some(kinds) = props::direct(plan, i, PropId::Atoms) else {
                continue;
            };
            if !area {
                return Err(
                    "The web draws `atoms` only in a textarea. Remove `atoms` from display text."
                        .into(),
                );
            }
            let kinds: Vec<serde_json::Value> =
                serde_json::from_str(kinds).map_err(|e| e.to_string())?;
            if !markdown && kinds.iter().any(|k| k.get("link").is_some()) {
                return Err(
                    "Link atoms need Markdown. Use a prefix atom in a plain textarea.".into(),
                );
            }
            let paint: BTreeMap<String, Vec<serde_json::Value>> =
                serde_json::from_str(props::direct(plan, i, PropId::AtomStyles).unwrap_or("{}"))
                    .map_err(|e| e.to_string())?;
            if paint.values().any(|rows| !rows.is_empty())
                || kinds.iter().any(|k| {
                    ["padding", "gap", "border", "iconSize"]
                        .iter()
                        .any(|key| k.get(key).is_some())
                })
            {
                return Err("Remove styles from the atom declaration. Set color and backgroundColor on each AtomFace.".into());
            }
            result.atoms = true;
        }
        if result.atoms
            && plan
                .handlers
                .iter()
                .any(|h| h.event == exact_plan::EventKind::Atompress)
        {
            return Err("Web editors select a token on press. Replace `atompress` with `select` and read `MarkdownSelection.atom`.".into());
        }
        result.editor = result.markdown_editor || result.atoms;
        if let Some(value) = manifest.get("web_styled_markdown") {
            result.styled = value
                .as_bool()
                .ok_or("web_styled_markdown must be a boolean")?
                && result.editor;
        }
        result.sends = plan
            .fetches
            .iter()
            .any(|f| plan.str(f.method) == contract_syntax::SourceForm::Socket.word());
        let streams = map.event_streams()?;
        if !streams.is_empty() && crate::resource::sources::keyed(plan) {
            return Err("event_streams requires scalar resources".into());
        }
        for (name, spec) in streams {
            let matches = plan
                .resources
                .iter()
                .enumerate()
                .filter(|(_, r)| plan.str(r.name) == name)
                .collect::<Vec<_>>();
            let &[(i, row)] = matches.as_slice() else {
                return Err(format!(
                    "event_streams.{name} must select one declared resource"
                ));
            };
            if plan.pagination(ResourcesId(i as u32)).is_some() {
                return Err(format!("{name} is paginated and needs one reply per page"));
            }
            let fetch = plan
                .fetch_named(plan.str(row.source))
                .ok_or_else(|| format!("{name} needs a declared source with a URL"))?;
            let origin = plan.str(fetch.origin);
            let socket = origin.starts_with("wss://") || origin.starts_with("ws://");
            if socket {
                let url = url::Url::parse(plan.str(fetch.url)).map_err(|e| e.to_string())?;
                let loopback = match url.host() {
                    Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
                    Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
                    host => host == Some(url::Host::Domain("localhost")),
                };
                if url.scheme() == "ws" && !(development && loopback) {
                    return Err(format!(
                        "{name} needs wss:// outside a loopback development build"
                    ));
                }
                let grants = crate::modules::grant_lines(manifest)
                    .filter(|g| g.split_whitespace().next() == Some("net.websocket"))
                    .collect::<Vec<_>>()
                    .join("\n");
                if exact_data_seam::grants::admitting(&grants, None, url.as_str()).is_none() {
                    return Err(format!(
                        "Add `net.websocket {}` to grants in app.json for `{name}`",
                        url.origin().ascii_serialization()
                    ));
                }
            }
            if row.keep
                || row.args.len != 0
                || plan.str(fetch.method) != "GET"
                || !plan.str(fetch.body).is_empty()
                || fetch.params.len != 0
                || !plan.str(fetch.pointer).is_empty()
                || plan
                    .fetch_parts(fetch.headers)
                    .any(|(n, _)| n.eq_ignore_ascii_case("accept"))
            {
                return Err(format!(
                    "{name} needs a fixed GET without keep, pointer or an Accept override"
                ));
            }
            let callback = |name: &str| -> Result<ActionsId, String> {
                let mut candidates = plan
                    .actions
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| plan.str(a.name) == name);
                let Some((id, action)) = candidates.next() else {
                    return Err(format!("Missing stream action {name}"));
                };
                if candidates.next().is_some()
                    || action.params.len != 0
                    || !crate::active::access(plan, action.body, Opcode::Refresh).is_empty()
                {
                    return Err(format!("Stream action {name} must be unique, take no arguments and never refresh resources"));
                }
                Ok(ActionsId(id as u32))
            };
            let idle = spec.idle_ms.unwrap_or(60000);
            if !(100..=3600000).contains(&idle) {
                return Err(format!("{name} idle_ms must be between 100 and 3600000"));
            }
            let callbacks = [
                Some(callback(&spec.on_event)?),
                spec.on_open.as_deref().map(callback).transpose()?,
                spec.on_end.as_deref().map(callback).transpose()?,
            ];
            result.streams.insert(
                row.name,
                Stream {
                    callbacks,
                    idle,
                    socket,
                },
            );
        }
        Ok(result)
    }
    pub fn transport(&self, mut template: String, launch: bool) -> Result<String, String> {
        if self.streams.is_empty() {
            return Ok(template);
        }
        crate::diagnostic::reject_if(launch, "Event streams cannot start as speculative requests")?;
        if self.sends {
            template.after("number:++sequence};", "bindSocket(head);")?;
            template.before(
                "/*request.send*/",
                "if(entry.socket!==undefined){sendSocket(entry);continue;}",
            )?;
        }
        crate::active::events::replace_once(&template,"/*request.send*/",
            "if(eventStreams[entry.resource]){startEvents(entry,eventStreams[entry.resource]);continue;}/*request.send*/")
    }
}
pub fn editor(plan: &Plan, site: usize, tag: &str, attrs: &mut Vec<String>) -> String {
    if tag == "textarea" {
        let atoms = props::has_prop(plan, site, PropId::Atoms);
        let markup = props::has_prop(plan, site, PropId::Markup);
        if atoms || markup {
            attrs.push("'data-exact-editor':''".into());
        }
        if plan.facts.replies.handle_sites.contains(&site) {
            return ",handles:true".into();
        }
        if atoms && !markup {
            return ",plain:true".into();
        }
    }
    String::new()
}

pub fn content(plan: &Plan, site: usize, text: String) -> String {
    if plan.facts.replies.sites.contains(&site) {
        let mapped = !plan.facts.replies.editor && crate::markup::preview_paragraph(plan, site);
        format!(
            "reader:true,{}text:{text}",
            crate::control_emission::pick(mapped, "mapped:true,")
        )
    } else {
        format!("text:{text}")
    }
}

pub fn stream_callbacks(plan: &Plan, census: &mut Census) -> String {
    let mut js = String::new();
    let replies = &plan.facts.replies;
    if !replies.streams.is_empty() {
        js.push_str("const eventStreams={");
        for (index, row) in plan.resources.iter().enumerate() {
            let Some(stream) = replies.streams.get(&row.name) else {
                continue;
            };
            let [event, open, end] = stream.callbacks.map(|id| {
                id.map_or("null".into(), |id| {
                    let mut scope = crate::expr::Scope::default();
                    scope.turns = true;
                    let body = census.action_expression(
                        plan,
                        id,
                        &scope,
                        &format!("event_streams:{index}"),
                    );
                    format!("()=>{{{body}}}")
                })
            });
            js.push_str(&format!(
                "{index}:{{{}idle:{},event:{event},open:{open},end:{end}}},",
                crate::control_emission::pick(stream.socket, "socket:true,"),
                stream.idle
            ));
        }
        js.push_str("};\n");
    }
    js
}

pub fn emit(plan: &Plan, callbacks: &str, js: &mut String) {
    let replies = &plan.facts.replies;
    if !callbacks.is_empty() {
        js.push_str(callbacks);
        let sockets = replies.streams.values().any(|s| s.socket);
        if replies.sends {
            js.push_str("const socketTargets={");
            for (i, fetch) in plan.fetches.iter().enumerate() {
                if plan.str(fetch.method) == contract_syntax::SourceForm::Socket.word() {
                    let owner = plan
                        .resources
                        .iter()
                        .position(|r| r.source == fetch.url)
                        .expect("checked socket owner");
                    js.push_str(&format!("{i}:{owner},"));
                }
            }
            js.push_str("};\n");
        }
        if sockets {
            js.push_str(&crate::routes::select_template(
                include_str!("socket.js"),
                "send",
                replies.sends,
            ));
        }
        let events =
            crate::routes::select_template(include_str!("event_stream.js"), "socket", sockets);
        js.push_str(&crate::routes::select_template(
            &events,
            "sse",
            replies.streams.values().any(|s| !s.socket),
        ));
    }
    if replies.editor || !replies.sites.is_empty() {
        let preview = replies
            .sites
            .iter()
            .any(|&site| crate::markup::preview_paragraph(plan, site));
        let mapped = preview && !replies.editor;
        let module: &[u8] = if replies.editor {
            let select = |source| crate::routes::select_template(source, "atoms", replies.atoms);
            if replies.styled || replies.upgrades() {
                js.push_str(&crate::routes::select_template(
                    &select(include_str!("styled_editor.js")),
                    "upgrade",
                    replies.upgrades(),
                ));
            }
            js.push_str(&select(include_str!("editor.js")));
            let moves = crate::commands::selected(plan).block_moves.get();
            if moves || replies.handles() {
                js.push_str(&crate::routes::select_template(
                    &select(include_str!("block-move.js")),
                    "commands",
                    moves,
                ));
                js.push_if(replies.handles(), include_str!("block-handles.js"));
            }
            if !replies.markdown_editor && replies.sites.is_empty() {
                include_bytes!(concat!(env!("OUT_DIR"), "/plain.wasm"))
            } else if replies.atoms && replies.handles() {
                include_bytes!(concat!(env!("OUT_DIR"), "/atom-handles.wasm"))
            } else if replies.handles() {
                include_bytes!(concat!(env!("OUT_DIR"), "/handles.wasm"))
            } else if replies.atoms && moves {
                include_bytes!(concat!(env!("OUT_DIR"), "/atom-moves.wasm"))
            } else if replies.atoms {
                include_bytes!(concat!(env!("OUT_DIR"), "/atoms.wasm"))
            } else if moves {
                include_bytes!(concat!(env!("OUT_DIR"), "/moves.wasm"))
            } else {
                include_bytes!(concat!(env!("OUT_DIR"), "/editor.wasm"))
            }
        } else if mapped {
            include_bytes!(concat!(env!("OUT_DIR"), "/mapped.wasm"))
        } else {
            include_bytes!(concat!(env!("OUT_DIR"), "/reader.wasm"))
        };
        let reader = crate::routes::select_template(
            include_str!("live_markdown.js"),
            "editor",
            replies.editor,
        );
        let reader = crate::routes::select_template(&reader, "preview", preview);
        let reader = crate::routes::select_template(&reader, "mapped", mapped);
        let reader = crate::routes::select_template(&reader, "ranges", mapped || replies.editor);
        js.push_str(&reader.replace(
            "/*reader*/",
            &base64::engine::general_purpose::STANDARD.encode(module),
        ));
        if replies.upgrades() {
            let selector = match (replies.atoms, replies.handles()) {
                (true, true) => "textarea[data-exact-atoms],textarea[data-exact-block-handles]",
                (_, true) => "textarea[data-exact-block-handles]",
                _ => "textarea[data-exact-atoms]",
            };
            js.push_str(&include_str!("upgrade-editor.js").replace("/*fields*/", selector));
        }
        js.push_if(replies.atoms, include_str!("atoms.js"));
    }
}

#[test]
fn web_atom_refusals_name_the_supported_form() {
    let source = r#"atom mention prefix="@"
component Tokens:
  state draft = ""
  action pick(event: AtomEvent):
    draft = event.source
  view:
    textarea value=draft atoms="mention" aria-label="Draft"
"#;
    let (_temp, request) = crate::regressions_tests::fixture(source);
    let entry = request.app.join("app.contract");
    for (from, to, remedy) in [
        (
            "textarea value=draft",
            "text draft markup=\"markdown\"",
            "Remove `atoms` from display text",
        ),
        ("prefix=\"@\"", "link=\"relative\"", "Use a prefix atom"),
        (
            "prefix=\"@\"",
            "prefix=\"@\" color=\"red\"",
            "Set color and backgroundColor",
        ),
        (
            "textarea",
            "textarea atompress=pick",
            "Replace `atompress` with `select`",
        ),
    ] {
        let findings = crate::check_source(&entry, &source.replace(from, to));
        assert!(
            findings.iter().any(|d| d.message.contains(remedy)),
            "{findings:?}"
        );
    }
}
