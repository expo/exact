use super::*;

#[test]
fn conditional_photos_visit_each_instruction_once() {
    let compiled = contract::compile(
        r#"component App:
  state dark = false
  state v = 1
  derive photos = [
    dark ? "assets/a" : "assets/b",
    `assets/c${`${(dark ? "?v=" : "assets/b?v=")}${v}`}`,
    `assets/d${`${(dark ? "assets/a?v=" : "?v=")}${v}`}`
  ]
  view:
    column:
      for photo in photos key=photo:
        image photo alt=photo width=40 height=40
"#,
    )
    .unwrap();
    let plan = Plan::new(&compiled);
    let flow = analyze_flow(&plan, plan.derives[0].body).unwrap();
    assert_eq!(
        flow.returned.strings,
        ["assets/a", "assets/b", "assets/c", "assets/d"]
            .map(String::from)
            .into()
    );
}

#[test]
fn action_params_visit_only_their_own_handlers() {
    const N: usize = 200;
    let mut source = String::from("component App:\n  state selected = \"assets/none.svg\"\n");
    for i in 0..N {
        source += &format!("  action pick{i}(next: string):\n    selected = next\n");
    }
    source += "  view:\n    column:\n      image selected alt=\"Selected\" width=32 height=32\n";
    for i in 0..N {
        source += &format!(
            "      button press=pick{i}(\"assets/p{i}.svg\"):\n        text \"Pick {i}\"\n"
        );
    }
    let compiled = contract::compile(&source).unwrap();
    let plan = Plan::new(&compiled);
    let seed = plan
        .view_nodes()
        .flat_map(|(_, node)| node.bindings.iter())
        .map(|bid| plan.binding(bid))
        .find(|b| b.kind == BindingKind::Prop && b.id == PropId::ImageSource as u16)
        .unwrap()
        .expr;
    let mut walker = AssetWalker::new(&plan, &[(seed, None)]);
    while let Some((code, arm, use_ctx, path, case)) = walker.queue.pop() {
        if let Some(flow) = analyze_flow(&plan, code) {
            walker.follow(&flow.returned, arm, use_ctx, &path, case);
        }
    }
    let mut found = walker.out.clone();
    found.sort();
    found.dedup();
    assert_eq!(found.len(), N + 1);
    // Each action param reaches the handler that calls it, not every handler in the view.
    assert_eq!(walker.handler_visits, N);
}
