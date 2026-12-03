//! Keep a private cache entry only after its reader reaches EOF. A refresh or write
//! can supersede it after the head has already left the executor's running queue.
use super::*;
use std::sync::Weak;

pub(super) struct Pending {
    pub(super) key: Key,
    pub(super) preloads: u16,
    started: Instant,
}

pub(in super::super) struct StreamStore {
    shared: Weak<Shared>,
    entry: Arc<Pending>,
    response: Response,
    keep: bool,
}

impl StreamStore {
    pub(in super::super) fn begin(
        shared: &Arc<Shared>,
        ticket: u64,
        head: &Response,
        redirected: bool,
    ) -> Option<Self> {
        let mut state = shared.state.lock().unwrap();
        let exchange = state
            .running
            .iter_mut()
            .find(|run| run.ticket == ticket)?
            .cache_exchange
            .take()?;
        let cache = state.cache.as_mut()?;
        if !exchange.store
            || (head.status != 200 && !redirected && !Directives::of(&head.headers).no_store)
        {
            return None;
        }
        let entry = Arc::new(Pending {
            key: exchange.key,
            preloads: exchange.previous.as_ref().map_or(0, |entry| entry.preloads),
            started: exchange.started,
        });
        cache.streaming.retain(|live| live.strong_count() != 0);
        cache.streaming.push(Arc::downgrade(&entry));
        let keep = !redirected
            && head.status == 200
            && freshness(
                &head.headers,
                Duration::ZERO,
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default(),
            )
            .is_some()
            && first(&head.headers, "content-length")
                .and_then(|v| v.parse::<usize>().ok())
                .is_none_or(|n| n <= MAX_ENTRY);
        Some(Self {
            shared: Arc::downgrade(shared),
            entry,
            response: head.clone(),
            keep,
        })
    }

    pub(in super::super) fn append(&mut self, bytes: &[u8]) {
        if self.keep {
            if self.response.body.len() + bytes.len() <= MAX_ENTRY {
                self.response.body.extend_from_slice(bytes);
            } else {
                self.response.body = Vec::new();
                self.keep = false;
            }
        }
    }

    pub(in super::super) fn finish(mut self) {
        let Some(shared) = self.shared.upgrade() else {
            return;
        };
        let mut state = shared.state.lock().unwrap();
        if state.retired {
            return;
        }
        let Some(cache) = state.cache.as_mut() else {
            return;
        };
        let id = Arc::downgrade(&self.entry);
        let Some(index) = cache.streaming.iter().position(|live| live.ptr_eq(&id)) else {
            return;
        };
        cache.streaming.swap_remove(index);
        // The cache holds weak references and only inspects them under this lock.
        let Pending {
            key,
            preloads,
            started,
        } = Arc::into_inner(self.entry).expect("the reader owns its cache fill");
        if self.keep {
            store_response(
                cache,
                key,
                started,
                true,
                &mut self.response,
                false,
                preloads,
                Instant::now(),
                SystemTime::now(),
            );
        } else {
            discard_redirected(cache, &key, true);
        }
    }
}
