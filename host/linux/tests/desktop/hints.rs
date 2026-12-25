//! Hints that a pointer or the keyboard opens beside a button (LLP 1231.000 D27).
use super::*;

const SOURCE: &str = r#"component App
  state n = 0
  action act
    n = n + 1
  view
    column width=400 height=300 padding=100
      scroll height=60
        for label in ["One", "Two", "Three"] key=label
          Row(label=label, act=act)
      text `Presses ${n}`
      button "Open" commandfor="box" command="show-modal"
      dialog id="box" aria-label="Box" width=200 height=100
        button "Inside" press=act interestfor="inside"
        text "About Inside" id="inside" popover="hint"
component Row(label: string, act: action)
  view
    column height=40
      button label press=act interestfor="tip" aria-describedby="tip" width=120 height=30
      column id="tip" role="tooltip" popover="hint" position-area="bottom" height=50
        text `About ${label}`
"#;

fn named<'a>(frame: &'a Frame, name: &str) -> Option<&'a Control> {
    frame.controls.iter().find(|c| c.name == name)
}

fn host(source: &str) -> Host {
    let plan = contract::compile(source).unwrap();
    Host::boot_product(plan, "/", (), (), (400, 300), api::desktop_links()).unwrap()
}

/// The frame after the presenter asks for the hint of this button.
fn open(source: &str, button: Option<Target>) -> Frame {
    let ask = Action::Hint(button);
    let actions = [Action::Presented(1), ask, Action::Presented(2), Action::End];
    replies(host(source), actions).pop().unwrap()
}

#[test]
fn each_row_opens_its_own_hint() {
    let closed = open(SOURCE, None);
    assert!(named(&closed, "About Two").is_none());
    for label in ["One", "Two"] {
        let button = named(&closed, label).unwrap();
        assert_eq!(button.description, format!("About {label}"));
        assert!(button.parent.is_some(), "{label} is not in the scroller");
        let frame = open(SOURCE, Some(button.target));
        let tips = frame.controls.iter();
        let tips: Vec<_> = tips.filter(|c| c.name.starts_with("About")).collect();
        assert!(!tips.is_empty());
        assert!(tips.iter().all(|c| c.name == format!("About {label}")));
        // The hint has no scroller around it.
        let mut roots = frame.controls.iter().filter(|c| c.meta.popover.is_some());
        assert_eq!(roots.next().unwrap().parent, None);
        assert!(roots.next().is_none());
    }
    let mut stale = named(&closed, "One").unwrap().target;
    stale.generation += 1;
    assert!(named(&open(SOURCE, Some(stale)), "About One").is_none());
}

#[test]
fn a_hint_closes_with_its_button() {
    let source = SOURCE.replace(
        r#"["One", "Two", "Three"]"#,
        r#"(n == 0 ? ["One", "Two"] : ["Two"])"#,
    );
    let mut host = host(&source);
    let frame = open(&source, None);
    let [one, two] = ["One", "Two"].map(|name| named(&frame, name).unwrap().target.node);
    let opener = |host: &Host| {
        let menus = host.surface().view.menus.unwrap();
        menus.hint.as_ref().map(|hint| hint.opener.node)
    };
    host.show_hint(Some(one));
    assert_eq!(opener(&host), Some(one));
    host.press(two).unwrap();
    host.frame().unwrap();
    assert_eq!(opener(&host), None);
    host.show_hint(Some(two));
    assert_eq!(opener(&host), Some(two));
}

#[test]
fn a_hint_takes_no_room_on_the_page() {
    let tip = r#"id="tip" popover="hint""#;
    let widths = [
        format!("text \"Saves a copy\" {tip}"),
        format!("column {tip}\n        text \"Saves a copy\""),
    ]
    .map(|hint| {
        let source = format!(
            r#"component App
  view
    column width=300
      button "Save" interestfor="tip" height=30
      {hint}
      button "Next" height=30
"#
        );
        let frame = replies(host(&source), [Action::End]).remove(0);
        let [save, next] = ["Save", "Next"].map(|name| named(&frame, name).unwrap());
        assert_eq!(next.rect.y, save.rect.y + save.rect.h, "{hint}");
        named(&open(&source, Some(save.target)), "Saves a copy")
            .unwrap()
            .rect
            .w
    });
    // Each root fits its text.
    assert_eq!(widths[0], widths[1]);
    assert!(widths[0] < 200, "{widths:?}");
}

fn find(root: &Widget, wanted: &dyn Fn(&Widget) -> bool) -> Option<Widget> {
    if wanted(root) {
        return Some(root.clone());
    }
    std::iter::successors(root.first_child(), WidgetExt::next_sibling)
        .find_map(|child| find(&child, wanted))
}

/// Drive the shown window. Each step ends when the hint has the wanted text.
struct Desk {
    window: Window,
    title: String,
}

impl Desk {
    fn hint(&self) -> Option<(String, gtk4::Popover)> {
        let popover = find(self.window.upcast_ref(), &|w| {
            w.is::<gtk4::Popover>() && w.accessible_role() == gtk4::AccessibleRole::Tooltip
        })?;
        let label = find(&popover, &|w| w.is::<gtk4::Label>())?;
        let popover = popover.downcast::<gtk4::Popover>().unwrap();
        let text = label.downcast::<gtk4::Label>().unwrap().text();
        popover.is_mapped().then(|| (text.into(), popover))
    }

    fn button(&self, name: &str) -> Widget {
        let named = |w: &Widget| {
            w.is::<Button>()
                && find(w, &|w| {
                    w.downcast_ref::<gtk4::Label>()
                        .is_some_and(|l| l.text() == name)
                })
                .is_some()
        };
        find(self.window.upcast_ref(), &named).unwrap_or_else(|| panic!("no button {name}"))
    }

    async fn until(&self, what: &str, mut ready: impl FnMut() -> bool) {
        let limit = Instant::now() + Duration::from_secs(20);
        while !ready() {
            assert!(Instant::now() < limit, "{what}: {:?}", self.hint());
            glib::timeout_future(Duration::from_millis(20)).await;
        }
    }

    async fn input(&self, args: &[&str]) {
        let mut child = std::process::Command::new("xdotool")
            .args(["search", "--onlyvisible", "--name", &self.title])
            .args(args)
            .spawn()
            .unwrap();
        self.until("xdotool", || child.try_wait().unwrap().is_some())
            .await;
    }

    async fn expect(&self, step: &str, text: Option<&str>) {
        self.until(step, || self.hint().map(|h| h.0).as_deref() == text)
            .await;
    }

    /// Wait for a line of text on the page.
    async fn shows(&self, text: &str) {
        let line = |w: &Widget| {
            w.downcast_ref::<gtk4::Label>()
                .is_some_and(|l| l.text() == text)
        };
        self.until(text, || find(self.window.upcast_ref(), &line).is_some())
            .await;
    }

    async fn hover(&self, widget: &Widget) {
        let bounds = widget.compute_bounds(&self.window).unwrap();
        let (dx, dy) = self.window.surface_transform();
        let x = (dx as f32 + bounds.x() + 20.).to_string();
        let y = (dy as f32 + bounds.y() + 10.).to_string();
        self.input(&["mousemove", "--window", "%1", &x, &y]).await;
    }
}

fn on_a_window<F: std::future::Future<Output = ()> + 'static>(
    delays: [Option<u16>; 2],
    steps: impl FnOnce(Rc<Desk>) -> F + 'static,
) {
    let plan = contract::compile(SOURCE).unwrap();
    let title = format!("Hints-{}", std::process::id());
    let name = title.clone();
    let done = Rc::new(Cell::new(false));
    let ended = done.clone();
    glib::spawn_future_local(async move {
        let window = loop {
            let mut all = Window::list_toplevels().into_iter();
            if let Some(w) = all.find_map(|w| w.downcast::<Window>().ok().filter(|w| w.is_mapped()))
            {
                break w;
            }
            glib::timeout_future(Duration::from_millis(20)).await;
        };
        let desk = Rc::new(Desk { window, title });
        let caption = |w: &Widget| {
            w.downcast_ref::<gtk4::Label>()
                .is_some_and(|l| l.text() == "One")
        };
        desk.until("first frame", || {
            find(desk.window.upcast_ref(), &caption).is_some()
        })
        .await;
        desk.input(&["windowfocus", "%1"]).await;
        desk.until("active", || desk.window.is_active()).await;
        steps(desk.clone()).await;
        ended.set(true);
        desk.window.close();
    });
    let options = Options {
        hint_delays: delays,
        ..Default::default()
    };
    let start = work::<false, _, _>(plan, false, HashMap::new(), |_| {
        Ok((api::Images::default(), (), ()))
    });
    window(name, options, start).unwrap();
    assert!(done.get(), "the steps did not finish");
}

#[gtk4::test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn the_pointer_opens_a_whole_hint_and_leaving_closes_it() {
    on_a_window([Some(50), None], |desk| async move {
        let one = desk.button("One");
        desk.hover(&one).await;
        desk.expect("hover", Some("About One")).await;
        let (_, popover) = desk.hint().unwrap();
        // The hint is 50 px high. The scroller shows 30 px below the button.
        desk.until("the hint's own height", || popover.height() >= 50)
            .await;
        assert!(one.compute_bounds(&desk.window).unwrap().height() <= 30.);
        assert!(popover
            .ancestor(gtk4::ScrolledWindow::static_type())
            .is_none());
        assert!(!popover.has_focus() && popover.focus_child().is_none());
        desk.input(&["mousemove", "--window", "%1", "2", "2"]).await;
        desk.expect("leave", None).await;
        desk.hover(&one).await;
        desk.expect("again", Some("About One")).await;
        desk.input(&["click", "1"]).await;
        desk.expect("press", None).await;
        desk.shows("Presses 1").await;
        desk.input(&["mousemove", "--window", "%1", "2", "2"]).await;
        desk.hover(&one).await;
        desk.expect("after a press", Some("About One")).await;
        desk.input(&["click", "5"]).await;
        desk.expect("scroll", None).await;
    });
}

#[gtk4::test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn the_keyboard_opens_a_hint_and_escape_closes_it() {
    on_a_window([None, Some(0)], |desk| async move {
        // A focus change without a key opens nothing.
        let one = desk.button("One");
        one.grab_focus();
        // Row two is partly hidden, so GTK scrolls it into view.
        desk.input(&["key", "Tab"]).await;
        desk.expect("Tab", Some("About Two")).await;
        let two = desk.button("Two");
        assert!(two.has_focus());
        desk.input(&["key", "Escape"]).await;
        desk.expect("Escape", None).await;
        assert!(two.has_focus());
        desk.input(&["key", "shift+Tab"]).await;
        desk.expect("Shift+Tab", Some("About One")).await;
        assert!(one.has_focus());
        desk.input(&["key", "space"]).await;
        desk.expect("Space", None).await;
        desk.shows("Presses 1").await;
        desk.button("Open").grab_focus();
        desk.input(&["key", "Return"]).await;
        desk.expect("dialog", Some("About Inside")).await;
        let inside = desk.button("Inside");
        // Escape closes the hint first and then the dialog.
        desk.input(&["key", "Escape"]).await;
        desk.expect("Escape in a dialog", None).await;
        assert!(inside.has_focus());
        // The press reaches the app only while the dialog is open.
        desk.input(&["key", "space"]).await;
        desk.shows("Presses 2").await;
        desk.input(&["key", "Escape"]).await;
        desk.until("the dialog closes", || !inside.is_mapped())
            .await;
    });
}
