//! One small app library, written in Rust here and in C in `notes.c`. Both have the same sources.
use exact_app::{abi, http, thread, Answering, App, Error, Function, Kept, Table, Value};
use std::{
    cell::Cell,
    ffi::c_void,
    future::poll_fn,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, OnceLock,
    },
    task::Poll,
};

const NOTES: &str = "https://notes.test/notes";

/// The types of every export, in place of the digest that the build will compute.
pub const TYPES: &str = "notes-1";

pub const SOURCES: [&str; 8] = [
    "addNote",
    "readNotes",
    "count",
    "sum",
    "crash",
    "addThenCrash",
    "signOut",
    "reading",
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
    closing: Arc<AtomicBool>,
    /// Whether `sum` has read its table once.
    reading: Arc<AtomicBool>,
}

impl App for Notes {
    fn open(after_failure: bool) -> Self {
        Self {
            count: Cell::new(0),
            after_failure,
            closing: Arc::default(),
            reading: Arc::default(),
        }
    }

    fn call(self: Rc<Self>, source: &str, args: Vec<Value>, tables: Vec<Table>) -> Answering {
        let source = source.to_owned();
        Box::pin(async move {
            match (source.as_str(), &args[..], &tables[..]) {
                ("addNote", [Value::Text(title)], []) => add(title).await,
                ("readNotes", [], []) => answer(http::get(NOTES).send().await?),
                ("count", [], []) => Ok(self.count()),
                ("sum", [Value::Number(rounds)], [table]) => {
                    self.sum(*rounds as u32, table.keep().await?).await
                }
                ("reading", [], []) => Ok(Value::Bool(self.reading.load(Ordering::Relaxed))),
                ("crash", [], []) => panic!("the test asked for it"),
                ("addThenCrash", [Value::Text(title)], []) => {
                    add(title).await?;
                    panic!("the test asked for it")
                }
                ("signOut", [], []) => {
                    exact_app::reopen();
                    Ok(Value::Unit)
                }
                _ => Err(Error::code("E_ARGUMENTS", source)),
            }
        })
    }
}

/// Ends the thread of `sum`, which the library waits for before it closes.
impl Drop for Notes {
    fn drop(&mut self) {
        self.closing.store(true, Ordering::Relaxed);
    }
}

async fn add(title: &str) -> Result<Value, Error> {
    if title.is_empty() {
        return Err(Error::code("E_EMPTY", "A title is required"));
    }
    answer(http::post(NOTES, title).send().await?)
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

/// The library in Rust.
#[no_mangle]
pub extern "C" fn exact_library_notes_rust(_: *const abi::Platform) -> *const abi::Library {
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
        exact_app::library::<Notes>(exports.leak(), &FUNCTIONS)
    })
}

extern "C" {
    /// The library in C. It also has the source `misbehave`.
    pub fn exact_library_notes_c(platform: *const abi::Platform) -> *const abi::Library;
    /// The sizes and offsets of the header's structs, for a comparison with `exact-library-abi`.
    pub fn notes_layout(out: *mut usize) -> usize;
}
