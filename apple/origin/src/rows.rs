//! The writer projects every committed row into a map that is sent to Spotlight.
//! At launch the store supplies the map. A log records what Spotlight received.
//! A batch goes in before publication and its final byte after acknowledgement. An unfinished
//! batch leaves the domain's contents unknown, so the next pass replaces the entire domain.
use exact_collection::storage::{collection_prefix, PrimaryRecord};
use exact_collection_api::{origin::collection_id, Value};
use exact_core_route::{template_url, RouteTables, Routes};
use exact_store_api::{
    Admission, Batch, Bound, Durability, Epoch, Range, Refusal, Space, Store, StoreDirectory,
};
use exact_store_file_host::NativeDirectory;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::ffi::{c_void, OsString};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::{fs, io, ptr};

/// Takes one reference to the live rows.
type Changed = extern "C" fn(*const Rows);

#[derive(Clone)]
pub(crate) struct Labels {
    /// The kind in `intents.entities`, for messages.
    pub kind: String,
    /// The path that opens a row. The encoded identifier replaces `%s`.
    pub url: String,
    pub title: usize,
    pub detail: Option<usize>,
    pub changed: Changed,
    pub search: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Label {
    title: String,
    detail: Option<String>,
}

type Live = BTreeMap<String, Label>;
type Changes = BTreeMap<String, Option<Label>>;

/// A log grows by this much beyond twice its rows before they are written afresh.
const SLACK: u64 = 64 << 10;

fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn put(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend((bytes.len() as u32).to_le_bytes());
    out.extend(bytes);
}

fn frame<'a>(rows: impl IntoIterator<Item = (&'a String, Option<&'a Label>)>) -> Vec<u8> {
    let mut body = Vec::new();
    for (id, label) in rows {
        put(&mut body, id.as_bytes());
        let detail = label.and_then(|l| l.detail.as_ref());
        body.push(u8::from(label.is_some()) + u8::from(detail.is_some()));
        if let Some(label) = label {
            put(&mut body, label.title.as_bytes());
        }
        if let Some(detail) = detail {
            put(&mut body, detail.as_bytes());
        }
    }
    let mut out = Vec::with_capacity(body.len() + 12);
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(checksum(&body).to_le_bytes());
    out.extend(body);
    out
}

struct Input<'a>(&'a [u8]);

impl<'a> Input<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }
    fn count(&mut self) -> Option<usize> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?) as usize)
    }
    fn number(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn bytes(&mut self) -> Option<&'a [u8]> {
        let count = self.count()?;
        self.take(count)
    }
    fn text(&mut self) -> Option<String> {
        String::from_utf8(self.bytes()?.to_vec()).ok()
    }
}

const ACCEPTED: u8 = 1;

/// A short read anywhere, including at the last acknowledgement, invalidates the whole log.
fn published(path: &Path) -> Option<(Live, u64, u64)> {
    let bytes = fs::read(path).ok()?;
    let mut input = Input(&bytes);
    let mut live = Live::new();
    let mut first = None;
    while !input.0.is_empty() {
        let (count, sum) = (input.count()?, input.number()?);
        let body = input.take(count)?;
        if checksum(body) != sum || input.take(1)? != [ACCEPTED] {
            return None;
        }
        first.get_or_insert(count as u64 + 13);
        let mut body = Input(body);
        while !body.0.is_empty() {
            let id = body.text()?;
            match body.take(1)? {
                [0] => {
                    live.remove(&id);
                }
                [parts @ (1 | 2)] => {
                    let title = body.text()?;
                    let detail = if *parts == 2 {
                        Some(body.text()?)
                    } else {
                        None
                    };
                    live.insert(id, Label { title, detail });
                }
                _ => return None,
            }
        }
    }
    Some((live, bytes.len() as u64, first?))
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(suffix);
    name.into()
}

struct Current {
    live: Live,
    pending: Changes,
    reset: bool,
    length: u64,
    whole: u64,
    sending: bool,
}

pub(crate) struct Rows {
    active: AtomicBool,
    path: PathBuf,
    search: bool,
    current: Mutex<Current>,
}

pub(crate) struct Delivery {
    rows: Arc<Rows>,
    file: fs::File,
}

impl Rows {
    fn open(path: PathBuf, live: Live, search: bool) -> Self {
        let read = search.then(|| published(&path)).flatten();
        let reset = read.is_none();
        let (mut given, length, whole) = read.unwrap_or_default();
        let mut pending = Changes::new();
        if !reset {
            for (id, label) in &live {
                if given.remove(id).as_ref() != Some(label) {
                    pending.insert(id.clone(), Some(label.clone()));
                }
            }
            pending.extend(given.into_keys().map(|id| (id, None)));
        }
        Self {
            active: AtomicBool::new(true),
            path,
            search,
            current: Mutex::new(Current {
                live,
                pending,
                reset,
                length,
                whole,
                sending: false,
            }),
        }
    }

    fn apply(&self, changes: Changes) {
        let mut current = self.current.lock().unwrap();
        for (id, label) in changes {
            if self.search {
                current.pending.insert(id.clone(), label.clone());
            }
            match label {
                Some(label) => {
                    current.live.insert(id, label);
                }
                None => {
                    current.live.remove(&id);
                }
            }
        }
    }

    /// Reserve a batch under the writer's lock. File and Spotlight I/O run outside it.
    fn prepare(self: &Arc<Self>, force: bool) -> io::Result<Option<(Delivery, bool, Changes)>> {
        let (reset, changes, compact) = {
            let mut current = self.current.lock().unwrap();
            if current.sending {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            let reset = force || current.reset;
            if !reset && current.pending.is_empty() {
                return Ok(None);
            }
            current.sending = true;
            current.reset = true;
            let mut changes = std::mem::take(&mut current.pending);
            let compact = !reset && current.length > SLACK + 2 * current.whole;
            if reset {
                changes = current
                    .live
                    .iter()
                    .map(|(id, label)| (id.clone(), Some(label.clone())))
                    .collect();
            }
            (reset, changes, compact.then(|| current.live.clone()))
        };
        let replace = reset || compact.is_some();
        let bytes = match compact {
            Some(live) => frame(live.iter().map(|(id, label)| (id, Some(label)))),
            None => frame(changes.iter().map(|(id, label)| (id, label.as_ref()))),
        };
        let write = || -> io::Result<fs::File> {
            // A torn replacement forces a reset too. No file is removed during compaction.
            let mut file = fs::OpenOptions::new()
                .create(replace)
                .write(true)
                .truncate(replace)
                .append(!replace)
                .open(&self.path)?;
            file.write_all(&bytes)?;
            file.sync_data()?;
            Ok(file)
        };
        let file = match write() {
            Ok(file) => file,
            Err(error) => {
                self.current.lock().unwrap().sending = false;
                return Err(error);
            }
        };
        let mut current = self.current.lock().unwrap();
        let size = bytes.len() as u64 + 1;
        if replace {
            current.whole = size;
            current.length = size;
        } else {
            current.length += size;
        }
        Ok(Some((
            Delivery {
                rows: self.clone(),
                file,
            },
            reset,
            changes,
        )))
    }
}

impl Delivery {
    fn finish(mut self, success: bool) -> io::Result<()> {
        let result = if success {
            self.file.write_all(&[ACCEPTED])
        } else {
            Ok(())
        };
        let mut current = self.rows.current.lock().unwrap();
        current.reset = !success || result.is_err();
        current.sending = false;
        result
    }
}

/// Reads the rows that the router can open.
struct Reader {
    primary: Vec<u8>,
    labels: Labels,
    routes: Routes,
    destination: Option<usize>,
    told: Cell<bool>,
}

impl Reader {
    /// The identifier and the label in a stored record, or none if the router refuses its address.
    fn row(&self, record: &[u8]) -> Result<Option<(String, Label)>, Refusal> {
        let unreadable = || Refusal::CannotRecover("Unreadable collection row".into());
        let record = PrimaryRecord::decode(record, None).map_err(|_| unreadable())?;
        let [Value::Text(id)] = &record.identity.key[..] else {
            return Err(unreadable());
        };
        // Spotlight's selection event cannot name a row without an identifier.
        if id.is_empty() {
            return Ok(None);
        }
        let text = |field: usize| match record.body.fields.get(field) {
            Some(Value::Text(text)) => Some(text.clone()),
            _ => None,
        };
        let label = Label {
            title: text(self.labels.title).ok_or_else(unreadable)?,
            detail: self.labels.detail.and_then(text).filter(|t| !t.is_empty()),
        };
        let Labels { kind, url, .. } = &self.labels;
        let destination = self
            .routes
            .canonical_url(&template_url(url, id))
            .ok()
            .and_then(|path| self.routes.table.matches_pattern_index(&path));
        if destination.is_none() || destination != self.destination {
            if !self.told.replace(true) {
                eprintln!("intents.entities.{kind}: The app leaves out each row whose address does not open the declared route. Put the key in a query of `url`, as in /{kind}?id=%s.");
            }
            return Ok(None);
        }
        Ok(Some((id.clone(), label)))
    }

    fn read(&self, store: &impl Store) -> Result<Live, Refusal> {
        let mut live = Live::new();
        let mut end = self.primary.clone();
        *end.last_mut().expect("a key family") += 1;
        let all = Range {
            lo: Bound::Included(&self.primary),
            hi: Bound::Excluded(&end),
            limit: usize::MAX,
            reverse: false,
        };
        let mut read = Ok(());
        store.range(all, &mut |_, record| {
            read = self.row(record).map(|row| live.extend(row));
            read.is_ok()
        })?;
        read.map(|()| live)
    }
}

struct Tracker {
    reader: Reader,
    rows: Arc<Rows>,
}

impl Drop for Tracker {
    fn drop(&mut self) {
        self.rows.active.store(false, Ordering::Release);
    }
}

/// A callback queued on the main thread can outlive the writer that sent it.
///
/// # Safety
/// The caller owns a live reference.
#[no_mangle]
pub(crate) unsafe extern "C" fn exact_rows_active(rows: *const Rows) -> bool {
    (*rows).active.load(Ordering::Acquire)
}

impl Tracker {
    fn notify(&self) {
        (self.reader.labels.changed)(Arc::into_raw(self.rows.clone()));
    }

    fn changes(&self, store: &impl Store, batch: &Batch) -> Result<Changes, Refusal> {
        let mut changes = Changes::new();
        let row = |record: Option<&[u8]>| match record {
            Some(record) => self.reader.row(record),
            None => Ok(None),
        };
        for (key, record) in batch
            .entries()
            .filter(|(k, _)| k.starts_with(&self.reader.primary))
        {
            let before = row(store.get(key)?.as_deref())?;
            let after = row(record)?;
            if before != after {
                let (id, label) = match after {
                    Some((id, label)) => (id, Some(label)),
                    None => (before.unwrap().0, None),
                };
                changes.insert(id, label);
            }
        }
        Ok(changes)
    }
}

/// What the writer does for the rows of its collection.
pub(crate) struct Tracked {
    collection: u32,
    labels: Labels,
    routes: Arc<RouteTables>,
    destination: Option<usize>,
}

impl Tracked {
    pub(crate) fn new(plan: &exact_plan::Plan, name: &str, labels: Labels) -> Result<Self, String> {
        let routes = Routes::new(plan)?;
        Ok(Self {
            collection: collection_id(&plan.app_id, name).map_err(|e| format!("{e:?}"))?,
            destination: routes.template_route(&labels.url).ok(),
            labels,
            routes: routes.tables().clone(),
        })
    }
}

/// The store's directory. Without `tracked` it only passes calls on.
pub(crate) struct Directory<D = NativeDirectory> {
    native: D,
    tracked: Option<Tracked>,
}

impl<D: StoreDirectory> Directory<D> {
    pub(crate) fn new(native: D, tracked: Option<Tracked>) -> Self {
        Self { native, tracked }
    }

    fn track(&self, store: D::Handle, dir: &Path) -> Result<Handle<D::Handle>, Refusal> {
        let tracker = match &self.tracked {
            None => None,
            Some(Tracked {
                collection,
                labels,
                routes,
                destination,
            }) => {
                let reader = Reader {
                    primary: [&collection_prefix(*collection)[..], &[1]].concat(),
                    labels: labels.clone(),
                    routes: Routes::sharing(routes.clone()),
                    destination: *destination,
                    told: Cell::new(false),
                };
                let live = reader.read(&store)?;
                let rows = Arc::new(Rows::open(beside(dir, ".rows.given"), live, labels.search));
                let tracker = Tracker { reader, rows };
                tracker.notify();
                Some(tracker)
            }
        };
        Ok(Handle { store, tracker })
    }
}

impl<D: StoreDirectory> StoreDirectory for Directory<D> {
    type Handle = Handle<D::Handle>;

    fn open(&self, dir: &Path, epoch: Epoch) -> Result<Self::Handle, Refusal> {
        let store = self.native.open(dir, epoch)?;
        self.track(store, dir)
    }

    fn open_next(&self, dir: &Path) -> Result<(Self::Handle, Epoch), Refusal> {
        let (store, epoch) = self.native.open_next(dir)?;
        Ok((self.track(store, dir)?, epoch))
    }

    fn open_next_when(
        &self,
        dir: &Path,
        admit: &mut Admission<'_>,
    ) -> Result<Option<(Self::Handle, Epoch)>, Refusal> {
        let opened = self.native.open_next_when(dir, admit)?;
        opened
            .map(|(store, epoch)| Ok((self.track(store, dir)?, epoch)))
            .transpose()
    }

    fn close(&self, handle: Self::Handle) -> Result<(), Refusal> {
        self.native.close(handle.store)
    }

    fn destroy(&self, dir: &Path) -> Result<(), Refusal> {
        self.native.destroy(dir)
    }
}

pub(crate) struct Handle<S> {
    store: S,
    tracker: Option<Tracker>,
}

impl<S: Store> Store for Handle<S> {
    fn opened_durable(&self) -> bool {
        self.store.opened_durable()
    }
    fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>, Refusal> {
        self.store.get(key)
    }
    fn get_many(&self, keys: &[&[u8]]) -> Result<Vec<Option<Vec<u8>>>, Refusal> {
        self.store.get_many(keys)
    }
    fn range(
        &self,
        range: Range<'_>,
        visit: &mut dyn FnMut(&[u8], &[u8]) -> bool,
    ) -> Result<(), Refusal> {
        self.store.range(range, visit)
    }
    fn commit(&mut self, batch: &Batch, durability: Durability) -> Result<(), Refusal> {
        let Some(tracker) = &self.tracker else {
            return self.store.commit(batch, durability);
        };
        let changes = tracker.changes(&self.store, batch)?;
        self.store.commit(batch, durability)?;
        if !changes.is_empty() {
            tracker.rows.apply(changes);
            tracker.notify();
        }
        Ok(())
    }
    fn maintain(&mut self) -> Result<bool, Refusal> {
        self.store.maintain()
    }
    fn space(&self) -> Result<Space, Refusal> {
        self.store.space()
    }
}

/// Receives an identifier, a title and a detail. A deleted row has no title.
pub type Emit =
    unsafe extern "C" fn(*mut c_void, *const u8, usize, *const u8, usize, *const u8, usize);

unsafe fn emit<'a>(
    rows: impl Iterator<Item = (&'a String, Option<&'a Label>)>,
    context: *mut c_void,
    receive: Emit,
) {
    let part = |text: Option<&String>| text.map_or((ptr::null(), 0), |t| (t.as_ptr(), t.len()));
    for (id, entry) in rows {
        let (title, title_len) = part(entry.map(|l| &l.title));
        let (detail, detail_len) = part(entry.and_then(|l| l.detail.as_ref()));
        let (id, len) = (id.as_ptr(), id.len());
        receive(context, id, len, title, title_len, detail, detail_len);
    }
}

/// Read a snapshot off the main thread. Only the copy holds the writer's lock.
///
/// # Safety
/// The caller owns a live reference. The receiver borrows the strings for one call.
#[no_mangle]
pub(crate) unsafe extern "C" fn exact_rows_read(
    rows: *const Rows,
    context: *mut c_void,
    receive: Emit,
) -> bool {
    let Ok(current) = (*rows).current.try_lock() else {
        return false;
    };
    let live = current.live.clone();
    drop(current);
    emit(
        live.iter().map(|(id, label)| (id, Some(label))),
        context,
        receive,
    );
    true
}

/// On the main thread, a busy writer means the caller must try again.
///
/// # Safety
/// The caller owns a live reference and lends count bytes of UTF-8.
#[no_mangle]
pub(crate) unsafe extern "C" fn exact_rows_contains(
    rows: *const Rows,
    id: *const u8,
    count: usize,
) -> i32 {
    let Ok(current) = (*rows).current.try_lock() else {
        return -1;
    };
    let key = std::str::from_utf8_unchecked(std::slice::from_raw_parts(id, count));
    current.live.contains_key(key) as i32
}

/// # Safety
/// Release one reference transferred by the writer.
#[no_mangle]
pub(crate) unsafe extern "C" fn exact_rows_drop(rows: *const Rows) {
    drop(Arc::from_raw(rows));
}

/// # Safety
/// The caller holds a reference from the writer, passes a writable reset flag and finishes each
/// batch once. The receiver only borrows its arguments. A null batch with the reset flag set
/// could not be recorded, and without it nothing is owed.
#[no_mangle]
pub(crate) unsafe extern "C" fn exact_rows_owed(
    rows: *const Rows,
    force: bool,
    reset: *mut bool,
    context: *mut c_void,
    receive: Emit,
) -> *mut Delivery {
    let rows = std::mem::ManuallyDrop::new(Arc::from_raw(rows));
    match rows.prepare(force) {
        Ok(Some((delivery, clear, changes))) => {
            *reset = clear;
            emit(
                changes.iter().map(|(id, label)| (id, label.as_ref())),
                context,
                receive,
            );
            Box::into_raw(Box::new(delivery))
        }
        Ok(None) => {
            *reset = false;
            ptr::null_mut()
        }
        Err(error) => {
            *reset = true;
            eprintln!("Cannot record the rows offered to Spotlight: {error}");
            ptr::null_mut()
        }
    }
}

/// # Safety
/// Consume the batch returned by exact_rows_owed exactly once.
#[no_mangle]
pub(crate) unsafe extern "C" fn exact_rows_finish(batch: *mut Delivery, success: bool) -> bool {
    if let Err(error) = Box::from_raw(batch).finish(success) {
        eprintln!("Cannot record Spotlight's acknowledgement: {error}");
        return false;
    }
    success
}

/// Label the product's rows with these fields. `detail` is `u32::MAX` for none.
///
/// # Safety
/// The product's selection must be live and exclusively borrowed. `kind` and `url` are C strings.
/// `changed` returns normally on any thread.
#[cfg(feature = "rows")]
#[no_mangle]
pub unsafe extern "C" fn exact_origin_links_rows(
    links: *mut c_void,
    kind: *const std::ffi::c_char,
    url: *const std::ffi::c_char,
    title: u32,
    detail: u32,
    search: bool,
    changed: extern "C" fn(*const Rows),
) {
    let text = |text| {
        std::ffi::CStr::from_ptr(text)
            .to_string_lossy()
            .into_owned()
    };
    (*links.cast::<crate::Product>()).rows = Some(Labels {
        kind: text(kind),
        url: text(url),
        title: title as usize,
        detail: (detail != u32::MAX).then_some(detail as usize),
        changed,
        search,
    });
}

#[cfg(test)]
#[path = "rows_tests.rs"]
mod tests;
