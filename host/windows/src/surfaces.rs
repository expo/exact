//! The app's Vulkan canvases. Each generation owns its thread and its return channel (LLP 1009).
use super::{Host, Input, Sources};
use display::surface_worker as thread;
use display::{frame::Grid, Picture};
use std::sync::{mpsc, Arc};
use thread::{Inbox, Input as Pass, Output, Point, Said};

type Wake = Arc<dyn Fn() + Send + Sync>;

enum Reply {
    Words(Said),
    Picture(Picture),
}

struct Out {
    name: String,
    send: mpsc::Sender<Reply>,
    wake: Wake,
}

impl Out {
    fn send(&self, said: Reply) {
        if self.send.send(said).is_ok() {
            (self.wake)();
        }
    }
}
impl Output for Out {
    fn name(&self) -> &str {
        &self.name
    }

    fn say(&self, said: Said) {
        self.send(Reply::Words(said));
    }

    fn picture(&self, width: u32, height: u32, rgba: &[u8]) {
        let pixels = rgba
            .chunks_exact(4)
            .map(|p| u32::from_be_bytes([p[0], p[1], p[2], 255]))
            .collect();
        self.send(Reply::Picture(Picture {
            width,
            height,
            pixels,
        }));
    }

    fn describe(&self, _text: String) {
        // The Windows accessibility tree uses the canvas's aria-label.
    }
}

struct Live {
    node: u32,
    generation: u32,
    name: String,
    args: Vec<u8>,
    inbox: Arc<Inbox>,
    replies: mpsc::Receiver<Reply>,
    focused: bool,
    shown: bool,
    captured: bool,
    last: Option<Point>,
    keys: Vec<&'static str>,
    pans: u32,
    pending: bool,
    ended: bool,
}

impl Drop for Live {
    fn drop(&mut self) {
        self.inbox.close();
    }
}

impl Live {
    fn mount(
        node: u32,
        generation: u32,
        name: String,
        args: Vec<u8>,
        pans: u32,
        wake: Wake,
    ) -> (Self, Out) {
        let inbox = Arc::new(Inbox::default());
        inbox.push(Pass::Args(args.clone()));
        let (send, replies) = mpsc::channel();
        let out = Out {
            name: name.clone(),
            send,
            wake,
        };
        let live = Self {
            node,
            generation,
            name,
            args,
            inbox,
            replies,
            pans,
            focused: false,
            shown: false,
            captured: false,
            last: None,
            keys: Vec::new(),
            pending: false,
            ended: false,
        };
        (live, out)
    }

    fn focus(&mut self, focused: bool) {
        if self.focused == focused {
            return;
        }
        self.focused = focused;
        if !focused {
            for code in self.keys.drain(..) {
                self.inbox.push(Pass::Key { code, down: false });
            }
        }
        self.inbox.push(Pass::Focus(focused));
    }

    fn leave(&mut self, cancel: bool) {
        if let Some(mut p) = self.last.take() {
            p.phase = if cancel { 3 } else { 5 };
            self.inbox.push(Pass::Point(p));
        }
        self.captured = false;
    }
}

pub(super) struct Canvases {
    library: Option<Arc<std::fs::File>>,
    minimized: bool,
    live: Vec<Live>,
    wake: Wake,
}

impl Canvases {
    pub fn new(wake: Wake, library: Option<Arc<std::fs::File>>) -> Self {
        Self {
            library,
            minimized: false,
            live: Vec::new(),
            wake,
        }
    }

    pub fn drain<C: Sources>(&mut self, host: &mut Host<C>) -> Result<(), String> {
        for live in &mut self.live {
            let (node, generation) = (live.node, live.generation);
            if host
                .surface_engine()
                .surface_name(node, generation)
                .is_none()
            {
                continue;
            }
            for said in live.replies.try_iter() {
                match said {
                    Reply::Picture(picture) => {
                        host.surface_picture(node, generation, Some(picture));
                        live.pending = true;
                    }
                    Reply::Words(Said::Record(json)) => {
                        host.surface_engine()
                            .set_surface_record(&live.name, Some(&json));
                    }
                    Reply::Words(Said::Message(message)) => host.surface_engine().surface_event(
                        node,
                        generation,
                        false,
                        &message.text,
                    )?,
                    Reply::Words(Said::Failed(why)) => {
                        live.ended = true;
                        live.inbox.close();
                        eprintln!("exact: surface {}: {why}", live.name);
                        host.surface_engine()
                            .surface_event(node, generation, true, &why)?;
                    }
                }
                host.settle()?;
            }
        }
        Ok(())
    }

    pub fn sync<C: Sources>(
        &mut self,
        host: &mut Host<C>,
        pixels: (u32, u32),
    ) -> Result<(), String> {
        let shown = host.surface_engine().shown_surfaces();
        self.live.retain(|live| {
            let keep = shown
                .iter()
                .any(|(node, generation, ..)| (*node, *generation) == (live.node, live.generation));
            if !keep {
                host.surface_picture(live.node, live.generation, None);
            }
            keep
        });
        let grid = Grid::new(host.size(), pixels);
        for (node, generation, name, args) in shown {
            let place = host
                .presented()
                .and_then(|p| p.controls.iter().find(|c| c.node == node))
                .copied();
            let live = if let Some(live) = self.live.iter_mut().find(|l| l.node == node) {
                if args != live.args {
                    live.inbox.push(Pass::Args(args.clone()));
                    live.args = args;
                }
                live
            } else {
                let pans = host
                    .surface_engine()
                    .surface_pans(node, generation)
                    .unwrap_or(0);
                let (live, out) =
                    Live::mount(node, generation, name, args, pans, self.wake.clone());
                let file = std::env::current_exe()
                    .map_err(|e| e.to_string())?
                    .with_file_name("surface.dll");
                let worker = live.inbox.clone();
                if self.live.iter().filter(|l| !l.ended).count() >= 4 {
                    out.say(Said::Failed(format!(
                        "At most 4 app surfaces can be mounted at a time. Remove one before showing {:?}.",
                        live.name
                    )));
                } else {
                    let library = self.library.clone();
                    std::thread::Builder::new()
                        .spawn(move || {
                            let checked = || {
                                library.as_ref().map(|_| ()).ok_or_else(|| {
                                    "The program has no verified surface.dll.".to_string()
                                })
                            };
                            // SAFETY: The program keeps its verified library open against replacement.
                            unsafe { thread::run(&file, checked, worker, out) }
                        })
                        .map_err(|e| e.to_string())?;
                }
                self.live.push(live);
                self.live.last_mut().unwrap()
            };
            let visible = place.filter(|c| !self.minimized && !c.rect.intersect(c.clip).is_empty());
            if live.shown && visible.is_none() {
                live.leave(live.captured);
                live.focus(false);
            }
            if live.shown != visible.is_some() {
                live.shown = visible.is_some();
                live.inbox.push(Pass::Show(live.shown));
            }
            live.focus(live.shown && host.focus() == Some(node));
            if let Some(place) = visible {
                let rect = grid.rect(place.rect);
                if rect.w > 0 && rect.h > 0 {
                    live.inbox
                        .resize(([rect.w as u32, rect.h as u32], grid.scale().0));
                }
            } else {
                live.inbox.suspend();
            }
            if std::mem::take(&mut live.pending) {
                live.inbox.painted(16_666_667);
            }
        }
        Ok(())
    }

    pub fn post<C: Sources>(&mut self, host: &mut Host<C>) {
        for message in host.surface_engine().take_surface_messages() {
            for live in self.live.iter().filter(|l| l.name == message.target) {
                live.inbox.push(Pass::Message(message.text.clone()));
            }
        }
    }

    pub fn input<C: Sources>(
        &mut self,
        host: &mut Host<C>,
        input: Input,
        position: impl Fn(i32, i32) -> (f32, f32),
    ) -> bool {
        let (x, y, phase, held, delta) = match input {
            Input::MouseDown(x, y, h) => (x, y, 0, h, None),
            Input::Down(x, y) => (x, y, 0, Default::default(), None),
            Input::MouseMove(x, y, h, _) => (x, y, 1, h, None),
            Input::Move(x, y) => (x, y, 1, Default::default(), None),
            Input::MouseUp(x, y, h) | Input::Lift(x, y, h) => (x, y, 2, h, None),
            Input::Up(x, y) => (x, y, 2, Default::default(), None),
            Input::Wheel(x, y, d) => (x, y, 255, Default::default(), Some([0., d])),
            Input::Pan(x, y, d) => (x, y, 255, Default::default(), Some([d, 0.])),
            Input::Size(w, h) | Input::Resize((w, h), _) => {
                self.minimized = w == 0 || h == 0;
                return false;
            }
            Input::Leave | Input::Cancel | Input::BlurCanvas => {
                if matches!(input, Input::BlurCanvas) && self.live.iter().any(|l| l.focused) {
                    host.set_focus(None);
                }
                for live in &mut self.live {
                    if matches!(input, Input::BlurCanvas) {
                        live.focus(false);
                    }
                    if live.captured != matches!(input, Input::Leave) {
                        live.leave(live.captured);
                    }
                }
                return false;
            }
            _ => {
                if let Some(live) = self.live.iter_mut().find(|l| l.focused) {
                    match input {
                        Input::Physical(code, down) => {
                            live.keys.retain(|&key| key != code);
                            if down {
                                live.keys.push(code);
                            }
                            live.inbox.push(Pass::Key { code, down });
                        }
                        Input::Stroke(_, h, _) => return !h.control && !h.alt && !h.meta,
                        #[cfg(feature = "tray")]
                        Input::Typed(..) => return true,
                        _ => {}
                    }
                }
                return false;
            }
        };
        let (x, y) = position(x, y);
        let Some(painted) = host.presented() else {
            return false;
        };
        let hit = painted
            .controls
            .iter()
            .rev()
            .find(|c| c.covers(x.floor() as i32, y.floor() as i32));
        let target = self
            .live
            .iter()
            .find(|l| l.captured && delta.is_none())
            .map(|l| l.node)
            .or_else(|| hit.map(|c| c.node));
        for live in &mut self.live {
            if target != Some(live.node) && phase == 1 && !live.captured {
                live.leave(false);
            }
        }
        let Some(live) = self.live.iter_mut().find(|l| Some(l.node) == target) else {
            return false;
        };
        let Some(area) = painted.controls.iter().find(|c| c.node == live.node) else {
            return false;
        };
        if let Some([dx, dy]) = delta {
            if (dx != 0. && live.pans & 1 != 0) || (dy != 0. && live.pans & 2 != 0) {
                return false;
            }
        }
        let flags = held.shift as u8
            | (held.control as u8) << 1
            | (held.alt as u8) << 2
            | (held.meta as u8) << 3;
        let point = Point {
            kind: delta.is_some() as u8,
            phase: if phase == 1 && !live.captured {
                thread::HOVER
            } else {
                phase
            },
            at: [x - area.rect.x as f32, y - area.rect.y as f32],
            flags,
            delta: delta.unwrap_or_default(),
            ..Default::default()
        };
        if phase == 0 {
            host.set_focus(Some(live.node));
            live.focus(true);
            live.captured = true;
        }
        if phase == 2 {
            if !live.captured {
                return false;
            }
            live.captured = false;
        }
        if delta.is_none() {
            live.last = Some(point);
        }
        live.inbox.push(Pass::Point(point));
        true
    }
}

/// Set 1 scan codes agree with the shared key table for the main block. The extended
/// prefix distinguishes the navigation cluster from the number pad.
#[cfg(any(windows, test))]
pub(super) fn physical(lparam: isize) -> Option<&'static str> {
    let scan = ((lparam >> 16) & 255) as u32;
    let code = if lparam & (1 << 24) == 0 {
        scan
    } else {
        match scan {
            28 => 96,
            29 => 97,
            53 => 98,
            56 => 100,
            71 => 102,
            72 => 103,
            73 => 104,
            75 => 105,
            77 => 106,
            79 => 107,
            80 => 108,
            81 => 109,
            82 => 110,
            83 => 111,
            91 => 125,
            92 => 126,
            93 => 127,
            _ => return None,
        }
    };
    display::keymap::key(code, false).map(|(code, _)| code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Display;

    #[test]
    fn a_fifth_canvas_reports_the_limit_without_opening_a_device() {
        let row =
            "      canvas surface=meter() error=failed width=10 height=10 aria-label=\"Meter\"\n";
        let source = format!(
            r#"component App:
  state reason = ""
  action failed(why: string):
    reason = why
  view:
    column:
{}      text reason testId="reason"
"#,
            row.repeat(5)
        );
        let mut page = Display::boot(contract::compile(&source).unwrap(), (100, 100), 96).unwrap();
        for (node, generation, name, args) in page
            .host
            .surface_engine()
            .shown_surfaces()
            .into_iter()
            .take(4)
        {
            let (live, _) = Live::mount(node, generation, name, args, 0, Arc::new(|| {}));
            page.view.surfaces.live.push(live);
        }
        for input in [Input::Expose, Input::Tick] {
            page.dispatch(input, |frame, _| Ok(frame)).unwrap();
        }
        assert!(page.host.text("reason").unwrap().contains("At most 4"));
        assert!(page.view.surfaces.live[4].ended);
    }

    #[test]
    fn two_canvases_keep_their_pixels_and_input_apart() {
        let plan = contract::compile(
            r#"component App:
  state level = 1
  action heard(text: string):
    level = 3
    postMessage(text, "second")
  view:
    column:
      canvas surface=first(level=level) message=heard width=32 height=20 aria-label="First"
      canvas surface=second(level=2) width=32 height=20 aria-label="Second"
"#,
        )
        .unwrap();
        let mut page = Display::boot(plan, (100, 100), 96).unwrap();
        let mut outputs = Vec::new();
        for (node, generation, name, args) in page.host.surface_engine().shown_surfaces() {
            let (live, out) = Live::mount(node, generation, name, args, 0, Arc::new(|| {}));
            page.view.surfaces.live.push(live);
            outputs.push(out);
        }
        assert_eq!(outputs.len(), 2);
        let draw = |frame, _| Ok(frame);
        page.dispatch(Input::Expose, draw).unwrap();
        outputs[0].picture(1, 1, &[5, 10, 15, 255]);
        outputs[1].picture(1, 1, &[10, 20, 30, 255]);
        page.dispatch(Input::Tick, draw).unwrap();
        let frame = &page.host.presented().unwrap().frame;
        assert_eq!(frame.pixel(5, 5), Some(0xff050a0f));
        assert_eq!(frame.pixel(5, 25), Some(0xff0a141e));
        outputs[1].picture(1, 1, &[40, 50, 60, 255]);
        let tick = page.targets().capture(Input::Tick);
        page.composed(tick, None, |frame, batch, _| Ok((frame, batch)))
            .unwrap();
        let frame = &page.host.presented().unwrap().frame;
        assert_eq!(frame.pixel(5, 5), Some(0xff050a0f));
        assert_eq!(frame.pixel(5, 25), Some(0xff28323c));
        let code = physical(30 << 16).unwrap();
        assert_eq!(code, "KeyA");
        assert_eq!(physical(0x14b << 16), Some("ArrowLeft"));
        for input in [
            Input::Down(5, 25),
            Input::Up(5, 25),
            Input::Wheel(5, 25, 48.),
            Input::Physical(code, true),
            Input::Physical(code, false),
        ] {
            page.dispatch(input, draw).unwrap();
        }
        let message = page.view.surfaces.live[0].inbox.message("again".into());
        outputs[0].say(Said::Message(message));
        page.dispatch(Input::Tick, draw).unwrap();
        let lives = &page.view.surfaces.live;
        let first = lives[0].inbox.inputs();
        let second = lives[1].inbox.inputs();
        let [Pass::Args(before), Pass::Show(true), Pass::Args(after)] = first.as_slice() else {
            panic!("the first surface should receive its new arguments, got {first:?}");
        };
        assert_ne!(before, after);
        let [Pass::Args(_), Pass::Show(true), Pass::Focus(true), Pass::Point(down), Pass::Point(up), Pass::Point(wheel), Pass::Key { down: true, .. }, Pass::Key { down: false, .. }, Pass::Message(message)] =
            second.as_slice()
        else {
            panic!("input and the reply should reach the second surface in order, got {second:?}");
        };
        assert_eq!((down.phase, down.at, up.phase), (0, [5., 5.], 2));
        assert_eq!(wheel.delta, [0., 48.]);
        assert_eq!(message, "again");
        page.dispatch(Input::Size(0, 0), draw).unwrap();
        page.dispatch(Input::Size(100, 100), draw).unwrap();
        assert!(matches!(
            page.view.surfaces.live[0].inbox.inputs().as_slice(),
            [Pass::Show(false), Pass::Show(true)]
        ));
        outputs[1].say(Said::Failed("device lost".into()));
        page.dispatch(Input::Tick, draw).unwrap();
        page.dispatch(Input::Physical(code, true), draw).unwrap();
        assert!(page.view.surfaces.live[1].inbox.inputs().is_empty());
    }
}
