//! Drag a stand-in of another application's offer over the painted page (LLP 1263.003).
#![cfg(feature = "standard")]
mod support;
use exact_windows::{
    drops::{names, Data, Drops, Names, Offer},
    files::Files,
    Display, Input, Targets,
};
use exact_windows_app::Standard;
use std::{
    path::{Path, PathBuf},
    sync::{mpsc, Arc},
    time::Duration,
};
use support::*;

const PAGE: &str = r#"component Import:
  state log = ""
  state paths = ""
  action enter(e: DragEvent):
    log = log + " enter " + e.types.join("+")
  action over(e: DragEvent):
    log = log + " over"
  action leave:
    log = log + " leave"
  action around:
    log = log + " around"
  action away:
    log = log + " away"
  action pictures(e: DragEvent):
    log = log + " pictures " + e.files.map(f => f.name + ":" + f.type + ":" + f.size.toString()).join("+")
    paths = e.files.map(f => f.path).join("|")
  action anything(e: DragEvent):
    log = log + " anything " + e.files.map(f => f.name).join("+") + e.offsetX.toString() + "," + e.offsetY.toString()
  action words(e: DragEvent):
    log = log + " words " + e.items.map(i => i.type + "=" + i.data).join("+")
  action failed(reason: string):
    log = log + " " + reason
  action more:
    log = log + " more"
  view:
    column width=400:
      column height=120 dragenter=around dragleave=away drop=anything dropAccept="files" testId="outer":
        row width=200 height=60 dragenter=enter dragover=over dragleave=leave drop=pictures dropAccept="image/*" error=failed testId="pictures"
      row height=40 drop=words dropAccept="text/uri-list, text/plain" testId="words"
      row height=40 drop=words dropAccept="text/plain" testId="plain"
      scroll height=80 testId="scroller":
        row height=200
        row height=60 drop=anything dropAccept=".csv" testId="deep"
      text log testId="log"
      text paths testId="paths"
"#;

/// The window thread of a page, and the application that drags over it.
struct Stand {
    page: Display<Standard>,
    drops: Drops,
    files: Files,
    offer: Arc<Offer>,
    wake: mpsc::Sender<()>,
    woken: mpsc::Receiver<()>,
}

impl Stand {
    fn new(source: &str) -> Self {
        let (wake, woken) = mpsc::channel();
        Self {
            page: open(source),
            drops: Drops::default(),
            files: Files::default(),
            offer: Offer::new(Names::None, false, false),
            wake,
            woken,
        }
    }

    fn targets(&self) -> Targets {
        self.page.targets()
    }

    /// A turn of the engine as the window runs it. Returns what the window has to say.
    fn turn(&mut self) -> Option<String> {
        send(&mut self.page, Input::Tick);
        let wake = self.wake.clone();
        let ended = move || wake.send(()).unwrap();
        let why = (self.page)
            .follow_drag(&mut self.drops, &mut self.files, &ended)
            .unwrap();
        show(&mut self.page);
        why
    }

    fn carry(&mut self, files: Names, text: bool, link: bool) {
        self.offer = Offer::new(files, text, link);
    }

    fn carry_files(&mut self, paths: &[PathBuf]) {
        let files = names(paths.to_vec(), |_| None);
        self.carry(files, false, false);
    }

    /// Hold the drag over a client pixel, and ask what Windows would hear there.
    fn hold(&mut self, at: (i32, i32)) -> Option<&'static str> {
        self.targets().drag_over(&self.offer, at);
        self.turn();
        self.targets().takes_drop(&self.offer)
    }

    /// Release the files at a client pixel, and wait for their copy.
    fn release(&mut self, at: (i32, i32)) -> Option<String> {
        assert_eq!(self.hold(at), Some("Files"));
        let (tx, opened) = mpsc::channel();
        tx.send(self.offer.open()).unwrap();
        self.targets().dropped(&self.offer, at, Data::Files(opened));
        assert_eq!(self.turn(), None, "the copy has not ended");
        self.woken.recv_timeout(Duration::from_secs(20)).unwrap();
        self.turn()
    }

    fn release_text(&mut self, at: (i32, i32), text: Option<&str>, link: Option<&str>) {
        let data = Data::Text {
            text: text.map(str::to_owned),
            link: link.map(str::to_owned),
        };
        self.targets().dropped(&self.offer, at, data);
        self.turn();
    }

    /// What the page wrote since the last call.
    fn log(&mut self, seen: &mut usize) -> String {
        let all = text(&self.page, "log");
        all[std::mem::replace(seen, all.len())..].trim().to_owned()
    }
}

fn text(page: &Display<Standard>, name: &str) -> String {
    let node = page.host.find(name).unwrap();
    page.host.snapshot().name(node).unwrap_or_default()
}

fn place(page: &Display<Standard>, name: &str) -> (i32, i32) {
    let [x, y, w, h] = bounds(page, name);
    (x + w / 2, y + h / 2)
}

fn files(folder: &Path, all: &[&str]) -> Vec<PathBuf> {
    let write = |name: &&str| {
        let path = folder.join(name);
        std::fs::write(&path, *name).unwrap();
        path
    };
    all.iter().map(write).collect()
}

#[test]
fn two_files_drop_only_where_every_kind_is_taken() {
    let folder = tempfile::tempdir().unwrap();
    let mut stand = Stand::new(PAGE);
    let mut seen = 0;
    let at = place(&stand.page, "pictures");

    // One of the two is refused here. The nearest target decides, and not the one around it.
    stand.carry_files(&files(folder.path(), &["one.png", "notes.txt"]));
    assert_eq!(stand.hold(at), None);
    let (_, opened) = mpsc::channel();
    let targets = stand.targets();
    targets.dropped(&stand.offer, at, Data::Files(opened));
    stand.turn();
    assert_eq!(stand.log(&mut seen), "");

    stand.carry_files(&files(folder.path(), &["one.png", "TWO.JPG"]));
    assert_eq!(stand.hold(at), Some("Files"));
    assert_eq!(stand.log(&mut seen), "around enter Files over");
    assert_eq!(stand.hold(at), Some("Files"));
    assert_eq!(stand.log(&mut seen), "", "a drag that rests is silent");
    assert_eq!(stand.release(at), None);
    assert_eq!(
        stand.log(&mut seen),
        "away pictures one.png:image/png:7+TWO.JPG:image/jpeg:7"
    );
    // The app gets handles, and never the folder that the files came from.
    let paths = text(&stand.page, "paths");
    assert_eq!(paths.split('|').count(), 2);
    for path in paths.split('|') {
        assert!(path.starts_with("app:/tmp/picked/"), "{path}");
    }
}

#[test]
fn a_drag_that_leaves_ends_its_preview() {
    let folder = tempfile::tempdir().unwrap();
    let mut stand = Stand::new(PAGE);
    let mut seen = 0;
    stand.carry_files(&files(folder.path(), &["one.png"]));
    let inner = place(&stand.page, "pictures");
    stand.hold(inner);
    stand.log(&mut seen);
    let [x, y, w, h] = bounds(&stand.page, "outer");
    assert_eq!(stand.hold((x + w - 4, y + h - 4)), Some("Files"));
    assert_eq!(stand.log(&mut seen), "leave");
    stand.targets().drag_left();
    assert_eq!(stand.targets().takes_drop(&stand.offer), None);
    stand.turn();
    assert_eq!(stand.log(&mut seen), "away");
}

#[test]
fn text_and_links_arrive_as_items() {
    let mut stand = Stand::new(PAGE);
    let mut seen = 0;
    let (words, plain) = (place(&stand.page, "words"), place(&stand.page, "plain"));
    stand.carry(Names::None, true, false);
    assert_eq!(stand.hold(place(&stand.page, "pictures")), None);
    assert_eq!(stand.hold(plain), Some("text/plain"));
    stand.release_text(plain, Some("two\nlines"), None);
    assert_eq!(stand.log(&mut seen), "words text/plain=two\nlines");

    let link = "https://example.com/?a=1,2";
    stand.carry(Names::None, true, true);
    assert_eq!(stand.hold(words), Some("text/uri-list,text/plain"));
    stand.release_text(words, Some("Example"), Some(link));
    let both = format!("words text/uri-list={link}+text/plain=Example");
    assert_eq!(stand.log(&mut seen), both);

    stand.carry(Names::None, false, true);
    assert_eq!(stand.hold(plain), None);
}

#[test]
fn a_drop_reaches_the_target_where_the_scroll_shows_it() {
    let folder = tempfile::tempdir().unwrap();
    let mut stand = Stand::new(PAGE);
    let mut seen = 0;
    let [x, y, _, h] = bounds(&stand.page, "scroller");
    let at = (x + 30, y + h - 20);
    stand.carry_files(&files(folder.path(), &["table.csv"]));
    assert_eq!(stand.hold(at), None, "the target is out of view");
    send(&mut stand.page, Input::Wheel(at.0, at.1, 1000.));
    // The content moves under a drag that rests.
    stand.turn();
    assert_eq!(stand.targets().takes_drop(&stand.offer), Some("Files"));
    assert_eq!(stand.release(at), None);
    assert_eq!(stand.log(&mut seen), "anything table.csv30,40");
}

#[test]
fn a_file_over_the_limit_is_refused_by_name() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("film.png");
    let file = std::fs::File::create(&path).unwrap();
    file.set_len((512 << 20) + 1).unwrap();
    let all = [files(folder.path(), &["one.png"]), vec![path]].concat();
    let mut stand = Stand::new(PAGE);
    let mut seen = 0;
    stand.carry_files(&all);
    // The app hears it from the target that has `error`.
    let at = place(&stand.page, "pictures");
    assert_eq!(stand.release(at), None);
    let heard = stand.log(&mut seen);
    assert!(heard.ends_with("copy-failed"), "{heard}");
    // Without a listener the window says it, and the next drop works.
    let [x, y, w, h] = bounds(&stand.page, "outer");
    let at = (x + w - 4, y + h - 4);
    let why = stand.release(at).unwrap();
    assert!(
        why.contains("“film.png”") && why.contains("512 MiB"),
        "{why}"
    );
    stand.carry_files(&all[..1]);
    assert_eq!(stand.release(at), None);
    assert!(stand.log(&mut seen).contains("anything one.png"));
}

#[test]
fn only_files_that_the_picker_would_return_have_names() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let all = files(root, &["a.txt", "b.LNK"]);
    let named = |paths: &[PathBuf]| match names(paths.to_vec(), |_| Some(all[0].clone())) {
        Names::Files(files) => files.into_iter().map(|(_, name)| name).collect(),
        _ => Vec::new(),
    };
    // A shortcut gives the file that it points to.
    assert_eq!(named(&all), ["a.txt", "a.txt"]);
    let broken = names(vec![all[1].clone()], |_| None);
    assert_eq!(broken, Names::None);
    let to_folder = names(vec![all[1].clone()], |_| Some(root.into()));
    assert_eq!(to_folder, Names::None);
    assert!(named(&[all[0].clone(), root.into()]).is_empty(), "a folder");
    assert!(named(&[root.join("gone.txt")]).is_empty());
    assert_eq!(named(&vec![all[0].clone(); 64]).len(), 64);
    assert!(named(&vec![all[0].clone(); 65]).is_empty(), "too many");
    #[cfg(unix)]
    {
        let link = root.join("link.txt");
        std::os::unix::fs::symlink(&all[0], &link).unwrap();
        assert!(named(&[link]).is_empty(), "a link of the file system");
    }
}

#[test]
fn no_target_takes_files_whose_names_are_not_read_yet() {
    let folder = tempfile::tempdir().unwrap();
    let mut stand = Stand::new(PAGE);
    let at = place(&stand.page, "pictures");
    stand.carry(Names::Reading, false, false);
    assert_eq!(stand.hold(at), None);
    let read = names(files(folder.path(), &["one.png"]), |_| None);
    assert!(stand.targets().drag_named(&stand.offer, read));
    stand.turn();
    assert_eq!(stand.targets().takes_drop(&stand.offer), Some("Files"));
}
