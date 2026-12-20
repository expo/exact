//! Localized texts on the web (LLP 1060). The page carries the base table,
//! and every other table is its own asset, fetched when the viewer's locale
//! resolves to it. The locale slot changes only once its table is present.
use crate::{plan::Plan, resource::quote};
use exact_plan::{LocalesRow, Opcode, Stdlib};
use std::collections::BTreeMap;

const DIR: &str = "exact-texts";

/// Whether the page reads a localized text or chooses its language.
pub(crate) fn enabled(plan: &Plan) -> bool {
    *plan.facts.texts.get_or_init(|| {
        plan.locale.is_some()
            && (exact_plan_kernel_helpers::uses::chooses_locale(plan)
                || exact_plan::bytecode::instructions(&plan.code_bytes())
                    .flatten()
                    .any(|i| i.op == Opcode::Call && i.args[0] == Stdlib::T as u64))
    })
}

/// A function returning the table a language tag reads: the longest subtag
/// prefix a table is named for, compared without case, else the base
/// (`Plan::resolve_locale`).
pub(crate) fn resolver(plan: &Plan) -> String {
    let tags = plan
        .locales
        .iter()
        .map(|row| quote(plan.str(row.name)))
        .collect::<Vec<_>>()
        .join(",");
    format!("(tag=>{{const tags=[{tags}];let requested=tag.toLowerCase(),resolved;while(requested){{resolved=tags.find(tag=>tag.toLowerCase()===requested);if(resolved)break;const end=requested.lastIndexOf('-');if(end<0)break;requested=requested.slice(0,end);}}return resolved??tags[0];}})")
}

fn table(plan: &Plan, row: &LocalesRow) -> String {
    let texts = &plan.texts[row.texts.start as usize..][..row.texts.len as usize];
    let table: BTreeMap<_, _> = texts
        .iter()
        .map(|t| (plan.str(t.key), plan.str(t.text)))
        .collect();
    serde_json::to_string(&table).unwrap()
}

/// One JSON file for each table but the base.
pub(crate) fn assets(plan: &Plan, assets: &mut BTreeMap<String, Vec<u8>>) {
    if !enabled(plan) {
        return;
    }
    for row in plan.locales.iter().skip(1) {
        let name = format!("{DIR}/{}.json", plan.str(row.name));
        assets.insert(name, table(plan, row).into_bytes());
    }
}

/// `$t` and the loader. `slot` is the locale slot's index among the page's slots.
pub(crate) fn runtime(plan: &Plan, slots: &[u32]) -> String {
    let Some(slot) = plan
        .locale
        .filter(|_| enabled(plan))
        .and_then(|id| slots.iter().position(|&s| s == id.0))
    else {
        return String::new();
    };
    let base = &plan.locales[0];
    format!(
        concat!(
            "const $textsBase={base},$texts={{[$textsBase]:{table}}};",
            // The plan validated every message: only escapes and names remain.
            r"function $t(l,k,a){{const m=new Map();for(let i=0;i<a.length;i+=2)m.set(a[i],a[i+1]);return ($texts[l]?.[k]??$texts[$textsBase][k]).replace(/\\([{{}}\\])|\{{\s*\$?([A-Za-z_][\w-]*)\s*\}}/g,(raw,c,n)=>c??(m.has(n)?m.get(n):raw));}}",
            // `setLocale` keeps its choice in the browser's storage for the
            // next load, and `setLocale("")` follows the browser again.
            "const $textsResolve={resolver},$textsKey={key};let $textsWanted;",
            "function $textsChosen(){{try{{return localStorage.getItem($textsKey)||''}}catch{{return ''}}}}",
            "function setLocale(tag){{if(typeof tag!=='string'||tag!==''&&!/^[A-Za-z0-9]+(-[A-Za-z0-9]+)*$/.test(tag)||tag.length>64)throw Error('setLocale expects a BCP 47 tag or the empty string');queueMicrotask(()=>{{try{{if(tag)localStorage.setItem($textsKey,tag);else localStorage.removeItem($textsKey);}}catch{{}}$textsSelect(tag||navigator.language);}});}}",
            "function $textsSelect(tag){{const l=$textsWanted=$textsResolve(tag??($textsChosen()||navigator.language)),apply=()=>{{if($textsWanted===l&&!hidden&&s{slot}!==l)turn(()=>write({slot},l));}};",
            "if(Object.hasOwn($texts,l))apply();",
            "else fetch('/{dir}/'+encodeURIComponent(l)+'.json').then(r=>{{if(!r.ok)throw Error('HTTP '+r.status);return r.json();}}).then(t=>{{$texts[l]=t;apply();}}).catch(e=>console.error('Exact texts for '+l+' did not load',e));}}",
            // After the boot turn, which declares the turn runtime this calls.
            "queueMicrotask(()=>$textsSelect());addEventListener('languagechange',()=>$textsSelect());",
        ),
        base = quote(plan.str(base.name)),
        table = crate::sanitize::escape_inline_script(&table(plan, base)),
        resolver = resolver(plan),
        dir = DIR,
        slot = slot,
        key = quote(&format!(
            "exact:locale:{}",
            plan.facts.app_id.as_deref().unwrap_or("")
        )),
    )
}

#[cfg(test)]
#[path = "texts_tests.rs"]
mod tests;
