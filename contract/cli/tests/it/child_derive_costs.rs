use super::diagnostics::App;

const FILTER: &str = "items.filter(i => i.length > 2 && i.length < 100 && i != \"hidden\")";

fn source(reads: usize, uses: usize, root: bool, alias: bool) -> String {
    let declaration = if root {
        format!("  derive picked = {FILTER}\n")
    } else {
        String::new()
    };
    let props = if root {
        "picked: string[]"
    } else {
        "items: string[]"
    };
    let child = if root {
        String::new()
    } else {
        format!(
            "  derive picked = {}\n",
            if alias { "items" } else { FILTER }
        )
    };
    let value = if root {
        "picked".to_string()
    } else if alias {
        FILTER.to_string()
    } else {
        "items".to_string()
    };
    let argument = if root { "picked" } else { "items" };
    let calls = format!("      Child({argument}={value})\n").repeat(uses);
    let texts = "      text `${picked.length}`\n".repeat(reads);
    format!("component App\n  state items = [\"alpha\", \"b\"]\n{declaration}  view\n    column\n{calls}component Child\n  props\n    {props}\n{child}  view\n    column\n{texts}")
}

#[test]
fn component_code_costs_count_compiled_uses_and_keep_regions_with_their_component() {
    let app = App::new("component-code");
    let src = source(20, 2, false, false).replace(
        "  view\n    column\n      text",
        "  view\n    if picked.length > 0\n      text",
    );
    app.write("app.contract", &src);
    let (plan, map) = contract::compile_path_mapped(&app.0.join("app.contract")).unwrap();
    let costs = map.component_code_costs(&plan);
    assert_eq!(costs.len(), 2, "{costs:?}");
    let child = costs.iter().find(|c| c.0 == "Child").unwrap();
    assert_eq!(child.1, 2);
    assert!(
        child.2 > plan.code.len(),
        "expanded uses include shared bodies: {costs:?}"
    );
    assert_eq!(costs[0].0, "Child");
    let root = costs.iter().find(|c| c.0 == "App").unwrap();
    assert_eq!(root.1, 1);
    let output = app.run(&["app.contract"]);
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        text.contains("own plan code by component (shared bodies counted per use)")
            && text.contains("Child:")
            && text.contains("(2 instances)"),
        "{text}"
    );
}

/// Root tasks lower before the view, so derives that they share precede a child's.
#[test]
fn shared_timer_gates_leave_a_childs_code_with_the_child() {
    let gate = |from: &str| {
        let any = |name: &str, last: &str| {
            format!("(n == 1 || {name} == \"one\" || {name} == \"two\" || {name} == \"three\" || {last})")
        };
        let last = format!("n == {from}");
        format!("{} && {}", any("a", &last), any("b", &last))
    };
    let compile = |second: &str| {
        let child = source(20, 1, false, false);
        let src = child.replacen(
            "  view\n",
            &format!(
                "  state a = \"\"\n  state b = \"\"\n  state n = 0\n  action tick\n    n = 9\n  task first when n < 7 && {}\n    after(100, tick)\n  task second when n < 8 && {}\n    after(200, tick)\n  view\n",
                gate("5"),
                gate(second)
            ),
            1,
        );
        let app = App::new("shared-gate-costs");
        app.write("app.contract", &src);
        contract::compile_path_mapped(&app.0.join("app.contract")).unwrap()
    };
    let child_cost = |(plan, map): &(exact_plan::Plan, contract::SourceMap)| {
        let costs = map.component_code_costs(plan);
        costs.into_iter().find(|c| c.0 == "Child").unwrap()
    };
    let shared = compile("5");
    let names: Vec<_> = (shared.0.derives.iter())
        .map(|d| shared.0.str(d.name))
        .collect();
    assert_eq!(names[..2], ["@gate:0", "@gate:1"]);
    assert!(names.len() > 2, "the child has a derive: {names:?}");
    let separate = compile("6");
    assert_eq!(child_cost(&shared), child_cost(&separate));
    let places = shared.1.declaration_places().unwrap();
    let placed: Vec<_> = (places.iter())
        .filter(|p| matches!(p.0, contract::Declaration::Derive))
        .map(|p| p.1)
        .collect();
    assert_eq!(placed, names);
}

/// `contract build` names component code for the apps, whose regions each
/// have a site. Shop's three-arm `match productRaw` is two plan regions, both
/// declared by the match; a map that recorded it once shifted every later
/// region onto the wrong owner and ran out before the plan's last region.
#[test]
fn build_names_component_code_with_a_site_for_every_region_of_each_app() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps");
    for app in ["shop", "notes", "hello"] {
        let path = root.join(app).join("app.contract");
        let (plan, map) = contract::compile_path_mapped(&path).unwrap();
        let regions = plan.regions.len();
        assert!(
            (0..regions).all(|r| map.region(r).is_some()) && map.region(regions).is_none(),
            "{app}: {regions} regions"
        );
        assert!(!map.component_code_costs(&plan).is_empty(), "{app}");
        if app == "shop" {
            let source = std::fs::read_to_string(&path).unwrap();
            let line = 1 + source
                .lines()
                .position(|l| l.trim() == "match productRaw:")
                .unwrap() as u32;
            let at_match = (0..regions)
                .filter(|r| {
                    let (file, (span, _)) = map.region(*r).unwrap();
                    file.ends_with("apps/shop/app.contract") && span.line == line
                })
                .count();
            assert_eq!(at_match, 2, "shop's three-arm match is two regions");
        }
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_contract"))
            .arg("build")
            .arg(&path)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{app}: {output:?}");
        assert!(
            text.contains("own plan code by component (shared bodies counted per use)"),
            "{app}: {text}"
        );
    }
}
