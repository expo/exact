//! What a window hears goes to the thread of its worker. All windows of an account put it into one
//! queue, so that the account hears it in the order in which it came.
use std::panic::{RefUnwindSafe, UnwindSafe};
pub use std::sync::mpsc::*;
use std::sync::Arc;

type Put<T> = Arc<dyn Fn(T) + Send + Sync>;

/// As [`std::sync::mpsc::Sender`].
pub enum Sender<T> {
    Own(std::sync::mpsc::Sender<T>),
    Joint(Put<T>),
}

// As of the standard sender.
impl<T> UnwindSafe for Sender<T> {}
impl<T> RefUnwindSafe for Sender<T> {}

impl<T> Clone for Sender<T> {
    fn clone(&self) -> Self {
        match self {
            Self::Own(own) => Self::Own(own.clone()),
            Self::Joint(put) => Self::Joint(put.clone()),
        }
    }
}

impl<T> Sender<T> {
    pub fn send(&self, value: T) -> Result<(), SendError<T>> {
        match self {
            Self::Own(own) => own.send(value),
            Self::Joint(put) => {
                put(value);
                Ok(())
            }
        }
    }
}

pub fn channel<T>() -> (Sender<T>, Receiver<T>) {
    let (send, receive) = std::sync::mpsc::channel();
    (Sender::Own(send), receive)
}
