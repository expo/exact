//! In-process `gio` D-Bus mock daemon over a private `dbus-daemon` for testing Linux Step 5d
//! services (`org.freedesktop.secrets`, `org.freedesktop.login1`,
//! `org.freedesktop.portal.Desktop`, `org.freedesktop.portal.Documents`).

use gio::glib::{
    self,
    prelude::*,
    variant::{Handle, ObjectPath, Variant, VariantTy},
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    ffi::c_int,
    fs,
    io::{BufRead, BufReader},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::ffi::OsStrExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    rc::Rc,
    sync::{mpsc, Arc, Mutex},
    thread::{self, JoinHandle},
};

const MOCK_XML: &str = concat!(
    "<node>",
    "<interface name='org.freedesktop.login1.Manager'>",
    "<method name='Inhibit'><arg type='s' direction='in'/><arg type='s' direction='in'/><arg type='s' direction='in'/><arg type='s' direction='in'/><arg type='h' direction='out'/></method>",
    "<signal name='PrepareForSleep'><arg type='b'/></signal></interface>",
    "<interface name='org.freedesktop.portal.FileChooser'>",
    "<method name='OpenFile'><arg type='s' direction='in'/><arg type='s' direction='in'/><arg type='a{sv}' direction='in'/><arg type='o' direction='out'/></method>",
    "<method name='SaveFile'><arg type='s' direction='in'/><arg type='s' direction='in'/><arg type='a{sv}' direction='in'/><arg type='o' direction='out'/></method></interface>",
    "<interface name='org.freedesktop.portal.Request'><method name='Close'/><signal name='Response'><arg type='u'/><arg type='a{sv}'/></signal></interface>",
    "<interface name='org.freedesktop.portal.Documents'>",
    "<method name='AddFull'><arg type='ah' direction='in'/><arg type='u' direction='in'/><arg type='s' direction='in'/><arg type='as' direction='in'/><arg type='as' direction='out'/><arg type='a{sv}' direction='out'/></method>",
    "<method name='Info'><arg type='s' direction='in'/><arg type='s' direction='out'/><arg type='a{sv}' direction='out'/></method></interface>",
    "<interface name='org.freedesktop.Secret.Service'>",
    "<method name='OpenSession'><arg type='s' direction='in'/><arg type='v' direction='in'/><arg type='v' direction='out'/><arg type='o' direction='out'/></method>",
    "<method name='ReadAlias'><arg type='s' direction='in'/><arg type='o' direction='out'/></method>",
    "<method name='SearchItems'><arg type='a{ss}' direction='in'/><arg type='ao' direction='out'/><arg type='ao' direction='out'/></method>",
    "<method name='GetSecrets'><arg type='ao' direction='in'/><arg type='o' direction='in'/><arg type='a{o(oayays)}' direction='out'/></method>",
    "<method name='Unlock'><arg type='ao' direction='in'/><arg type='ao' direction='out'/><arg type='o' direction='out'/></method>",
    "<property name='Collections' type='ao' access='read'/></interface>",
    "<interface name='org.freedesktop.Secret.Collection'>",
    "<method name='SearchItems'><arg type='a{ss}' direction='in'/><arg type='ao' direction='out'/></method>",
    "<method name='CreateItem'><arg type='a{sv}' direction='in'/><arg type='(oayays)' direction='in'/><arg type='b' direction='in'/><arg type='o' direction='out'/><arg type='o' direction='out'/></method>",
    "<property name='Items' type='ao' access='read'/><property name='Label' type='s' access='read'/>",
    "<property name='Locked' type='b' access='read'/><property name='Created' type='t' access='read'/><property name='Modified' type='t' access='read'/></interface>",
    "<interface name='org.freedesktop.Secret.Item'>",
    "<method name='GetSecret'><arg type='o' direction='in'/><arg type='(oayays)' direction='out'/></method>",
    "<method name='SetSecret'><arg type='(oayays)' direction='in'/></method>",
    "<method name='Delete'><arg type='o' direction='out'/></method>",
    "<property name='Locked' type='b' access='read'/><property name='Attributes' type='a{ss}' access='read'/>",
    "<property name='Label' type='s' access='read'/><property name='Type' type='s' access='read'/>",
    "<property name='Created' type='t' access='read'/><property name='Modified' type='t' access='read'/></interface>",
    "<interface name='org.freedesktop.Secret.Session'><method name='Close'/></interface>",
    "<interface name='org.freedesktop.Secret.Prompt'><method name='Prompt'><arg type='s' direction='in'/></method><method name='Dismiss'/>",
    "<signal name='Completed'><arg type='b'/><arg type='v'/></signal></interface></node>"
);

const SESSION_PATH: &str = "/org/freedesktop/secrets/session/s1";
const COLLECTION_PATH: &str = "/org/freedesktop/secrets/collection/default";
const PROMPT_PATH: &str = "/org/freedesktop/secrets/prompt/p1";

fn obj(p: &str) -> ObjectPath {
    ObjectPath::try_from(p.to_owned()).unwrap()
}

fn secret_tuple(value: &[u8], content_type: &str) -> Variant {
    Variant::tuple_from_iter([
        obj(SESSION_PATH).to_variant(),
        Variant::array_from_fixed_array::<u8>(&[]),
        Variant::array_from_fixed_array::<u8>(value),
        content_type.to_variant(),
    ])
}

fn encode_file_uri_raw(path: &Path) -> String {
    let mut out = String::from("file://");
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

struct SecretEntry {
    path: String,
    label: String,
    attrs: HashMap<String, String>,
    value: Vec<u8>,
    content_type: String,
}

#[derive(Default)]
struct MockState {
    next_item_id: u64,
    next_doc_id: u64,
    items: BTreeMap<String, SecretEntry>,
    docs: BTreeMap<String, String>,
    inhibit_readers: Vec<OwnedFd>,
    inhibit_count: usize,
    portal_paths: Vec<PathBuf>,
    portal_cancel: bool,
    portal_blocks: bool,
    portal_close_count: usize,
    collection_locked: bool,
    unlock_blocks: bool,
    unlock_calls: usize,
    last_portal_parent: String,
    last_doc_add_flags: u32,
}

impl MockState {
    fn search(&self, query: &HashMap<String, String>) -> Vec<ObjectPath> {
        self.items
            .values()
            .filter(|it| query.iter().all(|(k, v)| it.attrs.get(k) == Some(v)))
            .map(|it| obj(&it.path))
            .collect()
    }
}

#[derive(Clone)]
struct DispatchEnv {
    ctx: glib::MainContext,
    state: Arc<Mutex<MockState>>,
    item_iface: gio::DBusInterfaceInfo,
    request_iface: gio::DBusInterfaceInfo,
    item_regs: Rc<RefCell<BTreeMap<String, gio::RegistrationId>>>,
}

fn register_dispatch(
    conn: &gio::DBusConnection,
    path: &str,
    iface: &gio::DBusInterfaceInfo,
    env: DispatchEnv,
) -> gio::RegistrationId {
    let state = env.state.clone();
    conn.register_object(path, iface)
        .method_call(move |c, s, p, i, m, a, inv| handle_method(&env, &c, s, p, i, m, a, inv))
        .property(move |_, _, p, i, prop| handle_property(&state, p, i, prop))
        .build()
        .expect("register mock D-Bus object")
}

#[allow(clippy::too_many_arguments)]
fn handle_method(
    env: &DispatchEnv,
    conn: &gio::DBusConnection,
    sender: Option<&str>,
    path: &str,
    iface: Option<&str>,
    method: &str,
    params: Variant,
    inv: gio::DBusMethodInvocation,
) {
    match (iface.unwrap_or(""), method) {
        ("org.freedesktop.login1.Manager", "Inhibit") => {
            let mut fds = [0 as c_int; 2];
            assert_eq!(unsafe { pipe(fds.as_mut_ptr()) }, 0);
            let (reader, writer) =
                unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
            let mut st = env.state.lock().unwrap();
            st.inhibit_count += 1;
            st.inhibit_readers.push(reader);
            drop(st);
            inv.return_value_with_unix_fd_list(
                Some(&(Handle(0),).to_variant()),
                Some(&gio::UnixFDList::from_array([writer])),
            );
        }
        ("org.freedesktop.portal.FileChooser", "OpenFile" | "SaveFile") => {
            let (parent, _, opts) = params
                .get::<(String, String, HashMap<String, Variant>)>()
                .unwrap();
            let tok = opts
                .get("handle_token")
                .and_then(|v| v.get::<String>())
                .unwrap_or_else(|| "tok".into());
            let clean = sender
                .unwrap_or("")
                .trim_start_matches(':')
                .replace('.', "_");
            let req_path = format!("/org/freedesktop/portal/desktop/request/{clean}/{tok}");
            let (uris, cancel, blocks) = {
                let mut st = env.state.lock().unwrap();
                st.last_portal_parent = parent;
                (
                    st.portal_paths
                        .iter()
                        .map(|p| encode_file_uri_raw(p))
                        .collect::<Vec<_>>(),
                    st.portal_cancel,
                    st.portal_blocks,
                )
            };
            if blocks {
                let _ = register_dispatch(conn, &req_path, &env.request_iface, env.clone());
            }
            inv.return_value(Some(&(obj(&req_path),).to_variant()));
            if !blocks {
                let c = conn.clone();
                env.ctx.invoke(move || {
                    let mut res = HashMap::<String, Variant>::new();
                    if !cancel {
                        res.insert("uris".into(), uris.to_variant());
                    }
                    let _ = c.emit_signal(
                        None,
                        &req_path,
                        "org.freedesktop.portal.Request",
                        "Response",
                        Some(&(u32::from(cancel), res).to_variant()),
                    );
                });
            }
        }
        ("org.freedesktop.portal.Request", "Close") => {
            env.state.lock().unwrap().portal_close_count += 1;
            inv.return_value(None);
        }
        ("org.freedesktop.portal.Documents", "AddFull") => {
            let flags = params.child_value(1).get::<u32>().unwrap_or(0);
            let id = {
                let mut st = env.state.lock().unwrap();
                st.last_doc_add_flags = flags;
                st.next_doc_id += 1;
                let id = format!("doc{:x}", st.next_doc_id);
                st.docs.insert(id.clone(), "/mock".into());
                id
            };
            inv.return_value(Some(
                &(vec![id], HashMap::<String, Variant>::new()).to_variant(),
            ));
        }
        ("org.freedesktop.portal.Documents", "Info") => {
            let (id,) = params.get::<(String,)>().unwrap();
            match env.state.lock().unwrap().docs.get(&id).cloned() {
                Some(p) => {
                    inv.return_value(Some(&(p, HashMap::<String, Variant>::new()).to_variant()))
                }
                None => {
                    inv.return_dbus_error("org.freedesktop.portal.Error.NotFound", "unknown doc id")
                }
            }
        }
        ("org.freedesktop.Secret.Service", "OpenSession") => {
            if params.child_value(0).get::<String>().as_deref() != Some("plain") {
                inv.return_dbus_error("org.freedesktop.DBus.Error.NotSupported", "use plain");
                return;
            }
            let ret = Variant::tuple_from_iter([
                Variant::from_variant(&"".to_variant()),
                obj(SESSION_PATH).to_variant(),
            ]);
            inv.return_value(Some(&ret));
        }
        ("org.freedesktop.Secret.Service", "ReadAlias") => {
            let (name,) = params.get::<(String,)>().unwrap();
            let target = if name == "default" {
                COLLECTION_PATH
            } else {
                "/"
            };
            inv.return_value(Some(&(obj(target),).to_variant()));
        }
        ("org.freedesktop.Secret.Service", "SearchItems") => {
            let (q,) = params.get::<(HashMap<String, String>,)>().unwrap();
            let matched = env.state.lock().unwrap().search(&q);
            inv.return_value(Some(&(matched, Vec::<ObjectPath>::new()).to_variant()));
        }
        ("org.freedesktop.Secret.Service", "GetSecrets") => {
            let paths = params
                .child_value(0)
                .get::<Vec<ObjectPath>>()
                .unwrap_or_default();
            let entries: Vec<Variant> = {
                let st = env.state.lock().unwrap();
                paths
                    .into_iter()
                    .filter_map(|p| {
                        let e = st.items.get(p.as_str())?;
                        Some(Variant::from_dict_entry(
                            &p.to_variant(),
                            &secret_tuple(&e.value, &e.content_type),
                        ))
                    })
                    .collect()
            };
            let dict =
                Variant::array_from_iter_with_type(VariantTy::new("{o(oayays)}").unwrap(), entries);
            inv.return_value(Some(&Variant::tuple_from_iter([dict])));
        }
        ("org.freedesktop.Secret.Service", "Unlock") => {
            let (objs,) = params.get::<(Vec<ObjectPath>,)>().unwrap();
            let blocks = {
                let mut st = env.state.lock().unwrap();
                st.unlock_calls += 1;
                if !st.unlock_blocks {
                    st.collection_locked = false;
                }
                st.unlock_blocks
            };
            let reply = if blocks {
                (Vec::<ObjectPath>::new(), obj(PROMPT_PATH))
            } else {
                (objs, obj("/"))
            };
            inv.return_value(Some(&reply.to_variant()));
        }
        ("org.freedesktop.Secret.Prompt", "Prompt")
        | ("org.freedesktop.Secret.Session", "Close") => {
            inv.return_value(None);
        }
        ("org.freedesktop.Secret.Prompt", "Dismiss") => {
            inv.return_value(None);
            let sig = Variant::tuple_from_iter([
                true.to_variant(),
                Variant::from_variant(&Vec::<ObjectPath>::new().to_variant()),
            ]);
            let _ = conn.emit_signal(
                None,
                PROMPT_PATH,
                "org.freedesktop.Secret.Prompt",
                "Completed",
                Some(&sig),
            );
        }
        ("org.freedesktop.Secret.Collection", "SearchItems") => {
            let (q,) = params.get::<(HashMap<String, String>,)>().unwrap();
            let matched = env.state.lock().unwrap().search(&q);
            inv.return_value(Some(&(matched,).to_variant()));
        }
        ("org.freedesktop.Secret.Collection", "CreateItem") => {
            if env.state.lock().unwrap().collection_locked {
                inv.return_dbus_error("org.freedesktop.Secret.Error.IsLocked", "locked");
                return;
            }
            let props = params
                .child_value(0)
                .get::<HashMap<String, Variant>>()
                .unwrap_or_default();
            let sec = params.child_value(1);
            let replace = params.child_value(2).get::<bool>().unwrap_or(false);
            let label = props
                .get("org.freedesktop.Secret.Item.Label")
                .and_then(|v| v.get::<String>())
                .unwrap_or_default();
            let attrs = props
                .get("org.freedesktop.Secret.Item.Attributes")
                .and_then(|v| v.get::<HashMap<String, String>>())
                .unwrap_or_default();
            let value = sec
                .child_value(2)
                .fixed_array::<u8>()
                .map(<[u8]>::to_vec)
                .unwrap_or_default();
            let content_type = sec.child_value(3).get::<String>().unwrap_or_default();

            let mut st = env.state.lock().unwrap();
            let existing = replace
                .then(|| {
                    st.items
                        .values()
                        .find(|it| it.attrs == attrs)
                        .map(|it| it.path.clone())
                })
                .flatten();
            let item_path = if let Some(p) = existing {
                if let Some(e) = st.items.get_mut(&p) {
                    (e.label, e.value, e.content_type) = (label, value, content_type);
                }
                p
            } else {
                st.next_item_id += 1;
                let p = format!("{COLLECTION_PATH}/i{}", st.next_item_id);
                st.items.insert(
                    p.clone(),
                    SecretEntry {
                        path: p.clone(),
                        label,
                        attrs,
                        value,
                        content_type,
                    },
                );
                drop(st);
                let reg = register_dispatch(conn, &p, &env.item_iface, env.clone());
                env.item_regs.borrow_mut().insert(p.clone(), reg);
                p
            };
            inv.return_value(Some(&(obj(&item_path), obj("/")).to_variant()));
        }
        ("org.freedesktop.Secret.Item", "GetSecret") => {
            let st = env.state.lock().unwrap();
            if st.collection_locked {
                inv.return_dbus_error("org.freedesktop.Secret.Error.IsLocked", "locked");
            } else if let Some(e) = st.items.get(path) {
                let ret = Variant::tuple_from_iter([secret_tuple(&e.value, &e.content_type)]);
                drop(st);
                inv.return_value(Some(&ret));
            } else {
                inv.return_dbus_error("org.freedesktop.Secret.Error.NoSuchObject", "missing");
            }
        }
        ("org.freedesktop.Secret.Item", "SetSecret") => {
            let sec = params.child_value(0);
            if let Some(e) = env.state.lock().unwrap().items.get_mut(path) {
                e.value = sec
                    .child_value(2)
                    .fixed_array::<u8>()
                    .map(<[u8]>::to_vec)
                    .unwrap_or_default();
                e.content_type = sec.child_value(3).get::<String>().unwrap_or_default();
            }
            inv.return_value(None);
        }
        ("org.freedesktop.Secret.Item", "Delete") => {
            env.state.lock().unwrap().items.remove(path);
            if let Some(reg) = env.item_regs.borrow_mut().remove(path) {
                let _ = conn.unregister_object(reg);
            }
            inv.return_value(Some(&(obj("/"),).to_variant()));
        }
        _ => inv.return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", "unknown"),
    }
}

fn handle_property(state: &Arc<Mutex<MockState>>, path: &str, iface: &str, prop: &str) -> Variant {
    let st = state.lock().unwrap();
    match (iface, prop) {
        ("org.freedesktop.Secret.Service", "Collections") => {
            vec![obj(COLLECTION_PATH)].to_variant()
        }
        ("org.freedesktop.Secret.Collection", "Items") => st
            .items
            .keys()
            .map(|p| obj(p))
            .collect::<Vec<_>>()
            .to_variant(),
        ("org.freedesktop.Secret.Collection", "Label") => "Default".to_variant(),
        ("org.freedesktop.Secret.Collection" | "org.freedesktop.Secret.Item", "Locked") => {
            st.collection_locked.to_variant()
        }
        (
            "org.freedesktop.Secret.Collection" | "org.freedesktop.Secret.Item",
            "Created" | "Modified",
        ) => 1u64.to_variant(),
        ("org.freedesktop.Secret.Item", "Label") => st
            .items
            .get(path)
            .map(|e| e.label.clone())
            .unwrap_or_default()
            .to_variant(),
        ("org.freedesktop.Secret.Item", "Type") => "org.freedesktop.Secret.Generic".to_variant(),
        ("org.freedesktop.Secret.Item", "Attributes") => st
            .items
            .get(path)
            .map(|e| e.attrs.clone())
            .unwrap_or_default()
            .to_variant(),
        _ => "".to_variant(),
    }
}

fn request_name(conn: &gio::DBusConnection, name: &str) {
    conn.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "RequestName",
        Some(&(name, 0u32).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        2_000,
        gio::Cancellable::NONE,
    )
    .unwrap_or_else(|e| panic!("RequestName({name}) failed: {e}"));
}

pub struct PrivateDbusMock {
    pub address: String,
    ctx: glib::MainContext,
    main_loop: glib::MainLoop,
    conn: gio::DBusConnection,
    state: Arc<Mutex<MockState>>,
    thread: Option<JoinHandle<()>>,
    daemon: Child,
    _conf_dir: tempfile::TempDir,
}

impl PrivateDbusMock {
    pub fn start() -> Self {
        let conf_dir = tempfile::tempdir().expect("dbus temp dir");
        let conf_path = conf_dir.path().join("bus.conf");
        fs::write(
            &conf_path,
            "<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen><auth>EXTERNAL</auth>\
             <policy context=\"default\"><allow send_destination=\"*\"/><allow receive_sender=\"*\"/>\
             <allow own=\"*\"/></policy></busconfig>",
        )
        .unwrap();
        let mut daemon = Command::new("dbus-daemon")
            .args([
                "--config-file",
                conf_path.to_str().unwrap(),
                "--print-address",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn dbus-daemon");
        let mut line = String::new();
        BufReader::new(daemon.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let address = line.trim().to_owned();
        assert!(!address.is_empty());

        let (ready_tx, ready_rx) = mpsc::channel();
        let addr_clone = address.clone();
        let thread = thread::spawn(move || {
            let ctx = glib::MainContext::new();
            let _ = ctx.with_thread_default(|| {
                let main_loop = glib::MainLoop::new(Some(&ctx), false);
                let conn = gio::DBusConnection::for_address_sync(
                    &addr_clone,
                    gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                        | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
                    None,
                    gio::Cancellable::NONE,
                )
                .expect("mock dbus connect");
                let node = gio::DBusNodeInfo::for_xml(MOCK_XML).expect("mock xml");
                let state = Arc::new(Mutex::new(MockState::default()));
                let env = DispatchEnv {
                    ctx: ctx.clone(),
                    state: state.clone(),
                    item_iface: node
                        .lookup_interface("org.freedesktop.Secret.Item")
                        .unwrap(),
                    request_iface: node
                        .lookup_interface("org.freedesktop.portal.Request")
                        .unwrap(),
                    item_regs: Rc::new(RefCell::new(BTreeMap::new())),
                };
                for (path, iface) in [
                    ("/org/freedesktop/login1", "org.freedesktop.login1.Manager"),
                    (
                        "/org/freedesktop/portal/desktop",
                        "org.freedesktop.portal.FileChooser",
                    ),
                    (
                        "/org/freedesktop/portal/documents",
                        "org.freedesktop.portal.Documents",
                    ),
                    ("/org/freedesktop/secrets", "org.freedesktop.Secret.Service"),
                    (COLLECTION_PATH, "org.freedesktop.Secret.Collection"),
                    (SESSION_PATH, "org.freedesktop.Secret.Session"),
                    (PROMPT_PATH, "org.freedesktop.Secret.Prompt"),
                ] {
                    let _ = register_dispatch(
                        &conn,
                        path,
                        &node.lookup_interface(iface).unwrap(),
                        env.clone(),
                    );
                }
                for bus in [
                    "org.freedesktop.login1",
                    "org.freedesktop.portal.Desktop",
                    "org.freedesktop.portal.Documents",
                ] {
                    request_name(&conn, bus);
                }
                let _ = ready_tx.send((ctx.clone(), main_loop.clone(), conn.clone(), state));
                main_loop.run();
                let _ = conn.close_sync(gio::Cancellable::NONE);
            });
        });

        let (ctx, main_loop, conn, state) = ready_rx.recv().expect("mock dbus startup");
        Self {
            address,
            ctx,
            main_loop,
            conn,
            state,
            thread: Some(thread),
            daemon,
            _conf_dir: conf_dir,
        }
    }

    pub fn enable_secret_service(&self) {
        request_name(&self.conn, "org.freedesktop.secrets");
    }
    pub fn set_portal_paths(&self, paths: Vec<PathBuf>, cancel: bool) {
        let mut st = self.state.lock().unwrap();
        st.portal_paths = paths;
        st.portal_cancel = cancel;
    }
    pub fn set_portal_blocks(&self, b: bool) {
        self.state.lock().unwrap().portal_blocks = b;
    }
    pub fn portal_close_count(&self) -> usize {
        self.state.lock().unwrap().portal_close_count
    }
    pub fn set_collection_locked(&self, l: bool) {
        self.state.lock().unwrap().collection_locked = l;
    }
    pub fn set_unlock_blocks(&self, b: bool) {
        self.state.lock().unwrap().unlock_blocks = b;
    }
    pub fn unlock_count(&self) -> usize {
        self.state.lock().unwrap().unlock_calls
    }
    pub fn last_portal_parent(&self) -> String {
        self.state.lock().unwrap().last_portal_parent.clone()
    }
    pub fn last_doc_add_flags(&self) -> u32 {
        self.state.lock().unwrap().last_doc_add_flags
    }
    pub fn inhibit_count(&self) -> usize {
        self.state.lock().unwrap().inhibit_count
    }
    pub fn registered_doc_count(&self) -> usize {
        self.state.lock().unwrap().docs.len()
    }

    pub fn all_inhibitors_released(&self) -> bool {
        self.state.lock().unwrap().inhibit_readers.iter().all(|rd| {
            let mut pfd = PollFd {
                fd: rd.as_raw_fd(),
                events: 0x0011,
                revents: 0,
            };
            unsafe { poll(&mut pfd, 1, 50) > 0 && (pfd.revents & 0x0010) != 0 }
        })
    }

    pub fn emit_prepare_for_sleep(&self, going_to_sleep: bool) {
        self.conn
            .emit_signal(
                None,
                "/org/freedesktop/login1",
                "org.freedesktop.login1.Manager",
                "PrepareForSleep",
                Some(&(going_to_sleep,).to_variant()),
            )
            .expect("emit PrepareForSleep");
    }
}

impl Drop for PrivateDbusMock {
    fn drop(&mut self) {
        let lp = self.main_loop.clone();
        self.ctx.invoke(move || lp.quit());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

#[repr(C)]
struct PollFd {
    fd: c_int,
    events: i16,
    revents: i16,
}

unsafe extern "C" {
    fn pipe(fds: *mut c_int) -> c_int;
    fn poll(fds: *mut PollFd, nfds: usize, timeout: c_int) -> c_int;
}

pub fn dir_contains_bytes(root: &Path, needle: &[u8]) -> Option<PathBuf> {
    for entry in fs::read_dir(root).ok()?.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(hit) = dir_contains_bytes(&p, needle) {
                return Some(hit);
            }
        } else if fs::read(&p).is_ok_and(|b| b.windows(needle.len()).any(|w| w == needle)) {
            return Some(p);
        }
    }
    None
}
