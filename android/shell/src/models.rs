//! One worker channel per mounted Android preview.
use std::sync::{mpsc::Receiver, Arc, Mutex};

pub type Reply = Receiver<Result<bool, String>>;
pub type Worker = Arc<dyn Fn(&str, Option<Vec<u8>>) -> Result<Reply, String> + Send + Sync>;

#[derive(Clone, Default)]
pub struct ModelPort(Arc<Mutex<Option<Worker>>>);

impl ModelPort {
    /// Publish once, after the frame thread has opened the mount.
    pub fn publish(&self, worker: Worker) {
        let mut slot = self.0.lock().unwrap();
        assert!(slot.is_none());
        *slot = Some(worker);
    }

    /// A worker owns its copy so it can wait without holding the view lock.
    pub fn worker(&self) -> Option<Worker> {
        self.0.lock().unwrap().clone()
    }
}
