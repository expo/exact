//! The package holds one movie file. Each mounted video can also play an address
//! from a server that the app reads or that app.json grants (LLP 1042).
use super::*;
use exact_core_plan::{
    clipboard_identity::{READ_IMAGE, WRITE_IMAGE},
    native_tables,
};
use exact_grants::{origin_of, Grant, GrantSet, HttpMethod, Operation};

pub struct Videos {
    pub bundled: Option<String>,
    grants: GrantSet,
}

const SOURCE: &str = "Use an MP4 under assets/ or an HTTPS address for an MP4 or .m3u8 playlist. Grant its server with `net.fetch` in app.json or read it with a `source`.";
const START: &str = "Remove `-exact-video-start` or give the video an HTTPS .m3u8 playlist.";

fn grants(plan: &Plan, app: &App) -> GrantSet {
    let mut grants = GrantSet::none();
    for line in &app.grants {
        if line.split_whitespace().next() == Some("net.fetch") && !line.contains(['\n', '\r']) {
            if let Ok(set) = GrantSet::parse(line) {
                for grant in set.iter() {
                    if !matches!(grant, Grant::FetchMethods { methods, .. } if !methods.contains(&HttpMethod::Get))
                    {
                        grants = grants.with(grant.clone());
                    }
                }
            }
        }
    }
    for url in plan.fetches.iter().map(|f| plan.str(f.url)) {
        if exact_linux_api::read_url(url) {
            if let Ok(origin) = origin_of(url) {
                grants = grants.with(Grant::Fetch(origin));
            }
        }
    }
    grants
}

impl Videos {
    pub fn permits(&self, url: &str) -> bool {
        exact_linux_api::read_url(url)
            && !url.chars().any(char::is_control)
            && origin_of(url).is_ok_and(|origin| {
                self.grants.permits(&Operation::FetchMethod {
                    origin,
                    method: HttpMethod::Get,
                })
            })
    }

    pub fn read(plan: &Plan, app: &App) -> Result<Option<Self>, Refusal> {
        let mut videos = None;
        for (index, node) in plan.nodes.iter().enumerate() {
            if node.node_type != NodeType::Video as u8 {
                continue;
            }
            let refusal = |message: &str| Refusal {
                message: message.into(),
                sites: vec![AdmissionSite::Node(NodesId(index as u32))],
            };
            if native_tables::is_audio(plan, &node) {
                return Err(refusal(
                    "Windows does not play an `audio` in a packaged app yet.",
                ));
            }
            if videos.is_none()
                && plan
                    .modules
                    .iter()
                    .any(|m| crate::art::is_clipboard(plan, &m, &[READ_IMAGE, WRITE_IMAGE]))
            {
                return Err(refusal(
                    "Use a video without `readImage` or `writeImage` in the same Windows app.",
                ));
            }
            let all = videos.get_or_insert_with(|| Self {
                bundled: None,
                grants: grants(plan, app),
            });
            let bindings = || node.bindings.iter().map(|id| plan.binding(id));
            if let Some(poster) = bindings().find(|b| b.is_prop(PropId::Poster)) {
                if exact_linux_api::image_sources(plan, &node, &poster)
                    .is_some_and(|keys| keys.iter().any(|s| s.starts_with("symbol:")))
                {
                    return Err(refusal("Use a picture file or HTTPS address for `poster` on Windows. A symbol cannot be a video poster."));
                }
            }
            let source = bindings()
                .find(|b| b.is_prop(PropId::Src))
                .ok_or_else(|| refusal(SOURCE))?;
            let best = bindings().any(|b| b.is_prop(PropId::VideoStart));
            let names = exact_linux_api::image_sources(plan, &node, &source);
            if best
                && names
                    .as_ref()
                    .is_some_and(|all| !all.iter().any(|s| exact_linux_api::videos::stream(s)))
            {
                return Err(refusal(START));
            }
            if bindings().any(|b| native_tables::requests_playback_controls(plan, &b)) {
                return Err(refusal(
                    "Give the video your own buttons. Windows does not supply playback controls.",
                ));
            }
            let Some(names) = names else {
                if all.grants.is_empty() {
                    return Err(refusal(SOURCE));
                }
                continue;
            };
            for name in names {
                if all.permits(&name) {
                    continue;
                }
                if !name.starts_with("assets/")
                    || !exact_plan::is_portable_asset_path(&name)
                    || !name.to_ascii_lowercase().ends_with(".mp4")
                {
                    return Err(refusal(SOURCE));
                }
                if all.bundled.as_ref().is_some_and(|old| *old != name) {
                    return Err(refusal(
                        "Windows packages one MP4 file. Serve the other videos over HTTPS.",
                    ));
                }
                all.bundled = Some(name);
            }
        }
        Ok(videos)
    }
}
