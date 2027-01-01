use super::*;
use exact_collection::Engine;
use exact_collection_api::origin::{
    collection_id, Edit, EditDelivery, EditReply, OperationId, OriginPort, Write,
};
use exact_collection_api::{Collection, Descriptor, Field, Holding, Projection, Row, Scalar};
use std::sync::atomic::{AtomicUsize, Ordering};
use tempfile::TempDir;

const APP: &str = "example.rooms";
const NAME: &str = "rooms";
const fn text(number: u32) -> Field {
    Field {
        number,
        scalar: Scalar::Text,
        nullable: false,
        apart: None,
    }
}
const FIELDS: &[Field] = &[text(1), text(2), text(3), text(4)];

fn collection() -> Collection<'static> {
    Collection {
        id: collection_id(APP, NAME).unwrap(),
        holding: Holding::Windowed,
        shape: 1,
        version: 1,
        fields: FIELDS,
        primary: &[1],
        order: &[Projection {
            field: 1,
            descending: false,
        }],
        prefix_len: 0,
    }
}

extern "C" fn ignore() {}

const LABELS: Labels = Labels {
    title: 1,
    detail: Some(2),
    changed: ignore,
};

fn row(id: &str, name: &str, detail: &str, topic: &str) -> Row {
    let text = |text: &str| Value::Text(text.into());
    Row {
        shape: 1,
        version: 1,
        fields: vec![text(id), text(name), text(detail), text(topic)],
    }
}

fn add(id: &str, name: &str) -> Write {
    Write::Add(row(id, name, "", ""))
}

fn remove(id: &str) -> Write {
    Write::Remove(vec![Value::Text(id.into())])
}

/// The folder of one collection, and the index that takes its changes through the C entries.
struct Mac {
    root: TempDir,
    index: BTreeMap<String, String>,
}

/// The identifiers and labels that one call gave, a deleted row without a label.
type Given = Vec<(String, Option<String>)>;

unsafe extern "C" fn receive(
    context: *mut c_void,
    id: *const u8,
    id_len: usize,
    title: *const u8,
    title_len: usize,
    detail: *const u8,
    detail_len: usize,
) {
    let text = |at: *const u8, len| {
        (!at.is_null()).then(|| {
            String::from_utf8(std::slice::from_raw_parts(at, len).to_vec()).expect("UTF-8")
        })
    };
    let label = text(title, title_len).map(|title| match text(detail, detail_len) {
        Some(detail) => format!("{title}: {detail}"),
        None => title,
    });
    (*context.cast::<Given>()).push((text(id, id_len).expect("an identifier"), label));
}

impl Mac {
    fn new() -> Self {
        Self {
            root: tempfile::tempdir().unwrap(),
            index: BTreeMap::new(),
        }
    }

    fn path(&self) -> PathBuf {
        self.root.path().canonicalize().unwrap().join("rooms")
    }

    fn c_path(&self) -> std::ffi::CString {
        std::ffi::CString::new(self.path().to_str().unwrap()).unwrap()
    }

    fn launch(&self, labels: Option<Labels>, edits: &[&[Write]]) {
        let schema = Descriptor {
            sources: &[],
            collections: &[collection()],
        };
        let directory = Directory::new(
            NativeDirectory::new(1, Default::default()),
            labels.map(|labels| (collection().id, labels)),
        );
        let (store, epoch) = directory.open_next(&self.path()).unwrap();
        let mut engine = Engine::new_origin(&schema, store, APP, NAME).unwrap();
        let mut head = OriginPort::open(&mut engine, APP, NAME).unwrap();
        for (counter, writes) in edits.iter().enumerate() {
            let edit = Edit {
                collection: collection().id,
                op: OperationId {
                    epoch,
                    counter: counter as u64 + 1,
                },
                expected_head: head,
                writes: writes.to_vec(),
            };
            match engine.edit(edit) {
                EditDelivery::Answer(EditReply::Committed { head: next, .. }) => head = next,
                other => panic!("{other:?}"),
            }
        }
    }

    fn rows(&self) -> Given {
        let mut given = Given::new();
        let context = ptr::from_mut(&mut given).cast();
        unsafe { exact_rows_read(self.c_path().as_ptr(), context, receive) };
        given
    }

    fn owed(&self) -> (u64, bool, Given) {
        let (mut reset, mut given) = (false, Given::new());
        let context = ptr::from_mut(&mut given).cast();
        let last = unsafe { exact_rows_owed(self.c_path().as_ptr(), &mut reset, context, receive) };
        (last, reset, given)
    }

    /// Take what is owed, and return it.
    fn take(&mut self) -> Given {
        let (last, reset, given) = self.owed();
        if reset {
            self.index.clear();
        }
        for (id, label) in &given {
            match label {
                Some(label) => self.index.insert(id.clone(), label.clone()),
                None => self.index.remove(id),
            };
        }
        if last > 0 {
            assert!(unsafe { exact_rows_gave(self.c_path().as_ptr(), last) });
        }
        given
    }

    fn indexed(&self) -> Vec<(&str, &str)> {
        let rows = self.index.iter();
        rows.map(|(id, label)| (&**id, &**label)).collect()
    }
}

fn given(rows: &[(&str, Option<&str>)]) -> Given {
    let own = |(id, label): &(&str, Option<&str>)| (id.to_string(), label.map(String::from));
    rows.iter().map(own).collect()
}

#[test]
fn inserts_changes_and_deletions_reach_the_index_once() {
    let mut mac = Mac::new();
    mac.launch(Some(LABELS), &[&[add("a", "Alder"), add("b", "Birch")]]);
    assert_eq!(
        mac.take(),
        given(&[("a", Some("Alder")), ("b", Some("Birch"))])
    );
    assert_eq!(mac.owed(), (0, false, Vec::new()));

    let named = Write::Put(row("a", "Ash", "First floor", ""));
    mac.launch(Some(LABELS), &[&[named], &[remove("b"), add("c", "Cedar")]]);
    assert_eq!(
        mac.take(),
        given(&[
            ("a", Some("Ash: First floor")),
            ("b", None),
            ("c", Some("Cedar"))
        ])
    );
    assert_eq!(mac.indexed(), [("a", "Ash: First floor"), ("c", "Cedar")]);
    assert_eq!(
        mac.rows(),
        given(&[("a", Some("Ash: First floor")), ("c", Some("Cedar"))])
    );
}

#[test]
fn a_write_that_keeps_the_label_offers_nothing() {
    static CHANGED: AtomicUsize = AtomicUsize::new(0);
    extern "C" fn count() {
        CHANGED.fetch_add(1, Ordering::Relaxed);
    }
    let labels = Labels {
        changed: count,
        ..LABELS
    };
    let mut mac = Mac::new();
    mac.launch(Some(labels), &[&[add("a", "Alder")]]);
    assert_eq!(CHANGED.load(Ordering::Relaxed), 2, "the launch and the row");
    mac.take();
    let topic = Write::Put(row("a", "Alder", "", "Plans"));
    mac.launch(Some(labels), &[&[topic], &[remove("absent")]]);
    assert_eq!(CHANGED.load(Ordering::Relaxed), 3, "the second launch");
    assert_eq!(mac.owed(), (0, false, Vec::new()));
}

#[test]
fn a_relaunch_offers_what_the_index_did_not_take() {
    let mut mac = Mac::new();
    mac.launch(Some(LABELS), &[&[add("a", "Alder"), add("b", "Birch")]]);
    mac.take();
    mac.launch(Some(LABELS), &[&[remove("a")]]);
    mac.launch(Some(LABELS), &[]);
    assert_eq!(mac.take(), given(&[("a", None)]));
    assert_eq!(mac.indexed(), [("b", "Birch")]);
}

#[test]
fn a_relaunch_finds_rows_written_while_nothing_was_kept() {
    let mut mac = Mac::new();
    mac.launch(Some(LABELS), &[&[add("a", "Alder"), add("b", "Birch")]]);
    mac.take();
    let renamed = Write::Put(row("b", "Beech", "", ""));
    mac.launch(None, &[&[remove("a"), renamed, add("c", "Cedar")]]);
    mac.launch(Some(LABELS), &[]);
    assert_eq!(
        mac.take(),
        given(&[("a", None), ("b", Some("Beech")), ("c", Some("Cedar"))])
    );
}

#[test]
fn a_torn_log_is_compared_with_the_collection() {
    let mut mac = Mac::new();
    mac.launch(Some(LABELS), &[&[add("a", "Alder")]]);
    mac.take();
    mac.launch(Some(LABELS), &[&[remove("a"), add("b", "Birch")]]);
    let log = beside(&mac.path(), ".rows");
    let bytes = fs::read(&log).unwrap();
    fs::write(&log, &bytes[..bytes.len() - 1]).unwrap();
    mac.launch(Some(LABELS), &[&[add("c", "Cedar")]]);
    mac.take();
    assert_eq!(mac.indexed(), [("b", "Birch"), ("c", "Cedar")]);

    let mut bytes = fs::read(&log).unwrap();
    bytes.push(1);
    fs::write(&log, bytes).unwrap();
    mac.launch(Some(LABELS), &[&[remove("b")]]);
    mac.take();
    assert_eq!(mac.indexed(), [("c", "Cedar")]);
}

#[test]
fn a_lost_file_makes_the_index_start_again() {
    let mut mac = Mac::new();
    mac.launch(Some(LABELS), &[&[add("a", "Alder"), add("b", "Birch")]]);
    mac.take();

    // Nothing tells the new log that the index still holds `a`.
    mac.launch(None, &[&[remove("a")]]);
    fs::remove_file(beside(&mac.path(), ".rows")).unwrap();
    mac.launch(Some(LABELS), &[]);
    assert!(mac.owed().1);
    mac.take();
    assert_eq!(mac.indexed(), [("b", "Birch")]);

    fs::remove_file(beside(&mac.path(), ".rows.given")).unwrap();
    mac.launch(Some(LABELS), &[]);
    assert!(mac.owed().1);
    assert_eq!(mac.take(), given(&[("b", Some("Birch"))]));
}

#[test]
fn a_long_log_is_written_afresh_with_the_deletions_still_owed() {
    let mut mac = Mac::new();
    mac.launch(Some(LABELS), &[&[add("a", "Alder"), add("b", "Birch")]]);
    mac.take();
    let long = "n".repeat(SLACK as usize / 8);
    let names: Vec<_> = (0..40)
        .map(|at| [Write::Put(row("b", &format!("{at}{long}"), "", ""))])
        .collect();
    let gone = [remove("a")];
    let edits: Vec<&[Write]> = [&gone[..]]
        .into_iter()
        .chain(names.iter().map(|name| &name[..]))
        .collect();
    mac.launch(Some(LABELS), &edits);
    let length = fs::metadata(beside(&mac.path(), ".rows")).unwrap().len();
    assert!(length < 3 * SLACK, "{length}");
    mac.take();
    assert_eq!(mac.indexed(), [("b", &*format!("39{long}"))]);
}
