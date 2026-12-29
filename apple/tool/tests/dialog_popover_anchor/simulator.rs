use std::process::Command;

pub struct SimulatorLease {
    pub udid: String,
    _guard: std::sync::MutexGuard<'static, ()>,
}

static SIM_MUTEX: std::sync::Mutex<()> = std::sync::Mutex::new(());

impl Drop for SimulatorLease {
    fn drop(&mut self) {
        for command in ["shutdown", "delete"] {
            let _ = Command::new("xcrun")
                .args(["simctl", command, &self.udid])
                .output();
        }
    }
}

pub fn create_ephemeral_simulator(
    name: &str,
    pad: bool,
) -> exact_apple_tool::Result<Option<SimulatorLease>> {
    let guard = SIM_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let rt_out = Command::new("xcrun")
        .args(["simctl", "list", "runtimes", "-j"])
        .output()
        .map_err(|e| format!("list runtimes: {e}"))?;
    if !rt_out.status.success() {
        return Err(format!(
            "simctl list runtimes failed: {}",
            String::from_utf8_lossy(&rt_out.stderr)
        )
        .into());
    }
    let rt_json: serde_json::Value =
        serde_json::from_slice(&rt_out.stdout).map_err(|e| format!("parse runtimes: {e}"))?;
    let mut avail: Vec<&serde_json::Value> = rt_json["runtimes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| {
            r["isAvailable"].as_bool() == Some(true)
                && r["identifier"]
                    .as_str()
                    .is_some_and(|id| id.contains(".SimRuntime.iOS-"))
        })
        .collect();
    avail.sort_by(|a, b| {
        let ver = |v: &serde_json::Value| -> Vec<u32> {
            v["version"]
                .as_str()
                .unwrap_or("")
                .split('.')
                .filter_map(|s| s.parse().ok())
                .collect()
        };
        ver(b).cmp(&ver(a))
    });
    if avail.is_empty() {
        return Ok(None);
    }
    let model = if pad { "iPad-Pro-11" } else { "iPhone" };
    let (runtime_id, device_type) = avail
        .into_iter()
        .find_map(|runtime| {
            let device = runtime["supportedDeviceTypes"]
                .as_array()?
                .iter()
                .filter_map(|d| d["identifier"].as_str())
                .find(|id| id.contains(model))?;
            Some((runtime["identifier"].as_str()?, device))
        })
        .ok_or("no matching device type for runtime")?;
    eprintln!("{device_type} on {runtime_id}");
    let created = Command::new("xcrun")
        .args(["simctl", "create", name, device_type, runtime_id])
        .output()
        .map_err(|e| format!("simctl create: {e}"))?;
    if !created.status.success() {
        return Err(format!(
            "simctl create failed: {}",
            String::from_utf8_lossy(&created.stderr)
        )
        .into());
    }
    let udid = String::from_utf8_lossy(&created.stdout).trim().to_owned();
    let lease = SimulatorLease {
        udid: udid.clone(),
        _guard: guard,
    };
    let boot = Command::new("xcrun")
        .args(["simctl", "boot", &udid])
        .output()
        .map_err(|e| format!("simctl boot: {e}"))?;
    let already_booted = String::from_utf8_lossy(&boot.stderr)
        .contains("Unable to boot device in current state: Booted");
    if !boot.status.success() && !already_booted {
        return Err(format!(
            "simctl boot failed: {}",
            String::from_utf8_lossy(&boot.stderr)
        )
        .into());
    }
    let ready = Command::new("xcrun")
        .args(["simctl", "bootstatus", &udid, "-b"])
        .output()
        .map_err(|e| format!("simctl bootstatus: {e}"))?;
    if !ready.status.success() {
        return Err(format!(
            "simctl bootstatus failed: {}",
            String::from_utf8_lossy(&ready.stderr)
        )
        .into());
    }
    Ok(Some(lease))
}
