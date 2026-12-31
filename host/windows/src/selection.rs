//! The files that a person chose and the media that a window may play.
use super::*;

#[cfg(any(feature = "controls", feature = "script-file", feature = "player"))]
pub(crate) fn open_selection(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    #[cfg(not(windows))]
    return std::fs::File::open(path);
    #[cfg(windows)]
    {
        use std::os::windows::{fs::*, io::*};
        use windows::Win32::{
            Foundation::{GENERIC_READ, HANDLE},
            Storage::FileSystem::*,
        };
        let mut options = std::fs::File::options();
        options.read(true);
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0);
        let file = options.open(path)?;
        let metadata = file.metadata()?;
        let elsewhere = FILE_ATTRIBUTE_REPARSE_POINT
            | FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_OPEN
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
        if !metadata.is_file() || metadata.file_attributes() & elsewhere.0 == 0 {
            return Ok(file);
        }
        // This is a file, not a link. The flag above also turns off the filter that downloads its
        // contents, so open the same file again without the flag.
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
        let flags = FILE_FLAGS_AND_ATTRIBUTES(0);
        let again =
            unsafe { ReOpenFile(HANDLE(file.as_raw_handle()), GENERIC_READ.0, share, flags) };
        let again =
            again.map_err(|why| std::io::Error::from_raw_os_error(why.code().0 & 0xffff))?;
        Ok(unsafe { std::fs::File::from_raw_handle(again.0) })
    }
}

/// Read the selected regular file once, including a bound on concurrent growth.
#[cfg(any(feature = "script-file", feature = "player"))]
pub fn snapshot(path: &std::path::Path, limit: u64, too_large: &str) -> Result<Vec<u8>, String> {
    bounded_snapshot(path, limit)?.ok_or_else(|| too_large.to_owned())
}

/// Return None only when the regular file exceeds the snapshot budget.
#[cfg(any(feature = "script-file", feature = "player"))]
pub fn bounded_snapshot(path: &std::path::Path, limit: u64) -> Result<Option<Vec<u8>>, String> {
    use std::io::Read;
    let file = open_selection(path).map_err(|e| e.to_string())?;
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    if !metadata.is_file() {
        return Err("Choose a regular file.".into());
    }
    if metadata.len() > limit {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit {
        return Ok(None);
    }
    Ok(Some(bytes))
}

#[cfg(feature = "player")]
pub struct AudioFile {
    pub mime: &'static str,
    pub bytes: Box<[u8]>,
}

/// A window can play only these snapshots, addressed by opaque source IDs.
#[cfg(feature = "player")]
pub type AudioFiles = Arc<HashMap<String, AudioFile>>;

/// The player can open only the snapshots, handles or network addresses the window grants.
#[cfg(feature = "player")]
#[derive(Clone)]
pub enum MediaFiles {
    Snapshots(AudioFiles),
    #[cfg(feature = "video-feed")]
    Online(
        AudioFiles,
        Arc<dyn Fn(&str) -> bool + Send + Sync + std::panic::RefUnwindSafe>,
    ),
    #[cfg(windows)]
    Selected(Arc<HashMap<String, LocalTrack>>),
}

#[cfg(feature = "player")]
impl MediaFiles {
    /// Whether the player supplies the pictures of `key`.
    #[cfg(feature = "video-feed")]
    pub fn movie(&self, key: &str) -> bool {
        key.starts_with("\0video/")
    }

    #[cfg(not(feature = "video-feed"))]
    pub fn movie(&self, key: &str) -> bool {
        let mime = match self {
            Self::Snapshots(files) => files.get(key).map(|file| file.mime),
            #[cfg(windows)]
            Self::Selected(files) => files.get(key).map(|file| file.mime),
        };
        mime == Some("video/mp4")
    }

    /// Whether the window may open `source` as a network address.
    #[cfg(feature = "video-feed")]
    pub fn remote(&self, source: &str) -> bool {
        matches!(self, Self::Online(_, permit) if permit(source))
    }
}
