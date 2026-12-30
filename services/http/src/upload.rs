//! `exactBodyFrom`: a request body that is an app file, or a part of it, which the transport
//! reads while it sends (LLP 1185.002 D4). Only [`Upload::new`] leads to the code that checks
//! and opens a file, so a host that never constructs one links none of that code (P9).
use crate::{CarrierError, ExactHttpCarrier};
use exact_grants::AppFilePart;
use std::fs::File;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;

/// Default refusal when a host does not read request bodies from app files.
pub const NO_APP_FILES: &str = "this host cannot send an app file. Send bytes in `body` here";

/// The bytes a request sends.
#[derive(Debug)]
pub enum RequestBody {
    Bytes(Vec<u8>),
    File(Upload),
}

impl From<Vec<u8>> for RequestBody {
    fn from(bytes: Vec<u8>) -> Self {
        Self::Bytes(bytes)
    }
}

type Open = fn(&ExactHttpCarrier, &str, Upload, u64) -> Result<Option<Arc<FilePart>>, CarrierError>;

/// A file part a call has named, before the host opens the file.
#[derive(Debug)]
pub struct Upload {
    pub(crate) part: AppFilePart,
    pub progress: Arc<Progress>,
    pub(crate) open: Open,
}

impl Upload {
    pub fn new(part: AppFilePart) -> Result<Self, CarrierError> {
        match part.refusal() {
            Some(why) => Err(CarrierError::InvalidInput(why)),
            None => Ok(Self {
                part,
                progress: Default::default(),
                open: ExactHttpCarrier::open,
            }),
        }
    }
}

/// An open file and the bytes of it to send. Read by position: each hop starts at `start`.
#[derive(Debug)]
pub struct FilePart {
    pub file: File,
    pub start: u64,
    /// Never zero: a transport sends an empty part as an empty body.
    pub len: u64,
    pub progress: Arc<Progress>,
}

/// An open file and the bytes of it that an `app:/` path names. A host can keep several app files
/// in one.
pub type AppFile = (File, Range<u64>);

/// All of `file`.
pub fn whole(file: File) -> Result<AppFile, String> {
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    Ok((file, 0..size))
}

/// How much of a file part has gone out. The transport records it, any thread reads it.
#[derive(Debug, Default)]
pub struct Progress {
    sent: AtomicU64,
    total: AtomicU64,
}

impl Progress {
    /// The part has `total` bytes.
    pub fn begin(&self, total: u64) {
        self.total.store(total, Relaxed);
    }

    /// The bytes of the part this hop has sent so far.
    pub fn record(&self, sent: u64) {
        self.sent.store(sent, Relaxed);
    }

    /// The bytes sent and the length of the part, once the file is open.
    pub fn read(&self) -> Option<(u64, u64)> {
        let total = self.total.load(Relaxed);
        (total > 0).then(|| (self.sent.load(Relaxed), total))
    }
}
