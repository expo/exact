use super::*;
use exact_collection::Engine;
use exact_collection_api::origin::{Edit, EditDelivery, EditReply, OperationId, OriginPort, Write};
use exact_collection_api::{Collection, Descriptor, Field, Holding, Projection, Row, Scalar};
use std::rc::Rc;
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

extern "C" fn ignore(rows: *const Rows) {
    unsafe { exact_rows_drop(rows) }
}

fn labels() -> Labels {
    Labels {
        kind: "room".into(),
        url: "/rooms/%s".into(),
        title: 1,
        detail: Some(2),
        changed: ignore,
        search: true,
    }
}

const ROUTES: &str = r#"routes nav:
  home "/" Home:
    room "/rooms/:id" Detail

component App:
  view:
    main:
      outlet

component Home:
  view:
    text "Home"

component Detail(id: string):
  view:
    text id
"#;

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

/// A directory whose stores count every read.
struct Counted<T>(T, Rc<Cell<usize>>);

impl<T> Counted<T> {
    fn with<U>(&self, inner: U) -> Counted<U> {
        Counted(inner, self.1.clone())
    }
    fn read(&self) -> &T {
        self.1.set(self.1.get() + 1);
        &self.0
    }
}

impl<D: StoreDirectory> StoreDirectory for Counted<D> {
    type Handle = Counted<D::Handle>;
    fn open(&self, dir: &Path, epoch: Epoch) -> Result<Self::Handle, Refusal> {
        Ok(self.with(self.0.open(dir, epoch)?))
    }
    fn open_next(&self, dir: &Path) -> Result<(Self::Handle, Epoch), Refusal> {
        let (store, epoch) = self.0.open_next(dir)?;
        Ok((self.with(store), epoch))
    }
    fn open_next_when(
        &self,
        dir: &Path,
        admit: &mut Admission<'_>,
    ) -> Result<Option<(Self::Handle, Epoch)>, Refusal> {
        let opened = self.0.open_next_when(dir, admit)?;
        Ok(opened.map(|(store, epoch)| (self.with(store), epoch)))
    }
    fn close(&self, store: Self::Handle) -> Result<(), Refusal> {
        self.0.close(store.0)
    }
    fn destroy(&self, dir: &Path) -> Result<(), Refusal> {
        self.0.destroy(dir)
    }
}

impl<S: Store> Store for Counted<S> {
    fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>, Refusal> {
        self.read().get(key)
    }
    fn get_many(&self, keys: &[&[u8]]) -> Result<Vec<Option<Vec<u8>>>, Refusal> {
        self.read().get_many(keys)
    }
    fn range(
        &self,
        range: Range<'_>,
        visit: &mut dyn FnMut(&[u8], &[u8]) -> bool,
    ) -> Result<(), Refusal> {
        self.read().range(range, visit)
    }
    fn commit(&mut self, batch: &Batch, durability: Durability) -> Result<(), Refusal> {
        self.0.commit(batch, durability)
    }
    fn maintain(&mut self) -> Result<bool, Refusal> {
        self.0.maintain()
    }
    fn space(&self) -> Result<Space, Refusal> {
        self.0.space()
    }
}

/// The folder of one collection, and the index that takes its changes through the C entries.
struct Mac {
    root: TempDir,
    plan: exact_plan::Plan,
    current: Option<Arc<Rows>>,
    index: BTreeMap<String, String>,
    /// How often the last launch read the store.
    reads: usize,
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
        let mut plan = contract::compile(ROUTES).unwrap();
        plan.app_id = APP.into();
        Self {
            root: tempfile::tempdir().unwrap(),
            plan,
            current: None,
            index: BTreeMap::new(),
            reads: 0,
        }
    }

    fn path(&self) -> PathBuf {
        self.root.path().canonicalize().unwrap().join("rooms")
    }

    fn log(&self) -> PathBuf {
        beside(&self.path(), ".rows.given")
    }

    fn current(&self) -> &Arc<Rows> {
        self.current.as_ref().unwrap()
    }

    fn launch(&mut self, labels: Option<Labels>, edits: &[&[Write]]) {
        self.run(labels, edits, |_, _| {});
    }

    fn run(
        &mut self,
        labels: Option<Labels>,
        edits: &[&[Write]],
        mut after: impl FnMut(&mut Self, usize),
    ) {
        let schema = Descriptor {
            sources: &[],
            collections: &[collection()],
        };
        let native = Counted(NativeDirectory::new(1, Default::default()), Rc::default());
        let reads = native.1.clone();
        let directory = Directory::new(
            native,
            labels.map(|labels| Tracked::new(&self.plan, NAME, labels).unwrap()),
        );
        let (store, epoch) = directory.open_next(&self.path()).unwrap();
        self.current = store.tracker.as_ref().map(|t| t.rows.clone());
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
            after(self, counter);
        }
        self.reads = reads.get();
    }

    fn rows(&self) -> Given {
        let current = self.current().current.lock().unwrap();
        let mut given = Given::new();
        let context = ptr::from_mut(&mut given).cast();
        let live = current.live.iter().map(|(id, label)| (id, Some(label)));
        unsafe { emit(live, context, receive) };
        given
    }

    fn prepare(&self) -> (*mut Delivery, bool, Given) {
        let (mut reset, mut given) = (false, Given::new());
        let context = ptr::from_mut(&mut given).cast();
        let batch = unsafe {
            exact_rows_owed(
                Arc::as_ptr(self.current()),
                false,
                &mut reset,
                context,
                receive,
            )
        };
        (batch, reset, given)
    }

    fn send(&mut self, reset: bool, given: &Given) {
        if reset {
            self.index.clear();
        }
        for (id, label) in given {
            match label {
                Some(label) => self.index.insert(id.clone(), label.clone()),
                None => self.index.remove(id),
            };
        }
    }

    fn take(&mut self) -> Given {
        let (batch, reset, given) = self.prepare();
        self.send(reset, &given);
        if !batch.is_null() {
            assert!(unsafe { exact_rows_finish(batch, true) });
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
    mac.launch(Some(labels()), &[&[add("a", "Alder"), add("b", "Birch")]]);
    assert_eq!(
        mac.take(),
        given(&[("a", Some("Alder")), ("b", Some("Birch"))])
    );
    assert!(mac.prepare().0.is_null());

    let named = Write::Put(row("a", "Ash", "First floor", ""));
    mac.launch(
        Some(labels()),
        &[&[named], &[remove("b"), add("c", "Cedar")]],
    );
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
    extern "C" fn count(rows: *const Rows) {
        ignore(rows);
        CHANGED.fetch_add(1, Ordering::Relaxed);
    }
    let counted = Labels {
        changed: count,
        ..labels()
    };
    let mut mac = Mac::new();
    mac.launch(Some(counted.clone()), &[&[add("a", "Alder")]]);
    assert_eq!(CHANGED.load(Ordering::Relaxed), 2, "the launch and the row");
    mac.take();
    let topic = Write::Put(row("a", "Alder", "", "Plans"));
    mac.launch(Some(counted), &[&[topic], &[remove("absent")]]);
    assert_eq!(CHANGED.load(Ordering::Relaxed), 3, "the second launch");
    assert!(mac.prepare().0.is_null());
}

#[test]
fn with_search_off_the_store_is_read_as_without_the_kind() {
    static CLEARED: AtomicUsize = AtomicUsize::new(0);
    extern "C" fn cleared(rows: *const Rows) {
        assert!(rows.is_null(), "rows were kept");
        CLEARED.fetch_add(1, Ordering::Relaxed);
    }
    let off = Labels {
        changed: cleared,
        search: false,
        ..labels()
    };
    let rename = [Write::Put(row("a", "Ash", "", ""))];
    let edits: [&[Write]; 3] = [
        &[add("a", "Alder"), add("b", "Birch")],
        &rename,
        &[remove("b")],
    ];
    // The first launch writes the rows, the second finds them.
    let reads = |kept: Option<Labels>| {
        let mut mac = Mac::new();
        [&edits[..], &[]].map(|edits| {
            mac.launch(kept.clone(), edits);
            assert_eq!(
                mac.current.is_some(),
                kept.as_ref().is_some_and(|l| l.search)
            );
            mac.reads
        })
    };
    let without = reads(None);
    assert_eq!(reads(Some(off)), without);
    assert_eq!(CLEARED.load(Ordering::Relaxed), 2, "once for each launch");
    let on = reads(Some(labels()));
    assert!(
        on[0] > without[0] && on[1] > without[1],
        "{on:?} {without:?}"
    );
}

#[test]
fn a_relaunch_offers_what_the_index_did_not_take() {
    let mut mac = Mac::new();
    mac.launch(Some(labels()), &[&[add("a", "Alder"), add("b", "Birch")]]);
    mac.take();
    mac.launch(Some(labels()), &[&[remove("a")]]);
    mac.launch(Some(labels()), &[]);
    assert_eq!(mac.take(), given(&[("a", None)]));
    assert_eq!(mac.indexed(), [("b", "Birch")]);
}

#[test]
fn a_relaunch_finds_rows_written_while_nothing_was_kept() {
    let mut mac = Mac::new();
    mac.launch(Some(labels()), &[&[add("a", "Alder"), add("b", "Birch")]]);
    mac.take();
    let renamed = Write::Put(row("b", "Beech", "", ""));
    mac.launch(None, &[&[remove("a"), renamed, add("c", "Cedar")]]);
    mac.launch(Some(labels()), &[]);
    assert_eq!(
        mac.take(),
        given(&[("a", None), ("b", Some("Beech")), ("c", Some("Cedar"))])
    );
}

#[test]
fn every_interrupted_publication_recovers_the_store_on_launch() {
    #[derive(Debug)]
    enum Stop {
        Store,
        Log,
        Sent,
        Accepted,
        Compact,
        Torn,
        Missing,
    }
    for stop in [
        Stop::Store,
        Stop::Log,
        Stop::Sent,
        Stop::Accepted,
        Stop::Compact,
        Stop::Torn,
        Stop::Missing,
    ] {
        let mut mac = Mac::new();
        mac.launch(Some(labels()), &[&[add("a", "Alder"), add("b", "Birch")]]);
        mac.take();
        let rename = Write::Put(row("b", "Beech", "", ""));
        mac.launch(Some(labels()), &[&[remove("a"), rename, add("c", "Cedar")]]);
        if matches!(stop, Stop::Compact) {
            mac.current().current.lock().unwrap().length = SLACK * 3;
        }
        if !matches!(stop, Stop::Store) {
            let (batch, reset, delta) = mac.prepare();
            assert!(!batch.is_null() && !reset);
            if !matches!(stop, Stop::Log) {
                mac.send(reset, &delta);
            }
            match stop {
                Stop::Accepted | Stop::Missing => {
                    assert!(unsafe { exact_rows_finish(batch, true) })
                }
                _ => drop(unsafe { Box::from_raw(batch) }),
            }
            if matches!(stop, Stop::Missing) {
                fs::remove_file(mac.log()).unwrap();
            }
            if matches!(stop, Stop::Torn) {
                let bytes = fs::read(mac.log()).unwrap();
                fs::write(mac.log(), &bytes[..bytes.len() - 1]).unwrap();
            }
        }
        // This delete also has to undo a batch that may have reached Spotlight.
        mac.launch(None, &[&[remove("c")]]);
        mac.launch(Some(labels()), &[]);
        mac.take();
        assert_eq!(mac.indexed(), [("b", "Beech")], "{stop:?}");
        assert!(mac.prepare().0.is_null());
    }
}

#[test]
fn a_failed_log_write_keeps_the_later_changes() {
    let mut mac = Mac::new();
    mac.launch(Some(labels()), &[&[add("a", "Alder")]]);
    mac.take();
    mac.run(
        Some(labels()),
        &[&[remove("a")], &[add("b", "Birch")]],
        |mac, step| {
            if step == 0 {
                let log = mac.log();
                fs::remove_file(&log).unwrap();
                fs::create_dir(&log).unwrap();
                assert!(mac.current().prepare(false).is_err());
                assert!(mac.rows().is_empty());
                fs::remove_dir(&log).unwrap();
            }
        },
    );
    assert_eq!(mac.rows(), given(&[("b", Some("Birch"))]));
    mac.take();
    assert_eq!(mac.indexed(), [("b", "Birch")]);
}

#[test]
fn the_first_batch_marks_the_domain_before_delivery_and_excludes_a_second_writer() {
    let mut mac = Mac::new();
    mac.launch(Some(labels()), &[&[add("a", "Alder")]]);
    let (batch, reset, rows) = mac.prepare();
    assert!(reset && mac.log().is_file());
    assert!(published(&mac.log()).is_none());
    assert!(mac.current().prepare(false).is_err());
    assert_eq!(mac.rows(), rows);
    assert!(!unsafe { exact_rows_finish(batch, false) });
    mac.take();
    assert_eq!(mac.indexed(), [("a", "Alder")]);
}

#[test]
fn a_compacted_deletion_does_not_hide_the_next_insert() {
    let mut mac = Mac::new();
    mac.launch(Some(labels()), &[&[add("a", "Alder")]]);
    mac.take();
    mac.launch(Some(labels()), &[&[remove("a")]]);
    mac.current().current.lock().unwrap().length = SLACK * 3;
    mac.take();
    assert!(published(&mac.log()).unwrap().0.is_empty());
    mac.launch(Some(labels()), &[&[add("b", "Birch")]]);
    mac.take();
    assert_eq!(mac.indexed(), [("b", "Birch")]);
}

#[test]
fn changes_during_a_send_survive_compaction_and_a_restart() {
    let mut mac = Mac::new();
    let long = "n".repeat(SLACK as usize / 8);
    let writes: Vec<_> = (0..40)
        .map(|at| [Write::Put(row("b", &format!("{at}{long}"), "", ""))])
        .collect();
    let edits: Vec<_> = writes.iter().map(|write| &write[..]).collect();
    let mut previous: *mut Delivery = ptr::null_mut();
    mac.run(Some(labels()), &edits, |mac, _| {
        if !previous.is_null() {
            assert!(unsafe { exact_rows_finish(previous, true) });
        }
        let (batch, reset, changes) = mac.prepare();
        assert!(!batch.is_null());
        mac.send(reset, &changes);
        previous = batch;
    });
    assert!(unsafe { exact_rows_finish(previous, true) });
    let length = fs::metadata(mac.log()).unwrap().len();
    assert!(length < 3 * SLACK, "{length}");
    mac.launch(Some(labels()), &[]);
    assert!(mac.prepare().0.is_null());
    assert_eq!(mac.indexed(), [("b", &*format!("39{long}"))]);
}

#[test]
fn a_row_whose_address_the_router_refuses_is_never_offered() {
    let mut mac = Mac::new();
    let refused = ["a\\b", "a/b", "..", ".", "a\0b"];
    let edits = refused.map(|id| [add(id, "Refused")]);
    let mut edits: Vec<_> = edits.iter().map(|write| &write[..]).collect();
    let open = [add("a b", "Library"), add("caf\u{e9}", "Cafe")];
    edits.push(&open);
    // The rows arrive in this run and are read again from the store in the next one.
    for edits in [&edits[..], &[]] {
        mac.launch(Some(labels()), edits);
        mac.take();
        assert_eq!(mac.indexed(), [("a b", "Library"), ("caf\u{e9}", "Cafe")]);
        assert_eq!(mac.rows().len(), 2);
    }
    mac.launch(Some(labels()), &[&[remove("a\\b")]]);
    assert!(mac.prepare().0.is_null());
}

#[test]
fn a_creation_page_and_a_notfound_page_are_not_rooms() {
    let mut mac = Mac::new();
    let routes = ROUTES.replace(
        r#"    room "/rooms/:id" Detail"#,
        r#"    create "/rooms/new" Create
    room "/rooms/:id" Detail
  notfound Missing
  redirect "/retired/:id" -> create

component Create:
  view:
    text "Create"

component Missing:
  view:
    text "Missing""#,
    );
    mac.plan = contract::compile(&routes).unwrap();
    mac.plan.app_id = APP.into();
    let edits = [add("new", "New"), add("", "Empty"), add("a b", "Library")];
    for writes in [&[&edits[..]][..], &[]] {
        mac.launch(Some(labels()), writes);
        mac.take();
        assert_eq!(mac.indexed(), [("a b", "Library")]);
        assert_eq!(mac.rows(), given(&[("a b", Some("Library"))]));
    }

    // The redirect reaches a declared route but drops its key.
    let retired = Labels {
        url: "/retired/%s".into(),
        ..labels()
    };
    mac.launch(Some(retired), &[]);
    mac.take();
    assert!(mac.rows().is_empty() && mac.indexed().is_empty());
}

#[test]
fn a_row_without_an_identifier_stays_out_of_a_query_address() {
    let mut mac = Mac::new();
    let routes = ROUTES
        .replace(
            r#"    room "/rooms/:id" Detail"#,
            r#"    room "/room" ?id: string = "" Detail"#,
        )
        .replace(
            "component Detail(id: string):",
            "component Detail:\n  derive id = searchParam(top(nav), \"id\")",
        );
    mac.plan = contract::compile(&routes).unwrap();
    mac.plan.app_id = APP.into();
    let query = Labels {
        url: "/room?id=%s".into(),
        ..labels()
    };
    for writes in [&[&[add("", "Empty"), add("a/b", "Slash")][..]][..], &[]] {
        mac.launch(Some(query.clone()), writes);
        mac.take();
        assert_eq!(mac.indexed(), [("a/b", "Slash")]);
    }
}

#[cfg(feature = "rows")]
#[test]
fn an_update_keeps_the_page_that_opens_a_row() {
    use crate::startup_tests::{clock_fixture, listing, CLOCK_FIXTURE};
    let source = CLOCK_FIXTURE
        .replace("  order (updatedAt desc)", "  order (id)")
        .replace(
            "component App:",
            r#"routes nav:
  home "/" Home:
    room "/rooms/:id" Detail

component App:
  view:
    main:
      outlet

component Detail(id: string):
  view:
    text id

component Home:"#,
        );
    let installed = clock_fixture(&source);
    let update = |source: &str, search: bool| {
        let mut links = listing();
        links.router = true;
        let mut product = crate::Product::for_plan(&installed.plan, links);
        product.rows = Some(Labels { search, ..labels() });
        let candidate = clock_fixture(source);
        crate::accepts_update(product, &installed.envelope, &candidate.envelope)
    };
    let check = |source: &str| update(source, true);
    check(&source.replace("Sample", "New sample")).unwrap();
    let dropped = source.replace("/rooms/:id", "/halls/:id");
    let fallback = dropped.replace("\ncomponent App:", "  notfound Home\n\ncomponent App:");
    update(&dropped, false).unwrap();
    for changed in [dropped, fallback] {
        let reason = check(&changed).unwrap_err();
        assert!(reason.contains("/rooms/"), "{reason}");
    }
}
