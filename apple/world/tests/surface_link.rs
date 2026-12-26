//! Arguments to a mounted surface and messages from it, by a session (LLP 1009).
use exact_apple_world::{surface, AppleWindow, Sides, WorldRow, WorldSession};
use exact_game_host::ViewFacts;
use exact_gpu_surface::{Arg, Args, Cx, Gpu, Next, Pipeline, Refusal, Surface, View};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Sends each size that it hears, and ends at 0.
struct Echo;
impl Surface for Echo {
    const ARGS: &'static [Arg] = &[Arg::number("size")];
    const PIPELINES: &'static [Pipeline] = &[];
    fn new(_cx: &mut Cx) -> Result<Self, Refusal> {
        Ok(Self)
    }
    fn device(&mut self, _gpu: &mut Gpu<'_>) -> Result<(), Refusal> {
        Ok(())
    }
    fn args(&mut self, args: &Args, cx: &mut Cx) -> Result<(), Refusal> {
        let size = args.number("size")?;
        cx.send(size.to_string())?;
        match size {
            0.0 => Err("no room".into()),
            _ => Ok(()),
        }
    }
    fn draw(&mut self, _view: &View, _gpu: &mut Gpu<'_>) -> Result<Next, Refusal> {
        Ok(Next::Rest)
    }
}

const ROW: WorldRow = WorldRow {
    surface: "echo",
    make: |_args, _kept, _at, sides| surface::make::<Echo>("echo", sides),
    saves: false,
};

fn mounted() -> WorldSession {
    let facts = ViewFacts {
        points: [8.0; 2],
        scale: 1.0,
        safe: [0.0; 4],
    };
    let sides = Sides::new(Arc::new(|| {}));
    WorldSession::start_row_with(&ROW, AppleWindow::Headless, facts, sides, None).unwrap()
}
/// Passes `size` as an engine writes it.
fn pass(session: &WorldSession, size: f64) {
    let mut bytes = vec![];
    for field in [&b"size"[..], b"number", &size.to_le_bytes()] {
        bytes.extend((field.len() as u32).to_le_bytes());
        bytes.extend(field);
    }
    session.set_args(&bytes);
}
fn wait<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(found) = found() {
            return found;
        }
        assert!(Instant::now() < end, "no {what} in 10 s");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn arguments_that_did_not_change_are_not_passed_again() {
    let session = mounted();
    for (size, sent) in [(1.0, "1"), (2.0, "2")] {
        pass(&session, size);
        assert_eq!(wait("message", || session.take_message()), sent);
        pass(&session, size);
    }
    assert_eq!(session.refusal(), None);
}

#[test]
fn a_surface_ends_after_its_last_message_is_taken() {
    let session = mounted();
    pass(&session, 0.0);
    assert_eq!(wait("refusal", || session.refusal()).0, "no room");
    assert!(!session.ended());
    assert_eq!(session.take_message().as_deref(), Some("0"));
    wait("end", || session.ended().then_some(()));
}
