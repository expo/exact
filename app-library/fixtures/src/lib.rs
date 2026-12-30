//! One small app library, written in Rust here and in C in `notes.c`. Both have the same sources.
use exact_app::__private::{
    library, Answer, AnswerTable, Answering, App, Function, RawKept as Kept, RawTable as Table,
    Value,
};
#[cfg(not(target_arch = "wasm32"))]
use exact_app::thread;
use exact_app::{abi, http, Error};
use std::{cell::Cell, ffi::c_void, rc::Rc, sync::OnceLock};
#[cfg(not(target_arch = "wasm32"))]
use std::{
    future::poll_fn,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    task::Poll,
};

const NOTES: &str = "https://notes.test/notes";

/// The types of every export, in place of the digest that the build will compute.
pub const TYPES: &str = "notes-1";

pub const SOURCES: [&str; 13] = [
    "addNote",
    "putNote",
    "readNotes",
    "count",
    "sum",
    "crash",
    "addThenCrash",
    "signOut",
    "reading",
    "fanOut",
    "spawnWork",
    "makeTable",
    "echoTable",
];

/// What the direct function `best` gives for a table of orders.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Best {
    pub total: f64,
    pub active: u32,
    pub row: u32,
}

pub type BestFunction = unsafe extern "C" fn(*const abi::View, *mut Best) -> i32;

struct Notes {
    count: Cell<u32>,
    after_failure: bool,
    #[cfg(not(target_arch = "wasm32"))]
    closing: Arc<AtomicBool>,
    /// Whether `sum` has read its table once.
    #[cfg(not(target_arch = "wasm32"))]
    reading: Arc<AtomicBool>,
    #[cfg(target_arch = "wasm32")]
    reading: Cell<bool>,
}

impl Default for Notes {
    fn default() -> Self {
        Self {
            count: Cell::new(0),
            after_failure: exact_app::after_failure(),
            #[cfg(not(target_arch = "wasm32"))]
            closing: Arc::default(),
            #[cfg(not(target_arch = "wasm32"))]
            reading: Arc::default(),
            #[cfg(target_arch = "wasm32")]
            reading: Cell::new(false),
        }
    }
}

impl App for Notes {
    fn call(self: Rc<Self>, source: &str, args: Vec<Value>, tables: Vec<Table>) -> Answering {
        let source = source.to_owned();
        if source == "echoTable" {
            if let ([Value::Number(across)], [table]) = (&args[..], &tables[..]) {
                let across = *across != 0.0;
                let held = AnswerTable::from_raw_table(*table);
                return Box::pin(async move {
                    if across {
                        let _ = http::get(NOTES).send().await?;
                    }
                    Ok(Answer::Table(held))
                });
            }
        }
        Box::pin(async move {
            match (source.as_str(), &args[..], &tables[..]) {
                ("addNote", [Value::Text(title)], []) => add(title).await.map(Answer::Value),
                ("putNote", [Value::Text(title), Value::Text(token)], []) => {
                    put(title, token).await.map(Answer::Value)
                }
                ("readNotes", [], []) => answer(http::get(NOTES).send().await?).map(Answer::Value),
                ("count", [], []) => Ok(Answer::Value(self.count())),
                ("sum", [Value::Number(rounds)], [table]) => self
                    .sum(*rounds as u32, table.keep().await?)
                    .await
                    .map(Answer::Value),
                ("reading", [], []) => {
                    #[cfg(not(target_arch = "wasm32"))]
                    let reading = self.reading.load(Ordering::Relaxed);
                    #[cfg(target_arch = "wasm32")]
                    let reading = self.reading.get();
                    Ok(Answer::Value(Value::Bool(reading)))
                }
                ("crash", [], []) => panic!("the test asked for it"),
                ("addThenCrash", [Value::Text(title)], []) => {
                    add(title).await?;
                    panic!("the test asked for it")
                }
                ("signOut", [], []) => {
                    exact_app::reopen();
                    Ok(Answer::Value(Value::Unit))
                }
                ("fanOut", [Value::Number(n)], []) => {
                    let count = *n as usize;
                    let results = exact_app::join_all((0..count).map(|_| {
                        http::get(NOTES)
                            .timeout(std::time::Duration::from_millis(2500))
                            .send()
                    }))
                    .await;
                    let mut ok = 0usize;
                    for reply in results {
                        if reply?.status == 200 {
                            ok += 1;
                        }
                    }
                    Ok(Answer::Value(Value::Number(ok as f64)))
                }
                ("spawnWork", [], []) => {
                    exact_app::spawn(async {
                        let _ = http::get("https://notes.test/bg").no_timeout().send().await;
                    });
                    answer(http::get("https://notes.test/fg").send().await?).map(Answer::Value)
                }
                ("makeTable", [Value::Number(size)], []) => {
                    let len = *size as usize;
                    let data: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
                    Ok(Answer::Table(AnswerTable::from_raw_bytes(&data)))
                }
                _ => Err(Error::code("E_ARGUMENTS", source)),
            }
        })
    }
}

/// Ends the thread of `sum`, which the library waits for before it closes.
#[cfg(not(target_arch = "wasm32"))]
impl Drop for Notes {
    fn drop(&mut self) {
        self.closing.store(true, Ordering::Relaxed);
    }
}

async fn add(title: &str) -> Result<Value, Error> {
    if title.is_empty() {
        return Err(Error::code("E_EMPTY", "A title is required"));
    }
    answer(
        http::post(NOTES)
            .body(title)
            .header("Content-Type", "text/plain")
            .send()
            .await?,
    )
}

async fn put(title: &str, token: &str) -> Result<Value, Error> {
    let reply = http::request("PUT", NOTES)
        .header("Authorization", token)
        .header("X-Tag", "a")
        .header("X-Tag", "b")
        .body(title)
        .send()
        .await?;
    let etag = reply.header("etag").unwrap_or("").to_owned();
    let body = String::from_utf8(reply.body).map_err(|_| Error::code("E_TEXT", "not text"))?;
    let headers = reply
        .headers
        .into_iter()
        .map(|(name, value)| Value::List(vec![Value::Text(name), Value::Text(value)]))
        .collect();
    Ok(Value::Record(vec![
        Value::Number(f64::from(reply.status)),
        Value::Text(body),
        Value::Text(etag),
        Value::List(headers),
    ]))
}

fn answer(reply: http::Reply) -> Result<Value, Error> {
    let body = String::from_utf8(reply.body).map_err(|_| Error::code("E_TEXT", "not text"))?;
    let status = Value::Number(f64::from(reply.status));
    Ok(Value::Record(vec![status, Value::Text(body)]))
}

impl Notes {
    fn count(&self) -> Value {
        self.count.set(self.count.get() + 1);
        let count = Value::Number(f64::from(self.count.get()));
        Value::Record(vec![count, Value::Bool(self.after_failure)])
    }

    /// Reads the table on another thread `rounds` times, or until the library closes for 0.
    #[cfg(not(target_arch = "wasm32"))]
    async fn sum(&self, rounds: u32, table: Kept) -> Result<Value, Error> {
        let (closing, reading) = (self.closing.clone(), self.reading.clone());
        let waker = poll_fn(|context| Poll::Ready(context.waker().clone())).await;
        let total = thread(move || {
            let mut round = 0;
            loop {
                let total = std::hint::black_box(best_of(&table).total);
                reading.store(true, Ordering::Relaxed);
                round += 1;
                if round == rounds || closing.load(Ordering::Relaxed) {
                    break total;
                }
                waker.wake_by_ref();
            }
        });
        Ok(Value::Number(total.await?))
    }

    /// Reads the kept table in the turn on wasm32, where threads are native-only.
    #[cfg(target_arch = "wasm32")]
    async fn sum(&self, _rounds: u32, table: Kept) -> Result<Value, Error> {
        let total = table.read(|bytes| best_of(bytes).total);
        self.reading.set(true);
        Ok(Value::Number(total))
    }
}

/// `price * quantity` over the active rows of a table in the format of `js/value/src/slab.rs`.
fn best_of(table: &[u8]) -> Best {
    let u32_at = |at: usize| u32::from_le_bytes(table[at..at + 4].try_into().expect("four bytes"));
    let f64_at = |at: usize| f64::from_le_bytes(table[at..at + 8].try_into().expect("eight bytes"));
    let (count, stride, rows) = (u32_at(24), u32_at(28) as usize, u32_at(40) as usize);
    let mut best = Best::default();
    let mut most = f64::NEG_INFINITY;
    for (row, at) in (0..count).zip((rows..).step_by(stride)) {
        if u32_at(at + 16) == 0 {
            continue;
        }
        let value = f64_at(at) * f64_at(at + 8);
        best.total += value;
        best.active += 1;
        if value > most {
            (most, best.row) = (value, row);
        }
    }
    best
}

unsafe extern "C" fn best(table: *const abi::View, out: *mut Best) -> i32 {
    let ran = std::panic::catch_unwind(|| {
        // SAFETY: Exact's view and place for the result are valid during the call.
        let bytes = unsafe { (*table).bytes };
        best_of(unsafe { std::slice::from_raw_parts(bytes.data, bytes.length) })
    });
    match ran {
        Ok(best) => {
            unsafe { *out = best };
            0
        }
        Err(_) => 1,
    }
}

static FUNCTIONS: [Function; 1] = [Function(best as BestFunction as *const c_void)];

fn notes_library() -> *const abi::Library {
    static LIBRARY: OnceLock<abi::Library> = OnceLock::new();
    LIBRARY.get_or_init(|| {
        let export = |kind: u8, name: &str| {
            Value::List(vec![
                Value::Number(f64::from(kind)),
                name.into(),
                TYPES.into(),
            ])
        };
        let sources = SOURCES.map(|name| export(abi::export::SOURCE, name));
        let function = export(abi::export::FUNCTION, "best");
        let mut exports = Vec::new();
        Value::List(sources.into_iter().chain([function]).collect()).encode(&mut exports);
        library::<Notes>(exports.leak(), &FUNCTIONS)
    })
}

/// The library in Rust.
#[cfg(not(target_arch = "wasm32"))]
#[no_mangle]
pub extern "C" fn exact_library_notes_rust(_: *const abi::Platform) -> *const abi::Library {
    notes_library()
}

#[cfg(target_arch = "wasm32")]
exact_app::export_wasm!(Notes, notes_library);

/// # Safety
/// `table` and `out` must be valid pointers in linear memory for the duration of the call.
#[cfg(target_arch = "wasm32")]
#[no_mangle]
pub unsafe extern "C" fn exact_function_best(table: *const abi::View, out: *mut Best) -> i32 {
    unsafe { best(table, out) }
}

#[cfg(not(target_arch = "wasm32"))]
extern "C" {
    /// The library in C. It also has the source `misbehave`.
    pub fn exact_library_notes_c(platform: *const abi::Platform) -> *const abi::Library;
    /// The sizes and offsets of the header's structs, for a comparison with `exact-library-abi`.
    pub fn notes_layout(out: *mut usize) -> usize;
}
