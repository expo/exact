//! What `captureScreenshot` can save in an Android app (LLP 1020.002 D7).
use crate::hybrid_verify::app_config;
use exact_core_plan::{literal_text, vocab::NodeType, vocab::PropId};
use exact_grants::{Grant, GrantSet, PathPrefix};
use exact_plan::{EventKind, NodesRow, Opcode, Plan, StrId};
use std::path::Path;

const COMMAND: &str = "command.captureScreenshot";

/// Why an app cannot save the picture, by the key that `exact check` points at in the source.
#[derive(Debug)]
pub struct CaptureRefusal {
    pub key: &'static str,
    pub message: String,
}

/// The folders where the app can save a canvas. Shared by the check and the APK. `None` for an
/// app that captures nothing.
pub fn canvas_capture(plan: &Plan, app: &Path) -> Result<Option<Vec<String>>, CaptureRefusal> {
    if !exact_core_plan::uses_canvas_capture(plan) {
        return Ok(None);
    }
    let refuse = |key, message: String| Err(CaptureRefusal { key, message });
    let nodes = |ty: NodeType| plan.nodes.iter().filter(move |n| n.node_type == ty as u8);
    let calls = literal_calls(plan);
    let named = |node: &NodesRow| {
        let id = literal_text(plan, node, PropId::Id);
        id.is_some() && calls.iter().any(|call| call.id == id)
    };
    if nodes(NodeType::Canvas).next().is_none() || nodes(NodeType::WebView).any(|n| named(&n)) {
        let message = "Android saves a picture of a `canvas`, not of an `iframe`. Give `captureScreenshot` the id of a `canvas`.";
        return refuse(COMMAND, message.into());
    }
    let hears = |node: &NodesRow| {
        let mut handlers = node.handlers.iter().map(|id| plan.handler(id));
        handlers.any(|h| h.event == EventKind::Capture)
    };
    if nodes(NodeType::Canvas).any(|n| n.surface.is_some() && (named(&n) || hears(&n))) {
        let message = "Android saves only the elements inside a `canvas`. Remove `surface` from the canvas that `captureScreenshot` names, and draw with `image`, `svg` and `text` inside it.";
        return refuse("handlers.event.capture", message.into());
    }
    let folders = match app_config(app).and_then(|config| folders(&config)) {
        Ok(folders) => folders,
        Err(message) => return refuse(COMMAND, message),
    };
    if folders.is_empty() {
        let message = "`captureScreenshot` needs a grant for the folder where it saves the picture. Add \"fs.write app:/tmp\" to `grants` in app.json.";
        return refuse(COMMAND, message.into());
    }
    let granted = |path: &str| folders.iter().any(|folder| folder.covers(path));
    if let Some(path) = calls.iter().filter_map(|c| c.path).find(|p| !granted(p)) {
        let folder = path.rsplit_once('/').map_or(path, |(folder, _)| folder);
        let message = format!(
            "No grant in app.json lets `captureScreenshot` write {path}. Add \"fs.write {folder}\" to `grants`."
        );
        return refuse(COMMAND, message);
    }
    let folders = folders.iter().map(|folder| folder.components().join("/"));
    Ok(Some(folders.collect()))
}

fn folders(config: &serde_json::Value) -> Result<Vec<PathPrefix>, String> {
    let grants = config["grants"].as_array().into_iter().flatten();
    let writes = grants
        .filter_map(|grant| grant.as_str())
        .filter(|grant| grant.starts_with("fs.write"));
    let lines: Vec<_> = writes.collect();
    let set = GrantSet::parse(&lines.join("\n"))?;
    let folder = |grant: &Grant| match grant {
        Grant::FsWrite(folder) => Some(folder.clone()),
        _ => None,
    };
    Ok(set.iter().filter_map(folder).collect())
}

/// The arguments of a `captureScreenshot` that the source writes as literals.
struct Call<'a> {
    id: Option<&'a str>,
    path: Option<&'a str>,
}

/// Every call without a `clip`, which lowering ends with `none`. The host checks a path that the
/// app computes.
fn literal_calls(plan: &Plan) -> Vec<Call<'_>> {
    let mut calls = Vec::new();
    for action in plan.actions.iter() {
        let mut last = [None; 3];
        for op in exact_plan::bytecode::instructions_of(plan.code_at(action.body)).flatten() {
            if op.op == Opcode::Command && plan.str(StrId(op.args[0] as u32)) == "captureScreenshot"
            {
                if let [id, path, Some((Opcode::None, _))] = last {
                    let text = |op| match op {
                        Some((Opcode::Str, id)) => Some(plan.str(StrId(id))),
                        _ => None,
                    };
                    let (id, path) = (text(id), text(path));
                    calls.push(Call { id, path });
                }
            }
            last = [last[1], last[2], Some((op.op, op.args[0] as u32))];
        }
    }
    calls
}
