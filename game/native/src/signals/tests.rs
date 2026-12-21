//! A signal ends the process, so each case runs in a child: this test binary
//! again, running one world with a store offscreen, which signals its own
//! process from a tick.
use crate::{live_world, offscreen_by, Command, Display, Options, Start};
use exact_game_core::{Game, Input, Present, Read, Registration, Settings, ViewTick, World};
use exact_game_web_fixture::{Args, Drift, IDENTITY};
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::time::{Duration, Instant};

/// The signal's name and the store's directory, given to the child.
const CHILD: &str = "EXACT_GAME_SIGNAL_CHILD";
/// The tick that signals: the watch starts before the world does.
const AT: u64 = 2;

/// Drift, signalling its own process at tick `AT` with the signal `CHILD` names.
struct Signalling;

impl Game for Signalling {
    type Args = Args;
    fn registration() -> Registration {
        Drift::registration()
    }
    fn setup(w: &mut World, args: &Args) {
        Drift::setup(w, args)
    }
    fn tick(w: &mut World, input: &Input, args: &Args) {
        if w.tick().0 == AT {
            let child = std::env::var(CHILD).unwrap();
            let name = child.split_once(' ').unwrap().0;
            let pid = std::process::id().to_string();
            let mut kill = std::process::Command::new("kill");
            assert!(kill.args(["-s", name, &pid]).status().unwrap().success());
        }
        Drift::tick(w, input, args)
    }
    fn present(w: &Read, p: &mut Present, settings: &Settings) {
        Drift::present(w, p, settings)
    }
    fn view(w: &Read, v: &mut ViewTick) {
        Drift::view(w, v)
    }
}

/// A store's directory, removed however the test ends.
struct Store(std::path::PathBuf);

impl Drop for Store {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn options<G: Game<Args = Args>>(store: &Path) -> Options<G> {
    Options {
        title: "signals",
        start: Start::new(IDENTITY, Args::default()).store(store),
        bindings: None,
        size: [64.0; 2],
    }
}

/// The child's run, which has no time limit: only the signal ends it.
fn signalled(store: &Path) {
    let display = |_| Ok(Box::new(()) as Box<dyn Display>);
    let options = options::<Signalling>(store);
    let ended = offscreen_by(options, Command::default(), Instant::now(), display);
    panic!("the run returned: {ended:?}");
}

#[test]
fn a_signal_writes_the_store_and_then_ends_the_process_by_that_signal() {
    if let Ok(child) = std::env::var(CHILD) {
        return signalled(Path::new(child.split_once(' ').unwrap().1));
    }
    let name = "signals::tests::a_signal_writes_the_store_and_then_ends_the_process_by_that_signal";
    for (signal, number) in [("TERM", 15), ("INT", 2)] {
        let path = format!("exact-game-signal-{}-{signal}", std::process::id());
        let store = Store(std::env::temp_dir().join(path));
        let _ = std::fs::remove_dir_all(&store.0);
        std::fs::create_dir(&store.0).unwrap();
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name, "--nocapture"])
            .env(CHILD, format!("{signal} {}", store.0.display()))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        // A child that ignores the signal would never end.
        let limit = Instant::now() + Duration::from_secs(30);
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if Instant::now() > limit {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("SIG{signal} did not end the run within 30 s");
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let mut log = String::new();
        std::io::Read::read_to_string(&mut child.stderr.take().unwrap(), &mut log).unwrap();
        assert_eq!(
            status.signal(),
            Some(number),
            "SIG{signal}: {status}\n{log}"
        );
        let game = options::<Drift>(&store.0);
        let world = live_world(&game, Box::new(()), game.size, 1.0, None).unwrap();
        let tick = world.sim().tick().0;
        assert!(
            tick >= AT,
            "SIG{signal} left the store at tick {tick}\n{log}"
        );
    }
}
