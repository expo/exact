use super::*;
use layers::{
    bounds,
    tests::{in_window, labelled, xdotool, Hand},
};
use std::{
    path::Path,
    process::{Child, Command},
    time::Duration,
};

#[test]
fn a_target_takes_the_files_that_its_list_names() {
    let files = |names: &[&str]| -> Files {
        let named = names
            .iter()
            .map(|name| (PathBuf::from(name), (*name).to_owned()));
        named.collect()
    };
    let photo_and_table = files(&["été.PNG", "sales.csv"]);
    for accept in [
        "image/*, .csv",
        "files",
        "*/*",
        "x-exact/file",
        "image/png,text/csv",
    ] {
        assert!(takes(accept, &photo_and_table), "{accept}");
    }
    for accept in ["image/*", ".csv", ".zip"] {
        assert!(!takes(accept, &photo_and_table), "{accept}");
    }
}

#[test]
fn a_target_takes_only_a_few_regular_local_files() {
    let folder = tempfile::tempdir().unwrap();
    let [table, link, trip] = ["sales.csv", "link.csv", "trip.csv"].map(|n| folder.path().join(n));
    std::fs::write(&table, "a,b\n").unwrap();
    std::os::unix::fs::symlink(&table, &link).unwrap();
    std::fs::create_dir(&trip).unwrap();
    let reads = |second: Option<&PathBuf>| {
        named(vec![Some(table.clone()), second.cloned()]).is_some_and(|files| files.len() == 2)
    };
    assert!(reads(Some(&table)));
    assert!(!reads(Some(&link)));
    assert!(!reads(Some(&trip)));
    // GIO has no path for a file that is only on a server.
    assert!(!reads(None));
    assert!(named(vec![Some(table.clone()); MAX_BATCH]).is_some());
    assert!(named(vec![Some(table); MAX_BATCH + 1]).is_none());
}

#[test]
fn a_second_drop_during_an_import_fails_and_leaves_the_first_alone() {
    let plan = contract::compile(
        r#"component App:
  state trail = ""
  action receive(e: DragEvent):
    trail = `${trail}${e.files.map(f => f.name).join("+")} `
  action failed(reason: string):
    trail = `${trail}${reason} `
  view:
    column:
      column dropAccept=".csv" drop=receive error=failed testId="target":
        text testId="trail" trail
"#,
    )
    .unwrap();
    let links = api::desktop_links();
    let mut host: crate::Host =
        crate::Host::boot_product(plan, "/", (), (), (300, 300), links).unwrap();
    host.frame().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let mut store = files::Store::default();
    let mut session = Session::default();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut release = |host: &mut crate::Host, store: &mut files::Store, id, name| {
        let path = folder.path().join(name);
        std::fs::write(&path, "a,b\n").unwrap();
        let node = host.find("target").unwrap();
        let (answer, taken) = oneshot::channel();
        let landing = Landing {
            id,
            target: Target {
                visit: 0,
                node,
                generation: 0,
            },
            receiver: host.engine.drop_receiver(node).unwrap(),
            point: [1.; 4],
            answer,
        };
        copy(store, landing, vec![path], &mut session, &tx, None, host).unwrap();
        taken
    };
    let mut first = release(&mut host, &mut store, 1, "first.csv");
    let mut second = release(&mut host, &mut store, 2, "second.csv");
    assert_eq!(second.try_recv(), Ok(Some(false)));
    let Action::Transfer(event) = rx.recv_timeout(Duration::from_secs(5)).unwrap() else {
        panic!("no copies")
    };
    let Event::Copied(copied) = *event else {
        panic!("no copies")
    };
    deliver(&mut store, copied, &mut session, &mut host).unwrap();
    assert_eq!(first.try_recv(), Ok(Some(true)));
    host.frame().unwrap();
    assert_eq!(host.text("trail").unwrap(), "copy-failed first.csv ");
}

const APP: &str = r##"component App:
  state trail = ""
  state got: Picked[] = []
  state types = ""
  state card = "No card"
  state shows = true
  action hear(what: string):
    trail = `${trail}${what} `
  action over(e: DragEvent):
    types = `${e.types.join("+")} ${e.files.length} ${e.dropEffect}`
  action receive(e: DragEvent):
    trail = `${trail}drop `
    got = e.files
  action failed(reason: string):
    trail = `${trail}${reason} `
  action keep(e: DragEvent):
    card = e.items.map((item) => item.data).join("")
  action remove:
    shows = false
  view:
    column width=400 height=500:
      column dragenter=hear("around") dragleave=hear("past"):
        if shows:
          column height=80 dropAccept="image/*, .csv" dragenter=hear("enter") dragover=over dragleave=hear("leave") drop=receive error=failed:
            text "Pictures and tables"
      column height=80 dropAccept="image/*" dragenter=hear("wrong") drop=receive:
        text "Pictures"
      column height=60 dropAccept="x-exact/card" drop=keep:
        text card
      link href="/" draggable=true dataTransfer=DataTransfer(text="Oak", type="x-exact/card", data="oak-1") dragstart=hear("lift") height=40:
        text "Oak"
      column dropAccept=".csv" dragenter=hear("outer") dragleave=hear("left") drop=receive:
        column height=40 dropAccept="image/*" dragenter=hear("inner") drop=receive:
          text "Picture of a table"
      button "Remove" press=remove
      text `Trail ${trail}`
      text `Types ${types}`
      for file in got key=file.path:
        text `${file.name} ${file.type} ${file.size} ${file.path.startsWith("app:/tmp/picked/")}`
"##;

/// Makes a second process of a test the file manager that offers the files in this folder.
const OFFERED: &str = "EXACT_DRAG_OFFERED";

/// The other application. It writes `begun`, and then the operation that ended its drag.
fn offer_files(folder: &Path) {
    gtk4::init().unwrap();
    let order = std::fs::read_to_string(folder.join("order")).unwrap();
    let files: Vec<_> = order.lines().map(gtk4::gio::File::for_path).collect();
    let window = Window::builder()
        .title("Exact file manager")
        .default_width(200)
        .default_height(200)
        .build();
    let source = gtk4::DragSource::new();
    source.set_actions(DragAction::COPY | DragAction::MOVE);
    let list = gdk::FileList::from_array(&files);
    source.set_content(Some(&gdk::ContentProvider::for_value(&list.to_value())));
    let said = folder.join("said");
    let begun = said.clone();
    source.connect_drag_begin(move |_, _| std::fs::write(&begun, "begun").unwrap());
    let ended = Rc::new(Cell::new(false));
    let end = ended.clone();
    source.connect_drag_end(move |_, drag, _| {
        std::fs::write(&said, format!("{:?}", drag.selected_action())).unwrap();
        end.set(true);
    });
    window.add_controller(source);
    window.present();
    while !ended.get() {
        glib::MainContext::default().iteration(true);
    }
}

struct Manager {
    process: Child,
    folder: tempfile::TempDir,
}

impl Drop for Manager {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

async fn wait(what: &str, mut read: impl FnMut() -> bool) {
    for _ in 0..500 {
        if read() {
            return;
        }
        glib::timeout_future(Duration::from_millis(20)).await;
    }
    panic!("no {what}");
}

impl Manager {
    /// Presses in the window of the other application and drags the files out of it.
    async fn lift(test: &str, files: &[&Path]) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let order: Vec<_> = files.iter().map(|file| file.to_str().unwrap()).collect();
        std::fs::write(folder.path().join("order"), order.join("\n")).unwrap();
        let process = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", &format!("desktop::{test}")])
            .env(OFFERED, folder.path())
            .spawn()
            .unwrap();
        let manager = Self { process, folder };
        let search = [
            "search",
            "--sync",
            "--onlyvisible",
            "--name",
            "^Exact file manager$",
        ];
        xdotool(&[&search[..], &["windowmove", "--sync", "%1", "700", "100"]].concat()).await;
        xdotool(&["mousemove", "800", "200", "mousedown", "1"]).await;
        for step in 0..100 {
            if manager.said() == "begun" {
                return manager;
            }
            let x = (770 - step % 2 * 20).to_string();
            xdotool(&["mousemove", &x, "200"]).await;
        }
        panic!("the other application began no drag");
    }

    fn said(&self) -> String {
        std::fs::read_to_string(self.folder.path().join("said")).unwrap_or_default()
    }

    async fn release(self) -> String {
        xdotool(&["mouseup", "1"]).await;
        self.ended().await
    }

    /// Waits for the end of the drag in the other application.
    async fn ended(self) -> String {
        wait("end of the drag", || self.said() != "begun").await;
        self.said()
    }
}

/// Where the element that says `text` is on the display.
fn middle(hand: &Hand, text: &str) -> [i32; 2] {
    let label = labelled(hand.0.upcast_ref(), text).unwrap();
    let [x, y, w, h] = bounds(&label, &hand.0).unwrap();
    let (dx, dy) = hand.0.surface_transform();
    [x + w / 2 + dx as i32, y + h / 2 + dy as i32]
}

/// Moves the pointer over the element that says `text`, as a hand does.
async fn hover(hand: &Hand, text: &str) {
    let [x, y] = middle(hand, text);
    for step in [6, 4, 2, 0] {
        xdotool(&["mousemove", &(x + step).to_string(), &y.to_string()]).await;
    }
}

#[test]
#[ignore = "requires Xvfb with xdotool and no window manager"]
fn files_from_another_application_reach_the_target_that_takes_them() {
    if let Some(folder) = std::env::var_os(OFFERED) {
        return offer_files(Path::new(&folder));
    }
    let name =
        "drag::outside::tests::files_from_another_application_reach_the_target_that_takes_them";
    in_window(name, contract::compile(APP).unwrap(), async {
        let files = tempfile::tempdir().unwrap();
        let [photo, table, folder] =
            ["été 1.png", "sales.csv", "Trip.png"].map(|n| files.path().join(n));
        std::fs::write(
            &photo,
            include_bytes!("../../../../../apps/apple-images/assets/sample.png"),
        )
        .unwrap();
        std::fs::write(&table, "a,b\n").unwrap();
        std::fs::create_dir(&folder).unwrap();
        let hand = Hand::opened("Pictures and tables").await;
        let copy = format!("{:?}", DragAction::COPY);
        let says = |text: &str| labelled(hand.0.upcast_ref(), text).is_some();
        let none = format!("{:?}", DragAction::empty());
        let size = std::fs::metadata(&photo).unwrap().len();

        // Two files, in the order of the other application.
        let manager = Manager::lift(name, &[&table, &photo]).await;
        hover(&hand, "Pictures and tables").await;
        hand.shows("Trail around enter").await;
        hand.shows("Types Files 0 copy").await;
        assert_eq!(manager.release().await, copy);
        hand.shows("Trail around enter past drop").await;
        let photo_row = format!("été 1.png image/png {size} true");
        hand.shows("sales.csv text/csv 4 true").await;
        hand.shows(&photo_row).await;
        hand.eventually(|window| {
            let top = |text| {
                let label = labelled(window.upcast_ref(), text).unwrap();
                bounds(&label, window).unwrap()[1]
            };
            top("sales.csv text/csv 4 true") < top(&photo_row)
        })
        .await;

        // A target for pictures leaves a table alone, and no target takes a folder.
        for (file, target) in [(&table, "Pictures"), (&folder, "Pictures and tables")] {
            let manager = Manager::lift(name, &[file]).await;
            hover(&hand, target).await;
            glib::timeout_future(Duration::from_millis(500)).await;
            assert_eq!(manager.release().await, none);
            assert!(says("Trail around enter past drop"), "{target}");
        }

        // Leaving the target ends the hover.
        let manager = Manager::lift(name, &[&photo]).await;
        hover(&hand, "Pictures and tables").await;
        hand.shows("Trail around enter past drop around enter")
            .await;
        hover(&hand, "Remove").await;
        let left = "Trail around enter past drop around enter leave past";
        hand.shows(left).await;
        assert_eq!(manager.release().await, none);

        // A target around the nearest one hears only a drag that it takes too.
        let manager = Manager::lift(name, &[&photo]).await;
        hover(&hand, "Picture of a table").await;
        hand.shows(&format!("{left} inner")).await;
        assert_eq!(manager.release().await, copy);
        hand.shows(&format!("{left} inner drop")).await;

        // A drag inside the app keeps its own way.
        hover(&hand, "Oak").await;
        xdotool(&["mousedown", "1"]).await;
        let lifted = &format!("{left} inner drop lift");
        for _ in 0..20 {
            hover(&hand, "Remove").await;
            if says(lifted) {
                break;
            }
            hover(&hand, "Oak").await;
        }
        hand.shows(lifted).await;
        hover(&hand, "No card").await;
        glib::timeout_future(Duration::from_millis(300)).await;
        xdotool(&["mouseup", "1"]).await;
        hand.shows("oak-1").await;
        hand.0.close();
    });
}

#[test]
#[ignore = "requires Xvfb with xdotool and no window manager"]
fn a_dropped_file_that_cannot_be_copied_runs_error_once() {
    if let Some(folder) = std::env::var_os(OFFERED) {
        return offer_files(Path::new(&folder));
    }
    let name = "drag::outside::tests::a_dropped_file_that_cannot_be_copied_runs_error_once";
    in_window(name, contract::compile(APP).unwrap(), async {
        let files = tempfile::tempdir().unwrap();
        let [kept, gone] = ["kept.csv", "gone.csv"].map(|name| files.path().join(name));
        std::fs::write(&kept, "a").unwrap();
        std::fs::write(&gone, "b").unwrap();
        let hand = Hand::opened("Pictures and tables").await;
        let copy = format!("{:?}", DragAction::COPY);
        let manager = Manager::lift(name, &[&kept, &gone]).await;
        hover(&hand, "Pictures and tables").await;
        hand.shows("Trail around enter").await;
        std::fs::remove_file(&gone).unwrap();
        // GDK keeps the operation of the hover on X11, also when the drop fails.
        manager.release().await;
        hand.shows("Trail around enter past leave copy-failed")
            .await;

        // The next drop finds the target as it was.
        let manager = Manager::lift(name, &[&kept]).await;
        hover(&hand, "Pictures and tables").await;
        hand.shows("Trail around enter past leave copy-failed around enter")
            .await;
        assert_eq!(manager.release().await, copy);
        hand.shows("kept.csv text/csv 1 true").await;
        hand.shows("Trail around enter past leave copy-failed around enter past drop")
            .await;
        hand.0.close();
    });
}

#[test]
#[ignore = "requires Xvfb with xdotool and no window manager"]
fn a_release_beside_the_target_ends_the_drag() {
    if let Some(folder) = std::env::var_os(OFFERED) {
        return offer_files(Path::new(&folder));
    }
    let name = "drag::outside::tests::a_release_beside_the_target_ends_the_drag";
    in_window(name, contract::compile(APP).unwrap(), async {
        let files = tempfile::tempdir().unwrap();
        let table = files.path().join("sales.csv");
        std::fs::write(&table, "a,b\n").unwrap();
        let hand = Hand::opened("Pictures and tables").await;
        let manager = Manager::lift(name, &[&table]).await;
        hover(&hand, "Pictures and tables").await;
        hand.shows("Trail around enter").await;
        // The other application has the answer to its last motion.
        glib::timeout_future(Duration::from_millis(300)).await;
        // The window is busy while the pointer leaves the target and the button goes up, so the
        // other application still sees the copy that the target offered.
        let [x, y] = middle(&hand, "Remove").map(|at| at.to_string());
        let moved = Command::new("xdotool")
            .args(["mousemove", &x, &y, "mouseup", "1"])
            .status();
        assert!(moved.unwrap().success());
        std::thread::sleep(Duration::from_millis(500));
        manager.ended().await;
        hand.shows("Trail around enter leave past").await;

        // The next drag jumps to the corner of the window, which is the corner of the target.
        // GDK does not see a drag in the corner of the display.
        hand.run(&["windowmove", "--sync", "%1", "50", "50"]).await;
        let manager = Manager::lift(name, &[&table]).await;
        let (dx, dy) = hand.0.surface_transform();
        let [x, y] = [dx, dy].map(|at| (at + 50.).to_string());
        xdotool(&["mousemove", &x, &y]).await;
        hand.shows("Trail around enter leave past around enter")
            .await;
        assert_eq!(manager.release().await, format!("{:?}", DragAction::COPY));
        hand.shows("sales.csv text/csv 4 true").await;
        hand.0.close();
    });
}
