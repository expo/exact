#[test]
fn large_bodies_compare_the_full_wire_without_a_deep_slice_pattern() {
    let mut source = String::from("component App:\n  state n = 0\n  action run:\n");
    source.push_str(&"    focus(\"inbox\")\n".repeat(2000));
    source.push_str("  view:\n    button press=run:\n      text n.toString()\n");
    let plan = contract::compile(&source).unwrap();
    let mut longest: &[u8] = &[];
    plan.each_code(&mut |row| {
        if row.len as usize > longest.len() {
            longest = plan.code(row);
        }
    });
    assert!(longest.len() > 18_000);
    let links = exact_core_link::emit_appkit(&plan, false, false, true, false).unwrap();
    let guard = |bytes: &[u8]| format!("_ if wire == b\"{}\" => ", bytes.escape_ascii());
    assert!(links.contains(&guard(longest)));
    let mut changed = longest.to_vec();
    *changed.last_mut().unwrap() ^= 1;
    assert!(!links.contains(&guard(&changed)));
    assert!(!links.contains(&format!("{longest:?} =>")));
}

#[test]
fn many_bodies_share_one_sorted_index_without_approximating_the_wire() {
    use std::fmt::Write;
    let mut source = String::from("component App:\n  state n = 0\n  view:\n    column:\n");
    for i in 0..300 {
        writeln!(source, "      text (n + {i}).toString()").unwrap();
    }
    let plan = contract::compile(&source).unwrap();
    let mut bodies = std::collections::BTreeSet::new();
    plan.each_code(&mut |row| {
        if row.len > 0 {
            bodies.insert(plan.code(row));
        }
    });
    assert!(bodies.len() >= 300);
    let links = exact_core_link::emit_appkit(&plan, false, false, true, false).unwrap();
    assert!(!links.contains("match wire"));
    assert!(links.contains("exact_core_eval::indexed_body"));
    let mut rest = links.as_str();
    for body in bodies {
        let pair = format!("(b\"{}\", b\"", body.escape_ascii());
        rest = rest.split_once(&pair).expect("missing or unsorted body").1;
    }
}
