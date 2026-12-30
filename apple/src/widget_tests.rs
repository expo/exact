use super::*;
use crate::tests::{presented, Measured};

#[test]
fn a_ticking_time_names_its_instant_and_a_fixed_one_does_not() {
    let source = r#"component App:
  view:
    column:
      time datetime=1700000300000 format="countdown"
      time datetime=1700000300000 format="timer"
      time datetime=1700000300000 format="relative"
      time datetime=1700000300000 format="date-medium"
      time datetime=1700000300000
      text "Plain"
"#;
    let plan = contract::compile(source).unwrap().encode();
    let mut session =
        Session::boot::<false>(&plan, 905, 390., 700., 17., Box::new(Measured)).unwrap();
    assert!(session.open("/"), "{}", session.error);
    let shown = presented(&mut session);
    let texts = shown.texts.iter().map(|row| row.node);
    let raw = std::ptr::from_mut(&mut session).cast();
    let mut read = Vec::new();
    for node in texts {
        let mut instant = 0.;
        let kind = unsafe { exact_widget_time(raw, node, &raw mut instant) };
        read.push((kind, instant));
    }
    let instant = 1_700_000_300_000.;
    assert_eq!(
        read,
        [
            (3, instant),
            (2, instant),
            (1, instant),
            (0, instant),
            (0, instant),
            (0, 0.)
        ]
    );
}

/// Whether each text settles in the slot, and what the slot then holds.
fn settled(slot: &str, texts: &[&str]) -> Vec<(bool, String)> {
    let source = format!(
        "type Props = {{ title: string, at: number? }}\ncomponent App:\n  state {slot} = Props(title=\"Preview\", at=none)\n  view:\n    text {slot}.title\n"
    );
    let plan = contract::compile(&source).unwrap().encode();
    let mut session =
        Session::boot::<false>(&plan, 906, 390., 700., 17., Box::new(Measured)).unwrap();
    assert!(session.open("/"), "{}", session.error);
    let raw = std::ptr::from_mut(&mut session).cast();
    let settle = |saved: &&str| {
        let settled = unsafe { exact_widget_settle(raw, saved.as_ptr(), saved.len()) };
        let value = session.engine().unwrap().engine.slot_by_name(slot);
        (settled, format!("{value:?}"))
    };
    texts.iter().map(settle).collect()
}

#[test]
fn saved_props_replace_the_preview_and_others_do_not() {
    let tea = r#"["{title:s,at:?n,}",["Tea",3]]"#;
    let all = settled(
        "snapshot_props",
        &[tea, r#"["{title:s,}",["Milk"]]"#, "", "[1"],
    );
    assert!(all[0].0 && all[0].1.contains("Tea"), "{all:?}");
    for other in &all[1..] {
        assert_eq!(*other, (false, all[0].1.clone()));
    }
}

#[test]
fn a_choice_that_the_app_does_not_offer_leaves_the_default() {
    // An enum's default can be any member, and a `string` field takes what the menu offers.
    let source = r#"type Choices = { rows: enum<"one", "two">, unit: string }
component App:
  state snapshot_configuration = Choices(rows="two", unit="°C")
  view:
    text `${snapshot_configuration.rows} ${snapshot_configuration.unit}`
"#;
    let plan = contract::compile(source).unwrap().encode();
    for (choices, shown) in [
        ("unit\0°F\0rows\0one", ["one", "°F"]),
        ("rows\0three\0unit\0°F", ["two", "°F"]),
        ("rows\0one", ["one", "°C"]),
        ("gone\0one\0rows", ["two", "°C"]),
    ] {
        let mut session =
            Session::boot::<false>(&plan, 907, 390., 700., 17., Box::new(Measured)).unwrap();
        assert!(session.open("/"), "{}", session.error);
        let raw = std::ptr::from_mut(&mut session).cast();
        assert!(unsafe { exact_widget_choose(raw, choices.as_ptr(), choices.len()) });
        let engine = &session.engine().unwrap().engine;
        let value = engine.slot_by_name("snapshot_configuration").unwrap();
        let shown = Value::Record(shown.map(Value::str).into_iter().collect());
        assert_eq!(value, &shown, "{choices}");
    }
}

#[test]
fn a_chosen_row_of_the_app_is_its_id_and_none_before() {
    let source = r#"type Choices = { city: string? }
component App:
  state snapshot_configuration = Choices(city=none)
  view:
    text (snapshot_configuration.city ?? "none")
"#;
    let plan = contract::compile(source).unwrap().encode();
    let mut session =
        Session::boot::<false>(&plan, 908, 390., 700., 17., Box::new(Measured)).unwrap();
    assert!(session.open("/"), "{}", session.error);
    let raw = std::ptr::from_mut(&mut session).cast();
    let oslo = Value::some(Value::str("oslo"));
    for (choices, city) in [
        ("city\0oslo", oslo),
        ("land\0no", Value::NONE),
        ("", Value::NONE),
    ] {
        assert!(unsafe { exact_widget_choose(raw, choices.as_ptr(), choices.len()) });
        let engine = &session.engine().unwrap().engine;
        let value = engine.slot_by_name("snapshot_configuration").unwrap();
        assert_eq!(value, &Value::record(vec![city]), "{choices}");
    }
}

/// ActivityKit keeps the fields of a state by name, in any order.
#[test]
fn the_state_of_an_activity_is_its_json() {
    let tea = r#"{"at":3,"title":"Tea"}"#;
    let all = settled(
        "snapshot_state",
        &[tea, r#"{"title":"Milk"}"#, r#"{"title":1,"at":null}"#, "{"],
    );
    assert!(all[0].0 && all[0].1.contains("Tea"), "{all:?}");
    for other in &all[1..] {
        assert_eq!(*other, (false, all[0].1.clone()));
    }
}

fn departures(requires_secrets: bool) -> Vec<u8> {
    let widget = contract::Widget {
        kind: "departures".into(),
        title: None,
        description: None,
        families: vec!["systemSmall".into()],
        watch_families: vec![],
        component: "Card".into(),
        props: "Props".into(),
        refresh: "nextTrains".into(),
        requires_secrets,
        preview: serde_json::json!({"title": "Preview"}),
        configuration: None,
    };
    let source = r#"type Props = { title: string }
component App:
  view:
    text "App"
component Card:
  props:
    title: string
  view:
    text title
"#;
    let snapshot = contract::snapshot::compile(source, &widget).unwrap();
    let mut plan = b"departures\0".to_vec();
    plan.extend(snapshot.encode());
    plan
}

#[test]
fn standalone_refresh_uses_the_declared_source_and_only_the_supplied_clock() {
    let plan = departures(false);
    let module = exact_js_ibex_compile::compile_module(
        "widget.ts",
        r#"export function nextTrains(now: number) {
            if (now === 0) return [];
            if (now === 1) return [{date: now, props: {title: 1}}];
            if (now === 2) return [{date: Date.now(), props: {title: "Clock"}}];
            if (now === 3) while (true) {}
            if (now === 4) return [{date: Infinity, props: {title: "Invalid"}}];
            if (now === 5) return [{date: new Uint8Array(16 << 20).length, props: {title: "Large"}}];
            return [{date: now + 60, props: {title: "Later"}}, {date: now, props: {title: "Now"}}];
        }"#,
    )
    .unwrap()
    .with_grants(exact_js_api::StatelessGrants::CLOCK);
    let call = |plan: &[u8], now, out: &mut [u8]| unsafe {
        exact_widget_refresh(
            plan.as_ptr(),
            plan.len(),
            module.bytes.as_ptr(),
            module.bytes.len(),
            now,
            out.as_mut_ptr(),
            out.len(),
        )
    };
    let expected = b"100 [\"{title:s,}\",[\"Now\"]]\n160 [\"{title:s,}\",[\"Later\"]]\n";
    let mut out = [0; 128];
    assert_eq!(call(&plan, 100., &mut out), expected.len() as isize);
    assert_eq!(&out[..expected.len()], expected);
    out.fill(0);
    assert_eq!(call(&plan, 0., &mut out), 0);
    for now in [1., 2., 3., 4., 5., f64::NAN] {
        assert!(call(&plan, now, &mut out) < 0, "{now}");
    }
    assert!(call(&plan, 100., &mut out[..1]) < 0);
    assert!(call(&plan[1..], 100., &mut out) < 0);
    assert_eq!(out, [0; 128]);
}

#[test]
fn signed_standalone_refresh_reads_only_declared_secrets_and_cannot_change_them() {
    use exact_js_ibex::capsec_secrets::SecretStore;
    use exact_js_ibex::JsHttpTransport;
    use exact_service_http::{CarrierError, HttpRequest, HttpResponse, HttpTransport};
    use std::net::IpAddr;
    use std::sync::Arc;

    struct Store;
    impl SecretStore for Store {
        fn read(&self, name: &str) -> Result<Option<String>, String> {
            assert_eq!(name, "token");
            Ok(Some("fake-credential".into()))
        }

        fn write(&self, _: &str, _: Option<Option<&str>>, _: Option<&str>) -> Result<bool, String> {
            panic!("a widget changed a secret")
        }

        fn protect(&self, _: &str, _: &str) -> bool {
            panic!("a widget requested user presence")
        }
    }

    struct Server;
    impl HttpTransport for Server {
        fn resolve_ips(&self, host: &str) -> Result<Vec<IpAddr>, String> {
            assert_eq!(host, "api.example.test");
            Ok(vec![IpAddr::from([93, 184, 216, 34])])
        }

        fn send_hop(
            &self,
            request: &HttpRequest,
            _: IpAddr,
            reserve: &mut dyn FnMut(usize) -> Result<(), CarrierError>,
        ) -> Result<HttpResponse<Box<dyn std::io::Read>>, CarrierError> {
            assert_eq!(request.url, "https://api.example.test/next");
            assert!(request.headers.iter().any(|(key, value)| {
                key.eq_ignore_ascii_case("authorization") && value == "Bearer fake-credential"
            }));
            reserve(3)?;
            Ok(HttpResponse {
                status: 203,
                headers: vec![],
                body: Box::new(std::io::empty()),
            })
        }
    }
    impl JsHttpTransport for Server {}

    let source = r#"import { read, write, remove } from "exact:secrets";
import { fetch } from "exact:http";
async function nextTrains(now) {
    if (now === 0) return [];
    const token = await read("token");
    if (now === 1) return [{date: now, props: {title: token}}];
    try { await write("token", "changed"); return []; }
    catch (e) { if (e.code !== "CAP_DENIED") throw e; }
    try { await remove("token"); return []; }
    catch (e) { if (e.code !== "CAP_DENIED") throw e; }
    try { await read("other"); return []; }
    catch (e) { if (e.code !== "CAP_DENIED") throw e; }
    const reply = fetch("https://api.example.test/next", {headers: {Authorization: "Bearer " + token}});
    return [{date: now, props: {title: String(reply.status)}}];
}
export { nextTrains };"#;
    let range = source.rfind("export {").unwrap()..source.len();
    let exports = [("nextTrains".into(), "nextTrains".into())];
    let input = exact_js_ibex_compile::BundleInput::admit(source, range.clone(), &exports)
        .unwrap()
        .with_http()
        .with_secrets();
    let module =
        exact_js_ibex_compile::compile_bundle("app.bundle.mjs", &input, Some(range)).unwrap();
    let plan = departures(true);
    let run = |now, fetch: &str, secret: &str| {
        let module = module
            .clone()
            .with_fetch_grants(&[fetch.into()])
            .with_secret_grants(&[secret.into()])
            .confined_stateless();
        assert!(refresh(&plan, &module.bytes, now).is_none());
        auth::signed_refresh(&plan, &module.bytes, now, Arc::new(Store), Arc::new(Server))
    };
    let https = "net.fetch https://api.example.test";
    let keep = "secret.keep token";
    assert_eq!(
        run(100., https, keep).as_deref(),
        Some("100 [\"{title:s,}\",[\"203\"]]\n")
    );
    // Reject the module before invoking even a refresh that makes no request.
    assert_eq!(run(0., https, keep).as_deref(), Some(""));
    for origin in ["https://169.254.169.254", "https://127.0.0.1"] {
        assert!(
            run(0., &format!("net.fetch {origin}"), keep).is_none(),
            "{origin}"
        );
    }
    assert!(run(1., https, keep).is_none());
    assert!(run(100., https, "secret.keep token user-presence").is_none());
    assert!(run(100., "net.fetch https://*.example.test", keep).is_none());
    assert!(run(100., "net.fetch http://api.example.test", keep).is_none());
    assert!(run(100., "net.fetch https://other.example.test", keep).is_none());
}
