//! Opt-in `localStorage` repeat-visit hydration for declared `keep` resources (`LLP 1240.006` D3).
//!
//! Emits zero bytes on non-`keep`, `--embed`, `--fragment`, or account-server publications (`P9`, `P13`),
//! verifies raw JSON through `row.decode(JSON.parse(raw))` fail-closed, hashes full canonical request
//! payloads with a synchronous 128-bit `Math.imul` digest (never truncating GraphQL bodies), scrubs
//! `Cache-Control: no-store` and `Vary: *` entries, and bounds storage at `256 KiB` per entry and
//! `512 KiB` total across `exact:kept:v1:*` with stale-plan and oldest-entry eviction.
use crate::active::access;
use crate::control_emission::pick;
use crate::events::Template;
use crate::{census::Census, plan::Plan};
use exact_plan::Opcode;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

/// Indices of root declared-source resources eligible for browser `localStorage` `keep` hydration.
/// Strictly excludes embed, fragment, auth, per-item `each`, transient, secret-header, cookie or
/// non-declared-source resources.
pub(crate) fn eligible_indices(plan: &Plan, census: &Census) -> Vec<usize> {
    if census.embed.is_some()
        || census.fragment.is_some()
        || crate::admission::auth::declared(plan)
        || plan.facts.cold_region.is_some()
    {
        return Vec::new();
    }
    let settings = census.settings.as_ref();
    let windows = settings.map_or_else(BTreeSet::new, |s| s.window_slots(plan));
    // A tab ends with what only it knows, and so does an answer that was asked with it.
    let ends = |i: usize| {
        let row = &plan.resources[i];
        let mut asks = row.args.iter().chain(row.gate.iter());
        asks.any(|id| !access(plan, plan.arg(id).expr, Opcode::LoadSlot).is_disjoint(&windows))
    };
    let rows = 0..plan.resources.len();
    rows.filter(|&i| stored(plan, i) && !ends(i)).collect()
}

fn stored(plan: &Plan, index: usize) -> bool {
    let row = &plan.resources[index];
    if !row.keep || row.transient || row.placeholder.is_some() || !row.each.is_empty() {
        return false;
    }
    if crate::resource::sources::bypasses_request(plan, row) {
        return false;
    }
    let Some(fetch) = plan.fetch_named(plan.str(row.source)) else {
        return false;
    };
    // The key covers each header as it is sent, so a request with another token never matches.
    !plan
        .fetch_parts(fetch.headers)
        .any(|(k, v)| v.contains("{secret:") || k.eq_ignore_ascii_case("cookie"))
}

/// Stable 12-hex prefix identifying this plan's resource/shape layout for `exact:kept:v1:<digest>:`.
pub(crate) fn plan_digest12(plan: &Plan) -> String {
    let mut h = Sha256::new();
    h.update(b"exact-web-kept-v1\0");
    h.update(plan.encode());
    format!("{:x}", h.finalize())[..12].to_owned()
}

/// Select the scalar reply and its request gate on the transaction template.
/// Pages and reads with context share the same gate for keyed and ordinary requests.
pub(crate) fn template(plan: &Plan, mut turn: String) -> Result<String, String> {
    use crate::active::events::replace_once;
    if crate::resource::sources::tracks_inputs(plan) {
        let active = "row.active={resource:index,request,forced:refresh};";
        turn.after(active, "keptHydrate(row.family??index,row,request);")?;
    } else if crate::resource::sources::keyed(plan) {
        turn.patch(
            "row.active=enabled?{resource:index,request:f.request(args),forced:force}:null;",
            "const req=enabled?f.request(args):null;row.active=enabled?{resource:index,request:req,forced:force}:null;if(req)keptHydrate(family,row,req);",
        )?;
    }
    // Also for a reply that no turn sees: a held ask can meet the refusal alone. With the tag of
    // the answer on screen, that answer still holds, whatever the headers say.
    let live = crate::live_reads::enabled(plan);
    let same = pick(
        live,
        "&&!(reply.etag&&(f=>f?.entry===entry&&f.tag)(feeds.get(entry.resource))===reply.etag)",
    );
    let heard = format!("if(entry.mutation===undefined{same})keptHeard(resources[entry.resource].family??entry.resource,entry.request,reply);");
    turn.before("const apply=answer=>", &heard)?;
    if live {
        // The headers that let a server hold an ask are not part of the key.
        let ask = "if(f.held)request={...request,headers:";
        let noted = "keptNote(request);if(f.held)request={...request,plain:request,headers:";
        turn.patch(ask, noted)?;
    }
    replace_once(
        &turn,
        "if(success)row.value=answer.value;",
        "if(success){row.value=answer.value;keptPersist(row.family??entry.resource,entry.request,reply);}else if(reply.status===401||reply.status===403)keptRefuse(row.family??entry.resource,row);",
    )
}

/// Compact `localStorage` `keep` runtime injected ONLY when `eligible_indices` is non-empty (`P9`).
/// Exposes:
/// - Only a cold patch calls `keptHasAny()` to decide whether to paint before the first turn.
/// - `keptNote(req)` notes when a request was asked, and the last `reset` that this tab made or
///   started from. After a `reset` in another tab, this one can still hold the person who left, so
///   it stores nothing until it is loaded again.
/// - `keptHydrate(index, row, req)` — synchronously hydrates `row.value` via `row.decode(JSON.parse(b))`
/// - `keptHeard(index, req, reply)` — deletes the stored answer on `no-store` and `Vary: *`, and all
///   of them on 401 and 403: a refused request can close the `when` of another, which then never
///   hears for itself that the person is out.
/// - `keptRefuse(index, row)` — after a 401 or 403 shows the first value again, which `keptHydrate`
///   noted in `_kh`.
/// - `keptPersist(index, req, reply)` — writes raw JSON under 256 KiB entry / 512 KiB total cap with
///   stale-plan and oldest-entry eviction.
/// - `keptPut(index, req, body)` replaces the entry of the request, and those that the resource has
///   under other headers, such as an earlier token. An answer to an earlier ask never replaces one
///   to a later ask, also in another tab. So a deleted answer leaves the time of its ask.
/// - `keptDrop()` removes every stored answer after a `reset`, which ends a person's use of the app.
pub(crate) fn runtime(plan: &Plan, indices: &[usize], cold_patch: bool) -> String {
    const KEPT_ONE: usize = 256 * 1024;
    const KEPT_MAX: usize = 512 * 1024;
    let digest = plan_digest12(plan);
    let scan = pick(cold_patch, "function keptHasAny(){try{const s=globalThis.localStorage;if(!s)return false;for(let i=0;i<s.length;i++)if(s.key(i)?.startsWith(KEPT_PRE))return true;}catch{}return false;}");
    let resets = plan.facts.route_options.fresh.is_some();
    let drop = pick(resets, "const keptOwn={};function keptDrop(){keptOwn.g=routeAuthGen;try{const s=globalThis.localStorage;for(let j=s.length;j--;){const k=s.key(j);if(k?.startsWith('exact:kept:v1:'))s.removeItem(k);}}catch{}}");
    let own = pick(resets, ",g:+(routeFenceNext||(keptOwn.g??=routeAuthGen))");
    let late = pick(resets, "if(ask.g<routeAfRead()?.g)return;");
    let old = pick(resets, "&&!(env.g<routeAfRead()?.g)");
    // A Set initializer would keep the storage prefix in every route module.
    let (ids, skip) = if indices.len() == plan.resources.len() {
        (String::new(), "")
    } else {
        let set = crate::resource::comma(indices.iter());
        (format!(",KEPT_IDS=new Set([{set}])"), "!KEPT_IDS.has(i)||")
    };
    format!(
        r#"const KEPT_PRE='exact:kept:v1:{digest}:'{ids};
function keptHash(s){{let a=0x243f6a88,b=0x85a308d3,c=0x13198a2e,d=0x03707344;for(let i=0;i<s.length;i++){{const x=s.charCodeAt(i);a=Math.imul(a^x,0x9e3779b1);b=Math.imul(b^(x+1),0x85ebca6b);c=Math.imul(c^(x+2),0xc2b2ae35);d=Math.imul(d^(x+3),0x27d4eb2f);a^=b>>>13;b^=c>>>15;c^=d>>>11;d^=a>>>16;}}return [a,b,c,d].map(v=>(v>>>0).toString(16).padStart(8,'0')).join('');}}
const keptAsked=new WeakMap();
function keptNote(req){{keptAsked.set(req.plain||req,{{t:Date.now(){own}}});}}
function keptKey(i,req){{const h=(req.headers||[]).map(([k,v])=>[String(k).toLowerCase(),String(v)]).sort((x,y)=>x[0]<y[0]?-1:x[0]>y[0]?1:x[1]<y[1]?-1:x[1]>y[1]?1:0);return KEPT_PRE+i+':'+keptHash(JSON.stringify(h))+':'+keptHash(JSON.stringify([req.method,req.url,req.body||'']));}}
{scan}{drop}
function keptForbids(reply){{return /(^|,)\s*no-store\s*(,|$)/i.test(reply.cc)||/(^|,)\s*\*\s*(,|$)/.test(reply.vary);}}
function keptHydrate(i,row,req){{keptNote(req);if({skip}row._kh)return;row._kh=[row.value];try{{const raw=globalThis.localStorage?.getItem(keptKey(i,req));const env=raw&&JSON.parse(raw);if(typeof env?.b==='string'{old})row.value=row.decode(JSON.parse(env.b));}}catch{{}}}}
function keptHeard(i,req,reply){{const n=reply.status;if({skip}!n)return;if(n===401||n===403)keptEnd(i,req.plain||req);else if(n>=200&&n<300&&keptForbids(reply))keptPut(i,req);}}
function keptTime(s,k){{try{{const {{t}}=JSON.parse(s.getItem(k));return t<=Date.now()?t:0;}}catch{{return 0;}}}}
function keptEnd(i,req){{try{{const s=globalThis.localStorage,ask=keptAsked.get(req);{late}const all=[keptKey(i,req)];for(let j=s.length;j--;)if(s.key(j)?.startsWith('exact:kept:v1:'))all.push(s.key(j));for(const k of all)if(keptTime(s,k)<=ask.t)s.setItem(k,JSON.stringify(ask));}}catch{{}}}}
function keptRefuse(i,row){{if({skip}!row._kh)return;row.value=row._kh[0];row.answered=null;}}
function keptPersist(i,req,reply){{if({skip}typeof reply?.body!=='string'||keptForbids(reply))return;keptPut(i,req,reply.body.length>{KEPT_ONE}?undefined:reply.body);}}
function keptPut(i,req,b){{try{{req=req.plain||req;const s=globalThis.localStorage,ask=keptAsked.get(req);if(!ask)return;{late}const k=keptKey(i,req),val=JSON.stringify({{...ask,b}}),items=[],gone=[];let total=val.length;for(let j=s.length;j--;){{const x=s.key(j);if(!x?.startsWith('exact:kept:v1:'))continue;if(!x.startsWith(KEPT_PRE)){{s.removeItem(x);continue;}}const t=keptTime(s,x);if(x===k||x.startsWith(KEPT_PRE+i+':')&&!x.startsWith(k.slice(0,-32))){{if(t>ask.t)return;gone.push(x);}}else{{const n=s.getItem(x).length;items.push([x,t,n]);total+=n;}}}}for(const x of gone)s.removeItem(x);if(total>{KEPT_MAX}){{items.sort((a,b)=>a[1]-b[1]);for(const [x,,len]of items){{if(total<={KEPT_MAX})break;s.removeItem(x);total-=len;}}}}if(total<={KEPT_MAX})s.setItem(k,val);}}catch{{}}}}"#,
    )
}

#[cfg(test)]
#[path = "web_keep_tests.rs"]
mod tests;
