//! Launch writes reach each host on its owner thread (LLP 1162.000 D4).
use super::*;

type Wake = Arc<dyn Fn() + Send + Sync>;

/// One session's mark that a launch write changed its store.
#[derive(Default)]
pub struct StoreWatch {
    changed: AtomicBool,
    wake: Mutex<Option<Wake>>,
}
impl StoreWatch {
    pub(crate) fn pending(&self) -> bool {
        self.changed.load(Ordering::Acquire)
    }
    pub(crate) fn take_changed(&self) -> bool {
        self.changed.swap(false, Ordering::AcqRel)
    }
    pub(crate) fn listen(&self, wake: Wake) {
        *self.wake.lock().unwrap() = Some(wake.clone());
        if self.changed.load(Ordering::Acquire) {
            wake();
        }
    }
    fn changed(&self) {
        self.changed.store(true, Ordering::Release);
        let wake = self.wake.lock().unwrap().clone();
        if let Some(wake) = wake {
            wake();
        }
    }
}
impl LaunchPreloads {
    pub(crate) fn watch_store(&self, pending: impl FnOnce() -> bool) -> Arc<StoreWatch> {
        // Register before reading the snapshot, in the writers' order: a write is
        // either already persisted or marks this host, including during its read (D4).
        let _versions = self.0.invalidated.lock().unwrap();
        let watch = Arc::new(StoreWatch {
            changed: AtomicBool::new(pending()),
            wake: Mutex::new(None),
        });
        let mut hosts = self.0.hosts.lock().unwrap();
        hosts.retain(|host| host.strong_count() != 0);
        hosts.push(Arc::downgrade(&watch));
        watch
    }
    pub(super) fn store_written(&self) {
        let hosts: Vec<_> = self
            .0
            .hosts
            .lock()
            .unwrap()
            .iter()
            .filter_map(|host| host.upgrade())
            .collect();
        for host in hosts {
            host.changed();
        }
    }
}

/// The store as read for the first boot, the watch registered before the read,
/// and the app group's store and widget counter as they were before it.
pub(super) struct StoreRead {
    grants: String,
    app: String,
    group: Option<crate::store::GroupGeneration>,
    watch: Arc<StoreWatch>,
    endowed: crate::store::Endowed,
}

/// The store read while UIKit finishes launching, which the first boot takes.
#[derive(Default)]
pub(super) enum EarlyStore {
    #[default]
    Unread,
    Reading,
    Read(Box<StoreRead>),
    /// A boot asked, or the read failed: boots read for themselves.
    Spent,
}

/// The I/O link's [`crate::store::endowed`].
pub type Endow = fn(&str, &str, bool) -> crate::store::Endowed;

impl LaunchPreloads {
    /// Read the store for the first boot, after registering a watch on launch
    /// writes and noting the app group's widget counter; nothing once a boot
    /// has asked.
    pub(super) fn read_store(&self, grants: &str, app: &str, endow: Endow) {
        {
            let mut early = self.0.early_store.lock().unwrap();
            if !matches!(*early, EarlyStore::Unread) {
                return;
            }
            *early = EarlyStore::Reading;
        }
        // The read's end, its result unless it panics, set under one lock
        struct Settled<'a>(&'a Launch, Option<Box<StoreRead>>);
        impl Drop for Settled<'_> {
            fn drop(&mut self) {
                let mut early = self.0.early_store.lock().unwrap();
                *early = self.1.take().map_or(EarlyStore::Spent, EarlyStore::Read);
                self.0.early_store_read.notify_all();
            }
        }
        let mut settled = Settled(&self.0, None);
        let watch = self.watch_store(|| false);
        let group = crate::store::group_generation(app);
        if crate::watch_sync::startup(grants, app).is_ok() {
            settled.1 = Some(Box::new(StoreRead {
                grants: grants.to_owned(),
                app: app.to_owned(),
                group,
                watch,
                endowed: endow(grants, app, true),
            }));
        }
    }
    /// The early read for a boot of `grants` and `app`, waiting for one in
    /// progress, and spent whatever the answer. None for a later boot, other
    /// grants or app, a read where any listing or read failed, a launch write
    /// after the read, or a write another process announced on the widget
    /// counter: the boot reads.
    pub(crate) fn take_store(
        &self,
        grants: &str,
        app: &str,
    ) -> Option<(Arc<StoreWatch>, crate::store::Endowed)> {
        let early = {
            let mut early = self.0.early_store.lock().unwrap();
            while matches!(*early, EarlyStore::Reading) {
                early = self.0.early_store_read.wait(early).unwrap();
            }
            std::mem::replace(&mut *early, EarlyStore::Spent)
        };
        match early {
            EarlyStore::Read(read)
                if read.grants == grants
                    && read.app == app
                    && read.endowed.complete
                    && !read.watch.pending()
                    && read.group == crate::store::group_generation(app) =>
            {
                Some((read.watch, read.endowed))
            }
            _ => None,
        }
    }
}
