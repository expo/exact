//! The carrier of a plan's HTTP work.

use super::*;

/// What carries the plan's HTTP work.
pub trait Http {
    #[cfg(all(target_os = "linux", feature = "reader"))]
    fn documents(&self) -> Option<&crate::desktop::reader::Documents> {
        None
    }

    #[cfg(all(target_os = "linux", feature = "showcase"))]
    fn regions(&self) -> Option<&dyn crate::desktop::regions::Registry> {
        None
    }

    #[cfg(all(target_os = "linux", feature = "desktop"))]
    fn image(&self, _url: String, _answer: Box<dyn FnOnce(Option<Vec<u8>>) + Send>) -> bool {
        false
    }

    /// The pictures that this carrier fetched for resources, which `image` shows.
    #[cfg(any(feature = "web-reads", all(target_os = "linux", feature = "reads")))]
    fn pictures(&self) -> Option<&Arc<crate::reads::SourcePictures>> {
        None
    }

    /// A queued provider can check the live owner at dispatch without retaining the engine.
    fn dispatch<'a>(
        &mut self,
        _owner: &dyn Fn(&Capability) -> Option<exact_core_engine::HttpOwner<'a>>,
    ) {
    }

    fn finished(&mut self, _capability: &Capability) {}

    #[cfg(all(target_os = "linux", feature = "commands", feature = "sends"))]
    fn window_epoch(&mut self, _epoch: u64) {}

    /// A device or network request can return its answer from another thread.
    fn submit(&mut self, work: &exact_engine_api::Work<Capability>, answer: HttpAnswer) {
        answer.give(self.fetch(&work.method, &work.url, &work.body));
    }

    /// Fetch the picture that the declared `source` answers.
    #[cfg(feature = "picture-cache")]
    fn submit_picture(
        &mut self,
        work: &exact_engine_api::Work<Capability>,
        answer: HttpAnswer,
        _source: &str,
    ) {
        self.submit(work, answer);
    }

    fn fetch(&mut self, _: &str, url: &str, _: &[u8]) -> Reply {
        Reply::Failed {
            kind: FailureKind::Refused,
            message: format!("no HTTP carrier is configured for {url}; give the host one"),
        }
    }
}

impl Http for () {}
