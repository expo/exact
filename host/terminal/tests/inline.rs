//! What the inline writer sends when the live region changes height (LLP 1282.000 D2).

use exact_plan::Value;
use exact_terminal::inline::Inline;
use exact_terminal::{CallHandler, Host, Mode};

const COLS: u16 = 30;

const TAIL: &str = r##"type Terminal = {
  mode: string,
  printed: string,
  seq: number,
}

component App:
  resource t = exactSurface("terminal") as shape Terminal
  resource tail = lines(t.seq) as shape string
  state draft = ""
  action write(value: string):
    draft = value
  view:
    column width="100%":
      text tail white-space="pre" color="#ff8700"
      row width="100%" background-color="#303030":
        text "> "
        input id="prompt" value=draft input=write aria-label="Prompt" flex=1
"##;

struct Tail(String);

impl CallHandler for Tail {
    fn call(&mut self, _: &str, _: &[Value]) -> Result<Value, String> {
        Ok(Value::str(&self.0))
    }
}

/// `count` lines whose text differs with `turn`.
fn lines(count: usize, turn: usize) -> String {
    let line = |i: usize| format!("{} 界 {}", "ab".repeat((i * 5 + turn) % 13), i * turn);
    (0..count).map(line).collect::<Vec<_>>().join("\n")
}

fn boot(rows: usize) -> Host<Tail> {
    let plan = contract::compile_terminal(TAIL).unwrap_or_else(|e| panic!("{e}"));
    let tail = Tail(lines(1, 0));
    let mut host = Host::boot(plan, "/", tail, (), Mode::Inline, COLS.into(), rows).unwrap();
    // The next change waits until this frame is shown.
    host.frame();
    host
}

/// A terminal that shows `history` lines of a shell above the app.
struct Terminal {
    parser: vt100::Parser,
    inline: Inline,
}

impl Terminal {
    fn new(host: &Host<Tail>, history: usize) -> Self {
        let rows = u16::try_from(host.size().1).unwrap();
        let size = (rows.try_into().unwrap(), COLS.try_into().unwrap());
        let mut parser = vt100::Parser::new(size.0, size.1, 10_000);
        for i in 0..history {
            parser.process(format!("shell {i}\r\n").as_bytes());
        }
        let inline = Inline::new(host.image_protocol);
        Self { parser, inline }
    }

    /// Every row in the scrollback and on the screen, and the cursor.
    fn shows(&mut self) -> (Vec<String>, (u16, u16)) {
        let screen = self.parser.screen_mut();
        let row = |screen: &vt100::Screen, y: u16| {
            let cell = |x| screen.cell(y, x).unwrap();
            let text = |x| match cell(x).contents() {
                "" => " ",
                text => text,
            };
            let style = |x| (cell(x).fgcolor(), cell(x).bgcolor());
            // A blank cell shows no text color.
            let blank = |x| text(x) == " ";
            let cells = (0..COLS).map(|x| (text(x), (!blank(x)).then(|| style(x).0), style(x).1));
            format!("{:?}", cells.collect::<Vec<_>>())
        };
        let mut all = Vec::new();
        for back in (1..=screen.scrollback_len()).rev() {
            screen.set_scrollback(back);
            all.push(row(screen, 0));
        }
        screen.set_scrollback(0);
        all.extend((0..u16::from(screen.size().0)).map(|y| row(screen, y)));
        (all, screen.cursor_position())
    }
}

/// Take the live region through many heights. After each, compare the screen and scrollback with
/// those of a terminal that got a full redraw. `writer` can change the bytes.
fn matches_a_full_redraw(history: usize, writer: fn(String) -> String) -> bool {
    let mut host = boot(12);
    let mut terminal = Terminal::new(&host, history);
    let mut redrawn = Terminal::new(&host, history);
    (0..60).all(|turn| {
        host.calls_mut().0 = lines(1 + turn * 7 % 14, turn);
        host.bump_seq().unwrap();
        let (mut out, mut full) = (String::new(), String::new());
        terminal.inline.frame(&host, &mut out);
        redrawn.inline.redraw();
        let (painted, _) = redrawn.inline.frame(&host, &mut full).unwrap();
        terminal.parser.process(writer(out).as_bytes());
        redrawn.parser.process(full.as_bytes());
        host.commit_presented(painted);
        terminal.shows() == redrawn.shows()
    })
}

#[test]
fn a_region_that_changes_height_looks_as_if_redrawn() {
    for history in [0, 5, 40] {
        assert!(matches_a_full_redraw(history, |out| out), "{history} lines");
    }
}

#[test]
fn seeded_a_writer_that_moves_down_without_line_feeds_is_refused() {
    let moves_down = |out: String| out.replace('\n', "\x1b[B");
    assert!(!matches_a_full_redraw(40, moves_down));
}

#[test]
fn one_more_line_costs_the_same_below_a_short_and_a_long_answer() {
    let added = |count: usize| {
        let mut host = boot(60);
        let mut inline = Inline::new(host.image_protocol);
        let mut bytes = 0;
        for count in [count, count + 1] {
            host.calls_mut().0 = lines(count, 1);
            host.bump_seq().unwrap();
            let mut out = String::new();
            let (painted, _) = inline.frame(&host, &mut out).unwrap();
            host.commit_presented(painted);
            bytes = out.len();
        }
        bytes
    };
    // Lines 13 apart have equal text, except for their number.
    let (short, long) = (added(12), added(51));
    assert!(long <= short + 4, "{short} bytes, then {long}");
}
