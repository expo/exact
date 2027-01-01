use super::*;
use crate::tests::Measured;
use exact_plan::Value;

fn read(session: &mut Session, names: &str) -> Result<String, i32> {
    let (mut text, mut size) = (std::ptr::null(), 0);
    let raw = std::ptr::from_mut(session).cast();
    let answer = unsafe {
        exact_session_widget_values(
            raw,
            names.as_ptr(),
            names.len(),
            &raw mut text,
            &raw mut size,
        )
    };
    if answer < 1 {
        return Err(answer);
    }
    let text = unsafe { std::slice::from_raw_parts(text, size) };
    Ok(String::from_utf8(text.to_vec()).unwrap())
}

#[test]
fn a_value_waits_for_its_resources_and_is_a_line_for_each_date() {
    let empty = "Entry(date=1, props=Props(title=\"\", at=none))";
    let long = [empty; 101].join(", ");
    let source = r#"type Props = { title: string, at: number? }
type Entry = { date: number, props: Props }
component App:
  state title = "Tea \"1\"\nand 2"
  state cleared: Entry[] = []
  resource feed = exactFetch("https://example.com/entries.json") as shape Entry[]
  resource clock = exactTime()
  derive next = [Entry(date=2, props=Props(title=title, at=none)), Entry(date=1, props=Props(title="", at=some(3)))]
  derive long = [LONG]
  derive wide = [Entry(date=1, props=Props(title="WIDE", at=none))]
  view:
    text "{feed.length} {clock.firstDayOfWeek} {next.length} {long.length} {wide.length} {cleared.length}"
"#;
    let source = source
        .replace("LONG", &long)
        .replace("WIDE", &"w".repeat(exact_plan_observe::PERSIST_LIMIT));
    let plan = contract::compile(&source).unwrap().encode();
    let mut session =
        Session::boot::<false>(&plan, 906, 390., 700., 17., Box::new(Measured)).unwrap();
    assert!(session.open("/"), "{}", session.error);
    let shape = r#"["{title:s,at:?n,}","#;
    let expected = format!("1 {shape}[\"\",3]]\n2 {shape}[\"Tea \\\"1\\\"\\nand 2\",null]]\n");
    assert_eq!(read(&mut session, "next\0clock"), Ok(expected));
    assert_eq!(read(&mut session, "next\0feed"), Err(0));
    assert_eq!(read(&mut session, "feed\0feed"), Err(0));
    assert_eq!(read(&mut session, "long"), Err(-1));
    assert_eq!(read(&mut session, "wide"), Err(-1));
    assert_eq!(read(&mut session, "cleared"), Ok(String::new()));
}

#[test]
fn rows_are_json_with_one_for_each_id() {
    let source = r#"type City = { id: string, title: string, description: string?, within: string? }
component App:
  state emptyCities: City[] = []
  derive cities = [
    City(id="oslo", title="Oslo", description=some("Now 4°"), within=some("no")),
    City(id="a\u0000b", title="Invalid", description=none, within=none),
    City(id="", title="Nowhere", description=none, within=none),
    City(id="oslo", title="Oslo again", description=none, within=none),
    City(id="rome", title="\"Roma\"", description=none, within=none),
  ]
  view:
    text `${cities.length} ${emptyCities.length}`
"#;
    let plan = contract::compile(source).unwrap().encode();
    let mut session =
        Session::boot::<false>(&plan, 909, 390., 700., 17., Box::new(Measured)).unwrap();
    assert!(session.open("/"), "{}", session.error);
    let rows = read(&mut session, "cities").unwrap();
    let rows: serde_json::Value = serde_json::from_str(&rows).unwrap();
    let expected = serde_json::json!([
        {"id": "oslo", "title": "Oslo", "description": "Now 4°", "within": "no"},
        {"id": "rome", "title": "\"Roma\""}
    ]);
    assert_eq!(rows, expected);
    assert_eq!(read(&mut session, "emptyCities"), Ok("[]".into()));
}

#[test]
fn the_placed_widgets_reach_the_resource_of_their_kind() {
    let source = r#"type Placement = { city: string? }
type Placed = { readAt: number?, placements: Placement[] }
component App:
  resource placed = placedWidgets(kind="forecast") as shape Placed
  view:
    text placed.placements.map(p => p.city ?? "none").join(" ")
"#;
    let plan = contract::compile(source).unwrap().encode();
    let mut session =
        Session::boot::<false>(&plan, 910, 390., 700., 17., Box::new(Measured)).unwrap();
    assert!(session.open("/"), "{}", session.error);
    let mut send = |kind: &str, json: &str| {
        let raw = std::ptr::from_mut(&mut session).cast();
        let taken = unsafe {
            exact_session_placed_widgets(raw, kind.as_ptr(), kind.len(), json.as_ptr(), json.len())
        };
        let engine = &session.engine().unwrap().engine;
        let placed = engine.resource_by_name("placed").unwrap().clone();
        (taken, placed)
    };
    let city = |city| Value::record(vec![city]);
    let placed = |cities| Value::record(vec![Value::some(Value::Number(5.)), Value::list(cities)]);
    let json = r#"{"readAt":5,"placements":[{"city":"oslo"},{"city":null}]}"#;
    let shown = placed(vec![
        city(Value::some(Value::str("oslo"))),
        city(Value::NONE),
    ]);
    assert_eq!(send("other", json).0, 0);
    assert_eq!(send("forecast", json), (1, shown.clone()));
    assert_eq!(send("forecast", json), (0, shown));
}

#[test]
fn a_windowless_reply_saves_the_same_dated_props_as_the_resource() {
    let source = r#"type Props = { title: string }
type Entry = { date: number, props: Props }
component App:
  resource widget = nights() as shape Entry[]
  view:
    text "{widget.length}"
"#;
    let plan = contract::compile(source).unwrap().encode();
    let js = r#"export async function nights() { return [{date: 2, props: {title: "Sleep"}}]; }"#;
    let ibc = exact_js_ibex_compile::compile_module("app.ts", js).unwrap();
    let mut carrier =
        exact_js_ibex::IbexAppCarrier::from_bytes(&plan, ibc.bytes, Default::default()).unwrap();
    let exact_engine_api::Reply::Called(Ok(reply)) =
        carrier.call_reply("nights", &Value::list(vec![]).to_bytes())
    else {
        panic!("handler failed")
    };
    let save = |plan: &[u8], bytes: &[u8], output: &mut [u8]| unsafe {
        exact_widget_wake_values(
            plan.as_ptr(),
            plan.len(),
            b"nights".as_ptr(),
            6,
            bytes.as_ptr(),
            bytes.len(),
            output.as_mut_ptr(),
            output.len(),
        )
    };
    let expected = b"2 [\"{title:s,}\",[\"Sleep\"]]\n";
    let mut output = [0; 64];
    assert_eq!(save(&plan, &reply, &mut output[..expected.len() - 1]), -1);
    assert_eq!(output, [0; 64]);
    assert_eq!(
        save(&plan, &reply, &mut output[..expected.len()]),
        expected.len() as isize
    );
    assert_eq!(&output[..expected.len()], expected);
    let empty = Value::list(vec![]).to_bytes();
    assert_eq!(save(&plan, &empty, &mut output), 0);
    assert_eq!(save(&[], &reply, &mut output), -2);
    assert_eq!(save(&plan, &[], &mut output), -2);
    let null = std::ptr::null();
    let (p, name, r, out) = (
        plan.as_ptr(),
        b"nights".as_ptr(),
        empty.as_ptr(),
        output.as_mut_ptr(),
    );
    for (p, name, r, out) in [
        (null, name, r, out),
        (p, null, r, out),
        (p, name, null, out),
        (p, name, r, std::ptr::null_mut()),
    ] {
        let n = unsafe { exact_widget_wake_values(p, plan.len(), name, 6, r, empty.len(), out, 0) };
        assert_eq!(n, -2);
    }
    let rows = source.replace("date: number, props: Props", "id: string, title: string");
    let rows_plan = contract::compile(&rows).unwrap().encode();
    assert_eq!(save(&rows_plan, &empty, &mut output), -2);
    let rejected = |bytes: &[u8]| save(&plan, bytes, &mut [0; 4096]) == -2;
    assert!(rejected(&reply[1..]));
    assert!(rejected(&Value::list(vec![Value::Number(1.)]).to_bytes()));
    let Value::List(rows) = Value::from_bytes(&reply).unwrap() else {
        panic!()
    };
    assert!(rejected(
        &Value::list(vec![rows[0].clone(); 101]).to_bytes()
    ));
}
