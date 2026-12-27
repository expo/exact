//! What the view of an app's `Surface` and its frame thread pass each other (LLP 1009).
use exact_gpu_surface::Link;
use std::sync::{Arc, OnceLock};

type Ask = Box<dyn Fn() + Send + Sync>;

/// The link of one mounted surface, and the way to ask it for a frame.
#[derive(Clone)]
pub struct Drawn {
    pub link: Link,
    draw: Arc<OnceLock<Ask>>,
}
impl Drawn {
    /// `tell` runs on the frame thread, and says that a message waits.
    pub fn new(tell: Arc<dyn Fn() + Send + Sync>) -> Self {
        Self {
            link: Link::new(tell),
            draw: Arc::default(),
        }
    }
    /// Sets, once and before the mount opens, what asks for a frame.
    pub fn draws_with(&self, ask: impl Fn() + Send + Sync + 'static) {
        let _ = self.draw.set(Box::new(ask));
    }
    /// Passes the arguments that the canvas has now. The surface hears them once, before its next
    /// draw, if one differs. The first draw takes the ones from before the mount opened.
    pub fn set_args(&self, args: &[u8]) {
        self.request_if(self.link.set_args(args));
    }

    pub fn step(&self, input: exact_gpu_surface::Input<'_>) {
        self.link.step(input);
        self.request_if(true);
    }

    pub fn set_reading(&self, reading: bool) {
        self.request_if(self.link.read(reading));
    }

    fn request_if(&self, changed: bool) {
        if changed {
            if let Some(ask) = self.draw.get() {
                ask();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[test]
    fn a_changed_argument_asks_for_one_frame_and_an_equal_one_for_none() {
        let drawn = Drawn::new(Arc::new(|| {}));
        // Before the mount opens there is no frame to ask for, and the first one takes these.
        drawn.set_args(b"before");
        let asked = Arc::new(AtomicU32::new(0));
        let counter = asked.clone();
        drawn.draws_with(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        assert_eq!(drawn.link.take_args().as_deref(), Some(&b"before"[..]));
        for args in [b"0.40", b"0.75", b"0.75"] {
            drawn.set_args(args);
        }
        assert_eq!(asked.load(Ordering::SeqCst), 2);
        assert_eq!(drawn.link.take_args().as_deref(), Some(&b"0.75"[..]));
        assert_eq!(drawn.link.take_args(), None);
        for reading in [false, true, true, false] {
            drawn.set_reading(reading);
        }
        assert_eq!(asked.load(Ordering::SeqCst), 4);
    }
}
