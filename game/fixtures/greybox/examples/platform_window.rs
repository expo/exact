//! Run the same window as apps/greybox-hud with terminal output and a keyboard shortcut.
include!("platform_window/desktop.rs");

struct Hud;

impl Hud {
    const BUTTON: Option<[f64; 2]> = None;

    fn new() -> Self {
        Self
    }

    fn record(&mut self, json: &str) {
        println!("{json}");
    }

    fn pixels(&mut self) -> Option<Panel<'_>> {
        None
    }

    fn down(&mut self, _: [f64; 2]) -> bool {
        false
    }

    fn up(&mut self, _: [f64; 2]) -> Option<bool> {
        None
    }

    fn cancel(&mut self) {}

    fn shortcut(&mut self, paused: bool) -> bool {
        !paused
    }
}
