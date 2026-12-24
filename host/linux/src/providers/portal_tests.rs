use super::*;
use crate::answer::{Mail, Mailbox};
use exact_module_schema::local;
use futures_util::StreamExt;
use gtk4::prelude::*;
use gtk4::{
    gio,
    glib::{self, Variant},
};
use std::{fs, process::Command};
const LIMIT: std::time::Duration = std::time::Duration::from_secs(5);

#[test]
fn seeded_linux_portal_replaces_and_withdraws_only_its_session() {
    // The test owns a desktop service name. Never request it on the developer's bus.
    if std::env::var_os("EXACT_PRIVATE_REMINDER_BUS").is_none() {
        let status = Command::new("dbus-run-session")
            .arg("--")
            .arg(std::env::current_exe().unwrap())
            .args(["--exact", std::thread::current().name().unwrap()])
            .env("EXACT_PRIVATE_REMINDER_BUS", "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let entry = root.join("app.contract");
    let package = exact_pkg_notifications::PACKAGE_ID;
    let manifest = serde_json::json!({
        "app":{"id":"org.example.notes","name":"Notes"},
        "packages":[package], "grants":["notifications.deliver"]
    });
    fs::write(root.join("app.json"), manifest.to_string()).unwrap();
    fs::write(
        &entry,
        format!(
            r#"use scheduleLocal as post from "{package}"
component App:
  action remind:
    post(id="one", title="Stale")
    post(id="one", title="First")
  action replace:
    post(id="one", title="Second", body="<plain> & café", requestPermission=true)
  view:
    column:
      button "Remind" press=remind testId="post"
      button "Replace" press=replace testId="replace"
"#
        ),
    )
    .unwrap();
    let contract::PortCompiled::Ordinary(plan, _) =
        contract::compile_path_ported_for_target(&entry, "linux").unwrap()
    else {
        panic!()
    };
    let (release, schema) =
        local::linux_providers(root, &plan, exact_pkg_notifications::schema).unwrap();
    let schema = schema.unwrap();
    let capabilities = release.linux_capabilities(&[&schema]).unwrap();
    let mut changed = release.clone();
    changed.grants.clear();
    assert!(changed.linux_capabilities(&[&schema]).is_err());
    let app = exact_linux_api::providers::describe(root, &plan, false, [0; 32]).unwrap();
    let data = exact_linux_api::encode(&app, &plan).unwrap();
    use sha2::{Digest, Sha256};
    let (_, plan) =
        exact_linux_api::providers::decode(&data, Sha256::digest(&data).into()).unwrap();
    let services = || {
        let package = Package::reminders(
            &serde_json::to_vec(&schema).unwrap(),
            std::sync::mpsc::channel().0,
        )
        .unwrap();
        let grants = SessionGrants {
            capabilities: capabilities.clone(),
            ..Default::default()
        };
        Services::start(&plan, vec![package], grants, None).unwrap()
    };
    let open = || {
        let links = exact_linux_api::providers::links(&plan);
        let mut host = crate::Host::<Services, ()>::boot_product(
            plan.clone(),
            "/",
            services(),
            (),
            (480, 360),
            links,
        )
        .unwrap();
        host.frame().unwrap();
        host.press(host.find("post").unwrap()).unwrap();
        host
    };
    let failure = |mut services: Services| async move {
        let mail = Arc::new(Mailbox::default());
        let (send, mut wake) = futures_channel::mpsc::unbounded();
        mail.wake_with(Box::new(move || send.unbounded_send(()).unwrap()));
        let source = services.exports.keys().next().unwrap().clone();
        let args = Value::record(vec![
            Value::Option(None),
            Value::str("denied"),
            Value::Option(None),
            Value::str("Denied"),
        ]);
        services.call(&source, &[args], Answer::to(1, mail.clone()));
        services.flush_reminders();
        glib::future_with_timeout(LIMIT, wake.next())
            .await
            .unwrap()
            .unwrap();
        let messages = mail.take();
        let [Mail::Called(1, Err(e))] = &messages[..] else {
            panic!("expected a failure")
        };
        e.message.clone()
    };
    let context = glib::MainContext::new();
    context.block_on(async {
        let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).unwrap();
        assert!(failure(services()).await.starts_with("Unavailable"));
        let node = gio::DBusNodeInfo::for_xml(
            r#"<node><interface name="org.freedesktop.portal.Notification">
            <method name="AddNotification"><arg type="s"/><arg type="a{sv}"/></method>
            <method name="RemoveNotification"><arg type="s"/></method>
            </interface></node>"#,
        )
        .unwrap();
        let info = node
            .lookup_interface("org.freedesktop.portal.Notification")
            .unwrap();
        let (send, mut calls) = futures_channel::mpsc::unbounded();
        let _registration = bus
            .register_object("/org/freedesktop/portal/desktop", &info)
            .method_call(move |_, _, _, _, method, args, reply| {
                if args.child_value(0).str().unwrap().ends_with(".denied") {
                    reply.return_dbus_error("org.freedesktop.portal.Error.NotAllowed", "Denied");
                    return;
                }
                reply.return_value(None);
                let _ = send.unbounded_send((method.to_owned(), args));
            })
            .build()
            .unwrap();
        let name = bus
            .call_sync(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "RequestName",
                Some(&("org.freedesktop.portal.Desktop", 4u32).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                5000,
                gio::Cancellable::NONE,
            )
            .unwrap();
        assert_eq!(name.get::<(u32,)>(), Some((1,)));
        assert!(failure(services()).await.starts_with("PermissionDenied"));
        let mut ids = Vec::new();
        let mut hosts = Vec::new();
        for _ in 0..2 {
            hosts.push(open());
            for title in ["First", "Second"] {
                let (method, args) = glib::future_with_timeout(LIMIT, calls.next())
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(method, "AddNotification");
                let (id, fields) = args.get::<(String, BTreeMap<String, Variant>)>().unwrap();
                assert_eq!(fields["title"].str(), Some(title));
                if title == "First" {
                    assert!(!fields.contains_key("body"));
                    ids.push(id);
                    let host = hosts.last_mut().unwrap();
                    host.press(host.find("replace").unwrap()).unwrap();
                } else {
                    assert_eq!(&id, ids.last().unwrap());
                    assert_eq!(fields["body"].str(), Some("<plain> & café"));
                }
            }
        }
        assert_ne!(ids[0], ids[1]);
        while let Some(host) = hosts.pop() {
            drop(host);
            let (method, args) = glib::future_with_timeout(LIMIT, calls.next())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(method, "RemoveNotification");
            assert_eq!(args.get::<(String,)>().unwrap().0, ids.pop().unwrap());
        }
    });
}
