//! The writes of a store's actions, answered after the view that owned the store is gone
//! (LLP 1035.005.004 D6).
mod support;
use exact_collection_door::*;
use exact_engine_api::*;
use support::*;

const SOURCE: &str = r#"type Note = {
  id: string,
  title: string,
}
collection notes: Note key id origin:
  order (id)

store Desk():
  state sent = 0
  action add:
    write added = notes.add(Note(title="c"))
    sent = sent + 1
  action rename:
    write renamed = notes.set("one", title="b")
    sent = sent + 1
  action remove:
    write removed = notes.remove("one")
    sent = sent + 1

component App:
  state open = true
  state round = 0
  action seed:
    write notes.put(Note(id="one", title="a"))
  action turn:
    open = !open
  action restart:
    round = round + 1
  view:
    column:
      button "Seed" press=seed testId="seed"
      button "Turn" press=turn testId="turn"
      button "Restart" press=restart testId="restart"
      if open:
        for r in [round] key=r:
          Panel()
      list virtualized=true height=384 estimated-item-height=48:
        for n in notes:
          row height=48 testId=`row-${n.id}`:
            text n.title

component Panel:
  store desk = Desk()
  store other = Desk()
  view:
    column:
      button "Add" press=desk.add testId="add"
      button "Rename" press=desk.rename testId="rename"
      button "Remove" press=desk.remove testId="remove"
      if desk.sent > 0:
        text "Sent" testId="sent"
      if pending(desk.added) || pending(desk.renamed) || pending(desk.removed):
        text "Saving" testId="saving"
      if failed(desk.added) || failed(desk.renamed) || failed(desk.removed):
        text "Not saved" testId="failed"
      if pending(other.added) || pending(other.renamed) || pending(other.removed):
        text "Other" testId="other"
"#;

/// How the instance that started the write ends before the answer.
#[derive(Clone, Copy, Debug)]
enum Gone {
    Closed,
    /// The row of a new key has another instance.
    Restarted,
}

#[derive(Clone, Copy, Debug)]
enum Answer {
    Saved,
    Refused,
    /// The seeded fault: the write ends with the instance that started it.
    Dropped,
}

#[derive(Debug, PartialEq)]
struct Seen {
    /// The titles while the answer is out and the instance is gone, and after the answer.
    titles: [Vec<String>; 2],
    /// What the next instance shows of the write, before and after the answer.
    saving: [bool; 2],
    failed: bool,
    /// The titles that the store on the device has.
    stored: Vec<String>,
}

fn titles(world: &World) -> Vec<String> {
    let mut titles: Vec<_> = world.window().into_iter().map(|(_, title)| title).collect();
    titles.sort();
    titles
}

fn run(write: &str, gone: Gone, answer: Answer) -> Seen {
    let mut world = World::new(SOURCE, counting(1));
    world.open();
    world.serve();
    assert_eq!(world.press("seed"), Verdict::Accepted);
    world.serve();
    assert_eq!(titles(&world), ["a"]);

    assert_eq!(world.press(write), Verdict::Accepted);
    assert!(world.node("sent").is_some());
    assert!(
        world.node("other").is_none(),
        "each instance has its status"
    );
    match gone {
        Gone::Closed => {
            world.press("turn");
            assert!(world.node(write).is_none());
        }
        Gone::Restarted => {
            world.press("restart");
        }
    }
    let waiting = titles(&world);
    if matches!(gone, Gone::Closed) {
        world.press("turn");
    }
    assert!(
        world.node("sent").is_none(),
        "the next instance starts afresh"
    );
    let saving = world.node("saving").is_some();
    if matches!(gone, Gone::Closed) {
        world.press("turn");
    }

    world.take();
    let work = world.held.pop_front().expect("the edit is out");
    let CollectionOp::Edit(edit) = &work.op else {
        panic!("an edit")
    };
    let reply = match answer {
        Answer::Saved => Some(world.perform(&work.op)),
        Answer::Refused => Some(CollectionReply::Edited(EditDelivery::Answer(
            EditReply::Refused {
                op: edit.op,
                why: OriginRefusal::Damaged,
            },
        ))),
        Answer::Dropped => None,
    };
    if let Some(reply) = reply {
        let verdict = world.engine.deliver_collection(&work.capability, reply);
        assert_eq!(verdict, Verdict::Accepted);
        world.present();
        world.serve();
    }
    let settled = titles(&world);
    if matches!(gone, Gone::Closed) {
        world.press("turn");
    }
    let mut stored = world.stored_titles();
    stored.sort();
    Seen {
        titles: [waiting, settled],
        saving: [saving, world.node("saving").is_some()],
        failed: world.node("failed").is_some(),
        stored,
    }
}

/// The collection has the row, its pending change and its answer, so they outlive the store.
#[test]
fn a_write_of_a_store_is_answered_after_its_owner_is_gone() {
    for (write, after) in [
        ("add", &["a", "c"][..]),
        ("rename", &["b"]),
        ("remove", &[]),
    ] {
        for gone in [Gone::Closed, Gone::Restarted] {
            let seen = |titles: [&[&str]; 2], failed, stored: &[&str]| {
                let owned = |list: &[&str]| list.iter().map(|t| t.to_string()).collect();
                Seen {
                    titles: titles.map(owned),
                    saving: [true, false],
                    failed,
                    stored: owned(stored),
                }
            };
            let saved = seen([after, after], false, after);
            let refused = seen([after, &["a"]], true, &["a"]);
            assert_eq!(run(write, gone, Answer::Saved), saved, "{write} {gone:?}");
            assert_eq!(
                run(write, gone, Answer::Refused),
                refused,
                "{write} {gone:?}"
            );
            let dropped = run(write, gone, Answer::Dropped);
            assert_ne!(dropped, saved, "{write} {gone:?}");
            assert_ne!(dropped, refused, "{write} {gone:?}");
        }
    }
}
