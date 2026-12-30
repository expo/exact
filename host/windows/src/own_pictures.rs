//! Pictures that a module of the app saved in the app's folder (LLP 1271.003 D1).
use crate::detail::Detail;
use crate::picture::{shown, File, Shown};
use crate::Artwork;
use display::Picture;
use std::collections::HashMap;
use std::io::Read;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

const ROOT: &str = "app:/data/";
const MOST_BYTES: u64 = 32 << 20;
/// How long a failure stands, and a finished picture waits for a page that moved on.
const KEPT: Duration = Duration::from_secs(10);

/// Whether `source` names a file of the app itself.
pub(crate) fn owns(source: &str) -> bool {
    #[cfg(feature = "clipboard-read-image")]
    if exact_linux_api::pasted::names(source) {
        return true;
    }
    source.starts_with(ROOT)
}

enum State {
    /// With the natural size of the picture that the page shows until a larger one is here.
    Loading(Option<(f32, f32)>),
    Ready(Instant, Shown),
    /// The page holds the picture. One decoded still can be 64 MiB, so nothing else does.
    Taken((f32, f32)),
    Failed(Instant, Arc<str>),
}

type Held = Arc<Mutex<HashMap<String, State>>>;
type Wake = Box<dyn Fn() + Send>;

/// What became of each picture.
#[derive(Clone, Default)]
pub(crate) struct Own(Held);

impl Own {
    /// A picture's natural size, or its failure. `None` while it loads.
    pub(crate) fn outcome(&self, source: &str) -> Option<Result<(f32, f32), Arc<str>>> {
        match self.0.lock().unwrap().get(source)? {
            State::Loading(size) => size.map(Ok),
            State::Ready(_, shown) => Some(Ok(shown.natural)),
            State::Taken(size) => Some(Ok(*size)),
            State::Failed(_, error) => Some(Err(error.clone())),
        }
    }
}

/// The first request for a file starts the thread that reads it.
pub(crate) struct Files {
    own: Own,
    art: Arc<Artwork>,
    detail: Detail,
    wake: Option<Wake>,
    /// Each file's source, and whether it failed before.
    work: Option<mpsc::Sender<(String, bool)>>,
}

impl Files {
    pub(crate) fn new(
        art: Arc<Artwork>,
        detail: Detail,
        wake: Weak<impl Fn() + Send + Sync + 'static>,
    ) -> (Self, Own) {
        let own = Own::default();
        let wake = Box::new(move || {
            if let Some(wake) = wake.upgrade() {
                wake();
            }
        });
        let files = Self {
            own: own.clone(),
            art,
            detail,
            wake: Some(wake),
            work: None,
        };
        (files, own)
    }

    /// The picture once it is ready. The page asks again only after it has dropped it.
    pub(crate) fn ask(&mut self, source: &str) -> Option<Picture> {
        let mut held = self.own.0.lock().unwrap();
        match held.get(source) {
            Some(State::Loading(_)) => return None,
            Some(State::Failed(at, _)) if at.elapsed() < KEPT => return None,
            Some(State::Ready(_, shown)) => {
                let taken = State::Taken(shown.natural);
                let Some(State::Ready(_, shown)) = held.insert(source.into(), taken) else {
                    unreachable!()
                };
                self.detail.gives(source, &shown);
                return Some(shown.picture);
            }
            _ => (),
        }
        let shown = match held.get(source) {
            Some(State::Taken(size)) if self.detail.wants(source) => Some(*size),
            _ => None,
        };
        let before = held.insert(source.into(), State::Loading(shown));
        let again = matches!(before, Some(State::Failed(..)));
        drop(held);
        if let Some(wake) = self.wake.take() {
            let (work, asked) = mpsc::channel::<(String, bool)>();
            let own = self.own.0.clone();
            let (art, detail) = (self.art.clone(), self.detail.clone());
            std::thread::spawn(move || loop {
                let next = if expire(&own) {
                    asked.recv_timeout(KEPT)
                } else {
                    asked.recv().map_err(Into::into)
                };
                match next {
                    Ok((source, again)) => {
                        let state = match read(&art, &source, &detail) {
                            Ok(shown) => State::Ready(Instant::now(), shown),
                            Err(error) => {
                                if !again {
                                    eprintln!("Windows cannot show {source}: {error}");
                                }
                                State::Failed(Instant::now(), error.into())
                            }
                        };
                        let mut own = own.lock().unwrap();
                        let state = match (own.get(&source), state) {
                            // The page keeps the picture that it has.
                            (Some(State::Loading(Some(size))), State::Failed(..))
                                if !detail.empty(&source) =>
                            {
                                detail.holds(&source, None);
                                State::Taken(*size)
                            }
                            (_, state) => state,
                        };
                        own.insert(source, state);
                        drop(own);
                        wake();
                    }
                    Err(RecvTimeoutError::Timeout) => (),
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            });
            self.work = Some(work);
        }
        let _ = self.work.as_ref()?.send((source.into(), again));
        None
    }
}

/// Drop the pictures that no page took in time. Whether others still wait.
fn expire(own: &Held) -> bool {
    let mut held = own.lock().unwrap();
    held.retain(|_, state| !matches!(state, State::Ready(at, _) if at.elapsed() >= KEPT));
    held.values().any(|state| matches!(state, State::Ready(..)))
}

fn read(art: &Artwork, source: &str, detail: &Detail) -> Result<Shown, String> {
    let within = |length: u64| match length {
        0..=MOST_BYTES => Ok(()),
        _ => Err(format!(
            "it has {length} bytes. The limit is {MOST_BYTES} (32 MiB)."
        )),
    };
    let show = |bytes: Vec<u8>| {
        within(bytes.len() as u64)?;
        shown(
            Arc::new(bytes),
            File::Saved,
            &art.codec,
            &detail.cover(source, false),
        )
    };
    #[cfg(feature = "clipboard-read-image")]
    if exact_linux_api::pasted::names(source) {
        let bytes = art
            .pasted
            .read(source, MOST_BYTES + 1)
            .ok_or("Unknown pasted picture")?;
        return show(bytes);
    }
    let folder = art.folder.as_ref().ok_or("Missing app folder")?;
    let file = exact_fs::open_data_file(folder, source).map_err(|e| e.to_string())?;
    let length = file.metadata().map_err(|e| e.to_string())?.len();
    within(length)?;
    let mut bytes = Vec::with_capacity(length as usize);
    let read = file.take(MOST_BYTES + 1).read_to_end(&mut bytes);
    read.map_err(|e| e.to_string())?;
    // The module can still be writing, so check the length again.
    show(bytes)
}
