//! A transport body handed to a data source after its response headers arrive.
use crate::Outcome;
use std::{fmt, sync::Arc};

/// Maximum bytes returned and reserved for a single response-body pull.
pub const CHUNK_BYTES: u32 = 16 * 1024;

/// The head of a streaming fetch, or the raw bytes of one pull.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BodyDelivery {
    /// The response head and its single body cursor.
    Head(crate::Response, ResponseBody),
    /// The bytes returned from a read. An empty chunk marks EOF.
    Chunk(Vec<u8>),
}
impl BodyDelivery {
    pub(crate) fn summary(&self) -> String {
        match self {
            Self::Head(head, _) => format!("HTTP {}, streaming", head.status),
            Self::Chunk(bytes) => format!("body read, {} bytes", bytes.len()),
        }
    }
}

/// A single-consumer body. Clones retain the same cursor.
pub type ResponseBody = Arc<dyn BodyReader>;

/// One demand-driven read runs on a host worker. Cancellation must wake a pending read.
pub trait BodyReader: Send + Sync {
    /// An empty successful response marks EOF.
    fn read(&self) -> Outcome;
    /// Release the transport when its reader is cancelled or abandoned.
    fn cancel(&self);
}

impl fmt::Debug for dyn BodyReader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ResponseBody")
    }
}
impl PartialEq for dyn BodyReader {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}
impl Eq for dyn BodyReader {}
