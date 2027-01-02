//! The scripts that read the published addresses of pictures and media.

use super::*;

pub(crate) fn image_runtime(plan: &Plan) -> String {
    let blob = plan.facts.modules.enabled() || plan.has_pictures();
    asset_runtime(
        plan,
        crate::sanitize::image_runtime_js,
        "$imageAssets",
        blob,
    )
}

pub(crate) fn media_runtime(plan: &Plan) -> String {
    let blob = plan.facts.modules.enabled();
    asset_runtime(
        plan,
        crate::sanitize::media_runtime_js,
        "$mediaAssets",
        blob,
    )
}

/// `blob` lets object URLs through: a web module can create them for picked files and media
/// streams, and the page for the pictures of sources.
fn asset_runtime(plan: &Plan, guard: fn(&[&str]) -> String, name: &str, blob: bool) -> String {
    let mut base = guard(pick(blob, &["blob"]));
    let picked = crate::modules::shows_picked(plan);
    if picked || (name == "$mediaAssets" && crate::modules::plays_clips(plan)) {
        base = base.replacen("(s){", "(s){s=r._picked?.get(s)??s;", 1);
    }
    if plan.facts.development {
        let what = choose(name == "$mediaAssets", "media src", "imageSource");
        let file = ". For a picked file, return path: URL.createObjectURL(file) from pickFiles";
        let needs = "needs http, https or a relative browser URL";
        let report = format!("console.warn('{what} {needs}{}',s);", pick(picked, file));
        base = base.replacen("return '';", &format!("{{{report}return '';}}"), 1);
    }
    if plan.facts.asset_urls.is_empty() {
        return base;
    }
    let urls = serde_json::to_string(&*plan.facts.asset_urls).unwrap();
    let table = crate::sanitize::escape_inline_script(&urls);
    let root = crate::embed_build::root(plan);
    let guard = base.replacen(
        "return s;}",
        &format!(
            "const p=s.replace(/^\\/?(\\.\\/)*/,''),i=p.search(/[?#]/),k=i<0?p:p.slice(0,i);return Object.hasOwn({name},k)?'{root}'+{name}[k]+(i<0?'':p.slice(i)):s;}}"
        ),
        1,
    );
    format!("const {name}={table};{guard}")
}
