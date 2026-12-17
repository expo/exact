use exact_core_plan::Links;
use exact_plan::Plan;
use std::collections::BTreeSet;

/// Every admitted wire resolves to its lowered steps, and a wire outside the plan is refused
/// even when it lowers: an operand flip, a truncation, an extension or a changed final byte.
fn check(links: Links, plan: &[u8]) -> usize {
    let plan = Plan::decode(plan).unwrap();
    let mut wires = BTreeSet::new();
    plan.each_code(&mut |row| {
        if row.len > 0 {
            wires.insert(plan.code(row));
        }
    });
    let mut foreign_operands = 0;
    for wire in &wires {
        let steps = (links.body)(wire).unwrap();
        let expected = exact_core_eval::lower(wire).unwrap();
        assert_eq!(steps.len(), expected.len());
        for (step, want) in steps.iter().zip(expected) {
            assert_eq!(step.pc, want.pc);
            assert_eq!(step.operand, want.operand);
            assert!(std::ptr::fn_addr_eq(step.run, want.run));
        }
        if wire.len() > 2 {
            let mut foreign = wire.to_vec();
            foreign[1] ^= 1;
            if !wires.contains(foreign.as_slice()) && exact_core_eval::lower(&foreign).is_ok() {
                assert!((links.body)(&foreign).is_err());
                foreign_operands += 1;
            }
        }
        let mut extended = wire.to_vec();
        extended.push(0);
        let mut changed = wire.to_vec();
        *changed.last_mut().unwrap() ^= 1;
        for other in [&wire[..wire.len() - 1], &extended, &changed] {
            if !wires.contains(other) {
                assert!((links.body)(other).is_err());
            }
        }
    }
    assert!((links.body)(&[]).is_err());
    assert!(foreign_operands >= 320);
    wires.len()
}

#[test]
fn indexed_release_bodies_match_lowering_and_refuse_foreign_wires() {
    const LINKS: Links = include!(concat!(env!("OUT_DIR"), "/indexed.links.rs"));
    let source = include_str!(concat!(env!("OUT_DIR"), "/indexed.links.rs"));
    assert!(source.contains("static BODIES:"));
    assert!(!source.contains("exact_core_eval::lower"));
    let wires = check(
        LINKS,
        include_bytes!(concat!(env!("OUT_DIR"), "/indexed.plan")),
    );
    assert!(wires >= 320);
}

/// Above the step cap, the table holds only the admitted wire bytes (LLP 1172.008.002 D1).
#[test]
fn indexed_release_bodies_above_the_step_cap_lower_only_admitted_wires() {
    const LINKS: Links = include!(concat!(env!("OUT_DIR"), "/capped.links.rs"));
    let source = include_str!(concat!(env!("OUT_DIR"), "/capped.links.rs"));
    assert!(source.contains("Ok(i) => exact_core_eval::lower(BODIES[i].0),"));
    assert!(!source.contains("exact_core_eval::Step {"));
    assert!(source.contains("opcodes: |_| true,"));
    let wires = check(
        LINKS,
        include_bytes!(concat!(env!("OUT_DIR"), "/capped.plan")),
    );
    assert!(wires > 4_096);
}
