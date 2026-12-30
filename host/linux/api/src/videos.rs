//! The videos that a GTK window plays from the app's own files (LLP 1042).
use super::{images, App, Plan, PropId, Refusals};
use exact_core_plan::{native_tables::is_audio, AdmissionSite, BindingKey};
use exact_plan::{BindingsRow, EventKind, NodesId, NodesRow};
use exact_schema::NodeType;
use std::{collections::BTreeSet, path::Path};

/// Ends the protocol of a presenter that links the video player.
pub const PART: &str = "+video";
pub const REPAIR: &str =
    "This presenter was built without the video player. Install it again with the `videos` Cargo feature.";

const WINDOW: &str = "This Linux window plays no video. An app plays none with a collection, an account, native modules, live activities, signed updates, server regions or a game. Leave the video out of the Linux entry.";
const SOURCE: &str = "Linux plays a video from the app's own files. Give it a literal `src`, or a choice of literals, such as \"assets/clip.mp4\". The file is an .mp4, .m4v, .mov or .webm.";
/// What the admission calls a video that asks for the system's controls.
pub const CONTROLS: &str = "value.prop.controls";
pub const CONTROLS_REPAIR: &str = "Linux draws no playback controls. Remove `controls` from the video, or set it to the literal `false`, and put the actions on buttons.";
const EVENT: &str = "Put this handler on a `video`.";

fn node(plan: &Plan, node: &NodesRow) -> bool {
    node.node_type == NodeType::Video as u8 && !is_audio(plan, node)
}

pub fn used(plan: &Plan) -> bool {
    plan.nodes.iter().any(|n| node(plan, &n))
}

/// The files that the videos of the app name, which the build puts beside the app.
pub fn files(plan: &Plan) -> BTreeSet<String> {
    let videos = plan.nodes.iter().filter(|n| node(plan, n));
    let sources = videos.filter_map(|n| own(plan, &n));
    sources.flatten().collect()
}

/// The app's own files that a video can play, or none if it names anything else.
fn own(plan: &Plan, node: &NodesRow) -> Option<BTreeSet<String>> {
    let mut bindings = node.bindings.iter().map(|id| plan.binding(id));
    let source = bindings.find(|b| b.is_prop(PropId::Src))?;
    let files = images::sources(plan, node, &source)?;
    let plays = |file: &String| {
        // Cameras write `.MP4` and `.MOV`.
        let kind = file
            .rsplit_once('.')
            .map(|(_, kind)| kind.to_ascii_lowercase());
        file.starts_with("assets/")
            && !file.split('/').any(|part| part == "..")
            && matches!(kind.as_deref(), Some("mp4" | "m4v" | "mov" | "webm"))
    };
    // A picked file has no name before the app runs.
    (!files.is_empty() && files.iter().all(plays)).then_some(files)
}

pub(super) fn admit(app: &App, plan: &Plan) -> Result<(), Refusals> {
    let whole = match window(app, plan) {
        false => Err(WINDOW),
        true if cfg!(not(feature = "videos")) => Err(REPAIR),
        true => Ok(()),
    };
    check(plan, whole)
}

/// Refuses each video whose file is not in the app's folder.
pub(super) fn held(root: &Path, plan: &Plan) -> Result<(), Refusals> {
    let mut refusals = Refusals::default();
    for (index, row) in plan.nodes.iter().enumerate() {
        let named = node(plan, &row).then(|| own(plan, &row)).flatten();
        for file in named.unwrap_or_default() {
            if !root.join(&file).is_file() {
                let why = format!(
                    "The app has no file `{file}`. Add the file to the app or correct its path."
                );
                refusals.check(AdmissionSite::Node(NodesId(index as u32)), Err(why));
            }
        }
    }
    refusals.finish()
}

/// Why no window plays a video of this plan or sends one of its events.
pub fn refusals(plan: &Plan) -> Refusals {
    check(plan, Ok(())).err().unwrap_or_default()
}

fn check(plan: &Plan, window: Result<(), &str>) -> Result<(), Refusals> {
    let mut refusals = Refusals::default();
    for (index, row) in plan.nodes.iter().enumerate() {
        let id = NodesId(index as u32);
        if node(plan, &row) {
            let plays = window.and_then(|()| own(plan, &row).map(drop).ok_or(SOURCE));
            refusals.check(AdmissionSite::Node(id), plays.map_err(String::from));
            continue;
        }
        if is_audio(plan, &row) {
            continue;
        }
        for handler in row.handlers.iter() {
            use EventKind::{Durationchange, Ended, Pause, Play, Playing, Timeupdate};
            let result = match plan.handler(handler).event {
                Play | Playing | Pause | Ended | Timeupdate | Durationchange => Err(EVENT.into()),
                _ => Ok(()),
            };
            refusals.check(AdmissionSite::Handler(id, handler), result);
        }
    }
    refusals.finish()
}

/// Whether the player of a video reads this binding. The checks of every element have the others.
pub(super) fn takes(plan: &Plan, row: &NodesRow, binding: &BindingsRow) -> bool {
    use PropId::*;
    let read = [
        Src,
        Paused,
        Autoplay,
        Loop,
        Muted,
        Volume,
        CurrentTime,
        StartTime,
        EndTime,
        Playsinline,
        Controls,
    ];
    node(plan, row) && read.iter().any(|&prop| binding.is_prop(prop))
}

fn window(app: &App, plan: &Plan) -> bool {
    let provider = app.provider(plan);
    let own = match &app.payload {
        None => true,
        #[cfg(feature = "facts")]
        Some(super::Payload::Facts(_)) => true,
        #[cfg(feature = "script")]
        Some(super::Payload::Script(_) | super::Payload::Documents(..)) => true,
        #[cfg(feature = "queries")]
        Some(super::Payload::Queries(_)) => true,
        Some(_) => false,
    };
    own && app.world.is_none() && app.regions.is_none() && !provider.collection()
}
