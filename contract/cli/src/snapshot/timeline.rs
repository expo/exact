//! Where an iPhone app finds the values of its placed widgets (LLP 1126.000 D8).
use super::{refusal, Declaration, Entry, PROPS_SLOT};
use crate::CompileError;
use contract_syntax::Span;
use exact_plan::{bytecode::instructions_of, Code, Opcode, Plan, TypeKind, TypesId};
use std::collections::{BTreeMap, BTreeSet};

/// The value of the root component that `refresh` names.
#[derive(Debug, PartialEq, Eq)]
pub struct Timeline {
    /// The widget's kind.
    pub kind: String,
    /// The name of the `derive`, `state` or `resource`.
    pub value: String,
    /// The resources that the value reads. It is complete once each has an answer.
    pub resources: Vec<String>,
}

fn reads(plan: &Plan, code: Code, resources: &mut BTreeSet<usize>, derives: &mut BTreeSet<u32>) {
    for inst in instructions_of(plan.code_at(code)).flatten() {
        let index = inst.args[0] as u32;
        match inst.op {
            Opcode::LoadResource => {
                resources.insert(index as usize);
            }
            Opcode::LoadDerive if derives.insert(index) => {
                reads(plan, plan.derives[index as usize].body, resources, derives);
            }
            _ => {}
        }
    }
}

/// The type of the root value `name`, and the resources that it reads.
fn root_value(plan: &Plan, name: &str) -> Option<(TypesId, BTreeSet<usize>)> {
    let mut resources = BTreeSet::new();
    let named = |row: exact_plan::StrId| plan.str(row) == name;
    let derives = &mut plan.derives.iter().filter(|row| row.owner.is_none());
    if let Some(row) = derives.find(|row| named(row.name)) {
        reads(plan, row.body, &mut resources, &mut BTreeSet::new());
        return Some((row.ty, resources));
    }
    let slots = &mut plan.slots.iter().filter(|row| row.owner.is_none());
    if let Some(row) = slots.find(|row| named(row.name)) {
        return Some((row.ty, resources));
    }
    let index = plan.resources.iter().position(|row| named(row.name))?;
    resources.insert(index);
    Some((plan.resources[index].ty, resources))
}

/// Whether the app itself has the value `name`, so that no function answers it.
pub(super) fn is_value(plan: &Plan, name: &str) -> bool {
    root_value(plan, name).is_some()
}

fn props(plan: &Plan, ty: TypesId) -> Option<TypesId> {
    let entry = plan.type_(plan.type_(ty).elem?);
    let field = |name: &str| {
        let mut fields = entry.fields.iter().map(|id| plan.field(id));
        fields.find(|field| plan.str(field.name) == name)
    };
    let shaped = plan.type_(ty).kind == TypeKind::List && entry.kind == TypeKind::Record;
    let dated = plan.type_(field("date")?.ty).kind == TypeKind::Number;
    (shaped && dated && entry.fields.iter().count() == 2).then_some(field("props")?.ty)
}

/// The timelines of the widgets whose `refresh` names a value of the root component.
pub fn timelines(
    entries: &BTreeMap<String, Entry>,
    plan: &Plan,
) -> Result<Vec<Timeline>, Vec<CompileError>> {
    let mut found = Vec::new();
    let mut errors = Vec::new();
    for (kind, entry) in entries {
        let Declaration::Widget(widget) = &entry.declaration else {
            continue;
        };
        let Some((ty, resources)) = root_value(plan, &widget.refresh) else {
            continue;
        };
        let slots = &mut entry.plan.slots.iter();
        let own = slots.find(|slot| entry.plan.str(slot.name) == PROPS_SLOT);
        let own = own.expect("a widget has its props").ty;
        let shape = |plan: &Plan, ty| exact_plan_observe::record_shape(plan, ty);
        if props(plan, ty).and_then(|ty| shape(plan, ty)) == shape(&entry.plan, own) {
            found.push(Timeline {
                kind: kind.clone(),
                value: widget.refresh.clone(),
                resources: resources
                    .into_iter()
                    .map(|index| plan.str(plan.resources[index].name).to_owned())
                    .collect(),
            });
        } else {
            let (value, props) = (&widget.refresh, &widget.props);
            let message = format!("widget {kind}: `refresh` names `{value}` of the root component; give it the type `{{ date: number, props: {props} }}[]`, with the date in Unix milliseconds");
            errors.push(refusal("snapshot-refresh", message, Span::default()));
        }
    }
    if errors.is_empty() {
        Ok(found)
    } else {
        Err(errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_names_the_resources_that_it_reads_through_others() {
        let source = "type Props = { title: string }\ntype Entry = { date: number, props: Props }\ntype Time = { epochAtZero: number }\ncomponent App\n  resource zone = exactTime() as shape Time\n  resource other = exactTime() as shape Time\n  state title = \"Tea\"\n  derive hour = zone.epochAtZero + 1\n  derive next = [Entry(date=hour, props=Props(title=title))]\n  view\n    text \"{hour} {other.epochAtZero}\"\ncomponent Card\n  props\n    title: string\n  view\n    text title\n";
        let manifest = serde_json::json!({
            "app": {"id": "example.card", "name": "Card"},
            "widgets": [{"kind": "card", "families": ["systemSmall"], "component": "Card",
                "props": "Props", "refresh": "next", "preview": {"title": "Card"}}]
        });
        let files = [
            ("app.contract", source),
            ("app.json", &manifest.to_string()),
        ];
        let app = crate::watch::tests::App::new(&files);
        let entries = super::super::entries(&app.0).unwrap();
        let plan = crate::compile_path(&app.0.join("app.contract")).unwrap();
        let expected = Timeline {
            kind: "card".into(),
            value: "next".into(),
            resources: vec!["zone".into()],
        };
        assert_eq!(timelines(&entries, &plan).unwrap(), [expected]);
        // The app answers it, so neither the bake nor `app.ts` needs a function.
        let declared = super::super::source_plan(&entries, &plan).unwrap();
        assert!(!declared
            .sources
            .iter()
            .any(|s| declared.str(s.name) == "next"));
        super::super::bake_app(&entries, plan, (), ()).unwrap();
    }
}
