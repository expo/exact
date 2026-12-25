//! The arm that shows a child owns the results of its mutations.
use super::*;

const EDITOR: &str = r#"type Reply = { ok: bool }
api store:
  url "https://example.invalid"
  source save(title: string) -> Reply:
    post "/notes"
    body json

component App:
  state editing = true
  action toggle:
    editing = !editing
  view:
    column:
      button "Edit" press=toggle testId="toggle"
      if editing:
        Editor(dismiss=toggle)

component Editor(dismiss: action):
  state title = ""
  mutation saved as shape Reply then done
    on failed(e):
      title = "retry"
  action done:
    if match saved { case some(v) => v.ok, case none => false }:
      dismiss()
  action save:
    send saved = store.save(title)
  view:
    column:
      input bind=title aria-label="Title"
      button "Save" disabled=pending(saved) press=save testId="save"
      text `${title}|${pending(saved)}|${failed(saved)}|${match saved { case some(v) => v.ok, case none => false }}` testId="status"
"#;

#[test]
fn closing_the_editor_detaches_the_save_until_its_own_reply() {
    let reply = |ok| {
        Outcome::Response(Response {
            status: if ok { 200 } else { 500 },
            headers: vec![],
            body: br#"{"ok":true}"#.to_vec(),
        })
    };
    for a_succeeds in [true, false] {
        let mut r = boot(EDITOR);
        let save = |r: &mut Runner<Items>| {
            press(r, "save").unwrap();
            assert_eq!(text(r, "status"), "|true|false|false");
            let requests = r.take_requests();
            assert_eq!(requests.len(), 1);
            requests[0].ticket
        };
        let a = save(&mut r);
        press(&mut r, "toggle").unwrap();
        assert!(texts(&r, "status").is_empty());
        press(&mut r, "toggle").unwrap();
        assert_eq!(text(&r, "status"), "|false|false|false");
        let b = save(&mut r);
        assert!(r.holds(a) && r.holds(b));
        assert_eq!(r.fulfill(a, reply(a_succeeds)).unwrap(), Some(()));
        assert!(r.holds(b));
        assert_eq!(text(&r, "status"), "|true|false|false");
        assert_eq!(r.fulfill(b, reply(!a_succeeds)).unwrap(), Some(()));
        if a_succeeds {
            assert_eq!(text(&r, "status"), "retry|false|true|false");
            press(&mut r, "toggle").unwrap();
        } else {
            assert!(texts(&r, "status").is_empty());
        }
        press(&mut r, "toggle").unwrap();
        assert_eq!(text(&r, "status"), "|false|false|false");
        assert!(r.take_requests().is_empty());
    }
}

#[test]
fn a_lifted_child_timer_cannot_send_an_arm_owned_mutation() {
    let source = EDITOR.replace(
        "  action save:",
        "  task later mount:\n    after(1, save)\n  action save:",
    );
    let err = contract::compile(&source).expect_err("timer has no editor frame");
    assert_eq!(err.id, "syntax-child-request-state", "{err}");
    assert!(err.message.contains("saved"));
}

fn editor_panel(body: &str, plain_uses: usize) -> String {
    let plain = "      Panel(show=true):\n        text(\"other\")\n".repeat(plain_uses);
    format!(
        r#"type P = {{ n: number }}
component App:
  state editing = true
  state open = true
  action flip:
    open = !open
  view:
    column:
      if editing:
        Panel(show=open):
          Editor()
{plain}
component Panel(show: bool):
  slot
  view:
    column:
      {body}
component Editor:
  mutation saved as shape P[]
  action save:
    send saved = wait()
  view:
    column:
      button("Save", press=save, testId="save")
      text(`${{pending(saved)}}`, testId="pending")
"#
    )
}

#[test]
fn a_mutation_only_fill_follows_the_panels_inner_condition() {
    let mut r = boot(&editor_panel("if show:\n        children", 2));
    press(&mut r, "save").unwrap();
    let a = r.take_requests()[0].ticket;
    assert_eq!(text(&r, "pending"), "true");
    r.act("flip", vec![]).unwrap();
    assert!(texts(&r, "pending").is_empty());
    r.act("flip", vec![]).unwrap();
    assert!(r.holds(a));
    assert_eq!(text(&r, "pending"), "false");
    assert_eq!(r.plan().component_uses.len(), 2, "plain panels stay shared");
}

#[test]
fn a_mutation_only_fill_gets_a_slot_per_yield() {
    let mut r = boot(&editor_panel("children\n      children", 2));
    press(&mut r, "save").unwrap();
    assert_eq!(texts(&r, "pending"), ["true", "false"]);
}

#[test]
fn a_mutation_only_fill_in_a_row_is_refused_even_when_checking_shared_panels() {
    // Eight uses allow the type checker to keep a shared panel.
    let rows = editor_panel("for n in [1, 2] key=n:\n        children", 7);
    let err = contract::compile(&rows).err().expect("a mutation in a row");
    assert_eq!(err.id, "syntax-child-request-place", "{err}");
}

const VISITS: &str = include_str!("../../../../../web/tests/routes/visit-editor.contract");

fn respond(r: &mut Runner<Items>, ticket: exact_engine_api::Ticket, status: u16, value: &str) {
    let reply = Outcome::Response(Response {
        status,
        headers: vec![],
        body: format!("\"{value}\"").into_bytes(),
    });
    assert_eq!(r.fulfill(ticket, reply).unwrap(), Some(()));
}

#[test]
fn each_editor_visit_owns_its_save() {
    let mut r = boot(VISITS);
    let open = |r: &mut Runner<Items>, id: &str| {
        r.act("open", vec![Value::str(id)]).unwrap();
    };
    open(&mut r, "one");
    press(&mut r, "one").unwrap();
    open(&mut r, "two");
    assert_eq!(text(&r, "status-two"), "false|false||");
    press(&mut r, "two").unwrap();
    let work = r.take_requests();
    assert_eq!(work.len(), 2);
    r.act("close", vec![]).unwrap();
    open(&mut r, "two");
    respond(&mut r, work[1].ticket, 200, "stale");
    assert_eq!(text(&r, "status-two"), "false|false||");
    press(&mut r, "two").unwrap();
    respond(&mut r, work[0].ticket, 200, "first");
    assert_eq!(text(&r, "status-two"), "true|false||");
    let ticket = r.take_requests()[0].ticket;
    respond(&mut r, ticket, 500, "");
    assert_eq!(text(&r, "status-two"), "false|true||retry");
    r.act("close", vec![]).unwrap();
    assert_eq!(text(&r, "status-one"), "false|false|first|one");
}

#[test]
fn closing_a_panel_keeps_queued_writes_and_refreshes() {
    let source = r#"source read() -> string:
  url "https://save.example/list"
source write(id: string) -> string:
  url "https://save.example/{id}"
  method "POST"
component App:
  state visible = true
  action toggle:
    visible = !visible
  view:
    column:
      if visible:
        Editor()
component Editor:
  resource latest = read() as shape string
  mutation saved as shape string queue refreshes latest then done
  state note = ""
  action done:
    note = "done"
  action save:
    send saved = write("first")
    send saved = write("second")
  view:
    column:
      button "Save" testId="save" press=save
      text `${latest}|${pending(saved)}|${note}` testId="status"
"#;
    let mut r = boot(source);
    r.take_requests();
    press(&mut r, "save").unwrap();
    let first = r.take_requests();
    assert_eq!(first.len(), 1);
    r.act("toggle", vec![]).unwrap();
    r.act("toggle", vec![]).unwrap();
    assert_eq!(text(&r, "status"), "|false|");
    assert_eq!(r.take_requests().len(), 1);
    respond(&mut r, first[0].ticket, 200, "old");
    let requests = r.take_requests();
    assert_eq!(requests.len(), 2);
    let read = requests
        .iter()
        .find(|r| r.request.url.ends_with("/list"))
        .unwrap();
    let second = requests
        .iter()
        .find(|r| r.request.url.ends_with("/second"))
        .unwrap();
    respond(&mut r, read.ticket, 200, "fresh");
    respond(&mut r, second.ticket, 200, "old");
    assert_eq!(text(&r, "status"), "fresh|false|");
    assert_eq!(r.take_requests().len(), 1);
}
