//! What a shared template takes from each call (templates.rs).

fn js(src: &str) -> String {
    let plan = contract::compile(src).unwrap_or_else(|e| panic!("{src}\n{e}"));
    crate::emit::emit(&plan, false, false).unwrap().js
}

/// Each use of a component inside a row passes its shared action body the row slots it owns, which differ
/// from use to use only by where the use starts: the body adds the distance, so a use passes one number for
/// all of them (8,057 ButtonCore uses each passed some 16), and each use still writes its own slots.
#[test]
fn a_shared_body_takes_one_slot_number_for_a_use_numbered_together() {
    let pills = (0..3)
        .map(|k| format!("        Pill(start={k})\n"))
        .collect::<String>();
    let src = format!(
        "component App\n  state rows = [1]\n  view\n    column\n      for r in rows key=r\n        column\n{pills}component Pill\n  props\n    start: number\n  state a = 0\n  state b = 0\n  state c = 0\n  action bump\n    a = a + 1\n    b = b + start\n    c = a + b\n  view\n    button press=bump testId=\"p\"\n      text `${{a}} ${{b}} ${{c}}`\n"
    );
    let js = js(&src);
    let calls: Vec<&str> = (js.match_indices("=$action"))
        .map(|(i, _)| &js[i + 1..i + 1 + js[i + 1..].find(';').unwrap()])
        .collect();
    assert_eq!(calls.len(), 3, "{js}");
    let numbers: Vec<i64> = (calls.iter())
        .map(|call| {
            call[call.find('(').unwrap() + 1..call.len() - 1]
                .parse()
                .unwrap_or_else(|_| panic!("one number a use: {call}\n{js}"))
        })
        .collect();
    assert!(
        numbers[0] != numbers[1] && numbers[1] != numbers[2],
        "{numbers:?}"
    );
    assert!(
        js.contains("$r[($c0+1)]") && js.contains("$r[($c0+2)]"),
        "{js}"
    );
}

/// Three calls of one body, each passing `args` as its captured values, rendered: the shared body,
/// then each call.
fn shared(args: &[&[&str]]) -> (String, Vec<String>) {
    let mut t = super::templates::Templates::default();
    let calls: Vec<String> = (args.iter())
        .map(|a| {
            let body: String = a
                .iter()
                .enumerate()
                .map(|(i, v)| format!("x{i}=\0v:{v}\0;"))
                .collect();
            t.expression(format!("()=>{{{body}}}"))
        })
        .collect();
    let (decls, view) = t.render(calls.join("\u{1}"), false, "$f");
    (decls, view.split('\u{1}').map(str::to_owned).collect())
}

/// A column whose distance differs between calls stays a capture: every call passes both numbers.
#[test]
fn a_mismatched_distance_passes_both_numbers() {
    let (decls, calls) = shared(&[&["10", "11", "x"], &["20", "22", "x"], &["30", "31", "x"]]);
    assert!(
        calls.iter().all(|c| c.matches(',').count() >= 1),
        "{decls}\n{calls:?}"
    );
    assert!(!decls.contains("+1)") && !decls.contains("-1)"), "{decls}");
}

/// A column below its base reads `base-d`.
#[test]
fn a_negative_distance_reads_base_minus_d() {
    let (decls, calls) = shared(&[&["10", "7"], &["20", "17"], &["30", "27"]]);
    assert!(decls.contains("($c0-3)"), "{decls}");
    assert_eq!(calls, ["$f0(10)", "$f0(20)", "$f0(30)"], "{decls}");
}

/// Two integer groups numbered apart: each later column takes the first base whose distance holds, so a call
/// passes one number a group.
#[test]
fn two_integer_groups_each_pass_one_number() {
    let (decls, calls) = shared(&[
        &["10", "500", "11", "502"],
        &["20", "900", "21", "902"],
        &["30", "100", "31", "102"],
    ]);
    assert!(decls.contains("+1)") && decls.contains("+2)"), "{decls}");
    assert!(
        calls.iter().all(|c| c.matches(',').count() == 1),
        "{decls}\n{calls:?}"
    );
}

/// A getter or string capture beside slot numbers is still passed as itself.
#[test]
fn a_getter_and_a_string_beside_slot_numbers_are_passed_as_they_are() {
    let (decls, calls) = shared(&[
        &["10", "s_1", "11", "\"a\""],
        &["20", "s_2", "21", "\"b\""],
        &["30", "s_3", "31", "\"c\""],
    ]);
    assert!(decls.contains("+1)"), "{decls}");
    for (k, c) in calls.iter().enumerate() {
        assert!(
            c.contains(&format!("s_{}", k + 1)) && c.contains(['"']),
            "{c}"
        );
        assert_eq!(c.matches(',').count(), 2, "{decls}\n{c}");
    }
}

/// Arm-owned derives are packed into one frame array (`const d_L<depth>=[...]`) and a shared
/// mount reading several of them receives the frame once instead of one getter per derive
/// (expo/exact#3935).
#[test]
fn arm_owned_derives_pack_into_one_frame_and_collapse_shared_body_captures() {
    let src = "component App\n  state on = true\n  state a = 1\n  state b = 2\n  view\n    column\n      if on\n        Card(x=a, y=b)\n      else\n        Card(x=b, y=a)\ncomponent Card\n  props\n    x: number\n    y: number\n  derive s1 = x + 1\n  derive s2 = y + 2\n  derive s3 = x + y\n  derive s4 = s1 + s2\n  view\n    column\n      text `${s1} ${s2} ${s3} ${s4}`\n      text `${s1} ${s2} ${s3} ${s4}`\n";
    let js = js(src);
    assert!(
        js.contains("const d_L0=["),
        "expected packed arm derive frame:\n{js}"
    );
    assert!(
        !js.contains("const d_L0_0="),
        "individual d_L0_k declarations should be gone:\n{js}"
    );
    assert!(
        js.contains("$c1[0]()")
            && js.contains("$c1[1]()")
            && js.contains("$c1[2]()")
            && js.contains("$c1[3]()"),
        "expected shared body to index the derive frame:\n{js}"
    );
    assert!(
        js.contains("(d_L0,") || js.contains(",d_L0,") || js.contains(",d_L0)"),
        "expected call site to pass frame once:\n{js}"
    );
    assert!(
        !js.contains("[d_L0[0],d_L0[1]"),
        "expected call site not to pass individual frame elements:\n{js}"
    );
}

/// A shared body taking multiple indexed reads from the same frame binder collapses them to one
/// frame argument when indices are constant, or frame + base index when indices shift by a fixed
/// offset; a single indexed read stays ungrouped so no array is allocated.
#[test]
fn frame_collapsing_handles_const_relative_and_single_reads() {
    let pad = "/*padding-so-body-is-shared*/";
    let mut t = super::templates::Templates::mounts(0);
    t.scope_depth = 1;
    let c1 = t.expression(format!(
        "()=>{{{pad}\0R1:d_L:[0]\0()+\0R1:d_L:[1]\0()+\0R1:d_L:[2]\0()}}"
    ));
    t.scope_depth = 2;
    let c2 = t.expression(format!(
        "()=>{{{pad}\0R2:d_L:[0]\0()+\0R2:d_L:[1]\0()+\0R2:d_L:[2]\0()}}"
    ));
    let (decls, view) = t.render(format!("{c1}\u{1}{c2}"), false, "$f");
    let calls: Vec<&str> = view.split('\u{1}').collect();
    assert!(decls.contains("$c0[0]()+$c0[1]()+$c0[2]()"), "{decls}");
    assert_eq!(calls, ["$f0(d_L0)", "$f0(d_L1)"], "{decls}\n{calls:?}");

    let mut t = super::templates::Templates::mounts(0);
    t.scope_depth = 1;
    let c1 = t.expression(format!(
        "()=>{{{pad}\0R1:d_L:[2]\0()+\0R1:d_L:[3]\0()+\0R1:d_L:[5]\0()}}"
    ));
    t.scope_depth = 2;
    let c2 = t.expression(format!(
        "()=>{{{pad}\0R2:d_L:[10]\0()+\0R2:d_L:[11]\0()+\0R2:d_L:[13]\0()}}"
    ));
    let (decls, view) = t.render(format!("{c1}\u{1}{c2}"), false, "$f");
    let calls: Vec<&str> = view.split('\u{1}').collect();
    assert!(
        decls.contains("$c0[0][$c0[1]]()+$c0[0][$c0[1]+1]()+$c0[0][$c0[1]+3]()"),
        "{decls}"
    );
    assert_eq!(
        calls,
        ["$f0([d_L0,2])", "$f0([d_L1,10])"],
        "{decls}\n{calls:?}"
    );

    let mut t = super::templates::Templates::mounts(0);
    t.scope_depth = 1;
    let c1 = t.expression(format!("()=>{{{pad}\0R1:d_L:[2]\0()+1}}"));
    let c2 = t.expression(format!("()=>{{{pad}\0R1:d_L:[7]\0()+1}}"));
    let (decls, view) = t.render(format!("{c1}\u{1}{c2}"), false, "$f");
    let calls: Vec<&str> = view.split('\u{1}').collect();
    assert_eq!(
        calls,
        ["$f0(d_L0[2])", "$f0(d_L0[7])"],
        "{decls}\n{calls:?}"
    );
}

/// An inlined parent declaring a local frame binder (`LocalBinder`) and passing its elements to
/// a shared grandchild collapses them consistently with `Render::call`, and when `enclosing` is
/// true a shifted `FrameCol::Base` index is wrapped as a `\0v:...\0` operand.
#[test]
fn inlined_parent_local_binder_and_enclosing_base_index_collapse_cleanly() {
    let pad = "/*padding-so-grandchild-is-shared*/";
    let mut t = super::templates::Templates::mounts(0);
    t.scope_depth = 1;
    let gc1 = t.expression(format!(
        "()=>{{{pad}\0R1:d_L:[2]\0()+\0R1:d_L:[3]\0()+\0R1:d_L:[5]\0()}}"
    ));
    let gc2 = t.expression(format!(
        "()=>{{{pad}\0R1:d_L:[10]\0()+\0R1:d_L:[11]\0()+\0R1:d_L:[13]\0()}}"
    ));
    t.scope_depth = 0;
    let parent = t.mount(
        "p",
        format!("const \0D1:d_L:\0=[];{gc1};{gc2};"),
        Some("p"),
        None,
    );
    let (decls, view) = t.render(parent, true, "$f");
    assert!(
        decls.contains("$c0[0][$c0[1]]()+$c0[0][$c0[1]+1]()+$c0[0][$c0[1]+3]()"),
        "grandchild should collapse shifted LocalBinder frame elements:\n{decls}"
    );
    assert!(
        view.contains("[\0R1:d_L:\0,\0v:2\0]") && view.contains("[\0R1:d_L:\0,\0v:10\0]"),
        "enclosing mode must wrap shifted base indices as \\0v:<idx>\\0:\n{view:?}"
    );
}
