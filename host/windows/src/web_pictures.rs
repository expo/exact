//! Stills an app names by URL (LLP 1197 D1). Their workers are separate from the
//! data reads, so a page of pictures cannot fill the queue a source needs.
use crate::detail::Detail;
use crate::picture::{still, Codec, File, Shown};
use display::reads::{Reads, SourcePictures};
use display::Pictures;
use exact_linux_api::SOURCE_PICTURE;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// Decoded bytes kept for sources that leave the display and can return.
const KEPT: usize = 32 << 20;
/// How many pictures of declared sources decode at once.
const DECODES: usize = 4;
const RETRY: Duration = Duration::from_secs(10);
/// What `error` gets for a picture that no decoder saw.
const UNREAD: &str = "error";

enum State {
    /// With the picture that the page shows until the larger one is here.
    Loading(Option<Shown>),
    /// Whether the page has yet to take it.
    Ready(Shown, bool),
    Failed(Arc<str>),
}

#[derive(Default)]
struct Kept(HashMap<String, (Instant, State)>);

impl Kept {
    /// Forget the oldest results above the budget. A request in flight stays, and so does
    /// the newest result, which alone can exceed it.
    fn trim(&mut self) {
        let cost = |url: &str, state: &State| match state {
            State::Ready(shown, _) => 256 + url.len() + shown.picture.pixels.len() * 4,
            _ => 256 + url.len(),
        };
        let mut total: usize = self.0.iter().map(|(url, (_, s))| cost(url, s)).sum();
        let newest = self.0.values().map(|(at, _)| *at).max();
        while total > KEPT {
            let settled = self
                .0
                .iter()
                .filter(|(_, (_, state))| !matches!(state, State::Loading(_)))
                .filter(|(_, (at, _))| Some(*at) != newest);
            let Some(url) = settled
                .min_by_key(|(_, (at, _))| *at)
                .map(|(u, _)| u.clone())
            else {
                return;
            };
            let (_, state) = self.0.remove(&url).unwrap();
            total -= cost(&url, &state);
        }
    }
}

/// What became of each request.
#[derive(Clone, Default)]
pub(crate) struct Web(Arc<Mutex<Kept>>);

impl Web {
    /// How many decoded pictures it keeps.
    #[cfg(test)]
    pub(crate) fn kept(&self) -> usize {
        let held = self.0.lock().unwrap();
        let ready = |(_, state): &&(Instant, State)| matches!(state, State::Ready(..));
        held.0.values().filter(ready).count()
    }

    /// A picture's natural size, or its failure. `None` while it loads.
    #[cfg(feature = "artwork")]
    pub(crate) fn outcome(&self, url: &str) -> Option<Result<(f32, f32), Arc<str>>> {
        match &self.0.lock().unwrap().0.get(url)?.1 {
            State::Loading(shown) => Some(Ok(shown.as_ref()?.natural)),
            State::Ready(shown, _) => Some(Ok(shown.natural)),
            State::Failed(error) => Some(Err(error.clone())),
        }
    }
}

pub(crate) fn open(
    codec: Codec,
    detail: Detail,
    sources: Option<Arc<SourcePictures>>,
    wake: Weak<impl Fn() + Send + Sync + 'static>,
) -> Result<(Pictures, Web), String> {
    let reads = Reads::open()?;
    let web = Web::default();
    let kept = web.0.clone();
    if let Some(sources) = &sources {
        let (kept, detail) = (kept.clone(), detail.clone());
        sources.forget_with(Box::new(move |source| {
            kept.lock().unwrap().0.remove(source);
            detail.forget(source);
        }));
    }
    let decoding = Arc::new(());
    let ask = Box::new(move |url: &str| {
        let mut held = kept.lock().unwrap();
        match held.0.get_mut(url) {
            Some((_, State::Loading(_))) => return None,
            Some((at, State::Failed(_))) if at.elapsed() < RETRY => return None,
            Some((at, State::Ready(shown, new))) if *new || !detail.wants(url) => {
                (*at, *new) = (Instant::now(), false);
                detail.holds(url, shown.held);
                return Some(shown.picture.clone());
            }
            _ => (),
        }
        let answered = url.starts_with(SOURCE_PICTURE);
        let file = sources.as_ref().filter(|_| answered);
        let file = file.and_then(|sources| sources.get(url));
        if answered && file.is_none() {
            return None;
        }
        if !answered && !exact_linux_api::read_url(url) {
            held.0.insert(
                url.to_owned(),
                (Instant::now(), State::Failed(UNREAD.into())),
            );
            return None;
        }
        let again = matches!(held.0.get(url), Some((_, State::Failed(_))));
        let (kept, key) = (kept.clone(), url.to_owned());
        let (codec, detail) = (codec.clone(), detail.clone());
        let holder = sources.clone().filter(|_| answered);
        let kind = if answered {
            File::Answered
        } else {
            File::Named
        };
        let settle = move |bytes: Option<&[u8]>| {
            let still = |b: &[u8]| still(b, kind, &codec, detail.cover(&key));
            let state = match bytes.map(still) {
                None => State::Failed(UNREAD.into()),
                Some(Ok(shown)) => State::Ready(shown, true),
                Some(Err(error)) => {
                    if !again {
                        // What follows the address can be a secret.
                        let address = key.split(['?', '#']).next().unwrap_or_default();
                        eprintln!("Windows cannot show {address}: {error}");
                    }
                    State::Failed(error.into())
                }
            };
            let mut kept = kept.lock().unwrap();
            let before = kept.0.remove(&key);
            if holder.is_some_and(|sources| sources.get(&key).is_none()) {
                // The resource let go of it meanwhile.
                return;
            }
            if matches!(state, State::Failed(_)) {
                // The page can hold a picture that is forgotten here.
                detail.holds(&key, None);
            }
            let state = match (before, state) {
                // The page keeps the picture that it has.
                (Some((_, State::Loading(Some(mut shown)))), State::Failed(_)) => {
                    shown.held = None;
                    State::Ready(shown, false)
                }
                (_, state) => state,
            };
            kept.0.insert(key, (Instant::now(), state));
            kept.trim();
        };
        let wake = wake.clone();
        let woken = move || {
            if let Some(wake) = wake.upgrade() {
                wake();
            }
        };
        // A full queue leaves no record, so the next finished picture asks again.
        let taken = match file {
            None => reads.picture(
                url.to_owned(),
                Box::new(move |bytes| {
                    settle(bytes.as_deref());
                    woken();
                }),
            ),
            Some(file) if Arc::strong_count(&decoding) <= DECODES => {
                let turn = decoding.clone();
                let decode = move || {
                    settle(Some(&file));
                    // The page then asks for the next picture, which takes this turn.
                    drop(turn);
                    woken();
                };
                std::thread::Builder::new().spawn(decode).is_ok()
            }
            Some(_) => false,
        };
        if taken {
            let shown = match held.0.remove(url) {
                Some((_, State::Ready(shown, _))) => Some(shown),
                _ => None,
            };
            held.0
                .insert(url.to_owned(), (Instant::now(), State::Loading(shown)));
        }
        None
    });
    Ok((ask, web))
}
