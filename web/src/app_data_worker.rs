//! Select the inline or worker transport at build time. Both write the same
//! event batch into WebAssembly. Services and work validation stay on the page.
use super::*;

#[derive(Clone, Copy)]
pub(crate) enum Turns {
    Inline,
    Worker { restartable: bool },
}

impl Turns {
    pub(crate) fn select(folder: &Path, lang: Language, direct: bool) -> Self {
        if direct || !exact_library_build::uses_blocking(folder, lang) {
            return Self::Inline;
        }
        let restartable = fs::read(exact_library_build::code_config::manifest_path(folder))
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .is_some_and(|m| m["code"]["restartable"] == true);
        Self::Worker { restartable }
    }
}

const PAGE: &str = include_str!("../../app-library/web/worker_page.mjs.in");
const WORKER: &str = include_str!("../../app-library/web/turn_worker.mjs");

pub(super) fn carrier(worker: bool) -> (String, String) {
    let mut pieces = CARRIER_JS.split("// @local\n");
    let mut page = pieces.next().unwrap().to_owned();
    let mut batch = String::new();
    for piece in pieces {
        let (inline, tail) = piece.split_once("// @worker ").unwrap();
        let (slot, common) = tail.split_once('\n').unwrap();
        if worker {
            let body = PAGE.split_once(&format!("// @worker {slot}\n")).unwrap().1;
            page.push_str(body.split("// @worker ").next().unwrap());
            if slot == "batch" {
                batch.push_str(inline);
                batch.push_str("    return copied;\n  }\n");
            }
        } else {
            page.push_str(inline);
        }
        page.push_str(common);
    }
    (page, batch)
}

pub(super) fn stage(
    assets: &mut BTreeMap<String, Vec<u8>>,
    extra: &mut Vec<String>,
    kotlin: Option<&(String, String)>,
    swift: Option<&str>,
    batch: &str,
) -> String {
    let services = extra
        .iter()
        .find_map(|p| {
            p.strip_prefix("assets/")
                .filter(|s| s.starts_with("exact-services."))
        })
        .unwrap();
    let mut worker = WORKER.replace("'./services.mjs'", &quote(&format!("./{services}")));
    if let Some((adapter, imports)) = kotlin {
        writeln!(worker, "import {{adaptKotlinWasm}} from './{adapter}';\nimport {{importObject}} from './{imports}';\nconst adapt = module => adaptKotlinWasm(module, importObject);").unwrap();
    } else if let Some(adapter) = swift {
        writeln!(
            worker,
            "import {{adaptSwiftWasm as adapt}} from './{adapter}';"
        )
        .unwrap();
    } else {
        worker.push_str("const adapt = module => module;\n");
    }
    worker.push_str(batch);
    add_mjs_asset(assets, extra, "exact-turn", worker.into_bytes())
}

#[test]
fn rust_app_data_preserves_open_streams_and_slow_worker_calls() {
    let dir = tempfile::tempdir().unwrap();
    let web = Path::new(env!("CARGO_MANIFEST_DIR")).join("../app-library/web");
    for file in [
        "abi.mjs",
        "services.mjs",
        "net.mjs",
        "tests/worker-turns.mjs",
    ] {
        let path = web.join(file);
        fs::copy(&path, dir.path().join(path.file_name().unwrap())).unwrap();
    }
    fs::write(dir.path().join("carrier.mjs"), carrier(true).0).unwrap();
    for case in ["close", "slow"] {
        let result = std::process::Command::new("bun")
            .current_dir(dir.path())
            .args(["worker-turns.mjs", case])
            .output()
            .unwrap();
        assert!(
            result.status.success() && result.stdout == b"done\n",
            "{case}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
}
