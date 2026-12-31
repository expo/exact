//! An `iframe` with an app document or web page on either Apple host (LLP 1253.002). A document has the
//! one-based number of its declaration, which Core returns for a live frame.
use super::{swift_hooks::SwiftHooks, CapturedInputs, SwiftFiles};
use crate::swift_sources;
use exact_core_plan::BindingKey;
use exact_pkg_webview::artifact_jail::{ARTIFACT_SANDBOX_CSP, WEBKIT_DOCUMENT_RULES};
use exact_plan::{EventKind, Plan};
use exact_schema::{NodeType, PropId};
use std::{fmt::Write, fs, path::Path, path::PathBuf};

/// Both Apple hosts send Find through the document command stream, even without a reader.
pub fn document_commands(plan: &Plan) -> bool {
    if exact_core_link::reader::selected(plan) {
        exact_core_plan::document_commands_required(plan)
    } else {
        exact_core_plan::native_tables::editor_find(plan) && exact_core_plan::opens_find(plan)
    }
}

/// One-based declaration numbers, shared by all instances of a frame.
pub fn listeners(plan: &Plan, event: EventKind) -> Vec<usize> {
    exact_core_plan::native_tables::listeners(plan, event)
        .filter(|(_, node)| node.node_type == NodeType::WebView as u8)
        .map(|(id, _)| id.0 as usize + 1)
        .collect()
}

/// Only declarations with a closed set of HTTPS sources may reach the network.
pub fn pages(plan: &Plan) -> Vec<(usize, bool)> {
    exact_core_plan::native_tables::listeners(plan, EventKind::Navigate)
        .filter(|(_, node)| {
            node.node_type == NodeType::WebView as u8
                && exact_core_link::reader::web_page(plan, node)
        })
        .map(|(id, node)| (id.0 as usize + 1, scripted(plan, &node)))
        .collect()
}

fn scripted(plan: &Plan, node: &exact_plan::NodesRow) -> bool {
    exact_core_plan::node_bindings(plan, node)
        .any(|b| b.is_prop(PropId::Sandbox) && b.direct_text(plan) == Some("allow-scripts"))
}

/// Readers that also report steps the document starts by itself.
pub fn automatic_links(plan: &Plan) -> Vec<usize> {
    exact_core_plan::native_tables::listeners(plan, EventKind::Navigate)
        .filter(|(_, node)| {
            exact_core_link::reader::reports_all(plan, node)
                && !exact_core_link::reader::web_page(plan, node)
        })
        .map(|(id, _)| id.0 as usize + 1)
        .collect()
}

/// Only a link from a document that runs scripts needs a native tap.
pub fn tapped_links(plan: &Plan) -> Vec<usize> {
    exact_core_plan::native_tables::listeners(plan, EventKind::Navigate)
        .filter(|(_, node)| {
            node.node_type == NodeType::WebView as u8
                && scripted(plan, node)
                && !exact_core_link::reader::web_page(plan, node)
        })
        .map(|(id, _)| id.0 as usize + 1)
        .collect()
}

pub fn illustrations(plan: &Plan) -> Vec<(usize, String, String)> {
    plan.nodes
        .iter()
        .enumerate()
        .filter_map(|(i, node)| {
            let (operation, path) = exact_core_link::reader::illustration(plan, &node)?;
            Some((i + 1, operation, path))
        })
        .collect()
}

/// Whether an `iframe` says where its document opens.
pub fn opens_at_a_place(plan: &Plan) -> bool {
    plan.nodes.iter().any(|node| {
        node.node_type == NodeType::WebView as u8
            && exact_core_plan::node_bindings(plan, &node)
                .any(|b| b.is_prop(PropId::ScrollLeft) || b.is_prop(PropId::ScrollTop))
    })
}

/// Write the files that literal sources name.
pub fn bundle(documents: &[(usize, String)], resources: &Path) -> std::result::Result<(), String> {
    let root = resources.join("WebViews");
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    for (key, body) in documents {
        fs::write(root.join(format!("{key}.html")), body).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// What the declarations of an app ask of its reader. Each list holds declaration numbers.
#[derive(Clone, Debug, Default)]
pub struct Reader {
    pub illustrations: Vec<(usize, String, String)>,
    pub loads: Vec<usize>,
    pub navigations: Vec<usize>,
    pub pages: Vec<(usize, bool)>,
    pub taps: Vec<usize>,
    pub automatic: Vec<usize>,
    pub losses: Vec<usize>,
    pub messages: Vec<usize>,
    pub closes: Vec<usize>,
    pub scrolls: Vec<usize>,
    pub place: bool,
    pub prepared: bool,
}

/// How a host answers its reader, in Swift.
pub struct Answers<'a> {
    /// A condition of a live host, with its comma.
    pub live: &'a str,
    /// Return the decision to the gate that held the request.
    pub decide: &'a str,
    /// Send `kind` of the `shown` scene to the `current` session. False asks for another try.
    pub post: &'a str,
    /// Give `current` the `width` and `height` of `doc` in `target`. False asks for another try.
    pub resize: &'a str,
}

impl Reader {
    pub fn select(plan: &Plan) -> Option<Self> {
        let on = |event| listeners(plan, event);
        exact_core_link::reader::selected(plan).then(|| Self {
            illustrations: illustrations(plan),
            loads: on(EventKind::Load),
            navigations: on(EventKind::Navigate),
            pages: pages(plan),
            taps: tapped_links(plan),
            automatic: automatic_links(plan),
            losses: on(EventKind::Navigateerror),
            messages: on(EventKind::Message),
            closes: on(EventKind::Close),
            scrolls: on(EventKind::Scroll),
            place: !on(EventKind::Scroll).is_empty() || opens_at_a_place(plan),
            prepared: false,
        })
    }

    /// Present `doc` of the `target` in the scene `snapshot` of a `host`. The caller names them,
    /// the `reader`, the `node`, its `id` and the `sessionID`.
    pub fn present(&self, answers: &Answers, swift: &mut String) {
        let Self {
            illustrations,
            loads,
            navigations,
            pages,
            taps,
            automatic,
            losses,
            messages,
            closes,
            scrolls,
            place,
            prepared,
        } = self;
        let Answers {
            live,
            post,
            resize,
            decide,
        } = answers;
        if !illustrations.is_empty() {
            use exact_pkg_webview::artifact_jail::{READER_IMAGE_POLICY, READER_IMAGE_RULES};
            swift.push_str("  reader.illustrations = nil\n  switch doc {\n");
            for (doc, operation, path) in illustrations {
                writeln!(swift, r#"  case {doc}:
    reader.illustrations = {{ [weak host] in
      ReaderImages(policy: {READER_IMAGE_POLICY:?}, rules: {READER_IMAGE_RULES:?}) {{ [weak host] path in
        guard let host, {live}host.session == session else {{ throw CancellationError() }}
        return try await host.readerImage(sessionID, id, node.generation, {operation:?}, source, {path:?}, path)
      }}
    }}"#).unwrap();
            }
            swift.push_str("  default: break\n  }\n");
        }
        let (loaded, linked, lost, messaging) = (
            !loads.is_empty(),
            !navigations.is_empty(),
            !losses.is_empty(),
            !messages.is_empty(),
        );
        let local_links = navigations.len() > pages.len();
        let ids: Vec<_> = pages.iter().map(|&(id, _)| id).collect();
        let scripts: Vec<_> = pages
            .iter()
            .filter_map(|&(id, run)| run.then_some(id))
            .collect();
        swift_sources!(swift; loaded || messaging || linked || lost || *place => [&format!(r#"  let send: @MainActor (SceneNativeEvent, [UInt32]?, String, UInt64) -> Bool = {{ [weak host, weak reader] kind, listeners, value, request in
    guard let host, let reader, listeners?.contains(doc) != false,
      let current = host.session, {live}host.views[id] === reader,
      let shown = host.snapshot, shown.header.session == sessionID,
      shown.node(id)?.generation == target.generation,
      readerPolicy(current, sessionID, &target) == doc else {{ return true }}
{post}  }}
"#)]);
        let close = || match closes.as_slice() {
            [] => "true".to_owned(),
            ids => format!(r#"send(SceneNativeEvent.close, {ids:?}, "", 0)"#),
        };
        swift_sources! { swift;
            !taps.is_empty() => [&format!("  let tapped = [UInt32]({taps:?}).contains(doc)\n")];
            messaging => [&format!(r#"  let receive: (@MainActor (String?) -> Bool)?
  if [UInt32]({messages:?}).contains(doc) {{
    receive = {{ value in
      guard let value else {{ return {} }}
      return send(SceneNativeEvent.message, nil, value, 0)
    }}
  }} else {{
    receive = nil
  }}
"#, close())];
            lost => [&format!(r#"  var lost: (@MainActor () -> Bool)?
  if [UInt32]({losses:?}).contains(doc) {{
    lost = {{ send(SceneNativeEvent.navigate, nil, "crashed", 0) }}
  }}
"#)];
            true => [&format!(r#"  reader.present(
    session: sessionID, node: id, generation: node.generation, document: doc,
    source: source, width: node.width,
    policy: {{ [weak host, weak reader] in
      guard let host, {live}let reader, host.views[id] === reader,
        let current = host.session else {{ return false }}
      return readerPolicy(current, sessionID, &target) == doc
    }},
    resized: {{ [weak host, weak reader] width, height in
      guard let host, {live}let reader, host.views[id] === reader,
        let current = host.session else {{ return true }}
{resize}    }},
"#)];
            loaded => [&format!("    loaded: {{ send(SceneNativeEvent.load, {loads:?}, \"\", 0) }},\n")];
            lost => ["    lost: lost,\n"];
            messaging => ["    receive: receive,\n"];
            linked && !place && pages.is_empty() => ["    makeGate: { policy, height in\n"];
            linked && !place && !pages.is_empty() => ["    makeGate: { [weak host, weak reader] policy, height in\n"];
            *place => [&format!(r#"    makeGate: {{ [weak host, weak reader] policy, measured in
      let place = ReaderPlace(
        reader,
        start: {{
          let row: ExactSceneScrollPosition? = host?.snapshot?.row(id, .scrollposition)
          return row.map {{ CGPoint(x: CGFloat($0.left), y: CGFloat($0.top)) }} ?? .zero
        }},
        report: [UInt32]({scrolls:?}).contains(doc)
          ? {{ send(SceneNativeEvent.documentscroll, nil, $0, 0) }} : nil)
      let height: (Double) -> Void = {{
        measured($0)
        place.begin()
      }}
"#)];
            !pages.is_empty() => [&format!(r#"      if [UInt32]({ids:?}).contains(doc) {{
        let gate = ReaderPageGate(scripts: [UInt32]({scripts:?}).contains(doc), live: policy,
          loaded: {{ send(SceneNativeEvent.load, {loads:?}, "", 0) }})
        gate.ask = {{ [weak host, weak reader, weak gate] request, value in
          guard let host, let reader, let gate, {live}host.views[id] === reader,
            reader.content?.navigationDelegate === gate,
            let current = host.session, let shown = host.snapshot, shown.header.session == sessionID,
            shown.node(id)?.generation == target.generation, policy() else {{ return false }}
{decide}        }}
        return gate
      }}
"#)];
            local_links => [&format!(r#"      guard [UInt32]({navigations:?}).contains(doc) else {{
        return ExactWebViewNavigationGate(localPolicy: policy, height: height)
      }}
"#)];
            local_links && taps.is_empty() => ["      let gate = ReaderLinkGate(localPolicy: policy, height: height)\n"];
            !taps.is_empty() => [r#"      let gate = tapped
        ? ReaderTapGate(localPolicy: policy, height: height)
        : ReaderLinkGate(localPolicy: policy, height: height)
"#];
            !automatic.is_empty() => [&format!("      gate.reportsAll = [UInt32]({automatic:?}).contains(doc)\n")];
            local_links => [r#"      gate.report = { send(SceneNativeEvent.navigate, nil, $1, $0) }
      return gate
"#];
            (*place || linked) && !local_links => ["      return ExactWebViewNavigationGate(localPolicy: policy, height: height)\n"];
            linked || *place => ["    },\n"];
            *prepared => ["    prepared: host.readerPreparation.next.take,\n"];
        }
        let passive =
            ARTIFACT_SANDBOX_CSP.replace("script-src 'unsafe-inline'", "script-src 'none'");
        let scripts = match (messaging, !taps.is_empty()) {
            (true, true) => "receive != nil || tapped",
            (true, false) => "receive != nil",
            (false, true) => "tapped",
            (false, false) => "",
        };
        let csp = if scripts.is_empty() {
            format!("{passive:?}")
        } else {
            format!("{scripts} ? {ARTIFACT_SANDBOX_CSP:?} : {passive:?}")
        };
        writeln!(swift, "    csp: {csp}, rules: {WEBKIT_DOCUMENT_RULES:?})").unwrap();
    }
}

/// The files of an app that UIKit can show, or why it cannot.
pub(crate) fn uikit_documents(
    plan: &Plan,
    app: &Path,
) -> std::result::Result<Vec<(usize, String)>, String> {
    if !exact_core_link::reader::selected(plan) {
        return Ok(Vec::new());
    }
    let posts = |name: &str, n| name == "postMessage" && n == 3;
    reject_if!(exact_core_plan::any_command(plan, posts) =>
        "iOS iframe does not receive `postMessage`. Remove the call or name a canvas.".into());
    let events = [EventKind::Load, EventKind::Navigate, EventKind::Scroll];
    exact_core_link::reader::documents(plan, app, false, "iOS", &events, None)
}

/// Ship the documents of a UIKit app beside its plan.
pub(super) fn stage(plan: &Plan, app: &Path, resources: &Path) -> crate::Result<()> {
    if exact_core_link::reader::selected(plan) {
        let documents = uikit_documents(plan, app).map_err(crate::Failure::check)?;
        bundle(&documents, resources)?;
    }
    Ok(())
}

/// Answer the reader of a UIKit app that has one.
pub(super) fn emit(
    hooks: &SwiftHooks,
    inputs: Option<CapturedInputs>,
    header: &mut String,
    swift: &mut String,
) {
    if let (Some(reader), Some(inputs)) = (&hooks.reader, inputs) {
        reader.emit_uikit(inputs, hooks.reader_edges, header, swift);
    }
}

impl Reader {
    /// The Swift files of a UIKit app with these declarations.
    pub(super) fn attach(&self, commands: bool, sources: &mut Vec<PathBuf>) {
        sources.push(crate::root().join("modules/packages/webview/swift/ExactWebView.swift"));
        sources.swift(true, "reader/ReaderHost");
        if !self.illustrations.is_empty() {
            sources.swift(true, "reader/ReaderProvider");
            sources.push(
                crate::root().join("modules/packages/webview/swift/reader/ReaderImages.swift"),
            );
        }
        sources.swift(!self.pages.is_empty(), "reader/ReaderPageGate");
        sources.swift(
            self.navigations.len() > self.pages.len(),
            "reader/ReaderLinkGate",
        );
        sources.swift(!self.taps.is_empty(), "reader/ReaderTapGate");
        sources.swift(self.place, "reader/ReaderPlace");
        sources.swift(commands, "reader/DocumentCommands");
    }

    pub(super) fn emit_uikit(
        &self,
        inputs: CapturedInputs,
        edges: bool,
        header: &mut String,
        swift: &mut String,
    ) {
        let prefix = CapturedInputs::session_prefix(Some(inputs), false);
        *header += &format!(
            "uint32_t {prefix}webview_policy(void *, uint64_t, const ExactSceneTarget *);\n\
             bool {prefix}webview_sizes(void *, uint64_t, const ExactSceneTarget *, uint32_t, float, float);\n"
        );
        *swift += &format!("let readerPolicy = {prefix}webview_policy\n");
        swift.push_str(
            r#"@MainActor func syncReaderFace(_ host: SessionView, _ id: UInt32) {
  guard let reader = host.views[id] as? ExactWebViewReader, let session = host.session,
    let snapshot = host.snapshot, let node = snapshot.node(id)
  else { return }
  let sessionID = snapshot.header.session
  var target = ExactSceneTarget(revision: snapshot.header.revision, node: id, generation: node.generation)
  let doc = readerPolicy(session, sessionID, &target)
  guard doc != 0 else { return reader.detach() }
  let source = stringBytes {
    exact_snapshot_side_text(snapshot.raw, SceneTable.webviewsource.rawValue, UInt64(id), $0)
  }
"#,
        );
        swift_sources!(swift; edges => [r#"  let edges: ExactSceneScrollPolicy? = snapshot.row(id, .scrollpolicy)
  reader.covered = edges.map {
    UIEdgeInsets(
      top: CGFloat($0.content_top), left: CGFloat($0.content_left),
      bottom: CGFloat($0.content_bottom), right: CGFloat($0.content_right))
  } ?? .zero
"#]);
        let resize = format!(
            "      if {prefix}webview_sizes(current, sessionID, &target, doc, width, height) {{ host.take() }}\n      return true\n"
        );
        self.present(
            &Answers {
                live: "",
                decide: r#"          guard let input = shown.nativeTarget(id),
            host.postNativeInput(input, .navigate, request: request, value: value, reportError: false)
          else {
            gate.answer(request, false)
            return true
          }
          host.runPosted(shown: true) { [weak host, weak gate] _ in
            var decision = ExactSceneNativeDecision()
            let allow = host?.session == current && exact_session_native_decision(current, &decision)
              && decision.request == request && decision.node == id
              && decision.generation == target.generation && decision.allowed != 0
            gate?.answer(request, allow)
          }
          return true
"#,
                post: r"    guard let input = shown.nativeTarget(id) else { return true }
    host.nativeInput(input, kind, request: request, value: value, reportError: false)
    return true
",
                resize: &resize,
            },
            swift,
        );
        swift.push_str("}\n");
    }
}

#[cfg(test)]
#[path = "reader_tests.rs"]
mod tests;
