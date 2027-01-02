//! Chains of derives in a component that are longer than a value can nest.
use super::*;

/// `links` derives `d0` and on, each of which reads the one before it as `link` writes it.
fn chain(links: usize, first: &str, reverse: bool, link: impl Fn(&str) -> String) -> String {
    let mut lines: Vec<String> = (0..links)
        .map(|i| match i {
            0 => format!("  derive d0 = {first}\n"),
            _ => format!("  derive d{i} = {}\n", link(&format!("d{}", i - 1))),
        })
        .collect();
    if reverse {
        lines.reverse();
    }
    lines.concat()
}

/// `uses` calls of a child that holds `chain` and shows `shown`.
fn app(chain: &str, uses: usize, shown: &str, members: &str) -> String {
    let calls: String = (0..uses)
        .map(|i| format!("      Child(n=m * 10 + {i}, id=\"c{i}\")\n"))
        .collect();
    format!(
        "component App:\n  state m: number = 1\n  state on: bool = false\n  action more:\n    m = m + 1\n  view:\n    column:\n      button \"More\" press=more testId=\"more\"\n{calls}\ncomponent Child(n: number, id: string):\n{chain}{members}  view:\n    column:\n{shown}"
    )
}

/// The compiler's main thread has room for these depths; a test thread has 2 MiB.
fn on_small_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap()
}

fn boot(plan: exact_plan::Plan) -> Runner<Empty> {
    Runner::boot(
        plan,
        Empty,
        Kernel::with_monospace(),
        Default::default(),
        "/",
    )
    .unwrap()
}

fn press(runner: &mut Runner<Empty>, id: &str) {
    let key = runner.kernel().find_by_test_id(id)[0];
    let view = runner.kernel().node_by_key(key).unwrap().id;
    runner.dispatch(view, Event::Press).unwrap();
}

fn text(runner: &Runner<Empty>, id: &str) -> String {
    let key = runner.kernel().find_by_test_id(id)[0];
    let node = runner.kernel().node_by_key(key).unwrap();
    node.props.str(PropId::Text).unwrap().to_owned()
}

fn trapped(runner: &Runner<Empty>) -> bool {
    runner.journal().any(|line| line.contains("trapped"))
}

/// Each form of a chain, with the value at its end for a prop of `n` and a number of links.
type Form = (
    &'static str,
    fn(&str) -> String,
    &'static str,
    fn(usize, usize) -> usize,
);
const FORMS: [Form; 4] = [
    ("n + 1", |d| format!("{d} + 1"), "", |n, links| n + links),
    (
        "n + 1",
        |d| format!("{d} + {d} - {d} + 1"),
        "",
        |n, links| n + links,
    ),
    (
        "n + 1",
        |d| format!("n > 0 ? {d} + 1 : 0"),
        "",
        |n, links| n + links,
    ),
    (
        "n > 0 ? some(n) : none",
        |d| format!("{d} == none ? none : some(({d} ?? 0) + 1)"),
        " ?? 0",
        |n, links| n + links - 1,
    ),
];

#[test]
fn a_long_chain_in_a_component_shows_the_value_of_each_instance() {
    for links in [30, 200, 1_000] {
        for (form, (first, link, end, value)) in FORMS.into_iter().enumerate() {
            for reverse in [false, true] {
                on_small_stack(move || {
                    let last = format!("d{}{end}", links - 1);
                    let shown = format!(
                        "      text `${{{last}}}` testId=id\n      box width=({last}) height=4\n"
                    );
                    let plan =
                        contract::compile(&app(&chain(links, first, reverse, link), 2, &shown, ""))
                            .unwrap_or_else(|e| panic!("form {form}, {links} links: {e}"));
                    let mut runner = boot(plan);
                    for m in 1..=2 {
                        for i in 0..2 {
                            let shown = text(&runner, &format!("c{i}"));
                            let expected = value(m * 10 + i, links).to_string();
                            assert_eq!(shown, expected, "form {form}, {links} links");
                        }
                        press(&mut runner, "more");
                    }
                    assert!(!trapped(&runner), "form {form}, {links} links");
                });
            }
        }
    }
}

#[test]
fn a_long_chain_adds_the_same_rows_for_each_instance() {
    on_small_stack(|| {
        let plan = |links, uses| {
            let shown = format!(
                "      text `${{d{0}}}`\n      text `${{d{0}}}!`\n",
                links - 1
            );
            let chain = chain(links, "n + 1", false, |d| format!("{d} + 1"));
            contract::compile_inline(&app(&chain, uses, &shown, "")).unwrap()
        };
        for links in [200, 1_000] {
            let plans: Vec<_> = [2, 4, 6].map(|uses| plan(links, uses)).into();
            let grown = |size: fn(&exact_plan::Plan) -> usize| {
                let sizes: Vec<_> = plans.iter().map(size).collect();
                assert_eq!(
                    sizes[2] - sizes[1],
                    sizes[1] - sizes[0],
                    "{links}: {sizes:?}"
                );
                (sizes[1] - sizes[0]) / 2
            };
            let rows = grown(|plan| plan.derives.len());
            assert!(rows <= links / 50 + 2, "{links} links take {rows} rows");
            // Each link adds a number and a sum, once for an instance.
            let code = grown(|plan| plan.code.len());
            assert!(code <= links * 16, "{links} links take {code} bytes");
        }
    });
}

#[test]
fn a_long_chain_that_fails_runs_only_where_it_is_shown() {
    on_small_stack(|| {
        // `range` refuses a negative count.
        let chain = chain(200, "range(0 - n).length", false, |d| format!("{d} + 1"));
        let guarded = "      text (on ? `${d199}` : \"off\") testId=id\n      button \"On\" press=show testId=`${id}on`\n";
        let members = "  state on: bool = false\n  action show:\n    on = true\n";
        let plan = contract::compile(&app(&chain, 2, guarded, members)).unwrap();
        contract::check(&plan).unwrap();
        let mut runner = boot(plan);
        assert_eq!(text(&runner, "c0"), "off");
        press(&mut runner, "more");
        assert!(!trapped(&runner));
        let key = runner.kernel().find_by_test_id("c0on")[0];
        let view = runner.kernel().node_by_key(key).unwrap().id;
        let shown = runner.dispatch(view, Event::Press);
        assert!(shown.is_err() || trapped(&runner));
    });
}

#[test]
fn states_and_actions_read_the_end_of_a_long_chain() {
    on_small_stack(|| {
        let chain = chain(200, "n + 1", false, |d| format!("{d} + 1"));
        let members = "  state kept: number = 0\n  action keep:\n    kept = kept == 0 ? d199 : 0\n";
        let shown = "      text `${kept}` testId=id\n      button \"Keep\" press=keep testId=`${id}keep`\n      Held(value=d199, id=`${id}held`)\n";
        let held = "\ncomponent Held(value: number, id: string):\n  state first: number = value\n  action again:\n    first = value\n  view:\n    column:\n      button \"Again\" press=again testId=`${id}again`\n      text `${first}` testId=id\n";
        let mut runner = boot(contract::compile(&(app(&chain, 2, shown, members) + held)).unwrap());
        assert_eq!(text(&runner, "c1held"), "211");
        press(&mut runner, "more");
        assert_eq!(text(&runner, "c1held"), "211");
        press(&mut runner, "c1keep");
        press(&mut runner, "c1heldagain");
        assert_eq!(text(&runner, "c1"), "221");
        assert_eq!(text(&runner, "c1held"), "221");
        assert_eq!(text(&runner, "c0"), "0");
        assert!(!trapped(&runner));
    });
}

#[test]
fn an_action_that_could_run_a_link_it_skips_is_refused() {
    on_small_stack(|| {
        let chain = chain(200, "n + 1", false, |d| format!("n > 0 ? {d} + 1 : 0"));
        let members = "  state kept: number = 0\n  action keep:\n    kept = d199\n";
        let shown = "      button `${kept}` press=keep\n";
        let refusal = contract::compile(&app(&chain, 2, shown, members)).unwrap_err();
        assert_eq!(refusal.id, "syntax-derive-depth");
        assert!(refusal.message.contains("read it in the view"), "{refusal}");
        contract::compile(&app(&chain, 2, "      text `${d199}`\n", "")).unwrap();
    });
}

#[test]
fn a_callback_that_could_run_a_link_it_skips_is_refused() {
    on_small_stack(|| {
        // `d100` skips `d99`, whose first value fails for a negative `n`.
        let chain = chain(200, "range(n).length", false, |d| match d {
            "d99" => format!("n > 0 ? {d} + 1 : 0"),
            _ => format!("{d} + 1"),
        });
        let source = |members: &str, press: &str| {
            let held = format!("\ncomponent Held(value: number, id: string):\n  state kept: number = 7\n{members}  action keep:\n    kept = value\n  view:\n    button `${{kept}}` press={press} testId=id\n");
            app(&chain, 1, "      Held(value=d199, id=id)\n", "").replace("m * 10", "0 - m") + &held
        };
        let timer = "  task beat mount:\n    every(10, keep)\n";
        let answer = "  mutation saved as shape string then keep\n  action go:\n    send saved = save(\"a\")\n";
        for (members, press) in [(timer, "keep"), (answer, "go")] {
            let refusal = contract::compile(&source(members, press)).unwrap_err();
            assert_eq!(refusal.id, "syntax-derive-depth", "{members}");
        }
        // An event reads the prop where the view shows it, so it runs only what it needs.
        let mut runner = boot(contract::compile(&source("", "keep")).unwrap());
        press(&mut runner, "c0");
        assert!(!trapped(&runner));
    });
}

#[test]
fn an_action_reads_a_chain_whose_branches_all_read_the_link() {
    on_small_stack(|| {
        let chain = chain(200, "n", false, |d| format!("n > 15 ? {d} + 1 : {d} + 2"));
        let members = "  state kept: number = 0\n  action keep:\n    kept = d199\n";
        let shown =
            "      text `${kept}` testId=id\n      button \"Keep\" press=keep testId=`${id}keep`\n";
        let mut runner = boot(contract::compile(&app(&chain, 2, shown, members)).unwrap());
        press(&mut runner, "c0keep");
        assert_eq!(text(&runner, "c0"), (10 + 199 * 2).to_string());
        press(&mut runner, "more");
        press(&mut runner, "c1keep");
        assert_eq!(text(&runner, "c1"), (21 + 199).to_string());
    });
}

#[test]
fn a_chain_too_large_for_an_action_is_refused_for_its_size() {
    on_small_stack(|| {
        let chain = chain(1_000, "n + 1", false, |d| format!("{d} + {d} - {d} + 1"));
        let members = "  state kept: number = 0\n  action keep:\n    kept = d999\n";
        let shown = "      button `${kept}` press=keep\n";
        let refusal = contract::compile(&app(&chain, 2, shown, members)).unwrap_err();
        assert_eq!(refusal.id, "syntax-derive-size", "{refusal}");
        assert!(!refusal.message.contains("under a condition"), "{refusal}");
        // The same limit holds for a prop that a child's state reads.
        let held = "\ncomponent Held(value: number):\n  state kept: number = value\n  view:\n    text `${kept}`\n";
        for uses in [1, 2] {
            let source = app(&chain, uses, "      Held(value=d999)\n", "") + held;
            let refusal = contract::compile(&source).unwrap_err();
            assert_eq!(refusal.id, "syntax-derive-size", "{refusal}");
        }
    });
}

#[test]
fn a_state_that_reads_a_long_chain_many_times_holds_it_once() {
    on_small_stack(|| {
        let chain = chain(200, "n + 1", false, |d| format!("{d} + 1"));
        let plan = |reads: usize| {
            let sum = vec!["value"; reads].join(" + ");
            let held = format!("\ncomponent Held(value: number, id: string):\n  state kept: number = {sum}\n  view:\n    text `${{kept}}` testId=id\n");
            contract::compile(&(app(&chain, 1, "      Held(value=d199, id=id)\n", "") + &held))
                .unwrap()
        };
        let (once, often) = (plan(1), plan(40));
        let (once, often_code) = (once.code.len(), often.code.len());
        // The few derives after the last link are written out at each read.
        assert!(often_code < once * 5, "{once} and {often_code} bytes");
        assert_eq!(text(&boot(often), "c0"), (210 * 40).to_string());
        // Two reads in one expression, of which one is under the other.
        let held = "\ncomponent Held(a: number, b: number, id: string):\n  state kept: number = (a > 0 ? b : 0) + a\n  view:\n    text `${kept}` testId=id\n";
        let source = app(&chain, 1, "      Held(a=d199, b=d120, id=id)\n", "") + held;
        let two = contract::compile(&source).unwrap();
        assert!(
            two.code.len() < once * 3,
            "{once} and {} bytes",
            two.code.len()
        );
        assert_eq!(text(&boot(two), "c0"), (210 + 131).to_string());
    });
}

#[test]
fn a_chain_that_no_view_reads_adds_no_rows() {
    on_small_stack(|| {
        let rows = |links: usize, shown: &str, members: &str| {
            let last = format!("d{}", links - 1);
            let chain = chain(links, "n + 1", false, |d| format!("{d} + 1"));
            let (shown, members) = (shown.replace("LAST", &last), members.replace("LAST", &last));
            let held = "\ncomponent Held(value: number):\n  state first: number = value\n  view:\n    text `${first}`\n";
            let plan = contract::compile(&(app(&chain, 1, &shown, &members) + held)).unwrap();
            plan.derives.len()
        };
        let keep = "  state kept: number = 0\n  action keep:\n    kept = LAST\n";
        for (shown, members) in [
            ("      button `${kept}` press=keep\n", keep),
            ("      Held(value=LAST)\n", ""),
        ] {
            assert_eq!(
                rows(1_000, shown, members),
                rows(200, shown, members),
                "{shown}"
            );
        }
    });
}

#[test]
fn a_merged_label_runs_a_long_chain_only_where_its_text_shows() {
    on_small_stack(|| {
        // `n` starts at -1, which `range` refuses, and is 1 after a press.
        let label = |link: &dyn Fn(&str) -> String, shown: &str| {
            let chain = chain(200, "range(n).length", false, link);
            let source = app(&chain, 1, shown, "")
                .replace("m * 10 + 0", "0 - m")
                .replace("m = m + 1", "m = 0 - m")
                .replace(
                    "      Child(",
                    "      column a11y-merge=true:\n        Child(",
                );
            let mut runner = boot(contract::compile(&source).map_err(|e| e.id.to_string())?);
            let read = |runner: &Runner<Empty>| {
                let nodes = runner.kernel().tree().preorder_nodes();
                let mut labels = (nodes.into_iter())
                    .filter_map(|n| n.props.str(PropId::AccessibilityLabel).map(str::to_owned));
                labels.next().unwrap()
            };
            let before = read(&runner);
            press(&mut runner, "more");
            assert!(!trapped(&runner));
            Ok::<_, String>((before, read(&runner)))
        };
        let plus = |d: &str| format!("{d} + 1");
        let skips = |d: &str| match d {
            "d99" => format!("n > 0 ? {d} + 1 : 0"),
            _ => format!("{d} + 1"),
        };
        let arm = "      if n > 0:\n        text `${d199}`\n      else:\n        text \"none\"\n";
        let both = Ok(("none".to_owned(), "200".to_owned()));
        assert_eq!(label(&plus, arm), both);
        // The label would run `d99` where `d100` skips it.
        for shown in [arm, "      text `${d199}`\n"] {
            assert_eq!(label(&skips, shown), Err("syntax-derive-depth".to_owned()));
        }
    });
}

#[test]
fn chains_through_nested_components_stop_at_the_calls_that_can_nest() {
    let nested = |links: usize, components: usize| {
        let chain = chain(links, "n + 1", false, |d| format!("{d} + 1"));
        let mut source = app(
            &chain,
            2,
            &format!("      C1(n=d{}, id=id)\n", links - 1),
            "",
        );
        for c in 1..=components {
            let shown = match c == components {
                true => format!("    text `${{d{}}}` testId=id\n", links - 1),
                false => format!("    C{}(n=d{}, id=id)\n", c + 1, links - 1),
            };
            source += &format!("\ncomponent C{c}(n: number, id: string):\n{chain}  view:\n{shown}");
        }
        on_small_stack(move || contract::compile(&source))
    };
    let runner = boot(nested(200, 4).unwrap());
    assert_eq!(text(&runner, "c1"), (11 + 200 * 5).to_string());
    assert!(!trapped(&runner));
    let refusal = nested(1_000, 8).unwrap_err();
    assert_eq!(refusal.id, "syntax-derive-depth", "{refusal}");
}

/// A component that is compiled once, with its own derives under the prop, and the `let`s of a
/// view nest calls on top of the links that they read.
#[test]
fn lets_and_shared_components_over_long_chains_keep_to_the_calls_that_can_nest() {
    let over = |links: usize, lets: usize| {
        let chain = chain(links, "n + 1", false, |d| format!("{d} + 1"));
        let last = format!("d{}", links - 1);
        let mut shown = format!("    column:\n      let a0 = {last}\n");
        for i in 1..=lets {
            shown += &format!("      let a{i} = a{} + 1\n", i - 1);
        }
        shown += &format!("      text `${{a{lets}}}` testId=id\n");
        for leaf in ["l", "m", "o"] {
            shown += &format!("      Leaf(n=a{lets}, id=`${{id}}{leaf}`)\n");
        }
        let calls = format!("      C1(n={last}, id=id)\n");
        let mut source = app(&chain, 2, &calls, "");
        source += &format!(
            "\ncomponent C1(n: number, id: string):\n{chain}  view:\n    C2(n={last}, id=id)\n"
        );
        source += &format!("\ncomponent C2(n: number, id: string):\n{chain}  view:\n{shown}");
        source += "\ncomponent Leaf(n: number, id: string):\n  derive a = n + n\n  derive b = a + a\n  derive c = b + b\n  derive d = c + c\n  derive e = d + d\n  derive f = e + e\n  view:\n    column:\n      text `${f}` testId=id\n      text `${f} ${e} ${d} ${c} ${b} ${a}`\n      text `${e} ${d} ${c} ${b} ${a} ${f}`\n";
        on_small_stack(move || contract::compile(&source))
    };
    for (links, lets) in [(600, 0), (600, 8), (1_000, 0)] {
        let runner = boot(over(links, lets).unwrap());
        let value = 10 + links * 3 + lets;
        assert_eq!(text(&runner, "c0"), value.to_string());
        assert_eq!(text(&runner, "c0l"), (value * 64).to_string());
        assert!(!trapped(&runner));
    }
    for (links, lets) in [(600, 20), (1_000, 8), (1_150, 0)] {
        let refusal = over(links, lets).err().expect("the calls do not fit");
        assert_eq!(
            refusal.id, "syntax-derive-depth",
            "{links} links, {lets} lets"
        );
    }
}

#[test]
fn a_long_chain_counts_the_lets_above_its_component() {
    let under = |lets: usize| {
        let chain = chain(200, "n + 1", false, |d| format!("{d} + 1"));
        let mut above = String::from("    column:\n      let a0 = m\n");
        for i in 1..=lets {
            above += &format!("      let a{i} = a{} + 1\n", i - 1);
        }
        let source = app(&chain, 2, "      text `${d199}` testId=id\n", "")
            .replacen("    column:\n", &above, 1)
            .replace("m * 10", &format!("a{lets} * 10"));
        on_small_stack(move || contract::compile(&source))
    };
    let runner = boot(under(20).unwrap());
    assert_eq!(text(&runner, "c1"), "411");
    let refusal = under(70).err().expect("the calls do not fit");
    assert_eq!(refusal.id, "syntax-derive-depth", "{refusal}");
}
