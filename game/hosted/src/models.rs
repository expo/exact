//! Move a converted upload from a worker to a mounted world (LLP 1183.007 L6).
use super::{refusal, session_refusal, Frame, HostedWorld, Refusal, Session};
use exact_game_session::Uploads;
use exact_gpu_device::NoticeWake;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TrySendError};
use std::sync::Arc;

// An answer follows the request from the inbox through every upload frame.
// Dropping it also covers a full inbox and a world that closes mid-upload.
struct Answer {
    reply: Sender<Result<bool, String>>,
    pending: Arc<AtomicUsize>,
}

impl Drop for Answer {
    fn drop(&mut self) {
        self.pending.fetch_sub(1, Ordering::SeqCst);
    }
}

struct Request {
    place: String,
    bundle: Option<Vec<u8>>,
    answer: Answer,
}

/// A worker's handle to the places of one mounted world. Dropping the world
/// disconnects every unanswered receiver.
#[derive(Clone)]
pub struct Models {
    send: SyncSender<Request>,
    wake: NoticeWake,
    pending: Arc<AtomicUsize>,
}

impl Models {
    /// After a silent display cancels a draw, ask again while a worker awaits a picture.
    pub fn retry_draw(&self) {
        if self.pending.load(Ordering::SeqCst) != 0 {
            self.wake.request_draw();
        }
    }

    /// Read a converted bundle on a worker, stopping one byte past the app's limit.
    /// A failed read leaves the current model and the frame inbox untouched.
    pub fn read_model(
        &self,
        place: &str,
        reader: impl std::io::Read,
        limit: usize,
    ) -> Result<Receiver<Result<bool, String>>, Refusal> {
        use std::io::Read;
        let mut bytes = Vec::new();
        reader
            .take((limit as u64).saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|why| {
                Refusal(format!(
                    "could not read the model: {why}; reopen the file or stream and retry"
                ))
            })?;
        if bytes.len() > limit {
            return Err(Refusal(format!(
                "the model exceeds {limit} bytes; load a smaller bundle"
            )));
        }
        self.load_model(place, bytes)
    }

    /// Move one converted bundle to the frame thread. The receiver gives true
    /// after encoding the picture, or the session's refusal in words.
    pub fn load_model(
        &self,
        place: &str,
        bundle: Vec<u8>,
    ) -> Result<Receiver<Result<bool, String>>, Refusal> {
        self.post(place, Some(bundle))
    }

    /// The receiver gives false after encoding the empty place.
    pub fn unload_model(&self, place: &str) -> Result<Receiver<Result<bool, String>>, Refusal> {
        self.post(place, None)
    }

    fn post(
        &self,
        place: &str,
        bundle: Option<Vec<u8>>,
    ) -> Result<Receiver<Result<bool, String>>, Refusal> {
        let (reply, receive) = mpsc::channel();
        self.pending.fetch_add(1, Ordering::SeqCst);
        let answer = Answer {
            reply,
            pending: self.pending.clone(),
        };
        let request = Request {
            place: place.into(),
            bundle,
            answer,
        };
        self.send.try_send(request).map_err(|why| match why {
            TrySendError::Full(_) => refusal(
                "a model request awaits the next frame; wait for its answer before sending another",
            ),
            TrySendError::Disconnected(_) => {
                refusal("the world has closed; load the model into a mounted world")
            }
        })?;
        self.wake.request_draw();
        Ok(receive)
    }
}

impl HostedWorld {
    /// Install the session's reserved places once, before mounting. Supply
    /// the same wake as the mount so a request can draw a resting world.
    pub fn models(&mut self, uploads: Uploads, wake: NoticeWake) -> Result<Models, Refusal> {
        let hooks = self.hooks.get_or_insert_with(Default::default);
        if hooks.models.is_some() || uploads.loading() {
            return Err(refusal(
                "install fresh model places once before loading a model",
            ));
        }
        let (send, requests) = mpsc::sync_channel(1);
        hooks.models = Some(Box::new(Driver {
            uploads,
            requests,
            loads: VecDeque::new(),
            loaded: None,
            emptied: None,
            generation: 0,
        }));
        Ok(Models {
            send,
            wake,
            pending: Arc::default(),
        })
    }
}

// Only a world that installs places links the session's upload code.
pub(super) trait ModelFrames {
    fn restore(&mut self, session: &mut Session, generation: u32)
        -> Result<Option<Frame>, Refusal>;
    fn step(&mut self, session: &mut Session) -> bool;
    fn drawn(&mut self) -> bool;
}

struct Driver {
    uploads: Uploads,
    requests: Receiver<Request>,
    loads: VecDeque<Answer>,
    loaded: Option<Answer>,
    emptied: Option<Answer>,
    generation: u32,
}

impl ModelFrames for Driver {
    fn restore(
        &mut self,
        session: &mut Session,
        generation: u32,
    ) -> Result<Option<Frame>, Refusal> {
        if self.generation != generation {
            if let Some(frame) = session.restore_models().map_err(session_refusal)? {
                return Ok(Some(frame));
            }
            self.generation = generation;
        }
        Ok(None)
    }

    fn step(&mut self, session: &mut Session) -> bool {
        // Admit at most one bundle per frame. An unload gets its own picture
        // before another request can fill the place.
        if let Ok(Request {
            place,
            bundle,
            answer,
        }) = self.requests.try_recv()
        {
            let result = match &bundle {
                Some(bytes) => session.load_model(&mut self.uploads, &place, bytes),
                None => session.unload_model(&mut self.uploads, &place),
            };
            match result {
                Err(why) => {
                    let _ = answer.reply.send(Err(why.into()));
                }
                Ok(()) if bundle.is_some() => self.loads.push_back(answer),
                Ok(()) => self.emptied = Some(answer),
            }
        }
        if self.uploads.loading() {
            match session.step_model(&mut self.uploads) {
                Ok(false) => (),
                Ok(true) => self.loaded = self.loads.pop_front(),
                Err(why) => {
                    let answer = self.loads.pop_front().expect("one answer per load");
                    let _ = answer.reply.send(Err(why.into()));
                }
            }
            return true;
        }
        self.emptied.is_some()
    }

    fn drawn(&mut self) -> bool {
        if let Some(answer) = self.loaded.take() {
            let _ = answer.reply.send(Ok(true));
        }
        if let Some(answer) = self.emptied.take() {
            let _ = answer.reply.send(Ok(false));
        }
        self.uploads.loading()
    }
}
