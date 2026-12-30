include!("../../game/fixtures/greybox/examples/platform_window/desktop.rs");

#[cfg(test)]
mod tests;

use exact_engine_api::Verdict;
use exact_linux::Host;
use exact_plan::Plan;

struct Hud {
    host: Host,
}

impl Hud {
    const BUTTON: Option<[f64; 2]> = Some([48., 24.]);

    fn new() -> Self {
        let plan = Plan::decode(include_bytes!(concat!(env!("OUT_DIR"), "/hud.plan"))).unwrap();
        let mut host = Host::boot(plan, "/", (), (), (256, 56)).unwrap();
        host.frame().unwrap();
        Self { host }
    }

    fn record(&mut self, json: &str) {
        let verdict = self
            .host
            .surface_engine()
            .set_surface_record("world", Some(json));
        assert_eq!(verdict, Verdict::Accepted);
        self.host.settle().unwrap();
    }

    fn pixels(&mut self) -> Option<Panel<'_>> {
        let changed = self.host.stale();
        if changed {
            self.host.frame().unwrap();
        }
        let frame = &self.host.presented().unwrap().frame;
        Some(Panel {
            pixels: bytemuck::cast_slice(&frame.pixels),
            width: frame.width,
            height: frame.height,
            changed,
        })
    }

    fn down(&mut self, [x, y]: [f64; 2]) -> bool {
        self.host.pointer_down(x as f32, y as f32).unwrap();
        self.host.pointer_pressed()
    }

    fn cancel(&mut self) {
        self.host.pointer_leave();
    }

    fn up(&mut self, [x, y]: [f64; 2]) -> Option<bool> {
        self.host.pointer_up(x as f32, y as f32).unwrap();
        self.command()
    }

    fn shortcut(&mut self, _: bool) -> bool {
        let button = self.host.find("toggle").unwrap();
        self.host.press(button).unwrap();
        self.command().unwrap()
    }

    fn command(&mut self) -> Option<bool> {
        let mut posts = self
            .host
            .surface_engine()
            .take_surface_messages()
            .into_iter();
        let post = posts.next()?;
        assert!(posts.next().is_none());
        assert_eq!(post.target, "world");
        Some(match post.text.as_str() {
            "pause" => true,
            "resume" => false,
            other => panic!("unknown command {other}"),
        })
    }
}
