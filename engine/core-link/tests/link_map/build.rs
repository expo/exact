//! Builds the measured products and reads their maps.
use super::*;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

/// The maps of this run by example and plan. Another plan rebuilds the crates that read its
/// links, and several tests read one product.
static MAPS: Mutex<BTreeMap<(String, Vec<u8>), Arc<Map>>> = Mutex::new(BTreeMap::new());

/// Link one fixture product for its plan with a link map, run it and read the map. A seed
/// (`seed_state_clips`) is built for the plan of the product that it changes.
pub(super) fn product(example: &str, plan: &[u8]) -> Arc<Map> {
    let fixture = example.split('_').nth(1).unwrap();
    let links = PRODUCTS.iter().find(|p| p.name == fixture).unwrap().links;
    let path = link_directory().join(format!("{fixture}.rs"));
    write_changed(&path, links.as_bytes());
    selected_product(example, &path, plan)
}

/// Link one engine product for its plan. The build script of `exact-core-products` compiles
/// the plan and writes its links.
pub(super) fn engine_product(example: &str) -> Arc<Map> {
    let (name, variant) = match example {
        "adapter_colour" => ("colour", "links"),
        "adapter_list" => ("list", "links"),
        "adapter_opacity" => ("opacity-only", "links"),
        "adapter_route" => ("route", "links"),
        "adapter_named" => ("named", "with"),
        "adapter_block_option" => ("block-option", "with"),
        "adapter_bound_scroll" => ("bound-overflow", "with"),
        _ => ("hello", "links"),
    };
    let generated = generated_products();
    let plan = std::fs::read(generated.join(format!("{name}.plan"))).unwrap();
    let dir = link_directory().join("engine");
    std::fs::create_dir_all(&dir).unwrap();
    write_changed(&dir.join(format!("{name}.plan")), &plan);
    let links = dir.join(format!("{name}.{variant}.rs"));
    let source = std::fs::read(generated.join(format!("{name}.{variant}.rs"))).unwrap();
    write_changed(&links, &source);
    selected_product(example, &links, &plan)
}

/// The output directory of the build script of `exact-core-products`.
fn generated_products() -> PathBuf {
    let output = Command::new(env!("CARGO"))
        .current_dir(workspace())
        .args(["check", "--quiet", "--message-format=json"])
        .args(["-p", "exact-core-products"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .find(|row| {
            row["reason"] == "build-script-executed"
                && (row["package_id"].as_str()).is_some_and(|id| id.contains("core-products"))
        })
        .and_then(|row| row["out_dir"].as_str().map(PathBuf::from))
        .expect("Cargo did not report the generated products")
}

/// Cargo rebuilds a product when its links file is newer.
fn write_changed(path: &std::path::Path, bytes: &[u8]) {
    if std::fs::read(path).ok().as_deref() != Some(bytes) {
        std::fs::write(path, bytes).unwrap();
    }
}

/// The switches that an app's build takes from its plan. The build scripts read the rest
/// from the links.
fn plan_cfgs(plan: &exact_plan::Plan) -> Vec<&'static str> {
    let selected = [
        (true, "exact_core_product"),
        (!plan.has_timer_delays(), "exact_literal_timers"),
        (
            !exact_core_plan::needs_system_spacing(plan),
            NO_SYSTEM_SPACING,
        ),
        (
            !exact_core_plan::lists::windows_sections(plan),
            "exact_no_section_rows",
        ),
    ];
    let flags = selected.iter().filter(|(on, _)| *on);
    flags.map(|(_, name)| *name).collect()
}

const NO_SYSTEM_SPACING: &str = "exact_no_system_spacing";

/// A build with these switches in a target directory that only this set of switches uses.
/// Another set in the same directory would build every crate again.
fn cargo_with(cfgs: &[&str], package: &str) -> Command {
    let flags: Vec<_> = cfgs.iter().map(|name| format!("--cfg={name}")).collect();
    let mut cargo = Command::new(env!("CARGO"));
    cargo
        .env_remove("EXACT_CORE_LINKS")
        .env_remove("EXACT_ORIGIN_CODE")
        .env("CARGO_ENCODED_RUSTFLAGS", flags.join("\x1f"))
        .args(["rustc", "-p", package, "--target-dir"])
        .arg(link_directory().join("target").join(cfgs.join("+")));
    cargo
}

/// Build an example as an app's build does: the plan's links select the code of every crate
/// (`EXACT_CORE_LINKS`). `exact-core-cost` compiles neither the compiler nor the link
/// generator, which need every table.
///
/// The first request for a plan builds every example of that plan. A seed requested after
/// another plan's product would build the crates that read the links again.
fn selected_product(example: &str, links: &std::path::Path, plan: &[u8]) -> Arc<Map> {
    let built = |name: &str| {
        let key = (name.to_owned(), plan.to_vec());
        MAPS.lock().unwrap().get(&key).cloned()
    };
    if let Some(map) = built(example) {
        return map;
    }
    let cfgs = plan_cfgs(&exact_plan::Plan::decode(plan).unwrap());
    for name in of_one_plan(example) {
        let mut cargo = cargo_with(&cfgs, "exact-core-cost");
        cargo
            .env("EXACT_CORE_LINKS", links)
            .args(["--features", "link-map"]);
        let map = measured(cargo, &format!("cost_{name}"), plan).0;
        MAPS.lock()
            .unwrap()
            .insert((name, plan.to_vec()), Arc::new(map));
    }
    built(example).unwrap()
}

/// The example, and the product and seeds that are built for the same plan.
fn of_one_plan(example: &str) -> Vec<String> {
    // `seed_state_clips` changes `product_state`, and `seed_adapter_hello_data` changes
    // `adapter_hello`.
    fn plan_of(example: &str) -> (bool, &str) {
        let name = example.strip_prefix("seed_").unwrap_or(example);
        let adapter = name.strip_prefix("adapter_");
        let name = adapter.or(name.strip_prefix("product_")).unwrap_or(name);
        (adapter.is_some(), name.split('_').next().unwrap())
    }
    let directory = match plan_of(example).0 {
        true => "engine/core-products/examples",
        false => "engine/core-link/examples",
    };
    let files = std::fs::read_dir(workspace().join(directory)).unwrap();
    let mut names: Vec<_> = files
        .filter_map(|file| file.unwrap().file_name().into_string().ok())
        .filter_map(|file| file.strip_suffix(".rs").map(str::to_owned))
        .filter(|name| plan_of(name) == plan_of(example))
        .collect();
    names.sort();
    names
}

#[test]
fn the_examples_of_a_plan_are_built_together() {
    let style = ["product_style", "seed_style_guards", "seed_style_session"];
    assert_eq!(of_one_plan("product_style"), style);
    assert_eq!(of_one_plan("seed_style_session"), style);
    assert_eq!(of_one_plan("adapter_list"), ["adapter_list"]);
    assert!(of_one_plan("seed_adapter_hello_data").contains(&"adapter_hello".into()));
}

/// Build a host as an app's build makes the session archive of a collection, which reads
/// its plan when it starts: the plan selects the archive's readers (`EXACT_ORIGIN_CODE`) and
/// switches. `exact-origin-cost` compiles no compiler.
pub(super) fn archive_host(example: &str, plan: &exact_plan::Plan, envelope: &[u8]) -> (Map, u64) {
    let fixed = !exact_core_plan::needs_system_spacing(plan);
    let cfgs = [NO_SYSTEM_SPACING];
    let mut cargo = cargo_with(&cfgs[..usize::from(fixed)], "exact-origin-cost");
    let code = exact_core_link::archive_code(plan);
    cargo.env("EXACT_ORIGIN_CODE", code.to_string());
    measured(cargo, example, envelope)
}

/// The directory of the maps, in the target directory of this test.
fn link_directory() -> PathBuf {
    let target = std::env::current_exe().unwrap();
    let dir = target.parent().unwrap();
    let profile =
        if dir.ends_with("out") && dir.ancestors().nth(3).is_some_and(|p| p.ends_with("build")) {
            dir.ancestors().nth(4).unwrap()
        } else {
            dir.parent().unwrap()
        };
    let dir = profile.parent().unwrap().join("link-map");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Link an example with a link map, run it on its plan and read the map and its size.
fn measured(mut cargo: Command, example: &str, plan: &[u8]) -> (Map, u64) {
    let dir = link_directory();
    let map = dir.join(format!("{example}.map"));
    let exe = cargo_artifacts::artifacts(
        cargo
            .current_dir(workspace())
            .args(["--release", "--quiet"])
            .args(["--message-format=json", "--example", example, "--", "-C"])
            .arg(if cfg!(target_os = "macos") {
                format!("link-arg=-Wl,-map,{}", map.display())
            } else {
                format!("link-arg=-Wl,-Map={}", map.display())
            }),
    )
    .remove(example)
    .unwrap_or_else(|| panic!("Cargo did not report the {example} executable"));
    let plan_path = dir.join(format!("{example}.plan"));
    std::fs::write(&plan_path, plan).unwrap();
    let bytes = exe.metadata().unwrap().len();
    println!("{example}: {bytes} executable bytes");
    let run = Command::new(&exe).arg(&plan_path).output().unwrap();
    assert!(
        run.status.success(),
        "{example} failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    (
        read_map(&String::from_utf8_lossy(&std::fs::read(&map).unwrap())),
        bytes,
    )
}
