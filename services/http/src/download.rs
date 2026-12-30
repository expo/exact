//! `exactBodyTo`: the body of a 2xx reply, which the carrier writes to an app file as it arrives
//! (LLP 1185.002 D4). Only [`Download::new`] leads to the code that writes a file, so a host
//! that never constructs one links none of that code (P9).
use crate::{CarrierError, ExactHttpCarrier, Save};

/// Default refusal when a host does not write replies to app files.
pub const NO_REPLY_FILES: &str =
    "exactBodyTo: this host cannot write a reply to an app file. Read `body` here";

/// A file that takes the place of an app file once it is whole. Dropped before that, it is gone
/// and the app file is as it was.
pub trait StagedFile {
    fn write(&mut self, bytes: &[u8]) -> Result<(), String>;
    fn publish(self: Box<Self>) -> Result<(), String>;
}

/// The app file that took a reply's body, and its size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    pub path: String,
    pub bytes: u64,
}

type Stage = for<'a> fn(&'a ExactHttpCarrier, &str, String, u64) -> Result<Save<'a>, CarrierError>;

/// The app file a call has named, before the host starts to write.
#[derive(Debug)]
pub struct Download {
    pub(crate) path: String,
    pub(crate) stage: Stage,
}

impl Download {
    pub fn new(path: impl Into<String>) -> Result<Self, CarrierError> {
        let path = path.into();
        match exact_grants::app_path_refusal("exactBodyTo", &path) {
            Some(why) => Err(CarrierError::InvalidInput(why)),
            None => Ok(Self {
                path,
                stage: ExactHttpCarrier::stage,
            }),
        }
    }
}

/// Start the file that replaces `name`, for a host whose app keeps `app:/data/` in `folder`.
#[cfg(feature = "reply-files")]
pub fn stage(folder: &std::path::Path, name: &str) -> Result<Box<dyn StagedFile>, String> {
    struct Staged(exact_fs::Staged);
    impl StagedFile for Staged {
        fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
            self.0.write_all(bytes).map_err(|e| e.to_string())
        }
        fn publish(self: Box<Self>) -> Result<(), String> {
            self.0.publish().map_err(|e| e.to_string())
        }
    }
    if !name.starts_with("app:/data/") {
        return Err("write a reply below app:/data/".into());
    }
    let file = exact_fs::stage_data_file(folder, name).map_err(|e| e.to_string())?;
    Ok(Box::new(Staged(file)))
}
