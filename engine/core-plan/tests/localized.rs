//! `t` reads the plan's localized texts in the table the place's locale resolves to (LLP 1060).
use exact_core_data::host_facts::HostFacts;
use exact_plan::{DerivesId, Plan, SlotsId, Value};

fn plan() -> Plan {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../semantics/corpus/localized/texts.contract");
    Plan::decode(&contract::compile_path(&path).unwrap().encode()).unwrap()
}

#[test]
fn t_reads_the_base_table_then_the_place_locale_table() {
    let p = plan();
    let mut session =
        exact_core_link::boot(&p, 1, Default::default(), exact_core_plan::StyleColumn::Web)
            .unwrap();
    let first = p
        .slots
        .iter()
        .position(|s| p.str(s.name) == "first")
        .unwrap();
    let greeting = p
        .derives
        .iter()
        .position(|d| p.str(d.name) == "greeting")
        .unwrap();
    let read = |s: &exact_core_plan::Session| {
        (
            s.slot(SlotsId(first as u32)).cloned(),
            s.derive(DerivesId(greeting as u32)).cloned(),
        )
    };
    assert_eq!(
        read(&session),
        (
            Some(Value::str("No placeholders")),
            Some(Value::str("Hello, Ada!"))
        )
    );
    let fr = HostFacts {
        locale: "fr-CA".into(),
        ..HostFacts::default()
    };
    assert!(session.update_host_facts(fr).unwrap());
    assert_eq!(
        read(&session).1,
        Some(Value::str("Bonjour, Ada !")),
        "a place in fr reads fr.json"
    );
}
