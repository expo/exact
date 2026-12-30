//! One file dialog at a time. Only the engine thread commits a selection (LLP 1069.002).
use super::{tree::Id, Host, Sources};
use display::{
    folder::{self, Refused, MAX_FILES},
    host::choosing::{FileInput, Picker, TOO_MANY_FILES},
};
use std::{
    fs::File,
    io::{self, Read},
    ops::Range,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, Weak},
};

mod filter;

const MAX_BYTES: u64 = 512 << 20;

#[derive(Default)]
pub struct Files {
    pending: Slot,
    copies: Vec<Arc<File>>,
    count: usize,
    bytes: u64,
}

type Slot = Arc<Mutex<Option<Pending>>>;

struct Pending {
    id: Id,
    authored_id: Option<String>,
    picker: Picker,
    answer: Option<Result<Option<Batch>, Refused>>,
}

#[derive(Debug)]
pub struct Busy;

pub struct Dialog {
    title: String,
    input: FileInput,
    remaining: (usize, u64),
    pending: Option<Slot>,
}

// A rejected post or a window that lost focus drops the dialog without showing it.
impl Drop for Dialog {
    fn drop(&mut self) {
        if let Some(pending) = self.pending.take() {
            *pending.lock().unwrap() = None;
        }
    }
}

struct Batch {
    copy: Arc<File>,
    entries: Vec<(String, Range<u64>)>,
    bytes: u64,
    wire: String,
    title: String,
}

impl Files {
    pub fn take<C: Sources>(&mut self, host: &mut Host<C>) -> Option<Result<Dialog, Busy>> {
        let (node, picker, input) = host.take_file()?;
        let id = Id::of(host, node)?;
        let mut pending = self.pending.lock().unwrap();
        if pending.is_some() {
            return Some(Err(Busy));
        }
        *pending = Some(Pending {
            id,
            authored_id: host.companion().node(node).and_then(|m| m.id.clone()),
            picker,
            answer: None,
        });
        drop(pending);
        let title = host
            .snapshot()
            .name(node)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if input.folder {
                    "Choose folder"
                } else {
                    "Choose file"
                }
                .into()
            });
        let batch = if input.folder { MAX_FILES } else { 64 };
        Some(Ok(Dialog {
            title,
            input,
            remaining: ((MAX_FILES - self.count).min(batch), MAX_BYTES - self.bytes),
            pending: Some(self.pending.clone()),
        }))
    }

    /// Returns a failed import that had no listener, for the window to report.
    pub fn finish<C: Sources>(&mut self, host: &mut Host<C>) -> Result<Option<Refused>, String> {
        let mut pending = self.pending.lock().unwrap();
        let Some(answer) = pending.as_mut().and_then(|job| job.answer.take()) else {
            return Ok(None);
        };
        let Pending {
            id,
            authored_id,
            picker,
            ..
        } = pending.take().unwrap();
        drop(pending);
        let node = id.node;
        let live = |host: &Host<C>| {
            Id::of(host, node) == Some(id)
                && host.companion().node(node).and_then(|m| m.id.as_ref()) == authored_id.as_ref()
                && host.file_picker(node).as_ref() == Some(&picker)
        };
        if !live(host) {
            return Ok(None);
        }
        match answer {
            Err(why) => {
                let reason = match why {
                    Refused::TooMany => TOO_MANY_FILES,
                    Refused::Unreadable => "",
                };
                return Ok((!host.pick_files(node, Some(reason))?).then_some(why));
            }
            Ok(None) => {
                host.pick_files(node, None)?;
            }
            Ok(Some(batch)) => {
                // A change handler can send the bytes in this very turn.
                #[cfg(feature = "script-http")]
                for (path, span) in &batch.entries {
                    host.register_file(path, &batch.copy, span.clone());
                }
                if host.pick_files(node, Some(&batch.wire))? {
                    self.count += batch.entries.len();
                    self.bytes += batch.bytes;
                    if !batch.entries.is_empty() {
                        self.copies.push(batch.copy);
                    }
                    if live(host) {
                        host.show_draft(node, &batch.title);
                    }
                }
            }
        }
        Ok(None)
    }
}

impl Dialog {
    /// Present on the window thread. Walk and copy on a worker, including for a network drive.
    /// `choose` gets no filters for a folder.
    pub fn show(
        mut self,
        choose: impl FnOnce(&str, &[(&str, &str)], bool) -> io::Result<Vec<PathBuf>>,
        wake: impl FnOnce() + Send + Clone + 'static,
    ) {
        let accept = std::mem::take(&mut self.input.accept);
        let (multiple, folder) = (self.input.multiple, self.input.folder);
        let selected = if folder {
            choose(&self.title, &[], false)
        } else {
            let pattern = filter::pattern(&accept);
            let filters = [("Matching files", pattern.as_str()), ("All files", "*.*")];
            let start = usize::from(pattern.is_empty());
            choose(&self.title, &filters[start..], multiple)
        };
        // The window drops its slot when it closes.
        let window = Arc::downgrade(&self.pending.take().unwrap());
        let slot = window.clone();
        let done = move |result| {
            if let Some(slot) = slot.upgrade() {
                slot.lock().unwrap().as_mut().unwrap().answer = Some(result);
            }
            wake();
        };
        let (count, bytes) = self.remaining;
        match selected {
            Ok(paths) if paths.is_empty() => done(Ok(None)),
            Ok(paths) if paths.len() <= count && (multiple || paths.len() == 1) => {
                let deliver = done.clone();
                let work = move || {
                    let batch = if folder {
                        copy_folder(&paths[0], &accept, count, bytes, &window)
                    } else {
                        named(paths)
                            .and_then(|files| copy(files, false, bytes, &window))
                            .map_err(|_| Refused::Unreadable)
                    };
                    deliver(batch.map(Some));
                };
                if std::thread::Builder::new().spawn(work).is_err() {
                    done(Err(Refused::Unreadable));
                }
            }
            _ => done(Err(Refused::Unreadable)),
        }
    }
}

fn named(paths: Vec<PathBuf>) -> io::Result<Vec<(PathBuf, String)>> {
    let named = paths.into_iter().map(|path| {
        let name = path.file_name().and_then(|s| s.to_str());
        let name = name.ok_or(io::ErrorKind::InvalidInput)?.to_owned();
        Ok((path, name))
    });
    named.collect()
}

fn copy_folder(
    root: &Path,
    accept: &str,
    count: usize,
    bytes: u64,
    window: &Weak<Mutex<Option<Pending>>>,
) -> Result<Batch, Refused> {
    let files = folder::files(root, filter::matcher(accept), || window.strong_count() == 0)?;
    if files.len() > count {
        return Err(Refused::Unreadable);
    }
    let mut batch = copy(files, true, bytes, window).map_err(|_| Refused::Unreadable)?;
    if let Some(name) = root.file_name().and_then(|s| s.to_str()) {
        batch.title = name.into();
    }
    Ok(batch)
}

/// A file inside a folder that the person may not open, that another program has locked or that has
/// gone since the walk. A file whose download from the cloud fails is none of these.
fn left_out(error: &io::Error) -> bool {
    const ERROR_SHARING_VIOLATION: i32 = 32;
    matches!(
        error.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::NotFound
    ) || cfg!(windows) && error.raw_os_error() == Some(ERROR_SHARING_VIOLATION)
}

/// One unnamed file per selection. The page can name each slice only by its opaque path.
/// `skips` leaves out a file that cannot be opened. Any other failure ends the import.
fn copy(
    files: Vec<(PathBuf, String)>,
    skips: bool,
    limit: u64,
    window: &Weak<Mutex<Option<Pending>>>,
) -> io::Result<Batch> {
    let mut copy = tempfile::tempfile()?;
    let key = getrandom::u64().map_err(|_| io::ErrorKind::Other)?;
    let mut fields = Vec::new();
    let mut entries = Vec::new();
    let mut offset = 0;
    for (path, name) in files {
        if window.strong_count() == 0 {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let file = match super::open_selection(&path) {
            Err(why) if skips && left_out(&why) => {
                eprintln!("A file input leaves out `{name}`: {why}");
                continue;
            }
            file => file?,
        };
        let metadata = file.metadata()?;
        if !metadata.is_file() || metadata.len() > limit - offset {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let size = io::copy(&mut file.take(limit - offset + 1), &mut copy)?;
        if size > limit - offset {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let id = format!("app:/tmp/picked/{key:016x}/{}", entries.len());
        let mime = filter::mime(name.rsplit('/').next().unwrap());
        fields.extend([id.clone(), name, mime, size.to_string()]);
        entries.push((id, offset..offset + size));
        offset += size;
    }
    let title = if entries.len() == 1 {
        fields[1].clone()
    } else {
        format!("{} files selected", entries.len())
    };
    Ok(Batch {
        copy: Arc::new(copy),
        entries,
        bytes: offset,
        // A folder can hold nothing that the input takes. An empty list is a NUL alone.
        wire: if fields.is_empty() {
            "\0".into()
        } else {
            fields.join("\0")
        },
        title,
    })
}

#[test]
fn each_file_counts_towards_the_remaining_window_budget() {
    let slot = Slot::default();
    let window = Arc::downgrade(&slot);
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("part");
    std::fs::write(&file, b"abc").unwrap();
    let files = named(vec![file.clone(), file]).unwrap();
    assert!(copy(files.clone(), false, 5, &window).is_err());
    let batch = copy(files.clone(), false, 6, &window).unwrap();
    assert_eq!(batch.entries[1].1, 3..6);
    drop(slot);
    assert!(copy(files, false, 6, &window).is_err(), "the window closed");
}

#[test]
fn the_file_button_shows_its_selection_without_a_text_editor() {
    use crate::{Display, Input};
    let plan = contract::compile(
        "component App:\n  view:\n    input type=\"file\" aria-label=\"Open\" testId=\"pick\"\n",
    )
    .unwrap();
    let mut display = Display::with_calls(plan, (), (320, 200), 96, || {}).unwrap();
    display
        .dispatch(Input::Expose, |frame, _| Ok(frame))
        .unwrap();
    let node = display.host.find("pick").unwrap();
    display.host.press(node).unwrap();
    let mut files = Files::default();
    let dialog = files.take(&mut display.host).unwrap().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    dialog.show(
        |_, _, _| {
            Ok(vec![
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")
            ])
        },
        move || tx.send(()).unwrap(),
    );
    rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
    assert_eq!(files.finish(&mut display.host).unwrap(), None);
    assert_eq!(display.host.field_text(node), "Cargo.toml");
}
