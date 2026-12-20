//! A development build's test hooks: a reader for root states, derives and
//! resources, and an interceptor for app source calls, for a browser runner
//! of `.test.contract` files. Only `build_with_test_hooks` selects them, so a
//! release or plain development build carries none of these bytes.
use crate::plan::Plan;
use exact_plan::TypeKind;

/// Lets a runner answer an app source call: `__exactSourceCall(name, args, run)`
/// returns the answer, or calls `run` for the app's own. `call` runs the app's own.
pub(crate) fn source_call(plan: &Plan, call: &str) -> String {
    if plan.facts.test_hooks.get() {
        format!("(globalThis.__exactSourceCall?globalThis.__exactSourceCall(fnName,args,()=>{call}):{call})")
    } else {
        call.to_owned()
    }
}

/// Records whether this publication carries the hooks, so the source runtime
/// wraps its calls, and returns the reader's emitter.
pub(crate) fn select<'a>(
    plan: &'a Plan,
    census: &crate::census::Census,
) -> impl Fn(&[u32], &[(usize, u32)]) -> String + 'a {
    plan.facts.test_hooks.set(census.test_hooks);
    move |reached, persisted| runtime(plan, reached, persisted)
}

/// `globalThis.__exactTest`: `read(name)` decodes a root state, derive or
/// resource to plain JSON (records as objects), `has(name)` says whether one
/// exists, `pending()` counts resources still loading, and `persistKeys` maps
/// each persisted state to its storage key, so a runner can seed it.
fn runtime(plan: &Plan, reached: &[u32], persisted: &[(usize, u32)]) -> String {
    if !plan.facts.test_hooks.get() {
        return String::new();
    }
    use crate::resource::quote;
    let types = plan
        .types
        .iter()
        .enumerate()
        .filter_map(|(id, t)| match t.kind {
            TypeKind::Record => {
                let fields = t
                    .fields
                    .iter()
                    .map(|f| {
                        let f = plan.field(f);
                        format!("[{},{}]", quote(plan.str(f.name)), f.ty.0)
                    })
                    .collect::<Vec<_>>();
                Some(format!("{id}:[0,[{}]]", fields.join(",")))
            }
            TypeKind::List => t.elem.map(|e| format!("{id}:[1,{}]", e.0)),
            TypeKind::Option => t.elem.map(|e| format!("{id}:[2,{}]", e.0)),
            _ => None,
        })
        .collect::<Vec<_>>();
    let mut values = Vec::new();
    for (i, id) in reached.iter().enumerate() {
        let s = &plan.slots[*id as usize];
        if s.owner.is_none() {
            values.push(format!("{}:[()=>s{i},{}]", quote(plan.str(s.name)), s.ty.0));
        }
    }
    let derives = plan.facts.derive_functions.borrow();
    for (id, d) in plan.derives.iter().enumerate() {
        if d.owner.is_none() && derives.contains_key(&(id as u32)) {
            values.push(format!(
                "{}:[()=>d{id}(''),{}]",
                quote(plan.str(d.name)),
                d.ty.0
            ));
        }
    }
    for (i, r) in plan.resources.iter().enumerate() {
        values.push(format!(
            "{}:[()=>resources[{i}]?.value,{}]",
            quote(plan.str(r.name)),
            r.ty.0
        ));
    }
    let prefix = crate::web_persist::persist_prefix(plan);
    let keys = persisted
        .iter()
        .map(|&(_, id)| {
            let name = plan.str(plan.slots[id as usize].name);
            format!("{}:{}", quote(name), quote(&format!("{prefix}{name}")))
        })
        .collect::<Vec<_>>();
    // A list decodes each element, an option its value, a record its fields by name.
    format!(
        "{{const T={{{}}},V={{{}}},P={{{}}};const decode=(v,t)=>{{const m=T[t];if(v==null||!m)return v;if(m[0]===2)return decode(v,m[1]);if(m[0]===1)return Array.isArray(v)?v.map(x=>decode(x,m[1])):v;return Array.isArray(v)?Object.fromEntries(m[1].map(([n,f],i)=>[n,decode(v[i],f)])):v}};globalThis.__exactTest={{read(n){{if(!Object.hasOwn(V,n))return undefined;const [get,t]=V[n];return decode(get(),t)}},has:n=>Object.hasOwn(V,n),persistKeys:P,pending:()=>typeof resources==='undefined'?0:resources.filter(r=>r?.pending).length}}}}",
        types.join(","),
        values.join(","),
        keys.join(","),
    )
}

#[cfg(test)]
#[path = "test_hooks_tests.rs"]
mod tests;
