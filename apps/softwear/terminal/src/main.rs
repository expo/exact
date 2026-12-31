//! Softwear in a terminal. The runner of `exact tui` gives an app no access to the network or the
//! disk (LLP 1211.001). This one grants what `terminal.ts` uses: the store at `API_BASE_URL` and
//! the folder that keeps the bag.

use exact_plan::Plan;
use exact_terminal::{term::run_interactive, Host, Mode};
use exact_tui_stub::{TsWorkerBridge, WorkerConfig};
use ibex_standalone::capabilities::{current, Launch};
use ibex_standalone::vfs::EmbeddedVfs;
use std::error::Error;
use std::net::ToSocketAddrs;
use std::path::PathBuf;

const PLAN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/terminal.plan"));
const CODE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/terminal.ibc"));
const PHOTOS: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/photos.rs"));

/// The store's address as `terminal.ts` calls it, and the grant for it. A grant for plain HTTP
/// names an IP address, so the host's name is looked up here.
fn store(address: &str) -> Result<(String, String), Box<dyn Error>> {
    let address = address.trim_end_matches('/');
    let Some(host) = address.strip_prefix("http://") else {
        return Ok((address.into(), format!("--allow-fetch={address}")));
    };
    let host = if host.contains(':') {
        host.into()
    } else {
        format!("{host}:80")
    };
    let ip = host
        .to_socket_addrs()?
        .min_by_key(|ip| ip.is_ipv6())
        .ok_or_else(|| format!("{host} has no address"))?;
    Ok((format!("http://{ip}"), format!("--allow-connect={ip}")))
}

/// Where the bag is kept, by the XDG Base Directory Specification.
fn state_folder() -> Result<PathBuf, Box<dyn Error>> {
    let base = match std::env::var_os("XDG_STATE_HOME") {
        Some(folder) if !folder.is_empty() => folder.into(),
        _ => PathBuf::from(std::env::var_os("HOME").ok_or("HOME is not set")?).join(".local/state"),
    };
    let folder = base.join("softwear");
    std::fs::create_dir_all(&folder)?;
    Ok(folder.canonicalize()?)
}

fn main() -> Result<(), Box<dyn Error>> {
    let address = std::env::var("API_BASE_URL").unwrap_or("http://localhost:4399".into());
    let (store, reach) = store(&address)?;
    let folder = state_folder()?.display().to_string();
    let mut grants = vec![
        reach,
        format!("--allow-read={folder}/"),
        format!("--allow-write={folder}/"),
    ];
    Launch::parse(&mut grants)?.activate(None)?;

    let mut vfs = EmbeddedVfs::new();
    for (name, photo) in PHOTOS {
        vfs.insert_file(&format!("/$ibex/assets/p/{name}"), photo.to_vec());
    }
    let plan = Plan::decode_terminal(PLAN).map_err(|error| format!("{error:?}"))?;
    let code = TsWorkerBridge::spawn_with_policy(
        WorkerConfig {
            plan: plan.clone(),
            ibc_bytes: CODE.to_vec(),
            is_snapshot: false,
            vfs,
            argv: vec!["softwear".into(), "terminal.ts".into(), store, folder],
            web_fetch: true,
            lockdown: true,
            allow_piped_stdin: false,
            hot_reload_enabled: false,
            aot: None,
        },
        current().ok_or("the app has no grants")?,
    )?;
    let mut host = Host::boot(plan, "/", code, (), Mode::Fullscreen, 80, 24)?;
    run_interactive(&mut host)?;
    Ok(())
}
