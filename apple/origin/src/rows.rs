//! The identifiers and labels of a local collection's rows, as Spotlight and Shortcuts see them.
//!
//! The store's directory is wrapped, so each committed write is seen on the writer's thread,
//! whichever window made it and whether or not a list shows the row. A log beside the store,
//! `<directory>.rows`, holds the head of the last commit it knows and the rows with their
//! labels. A launch compares the heads and reads the collection again only when they differ.
//!
//! Each change has a sequence number. The index records the last one it took in
//! `<directory>.rows.given`, so a change that it has not taken is offered again after a
//! relaunch. Only the writer writes the log and only the index writes the other file.
use exact_collection::storage::{collection_prefix, PrimaryRecord};
use exact_collection_api::Value;
use exact_store_api::{
    Admission, Batch, Bound, Durability, Epoch, Range, Refusal, Space, Store, StoreDirectory,
};
use exact_store_file_host::NativeDirectory;
use std::collections::BTreeMap;
use std::ffi::{c_char, c_void, CStr, OsString};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::{fs, io, ptr};

/// The fields that label a row, and who hears that the log has changes to take.
#[derive(Clone, Copy)]
pub(crate) struct Labels {
    pub title: usize,
    pub detail: Option<usize>,
    pub changed: extern "C" fn(),
}

#[derive(Clone, Debug, PartialEq)]
struct Label {
    title: String,
    detail: Option<String>,
}

/// A row's label, or none for a deleted row, and the sequence number of its last change.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    seq: u64,
    label: Option<Label>,
}

#[derive(Debug, Default, PartialEq)]
struct Kept {
    head: Vec<u8>,
    /// An index that took nothing from here on holds rows this log never knew.
    reset: u64,
    last: u64,
    rows: BTreeMap<String, Entry>,
}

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

fn frame<'a>(
    head: &[u8],
    reset: u64,
    rows: impl IntoIterator<Item = (&'a String, &'a Entry)>,
) -> Vec<u8> {
    let mut body = Vec::new();
    put(&mut body, head);
    body.extend(reset.to_le_bytes());
    for (id, entry) in rows {
        put(&mut body, id.as_bytes());
        body.extend(entry.seq.to_le_bytes());
        let detail = entry.label.as_ref().and_then(|l| l.detail.as_ref());
        body.push(u8::from(entry.label.is_some()) + u8::from(detail.is_some()));
        if let Some(label) = &entry.label {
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

impl Kept {
    fn add(&mut self, body: &[u8]) -> Option<()> {
        let mut input = Input(body);
        self.head = input.bytes()?.to_vec();
        self.reset = input.number()?;
        self.last = self.last.max(self.reset);
        while !input.0.is_empty() {
            let (id, seq) = (input.text()?, input.number()?);
            let label = match input.take(1)? {
                [0] => None,
                [parts] => Some(Label {
                    title: input.text()?,
                    detail: if *parts == 2 {
                        Some(input.text()?)
                    } else {
                        None
                    },
                }),
                _ => return None,
            };
            self.last = self.last.max(seq);
            self.rows.insert(id, Entry { seq, label });
        }
        Some(())
    }

    /// The log's rows, and whether every byte of it was read. A crash can leave part of a frame.
    fn read(log: &Path) -> Option<(Self, bool)> {
        let bytes = fs::read(log).ok()?;
        let mut input = Input(&bytes);
        let mut kept = None;
        loop {
            if input.0.is_empty() {
                return Some((kept?, true));
            }
            let body = (|| {
                let (count, sum) = (input.count()?, input.number()?);
                input.take(count).filter(|body| checksum(body) == sum)
            })();
            let whole = body.and_then(|body| kept.get_or_insert_with(Self::default).add(body));
            if whole.is_none() {
                return Some((kept?, false));
            }
        }
    }

    fn owed(&self, given: u64) -> impl Iterator<Item = (&String, &Entry)> {
        self.rows.iter().filter(move |(_, entry)| entry.seq > given)
    }

    /// Write the rows afresh, without the deletions that the index has taken.
    fn write(&mut self, log: &Path) -> io::Result<u64> {
        let given = given(log);
        self.rows
            .retain(|_, entry| entry.label.is_some() || entry.seq > given);
        let bytes = frame(&self.head, self.reset, &self.rows);
        replace(log, &bytes)?;
        Ok(bytes.len() as u64)
    }
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(suffix);
    name.into()
}

fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let next = beside(path, ".next");
    fs::write(&next, bytes)?;
    fs::rename(next, path)
}

/// The last change that the index took.
fn given(log: &Path) -> u64 {
    fs::read_to_string(beside(log, ".given"))
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(0)
}

/// An open log: its file, the last sequence number, its length and its length when last whole.
struct Log {
    file: fs::File,
    reset: u64,
    last: u64,
    length: u64,
    whole: u64,
}

struct Tracker {
    primary: Vec<u8>,
    head: Vec<u8>,
    labels: Labels,
    path: PathBuf,
    /// None after a failure. The next launch then finds another head and compares the rows.
    log: Option<Log>,
}

impl Tracker {
    /// The identifier and the label in a stored record.
    fn row(&self, record: &[u8]) -> Option<(String, Label)> {
        let record = PrimaryRecord::decode(record, None).ok()?;
        let [Value::Text(id)] = &record.identity.key[..] else {
            return None;
        };
        let text = |field: usize| match record.body.fields.get(field) {
            Some(Value::Text(text)) => Some(text.clone()),
            _ => None,
        };
        let label = Label {
            title: text(self.labels.title)?,
            detail: self.labels.detail.and_then(text).filter(|t| !t.is_empty()),
        };
        Some((id.clone(), label))
    }

    fn open(&mut self, store: &impl Store) {
        self.log = match self.compare(store) {
            Ok(log) => Some(log),
            Err(error) => return eprintln!("Cannot keep the collection's search rows: {error}"),
        };
        (self.labels.changed)();
    }

    fn compare(&self, store: &impl Store) -> io::Result<Log> {
        let refused = |why: Refusal| io::Error::other(why.to_string());
        let head = store.get(&self.head).map_err(refused)?.unwrap_or_default();
        let read = Kept::read(&self.path);
        let known = read.is_some();
        let (mut kept, whole) = read.unwrap_or_default();
        let length = if known && whole && kept.head == head {
            fs::metadata(&self.path)?.len()
        } else {
            kept.last = kept.last.max(given(&self.path));
            let mut next = || {
                kept.last += 1;
                kept.last
            };
            if !known {
                kept.reset = next();
            }
            kept.head = head;
            let mut gone = std::mem::take(&mut kept.rows);
            let mut damaged = false;
            let mut end = self.primary.clone();
            *end.last_mut().expect("a key family") += 1;
            let all = Range {
                lo: Bound::Included(&self.primary),
                hi: Bound::Excluded(&end),
                limit: usize::MAX,
                reverse: false,
            };
            let visit = &mut |_: &[u8], record: &[u8]| {
                let Some((id, label)) = self.row(record) else {
                    damaged = true;
                    return false;
                };
                let label = Some(label);
                let same = gone.remove(&id).filter(|entry| entry.label == label);
                let entry = same.unwrap_or_else(|| Entry { seq: next(), label });
                kept.rows.insert(id, entry);
                true
            };
            store.range(all, visit).map_err(refused)?;
            if damaged {
                return Err(io::Error::other("a stored row cannot be read"));
            }
            for (id, mut entry) in gone {
                if entry.label.take().is_some() {
                    entry.seq = next();
                }
                kept.rows.insert(id, entry);
            }
            kept.write(&self.path)?
        };
        self.append_to(&kept, length)
    }

    fn append_to(&self, kept: &Kept, length: u64) -> io::Result<Log> {
        Ok(Log {
            file: fs::OpenOptions::new().append(true).open(&self.path)?,
            reset: kept.reset,
            last: kept.last,
            length,
            whole: length,
        })
    }

    /// What `batch` does to the head and to the labels that the store holds now.
    fn changes(&self, store: &impl Store, batch: &Batch) -> Option<Changes> {
        let head = batch.entries().find(|(key, _)| *key == self.head)?.1?;
        let mut rows = Vec::new();
        for (key, record) in batch
            .entries()
            .filter(|(k, _)| k.starts_with(&self.primary))
        {
            let before = store.get(key).ok()?;
            let before = match &before {
                Some(record) => Some(self.row(record)?),
                None => None,
            };
            let after = match record {
                Some(record) => Some(self.row(record)?),
                None => None,
            };
            if before != after {
                rows.push(match after {
                    Some((id, label)) => (id, Some(label)),
                    None => (before?.0, None),
                });
            }
        }
        Some((head.to_vec(), rows))
    }

    fn append(&mut self, (head, rows): Changes) -> io::Result<()> {
        let Some(log) = &mut self.log else {
            return Ok(());
        };
        let rows: BTreeMap<_, _> = (rows.into_iter())
            .map(|(id, label)| {
                log.last += 1;
                let seq = log.last;
                (id, Entry { seq, label })
            })
            .collect();
        let bytes = frame(&head, log.reset, &rows);
        log.file.write_all(&bytes)?;
        log.length += bytes.len() as u64;
        if log.length > SLACK + 2 * log.whole {
            let (mut kept, _) = Kept::read(&self.path).ok_or(io::ErrorKind::InvalidData)?;
            let length = kept.write(&self.path)?;
            self.log = Some(self.append_to(&kept, length)?);
        }
        if !rows.is_empty() {
            (self.labels.changed)();
        }
        Ok(())
    }
}

type Changes = (Vec<u8>, Vec<(String, Option<Label>)>);

/// The store's directory. Without `labels` it only passes calls on.
pub(crate) struct Directory {
    native: NativeDirectory,
    tracked: Option<(u32, Labels)>,
}

impl Directory {
    pub(crate) fn new(native: NativeDirectory, tracked: Option<(u32, Labels)>) -> Self {
        Self { native, tracked }
    }

    fn track(&self, store: <NativeDirectory as StoreDirectory>::Handle, dir: &Path) -> Handle {
        let tracker = self.tracked.map(|(collection, labels)| {
            let family = |last| [&collection_prefix(collection)[..], &[last]].concat();
            let mut tracker = Tracker {
                primary: family(1),
                head: family(8),
                labels,
                path: beside(dir, ".rows"),
                log: None,
            };
            tracker.open(&store);
            tracker
        });
        Handle { store, tracker }
    }
}

impl StoreDirectory for Directory {
    type Handle = Handle;

    fn open(&self, dir: &Path, epoch: Epoch) -> Result<Handle, Refusal> {
        let store = self.native.open(dir, epoch)?;
        Ok(self.track(store, dir))
    }

    fn open_next(&self, dir: &Path) -> Result<(Handle, Epoch), Refusal> {
        let (store, epoch) = self.native.open_next(dir)?;
        Ok((self.track(store, dir), epoch))
    }

    fn open_next_when(
        &self,
        dir: &Path,
        admit: &mut Admission<'_>,
    ) -> Result<Option<(Handle, Epoch)>, Refusal> {
        let opened = self.native.open_next_when(dir, admit)?;
        Ok(opened.map(|(store, epoch)| (self.track(store, dir), epoch)))
    }

    fn close(&self, handle: Handle) -> Result<(), Refusal> {
        self.native.close(handle.store)
    }

    fn destroy(&self, dir: &Path) -> Result<(), Refusal> {
        self.native.destroy(dir)
    }
}

pub(crate) struct Handle {
    store: <NativeDirectory as StoreDirectory>::Handle,
    tracker: Option<Tracker>,
}

impl Store for Handle {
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
        let Some(tracker) = self.tracker.as_mut().filter(|t| t.log.is_some()) else {
            return self.store.commit(batch, durability);
        };
        let heads = batch.entries().any(|(key, _)| key == tracker.head);
        let changes = tracker.changes(&self.store, batch);
        self.store.commit(batch, durability)?;
        let kept = match changes {
            Some(changes) => tracker.append(changes),
            None if heads => Err(io::ErrorKind::InvalidData.into()),
            None => Ok(()),
        };
        if let Err(error) = kept {
            eprintln!("Cannot keep the collection's search rows: {error}");
            tracker.log = None;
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
    rows: impl Iterator<Item = (&'a String, &'a Entry)>,
    context: *mut c_void,
    receive: Emit,
) {
    let part = |text: Option<&String>| text.map_or((ptr::null(), 0), |t| (t.as_ptr(), t.len()));
    for (id, entry) in rows {
        let (title, title_len) = part(entry.label.as_ref().map(|l| &l.title));
        let (detail, detail_len) = part(entry.label.as_ref().and_then(|l| l.detail.as_ref()));
        let (id, len) = (id.as_ptr(), id.len());
        receive(context, id, len, title, title_len, detail, detail_len);
    }
}

unsafe fn log(directory: *const c_char) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    let bytes = CStr::from_ptr(directory).to_bytes();
    beside(Path::new(std::ffi::OsStr::from_bytes(bytes)), ".rows")
}

/// Emit the rows of the collection in `directory`, in the order of their identifiers.
///
/// # Safety
/// The path is NUL-terminated. `receive` reads its arguments only during the call.
#[no_mangle]
pub unsafe extern "C" fn exact_rows_read(
    directory: *const c_char,
    context: *mut c_void,
    receive: Emit,
) {
    if let Some((kept, _)) = Kept::read(&log(directory)) {
        let live = kept.rows.iter().filter(|(_, entry)| entry.label.is_some());
        emit(live, context, receive);
    }
}

/// Emit the changes that the index has not taken. Return the last one, or 0 with none.
/// With `reset`, the index first drops all its rows.
///
/// # Safety
/// As [`exact_rows_read`], and `reset` is writable.
#[no_mangle]
pub unsafe extern "C" fn exact_rows_owed(
    directory: *const c_char,
    reset: *mut bool,
    context: *mut c_void,
    receive: Emit,
) -> u64 {
    let log = log(directory);
    let Some((kept, _)) = Kept::read(&log) else {
        return 0;
    };
    let given = given(&log);
    if kept.last <= given {
        return 0;
    }
    *reset = given < kept.reset;
    emit(kept.owed(given), context, receive);
    kept.last
}

/// Record that the index took every change through `last`, or with 0 that it lost them all.
///
/// # Safety
/// The path is NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn exact_rows_gave(directory: *const c_char, last: u64) -> bool {
    replace(
        &beside(&log(directory), ".given"),
        last.to_string().as_bytes(),
    )
    .is_ok()
}

/// Label the product's rows with these fields. `detail` is `u32::MAX` for none.
///
/// # Safety
/// The product's selection must be live and exclusively borrowed. `changed` returns normally
/// on any thread.
#[cfg(feature = "rows")]
#[no_mangle]
pub unsafe extern "C" fn exact_origin_links_rows(
    links: *mut c_void,
    title: u32,
    detail: u32,
    changed: extern "C" fn(),
) {
    (*links.cast::<crate::Product>()).rows = Some(Labels {
        title: title as usize,
        detail: (detail != u32::MAX).then_some(detail as usize),
        changed,
    });
}

#[cfg(test)]
#[path = "rows_tests.rs"]
mod tests;
