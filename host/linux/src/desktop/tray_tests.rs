use super::*;
use std::time::{Duration, Instant};

const APP: &str = r#"component App:
  state waiting = 1
  state muted = false
  state tried = 0
  action show:
    focus()
  action away:
    tried = tried + 1
    hideWindow()
  action more:
    waiting = waiting + 1
  action mute:
    muted = !muted
  view:
    column:
      button -exact-menu="status" aria-label="Sessions" title=`${waiting} waiting` popovertarget="tools" press=show testId="item":
        image "symbol:star-fill" width=16 height=16
      column id="tools" popover="auto" role="menu":
        button "Show _window" press=show popovertarget="tools" popovertargetaction="hide"
        hr
        button "Mute" press=mute popovertarget="tools" popovertargetaction="hide" aria-checked=muted
        button "More" press=more popovertarget="tools" popovertargetaction="hide" disabled=muted
      text `Tried ${tried}`
      button "Hide" press=away
"#;

/// A panel on the session bus.
struct Panel {
    bus: DBusConnection,
    context: glib::MainContext,
    item: Rc<RefCell<Option<String>>>,
    owner: Option<gio::OwnerId>,
}

impl Panel {
    fn new(context: &glib::MainContext) -> Self {
        let address =
            gio::dbus_address_get_for_bus_sync(gio::BusType::Session, gio::Cancellable::NONE);
        let flags = Flags::AUTHENTICATION_CLIENT | Flags::MESSAGE_BUS_CONNECTION;
        let bus = DBusConnection::for_address_sync(
            &address.unwrap(),
            flags,
            None,
            gio::Cancellable::NONE,
        )
        .unwrap();
        let node = gio::DBusNodeInfo::for_xml(
            r#"<node><interface name="org.kde.StatusNotifierWatcher">
            <method name="RegisterStatusNotifierItem"><arg type="s"/></method>
            <property name="IsStatusNotifierHostRegistered" type="b" access="read"/>
            </interface></node>"#,
        )
        .unwrap();
        let item = Rc::new(RefCell::default());
        let registered = item.clone();
        bus.register_object(WATCHER_PATH, &node.lookup_interface(WATCHER).unwrap())
            .method_call(move |_, _, _, _, _, args, reply| {
                registered.replace(args.child_value(0).get::<String>());
                reply.return_value(None);
            })
            .property(|_, _, _, _, _| true.to_variant())
            .build()
            .unwrap();
        Self {
            bus,
            context: context.clone(),
            item,
            owner: None,
        }
    }

    fn open(&mut self) {
        let flags = gio::BusNameOwnerFlags::NONE;
        let owner =
            gio::bus_own_name_on_connection(&self.bus, WATCHER, flags, |_, _| {}, |_, _| {});
        self.owner = Some(owner);
        self.until("a registration", |p| p.item.borrow().is_some());
    }

    fn quit(&mut self) {
        gio::bus_unown_name(self.owner.take().unwrap());
        self.item.take();
    }

    fn until(&self, what: &str, done: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(start.elapsed() < Duration::from_secs(20), "no {what}");
            self.context.iteration(false);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn call(&self, path: &str, interface: &str, method: &str, args: Variant) -> Variant {
        let item = self.item.borrow().clone();
        let (none, wait) = (gio::DBusCallFlags::NONE, 5000);
        self.bus
            .call_sync(
                item.as_deref(),
                path,
                interface,
                method,
                Some(&args),
                None,
                none,
                wait,
                gio::Cancellable::NONE,
            )
            .unwrap()
    }

    /// Each row's number, label, whether it can be chosen and whether it is on.
    fn menu(&self) -> Vec<(i32, String, bool, bool)> {
        let args = (0i32, -1i32, Vec::<String>::new()).to_variant();
        let reply = self.call(MENU_PATH, MENU, "GetLayout", args);
        let rows = reply.child_value(1).child_value(2);
        let row = |row: Variant| {
            let (id, p, _): (i32, Properties, Vec<Variant>) = row.as_variant()?.get()?;
            let label = p.get("label").and_then(|v| v.get()).unwrap_or_default();
            let enabled = p.get("enabled").is_none_or(|v| v.get() == Some(true));
            Some((id, label, enabled, p.contains_key("toggle-state")))
        };
        rows.iter().filter_map(row).collect()
    }

    fn click(&self, label: &str) {
        let id = self
            .menu()
            .into_iter()
            .find(|row| row.1 == label)
            .unwrap()
            .0;
        let args = (id, "clicked", 0i32.to_variant(), 0u32).to_variant();
        self.call(MENU_PATH, MENU, "Event", args);
    }

    fn tip(&self) -> String {
        let args = (ITEM, "ToolTip").to_variant();
        let reply = self.call(ITEM_PATH, "org.freedesktop.DBus.Properties", "Get", args);
        let tip = reply.child_value(0).as_variant().unwrap();
        tip.child_value(2).get().unwrap()
    }

    /// The app asks for a panel after it registers, so a first try can be too early.
    fn put_away(&self) {
        self.until("hidden window", |_| !hide());
    }

    fn window(&self, visible: bool) {
        let shown = |_: &Self| on_gtk(|w| w.is_visible()) == visible;
        self.until(&format!("window with visible={visible}"), shown);
    }
}

fn on_gtk<T: Send + 'static>(run: impl Fn(&Window) -> T + Send + 'static) -> T {
    let (tx, rx) = mpsc::channel();
    glib::MainContext::default().invoke(move || {
        let window = Window::list_toplevels().into_iter().next();
        if let Some(window) = window.and_downcast::<Window>() {
            let _ = tx.send(run(&window));
        }
    });
    rx.recv().unwrap()
}

fn find(window: &Window, wanted: impl Fn(&Widget) -> bool) -> Option<Widget> {
    let mut widgets = Vec::from_iter(window.child());
    while let Some(widget) = widgets.pop() {
        if widget.is_mapped() && wanted(&widget) {
            return Some(widget);
        }
        let children = std::iter::successors(widget.first_child(), |w| w.next_sibling());
        widgets.extend(children);
    }
    None
}

fn reads(window: &Window, text: &str) -> bool {
    let reads = |w: &Widget| w.downcast_ref::<Label>().is_some_and(|l| l.text() == text);
    find(window, reads).is_some()
}

/// Press the page's only button. Returns whether the window shows it.
fn hide() -> bool {
    on_gtk(|window| {
        let button = find(window, |w| w.is::<Button>()).and_downcast::<Button>();
        button.inspect(|b| b.emit_clicked()).is_some()
    })
}

fn operate(context: &glib::MainContext) {
    let mut panel = Panel::new(context);
    let labels = |p: &Panel| p.menu().into_iter().map(|row| row.1).collect::<Vec<_>>();
    panel.until("page", |_| hide());
    // The page shows the attempt only after the window has answered it.
    panel.until("attempt", |_| on_gtk(|w| reads(w, "Tried 1")));
    panel.window(true);
    panel.open();
    assert_eq!(
        labels(&panel),
        ["Show __window", "", "Mute", "More", "", "Quit"]
    );
    panel.put_away();
    panel.click("More");
    panel.until("new tip", |p| p.tip() == "2 waiting");
    let before = panel.menu();
    panel.click("Mute");
    panel.until("check mark", |p| p.menu()[2].3);
    let after = panel.menu();
    assert!(!after[3].2, "More is disabled");
    assert_eq!(before[2].0, after[2].0, "a row keeps its number");
    panel.click("Show __window");
    panel.window(true);

    on_gtk(|w| w.close());
    panel.window(false);
    let args = (0i32, 0i32).to_variant();
    panel.call(ITEM_PATH, ITEM, "Activate", args);
    panel.window(true);

    on_gtk(|w| w.close());
    panel.window(false);
    panel.quit();
    panel.window(true);
    panel.open();
    panel.put_away();
    panel.click("Quit");
}

#[test]
#[ignore = "requires a GTK display and a session bus"]
fn seeded_a_status_item_keeps_the_app_without_its_window() {
    let plan = contract::compile(APP).unwrap();
    let root = tempfile::tempdir().unwrap();
    let id = r#"{"app": {"id": "dev.exact.tray", "name": "Tray"}}"#;
    std::fs::write(root.path().join("app.json"), id).unwrap();
    let app = api::describe(root.path(), &plan, false).unwrap();
    gtk4::init().unwrap();
    let panel = std::thread::spawn(|| {
        let context = glib::MainContext::new();
        let run = || context.with_thread_default(|| operate(&context)).unwrap();
        // The app would run on without its panel.
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).is_err() {
            std::process::exit(101);
        }
    });
    windows::run::<false, _>(app, plan, LaunchUrl::default(), false, |_| Ok(())).unwrap();
    panel.join().unwrap();
}

#[test]
fn seeded_the_page_leaves_a_status_item_to_the_panel() {
    let plan = contract::compile(APP).unwrap();
    assert!(Spec::read("dev.exact.tray", &plan).unwrap().quit);
    let links = api::window_links(&plan);
    let mut host: crate::Host =
        crate::Host::boot_product(plan, "/", (), (), (360, 280), links).unwrap();
    host.frame().unwrap();
    let item = host.find("item").unwrap();
    assert!(!host.stage().controls.iter().any(|c| c.node == item));
    let [status] = host.statuses() else {
        panic!("one item");
    };
    let (button, tip) = (status.button.clone(), status.tip.clone());
    assert_eq!((button.node, tip.as_str()), (item, "1 waiting"));
    host.press_placed(item, button.generation + 1).unwrap();
    assert_eq!(host.take_window(), None);
    host.press_placed(item, button.generation).unwrap();
    assert_eq!(host.take_window(), Some(true));

    let own = APP.replace(
        "    column:\n",
        "    column -exact-menu-remove=\"status-quit\":\n",
    );
    assert_ne!(own, APP);
    let plan = contract::compile(&own).unwrap();
    assert!(!Spec::read("dev.exact.tray", &plan).unwrap().quit);
}

#[test]
fn seeded_icon_pixels_are_straight_and_start_with_alpha() {
    let drawn = render(|cr, side| {
        cr.set_source_rgba(1., 0.5, 0., 0.5);
        cr.rectangle(0., 0., side / 2., side);
        cr.fill().ok()
    });
    let sizes = drawn.iter().map(|(w, h, bytes)| (*w, *h, bytes.len()));
    assert!(sizes.eq([(22, 22, 22 * 22 * 4), (44, 44, 44 * 44 * 4)]));
    let first = &drawn[0].2[..4];
    let close = |(a, b): (&u8, i16)| (i16::from(*a) - b).abs() <= 2;
    assert!(first.iter().zip([128, 255, 128, 0]).all(close), "{first:?}");
    assert_eq!(drawn[0].2[21 * 4..22 * 4], [0; 4]);
}
