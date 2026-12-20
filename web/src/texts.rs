//! Localized texts on the web (LLP 1060). The page carries the base table,
//! and every other table is its own asset, fetched when the viewer's locale
//! resolves to it. The locale slot changes only once its table is present.
use crate::{plan::Plan, resource::quote};
use exact_plan::{LocalesRow, Opcode, Stdlib};
use std::collections::BTreeMap;

const DIR: &str = "exact-texts";

/// Whether the page reads a localized text. A picker alone needs no tables.
pub(crate) fn enabled(plan: &Plan) -> bool {
    *plan.facts.texts.get_or_init(|| {
        plan.locale.is_some()
            && exact_plan::bytecode::instructions(&plan.code_bytes())
                .flatten()
                .any(|i| i.op == Opcode::Call && i.args[0] == Stdlib::T as u64)
    })
}

/// Match Plan::resolve_locale for the page and for clock-only documents.
pub(crate) fn lookup(plan: &Plan) -> String {
    let language = if crate::commands::selected(plan).locale {
        "($textsChoice||navigator.language)"
    } else {
        "navigator.language"
    };
    let tags = plan
        .locales
        .iter()
        .map(|row| quote(plan.str(row.name)))
        .collect::<Vec<_>>()
        .join(",");
    format!("const tags=[{tags}];let requested={language}.toLowerCase(),resolved;while(requested){{resolved=tags.find(tag=>tag.toLowerCase()===requested);if(resolved)break;const end=requested.lastIndexOf('-');if(end<0)break;requested=requested.slice(0,end);}}")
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

pub(crate) fn slot(plan: &Plan) -> Option<usize> {
    let id = plan.locale.filter(|_| enabled(plan))?;
    crate::resource::slots(plan).iter().position(|&s| s == id.0)
}

pub(crate) fn live_clock(plan: &Plan) -> bool {
    slot(plan).is_some() && crate::wall_time::reads(plan).contains("resolvedLocale")
}

pub(crate) fn runtime(plan: &Plan, app_id: Option<&str>) -> Result<String, String> {
    let slot = slot(plan);
    let chooses = crate::commands::selected(plan).locale;
    let mut js = String::new();
    if chooses {
        let id = app_id
            .filter(|s| !s.is_empty())
            .ok_or("setLocale needs app.id in app.json")?;
        let key = quote(&format!("exact:locale:{id}"));
        let select = if slot.is_some() {
            "$textsSelect();"
        } else if crate::wall_time::reads(plan).contains("resolvedLocale") {
            "platformSample();"
        } else {
            ""
        };
        // Validate inside the action. Only an accepted turn releases browser commands.
        js.push_str(&format!(
            concat!(
                "const $textsKey={key};let $textsChoice;",
                "try{{$textsChoice=localStorage.getItem($textsKey)}}catch(e){{console.warn('Cannot read the language preference',e)}}",
                "function setLocale(tag){{if(typeof tag!=='string'||tag.length>64||tag!==''&&!/^[A-Za-z0-9]+(-[A-Za-z0-9]+)*$/.test(tag))throw Error('setLocale expects a BCP 47 tag or the empty string');browserCommands.push([$textsKeep,tag]);}}",
                "function $textsKeep(tag){{$textsChoice=tag;try{{if(tag)localStorage.setItem($textsKey,tag);else localStorage.removeItem($textsKey)}}catch(e){{console.warn('Cannot save the language preference',e)}}{select}}}",
            ),
            key = key,
            select = select,
        ));
    }
    let Some(slot) = slot else { return Ok(js) };
    let base = &plan.locales[0];
    let refresh = if live_clock(plan) {
        plan.resources
            .iter()
            .enumerate()
            .filter(|(_, row)| plan.str(row.source) == crate::wall_time::SOURCE)
            .map(|(i, _)| format!("forced.add({i});"))
            .collect::<String>()
    } else {
        String::new()
    };
    js.push_str(&format!(
        concat!(
            "const $textsBase={base},$texts={{[$textsBase]:{table}}};",
            r"function $t(l,k,a){{const m=new Map();for(let i=0;i<a.length;i+=2)m.set(a[i],a[i+1]);return ($texts[l]?.[k]??$texts[$textsBase][k]).replace(/\\([{{}}\\])|\{{\s*\$?([A-Za-z_][\w-]*)\s*\}}/g,(raw,c,n)=>c??(m.has(n)?m.get(n):raw));}}",
            "const $textsPending=new Set();let $textsWanted;",
            "async function $textsSelect(){{if(hidden||!r.isConnected)return;{lookup}const l=$textsWanted=resolved??tags[0];",
            "if(!Object.hasOwn($texts,l)){{if($textsPending.has(l))return;$textsPending.add(l);",
            "try{{const response=await fetch('/{dir}/'+encodeURIComponent(l)+'.json');if(!response.ok)throw Error('HTTP '+response.status);$texts[l]=await response.json()}}",
            "catch(e){{console.error('Exact texts for '+l+' did not load',e);return}}finally{{$textsPending.delete(l)}}}}",
            "if($textsWanted!==l||hidden||!r.isConnected)return;",
            "if(s{slot}!==l&&turn(()=>{{write({slot},l);{refresh}}})!=='Accepted')return;",
            "if(r===document.body&&document.documentElement.lang!==l)document.documentElement.lang=l;}}",
            "queueMicrotask($textsSelect);addEventListener('languagechange',$textsSelect);",
        ),
        base = quote(plan.str(base.name)),
        table = crate::sanitize::escape_inline_script(&table(plan, base)),
        lookup = lookup(plan),
        dir = DIR,
        slot = slot,
        refresh = refresh,
    ));
    Ok(js)
}

#[cfg(test)]
#[path = "texts_tests.rs"]
mod tests;
