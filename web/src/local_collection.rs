//! Publication of browser-local collection windows and their action writes.
use crate::{
    census::Census,
    events::Template,
    plan::Plan,
    resource::{quote, slots},
};
use exact_plan::{NodesId, Opcode};

pub(crate) fn writable<'a>(plan: &'a Plan) -> impl Iterator<Item = u32> + 'a {
    plan.slots.iter().enumerate().filter_map(|(i, s)| {
        let name = plan.str(s.name);
        (name.starts_with("#collection:") || name.starts_with("#window:") || name == "#made-key")
            .then_some(i as u32)
    })
}

pub(crate) fn row(plan: &Plan, root: usize) -> Option<String> {
    let arm = plan.node(NodesId(root as u32)).arm?;
    let code = plan.region(plan.arm(arm).region).subject;
    let op = exact_plan::bytecode::instructions(plan.code(code))
        .next()?
        .ok()?;
    if op.op != Opcode::LoadSlot {
        return None;
    }
    let id = op.args[0] as usize;
    plan.str(plan.slots[id].name)
        .starts_with("#window:")
        .then(|| format!(",collection:localWindows[{id}]"))
}

fn index(plan: &Plan, id: &str) -> Result<usize, String> {
    let missing = || format!("Missing collection state {id}");
    slots(plan)
        .binary_search(&id.parse().map_err(|_| missing())?)
        .map_err(|_| missing())
}

pub(crate) fn point(plan: &Plan, id: u32, value: &str) -> Result<String, String> {
    let slot = &plan.slots[id as usize];
    let parts = plan.str(slot.name).split(':').collect::<Vec<_>>();
    let ["#point", window, operation, pending, failure] = parts[..] else {
        return Err("Invalid collection write".into());
    };
    let op = quote(operation);
    let status = if pending.is_empty() {
        String::new()
    } else {
        format!(",{},{}", index(plan, pending)?, index(plan, failure)?)
    };
    let ty = plan
        .type_(slot.ty)
        .elem
        .ok_or("Missing collection write type")?;
    let fields = plan
        .type_(ty)
        .fields
        .iter()
        .map(|i| quote(plan.str(plan.field(i).name)))
        .collect::<Vec<_>>()
        .join(",");
    Ok(format!(
        "localPoint(localWindows[{window}],{op},{value},[{fields}]{status});"
    ))
}

pub(crate) fn wire(plan: &Plan, census: &Census, runtime: &mut String) -> Result<(), String> {
    let mut windows = Vec::new();
    for (i, s) in plan.slots.iter().enumerate() {
        let Some(name) = plan.str(s.name).strip_prefix("#window:") else {
            continue;
        };
        let parts = name.split(':').collect::<Vec<_>>();
        let [name, key, order, desc, pending, current, failure] = parts[..] else {
            return Err("Invalid collection window".into());
        };
        let ty = plan.type_(s.ty).elem.ok_or("Missing collection shape")?;
        let shape =
            crate::web_persist::record_reader(plan, ty).ok_or("Invalid collection shape")?;
        let prefix = format!("#point:{i}:");
        let stamps = plan.app_id == "com.exact.notebook"
            && name == "notes"
            && order == "updatedAt"
            && desc == "true"
            && plan.type_(ty).fields.iter().any(|id| {
                let field = plan.field(id);
                plan.str(field.name) == order
                    && plan.type_(field.ty).kind == exact_plan::TypeKind::Number
            })
            && plan
                .resources
                .iter()
                .any(|r| plan.str(r.source) == "exactTime")
            && plan
                .slots
                .iter()
                .filter_map(|s| plan.str(s.name).strip_prefix(&prefix))
                .all(|op| op.starts_with("Add:") || op.starts_with("Put:"));
        windows.push(format!(
            "{i}:{{name:{},key:{},order:{},desc:{desc},stamps:{stamps},fields:{shape}[1],\
             slot:{},pending:{},current:{},failure:{}}}",
            quote(name),
            quote(key),
            quote(order),
            index(plan, &i.to_string())?,
            index(plan, pending)?,
            index(plan, current)?,
            index(plan, failure)?
        ));
    }
    if windows.is_empty() {
        return Ok(());
    }
    runtime.after("function turn(body){", "localEdit=[];")?;

    let base = crate::commands::scheme_path(plan)?
        .map(|path| quote(&format!("{}/", path.trim_end_matches('/'))))
        .unwrap_or_else(|| "new URL('.',document.baseURI).pathname".into());
    runtime.push_str(&format!(
        "const localWindows={{{}}},localApp={},localBase={base};",
        windows.join(","),
        quote(census.app_id.as_deref().unwrap_or(""))
    ));
    runtime.push_str(include_str!("local-store.js"));
    runtime.push_str(include_str!("local-reader.js"));
    Ok(())
}

pub(crate) fn windows(plan: &Plan, script: &mut String) -> Result<(), String> {
    if writable(plan).next().is_none() {
        return Ok(());
    }
    script.after(
        "const onScroll=event=>{",
        "if(row.collection)localScroll(row.collection,node,pitch);",
    )?;
    script.before(
        "if(state.next===rows)return;",
        r#"if(row.collection){
        const {start=0,total=0}=row.collection;
        state.rail.style.minHeight=total*pitch+'px';
        state.offsetAt=i=>(start+i)*pitch;
        state.rowAt=y=>Math.max(0,Math.floor(y/pitch)-start);
        if(state.localStart!==start)state.rows=null;
        state.localStart=start;
    }"#,
    )?;
    Ok(())
}
