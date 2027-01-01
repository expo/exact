use super::*;
use crate::{Display, Input, Program, Targets};
use std::{sync::mpsc, time::Duration};

const WAIT: Duration = Duration::from_secs(20);

const NOTES: &str = r#"routes nav:
  home "/" Home
  note "/note/:id" Note
component App:
  view:
    column:
      outlet
component Home:
  state count = 0
  action add:
    count = count + 1
  action another:
    openWindow(path("note", "1"), reuse=false)
  action leave:
    openWindow(path("note", "9"))
    close()
  view:
    column:
      button "Add" press=add testId="add"
      button "New window" press=another testId="another"
      button "Open and close" press=leave testId="leave"
      link "Open" href=path("note", "2") target="_blank" testId="blank"
      text `${count}` testId="count"
component Note(id: string):
  state count = 0
  action add:
    count = count + 1
  action home:
    openWindow(path("home"), reuse=true)
  action done:
    close()
  view:
    column:
      button "Add" press=add testId="add"
      button "Home" press=home testId="home"
      button "Done" press=done testId="done"
      text `${count}` testId="count"
"#;

fn program(source: &str) -> Program {
    Program::admit(contract::compile(source).unwrap(), "/").unwrap()
}

/// What a window of the stand-in desktop shows and hears.
#[derive(Debug, PartialEq)]
enum Shown {
    Opened(u64, usize, String),
    Page(u64, String, Option<String>),
    Front(u64),
    Closed(u64),
}

enum Event {
    Press(&'static str),
    Input(Input),
}

struct Wire(u64, mpsc::Sender<Event>, mpsc::Sender<Shown>);

impl Reach for Wire {
    fn turn(&self) {
        let _ = self.1.send(Event::Input(Input::Tick));
    }
    fn present(&self) {
        let _ = self.2.send(Shown::Front(self.0));
    }
    fn close(&self) {
        let _ = self.1.send(Event::Input(Input::Close));
    }
}

type Inputs = Arc<Mutex<BTreeMap<u64, mpsc::Sender<Event>>>>;

/// One window without Win32: the calls of its engine thread in their order.
fn window(
    program: &Program,
    seat: Seat,
    inputs: &Inputs,
    shown: mpsc::Sender<Shown>,
) -> Result<(), String> {
    let (tx, rx) = mpsc::channel();
    inputs.lock().unwrap().insert(seat.id, tx.clone());
    shown
        .send(Shown::Opened(seat.id, seat.place(), seat.url().into()))
        .unwrap();
    seat.join(Arc::new(Wire(seat.id, tx.clone(), shown.clone())));
    let tx = Mutex::new(tx);
    let wake = move || {
        let _ = tx.lock().unwrap().send(Event::Input(Input::Tick));
    };
    let program = program.window(&seat);
    let mut display = Display::start(&program, (), (400, 300), 96, Targets::default(), wake)?;
    let mut input = Input::Tick;
    let mut before = None;
    loop {
        seat.follow(&mut display.host);
        let running = display.dispatch(input, |frame, _| Ok(frame))?;
        let stays = seat.report(&mut display.host);
        let page = (display.host.url(), display.host.text("count"));
        if before.as_ref() != Some(&page) {
            shown
                .send(Shown::Page(seat.id, page.0.clone(), page.1.clone()))
                .unwrap();
            before = Some(page);
        }
        if !running || !stays {
            break;
        }
        input = match rx.recv().unwrap() {
            Event::Input(input) => input,
            Event::Press(id) => {
                let node = display.host.find(id).expect(id);
                display.host.press(node)?;
                Input::Tick
            }
        };
    }
    shown.send(Shown::Closed(seat.id)).unwrap();
    Ok(())
}

struct Desktop {
    inputs: Inputs,
    shown: mpsc::Receiver<Shown>,
    done: mpsc::Receiver<Result<(), String>>,
}

impl Desktop {
    fn open(source: &str) -> Self {
        let program = program(source);
        let inputs = Inputs::default();
        let (tx, shown) = mpsc::channel();
        let (end, done) = mpsc::channel();
        let (held, tx) = (inputs.clone(), Mutex::new(tx));
        thread::spawn(move || {
            let show = |seat| {
                let tx = tx.lock().unwrap().clone();
                window(&program, seat, &held, tx)
            };
            let result = run(program.app(), "/", show, |why| panic!("{why}"));
            let _ = end.send(result);
        });
        Self {
            inputs,
            shown,
            done,
        }
    }
    fn press(&self, window: u64, id: &'static str) {
        let inputs = self.inputs.lock().unwrap();
        inputs[&window].send(Event::Press(id)).unwrap();
    }
    fn see(&self, want: Shown) {
        assert_eq!(self.shown.recv_timeout(WAIT).expect("a window"), want);
    }
    fn page(&self, window: u64, url: &str, count: u32) {
        self.see(Shown::Page(window, url.into(), Some(count.to_string())));
    }
    /// The launch of the app and its first page.
    fn launched(source: &str) -> Self {
        let desktop = Self::open(source);
        desktop.see(Shown::Opened(1, 0, "/".into()));
        desktop.page(1, "/", 0);
        desktop
    }
    fn ends(self) {
        assert_eq!(self.done.recv_timeout(WAIT).expect("the end"), Ok(()));
        assert!(self.shown.try_recv().is_err());
    }
}

#[test]
fn two_windows_have_their_own_pages_and_the_last_one_ends_the_app() {
    let desktop = Desktop::launched(NOTES);
    desktop.press(1, "add");
    desktop.page(1, "/", 1);
    desktop.press(1, "another");
    desktop.see(Shown::Opened(2, 1, "/note/1".into()));
    desktop.page(2, "/note/1", 0);
    for count in 1..=2 {
        desktop.press(2, "add");
        desktop.page(2, "/note/1", count);
    }
    desktop.press(1, "add");
    desktop.page(1, "/", 2);
    desktop.press(2, "done");
    desktop.see(Shown::Closed(2));
    assert!(desktop.done.try_recv().is_err());
    // The next window takes the place that is free again.
    desktop.press(1, "leave");
    let mut rest = [(); 2].map(|()| desktop.shown.recv_timeout(WAIT).unwrap());
    rest.sort_by_key(|shown| matches!(shown, Shown::Closed(_)));
    assert_eq!(
        rest,
        [Shown::Opened(3, 1, "/note/9".into()), Shown::Closed(1)]
    );
    desktop.page(3, "/note/9", 0);
    desktop.press(3, "done");
    desktop.see(Shown::Closed(3));
    desktop.ends();
}
