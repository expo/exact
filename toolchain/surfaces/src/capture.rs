//! Which canvases and files `captureScreenshot` may use (LLP 1009, LLP 1020.002 D7).
use contract::file_commands::{folders, literal_calls, staged, ungranted};
use exact_core_plan::{literal_text, vocab::NodeType, vocab::PropId};
use exact_plan::{EventKind, NodesRow, Plan};

const COMMAND: &str = "command.captureScreenshot";

/// Why an app cannot save the picture, by the key that `exact check` points at in the source.
#[derive(Debug)]
pub struct CaptureRefusal {
    pub key: &'static str,
    pub message: String,
}

/// Android draws the children. On Apple the app draws a named surface.
pub enum Drawing<'a> {
    Children,
    Surfaces(&'a crate::Rows),
}

pub fn check(
    plan: &Plan,
    config: &serde_json::Value,
    drawing: Drawing<'_>,
) -> Result<Option<Vec<String>>, CaptureRefusal> {
    if !exact_core_plan::uses_canvas_capture(plan) {
        return Ok(None);
    }
    let refuse = |key, message: String| Err(CaptureRefusal { key, message });
    let nodes = |ty: NodeType| plan.nodes.iter().filter(move |n| n.node_type == ty as u8);
    let Some(calls) = literal_calls(plan, "captureScreenshot") else {
        return refuse(COMMAND, "Cannot read the arguments of `captureScreenshot` in this plan. Rebuild the app from source.".into());
    };
    let named = |node: &NodesRow| {
        let id = literal_text(plan, node, PropId::Id);
        id.is_some() && calls.iter().any(|[named, _]| *named == id)
    };
    if nodes(NodeType::Canvas).next().is_none() || nodes(NodeType::WebView).any(|n| named(&n)) {
        let message = "This host can save a picture of a `canvas`, not of an `iframe`. Give `captureScreenshot` the id of a `canvas`.";
        return refuse(COMMAND, message.into());
    }
    let hears = |node: &NodesRow| {
        let mut handlers = node.handlers.iter().map(|id| plan.handler(id));
        handlers.any(|h| h.event == EventKind::Capture)
    };
    match drawing {
        Drawing::Surfaces(rows) => {
            let drawn = |node: &NodesRow| {
                node.surface
                    .and_then(|id| rows.get(plan.str(plan.surface(id).name)))
                    .and_then(|row| crate::drawer(row))
                    .is_some()
            };
            if !nodes(NodeType::Canvas).any(|n| drawn(&n))
                || nodes(NodeType::Canvas).any(|n| !drawn(&n) && (named(&n) || hears(&n)))
            {
                return refuse(COMMAND, "On iOS and macOS, give `captureScreenshot` the id of a `canvas` whose Rust drawer is listed in `surfaces` in app.json.".into());
            }
        }
        Drawing::Children
            if nodes(NodeType::Canvas).any(|n| n.surface.is_some() && (named(&n) || hears(&n))) =>
        {
            let message = "Android saves only the elements inside a `canvas`. Remove `surface` from the canvas that `captureScreenshot` names, and draw with `image`, `svg` and `text` inside it.";
            return refuse("handlers.event.capture", message.into());
        }
        Drawing::Children => {}
    }
    let folders = match folders(config, "fs.write") {
        Ok(folders) => folders,
        Err(message) => return refuse(COMMAND, message),
    };
    if folders.is_empty() {
        let message = "`captureScreenshot` needs a grant for the folder where it saves the picture. Add \"fs.write app:/tmp\" to `grants` in app.json.";
        return refuse(COMMAND, message.into());
    }
    let mut paths = calls.iter().filter_map(|[_, path]| *path);
    if let Some((path, grant)) = paths.find_map(|p| ungranted(p, &folders, "fs.write")) {
        let message = format!(
            "No grant in app.json lets `captureScreenshot` write {path}. Add {grant} to `grants`."
        );
        return refuse(COMMAND, message);
    }
    Ok(Some(staged(&folders)))
}
