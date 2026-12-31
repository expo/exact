mod sim;
use sim::{Server, Sim};
use std::{collections::BTreeMap, fs, path::Path, process::Command, sync::Mutex};

/// The first seed that breaks a promise, and what each run saw.
fn first_fault(runs: u64, steps: u64, server: Server) -> Result<BTreeMap<String, u64>, String> {
    let mut seen = BTreeMap::new();
    for seed in 1..=runs {
        let mut sim = Sim::new(seed, server, false);
        if let Err(why) = sim.run(steps) {
            let mut again = Sim::new(seed, server, true);
            let _ = again.run(steps);
            let trace = again.trace.unwrap();
            let last = trace[trace.len().saturating_sub(12)..].join("\n");
            return Err(format!("{why}, seed {seed}:\n{last}"));
        }
        for (what, times) in sim.seen {
            *seen.entry(what).or_default() += times;
        }
    }
    Ok(seen)
}

#[test]
fn random_networks_break_no_promise() {
    // `seeded_machines_are_caught` needs more runs to reach the rarest order of events.
    let runs = std::env::var("KEPT_RUNS").map_or(2_000, |runs| runs.parse().unwrap());
    let seen = first_fault(runs, 150, Server::Sound).unwrap_or_else(|why| panic!("{why}"));
    println!("{seen:?}");
    let effects = ["Save", "Remove", "Start", "Cancel", "Tell", "Wake"];
    let states = [
        "Waiting", "Sending", "Checking", "Closing", "Lost", "Done", "Failed",
    ];
    for what in effects.iter().chain(&states) {
        assert!(
            seen.get(*what).copied().unwrap_or(0) >= 100,
            "{what} is rare: {seen:?}"
        );
    }
}

#[test]
fn seeded_servers_are_caught() {
    for (server, promise) in [
        (
            Server::IgnoresIds,
            [
                "done, but the server",
                "the server did it twice",
                "failed, but",
            ],
        ),
        (
            Server::ForgetsEarly,
            [
                "done, but the server",
                "the server did it twice",
                "failed, but",
            ],
        ),
        (
            Server::AcceptsOldIds,
            [
                "the server did it twice",
                "failed, but",
                "done, but the server",
            ],
        ),
        (
            Server::ForgetsRefusals,
            ["failed, but the server did it"; 3],
        ),
        (Server::DoesNotClose, ["failed, but the server did it"; 3]),
    ] {
        let why = first_fault(20_000, 150, server).expect_err("no promise was broken");
        assert!(
            promise.iter().any(|p| why.starts_with(p)),
            "{server:?}: {why}"
        );
    }
}

/// Each replaces one text of `machine.rs`.
const SEEDED: [(&str, &str); 28] = [
    // A request leaves too early, beside another one, or without its mark.
    ("o.r.phase != Phase::Done && o.open()", "false"),
    ("|| matches!(o.call, Some((Call::Request, _)))", ""),
    ("!self.gone && self.r.phase.open() ||", ""),
    ("|| self.on_disk_soon().any(Phase::open)", ""),
    ("self.marking = !self.marked();", "self.marking = false;"),
    ("&& !self.gone && !self.expired()", "&& !self.gone"),
    ("if self.marked() && own &&", "if self.marked() &&"),
    ("self.high = self.high.max(self.r.send_until);", ""),
    ("held && want.is_some() && self.absent()", "false"),
    ("if !self.disk.contains(&asked)", "if false"),
    ("&& !e.told && !e.r.seen;", "&& e.r.phase.open();"),
    ("now >= e.entered + PAUSE", "true"),
    // The app is told too early, too late or wrongly.
    (
        "Phase::Failed if self.on_disk_soon().all(|p| p == Phase::Failed)",
        "Phase::Failed if true",
    ),
    (
        "if kept && self.call.is_none() => Outcome::Lost",
        "if kept => Outcome::Lost",
    ),
    (
        "e.told = false;\n                        e.leaving",
        "e.leaving",
    ),
    ("e.leaving |= e.told;", "e.gone |= e.told;"),
    ("&& !self.first_save()", ""),
    ("!self.on_disk() || self.marking ||", "self.marking ||"),
    // The end of an attempt is misread.
    (
        "(Call::Request, End::Unsent) if !earlier => {\n                self.r.may_have = false;",
        "(Call::Request, End::Unsent) if !earlier => {",
    ),
    (
        "if !earlier {\n                    self.r.may_have = false;",
        "if true {\n                    self.r.may_have = false;",
    ),
    // Something waits for ever.
    ("self.due = self.due.min(now + SLOWEST);", ""),
    ("self.retry = self.retry.min(now + SLOWEST);", ""),
    ("woken || self.wake != wake", "self.wake != wake"),
    ("self.high >= self.r.close_until", "false"),
    // A record goes too early, or a call stays.
    ("self.bare &= asked.is_none();", ""),
    ("e.gone |= e.r.seen && e.leaving;", ""),
    (
        "if self.gone && self.call.take().is_some()",
        "if false && self.call.take().is_some()",
    ),
    ("!o.gone && o.on_disk()", "!o.gone"),
];

/// Tests a copy of the crate with a changed machine, and says what its random networks report.
fn changed_machine(dir: &Path, from: &str, to: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = fs::read_to_string(root.join("src/machine.rs")).unwrap();
    assert!(source.contains(from), "{from}");
    fs::create_dir_all(dir.join("src")).unwrap();
    for name in ["lib.rs", "codec.rs"] {
        fs::copy(root.join("src").join(name), dir.join("src").join(name)).unwrap();
    }
    fs::write(dir.join("src/machine.rs"), source.replacen(from, to, 1)).unwrap();
    let test = root.join("tests/network.rs");
    let manifest = format!(
        "[package]\nname = \"exact-kept\"\nedition = \"2021\"\nautotests = false\n\
         [[test]]\nname = \"network\"\npath = {test:?}\n[workspace]\n"
    );
    fs::write(dir.join("Cargo.toml"), manifest).unwrap();
    let mut cargo = Command::new(env!("CARGO"));
    cargo.args([
        "test",
        "--offline",
        "--release",
        "--jobs=1",
        "--test=network",
        "--target-dir",
    ]);
    cargo.arg(dir.join("target")).current_dir(dir);
    cargo.args(["--", "--exact", "random_networks_break_no_promise"]);
    let output = cargo.env("KEPT_RUNS", "20000").output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let built = text.contains("running 1 test");
    assert!(built, "{from}: {}", String::from_utf8_lossy(&output.stderr));
    text
}

#[test]
#[ignore = "compiles the machine 28 times; the unit `kept-package-tests` runs it"]
fn seeded_machines_are_caught() {
    let dir = std::env::temp_dir().join(format!("exact-kept-{}", std::process::id()));
    let next = Mutex::new(SEEDED.iter().enumerate());
    let missed = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().unwrap().get().min(6) {
            scope.spawn(|| loop {
                let Some((i, (from, to))) = next.lock().unwrap().next() else {
                    break;
                };
                let text = changed_machine(&dir.join(i.to_string()), from, to);
                let why = text.lines().find(|line| line.contains(", seed "));
                println!("{from}: {why:?}");
                if why.is_none() {
                    missed.lock().unwrap().push(*from);
                }
            });
        }
    });
    let _ = fs::remove_dir_all(dir);
    let missed = missed.into_inner().unwrap();
    assert!(missed.is_empty(), "not caught: {missed:?}");
}
