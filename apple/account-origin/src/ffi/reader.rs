//! Each URLSession delegate owns one producer. Only the door releases the head
//! to the actor. The reader then owns the task until EOF or cancellation.
use super::*;
use std::sync::mpsc::{sync_channel, SyncSender};

pub(super) struct Stream {
    channel: exact_auth_door::ActorBody,
    task: Option<Box<dyn Send>>,
    parts: Option<SyncSender<Vec<u8>>>,
    bearer: Vec<u8>,
    held: Vec<u8>,
}

impl Stream {
    pub(super) fn new(
        (channel, task): (exact_auth_door::ActorBody, Box<dyn Send>),
        headers: &[(String, String)],
    ) -> Self {
        let bearer = headers.iter().find_map(|(name, value)| {
            name.eq_ignore_ascii_case("Authorization")
                .then(|| value.strip_prefix("Bearer "))
                .flatten()
        });
        Self {
            channel,
            task: Some(task),
            parts: None,
            bearer: bearer.unwrap_or_default().as_bytes().to_vec(),
            held: Vec::new(),
        }
    }

    fn write(&mut self, bytes: &[u8]) -> bool {
        let Some(parts) = &self.parts else {
            return false;
        };
        if self.bearer.is_empty() {
            return parts.send(bytes.to_vec()).is_ok();
        }
        // Keep only a suffix that could become the credential in the next callback.
        let mut block = std::mem::take(&mut self.held);
        block.extend_from_slice(bytes);
        if block.windows(self.bearer.len()).any(|w| w == self.bearer) {
            self.parts = None;
            return false;
        }
        let keep = (1..=block.len().min(self.bearer.len() - 1))
            .rev()
            .find(|&n| block.ends_with(&self.bearer[..n]))
            .unwrap_or(0);
        self.held = block.split_off(block.len() - keep);
        if block.len() <= 64 * 1024 {
            return block.is_empty() || parts.send(block).is_ok();
        }
        block
            .chunks(64 * 1024)
            .all(|part| parts.send(part.to_vec()).is_ok())
    }

    pub(super) fn finish(self) {
        if let Some(parts) = self.parts {
            if !self.held.is_empty() {
                let _ = parts.send(self.held);
            }
            let _ = parts.send(Vec::new());
        }
    }
}

/// # Safety
/// The host borrows a live request before starting its task.
#[no_mangle]
pub unsafe extern "C" fn exact_account_origin_streaming(done: *const c_void) -> bool {
    (*done.cast::<CarrierRequest<Pending>>()).1.stream.is_some()
}

/// # Safety
/// The serial delegate borrows the request before completion. Data holds len bytes.
#[no_mangle]
pub unsafe extern "C" fn exact_account_origin_part(
    done: *mut c_void,
    status: u16,
    data: *const u8,
    len: usize,
) -> bool {
    let pending = &mut (*done.cast::<CarrierRequest<Pending>>()).1;
    let Some(stream) = &mut pending.stream else {
        return false;
    };
    let data = bytes(data, len);
    if status == 0 {
        return data.chunks(64 * 1024).all(|chunk| stream.write(chunk));
    }
    let Some(headers) = decode_headers(data) else {
        return false;
    };
    let Some(answer) = pending.done.take() else {
        return false;
    };
    // A retry uses the same channel. Never enqueue the challenged body's reader.
    let read = status != 401;
    if read {
        let (parts, body) = sync_channel(4);
        let task = stream.task.take().unwrap();
        if stream.channel.send((body, task)).is_err() {
            answer(Answer::Failed {
                kind: FailureKind::Refused,
                message: "Account request cancelled".into(),
            });
            return false;
        }
        stream.parts = Some(parts);
    }
    answer(Answer::Response {
        status,
        headers,
        body: Vec::new(),
    });
    read
}

#[test]
fn a_split_bearer_interrupts_the_body_before_its_prefix_leaves_the_host() {
    let (channel, _) = std::sync::mpsc::channel();
    let mut stream = Stream::new(
        (channel, Box::new(())),
        &[("Authorization".into(), "Bearer abcdef".into())],
    );
    let (parts, body) = sync_channel(4);
    stream.parts = Some(parts);
    assert!(stream.write(b"hello ab"));
    assert_eq!(body.try_recv().unwrap(), b"hello ");
    assert!(stream.write(b"c"));
    assert!(!stream.write(b"def!"));
    stream.finish();
    assert!(matches!(
        body.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Disconnected)
    ));
}

#[test]
fn the_head_releases_the_reader_and_cancelling_it_drops_the_task() {
    use std::io::Read;
    use std::os::unix::net::UnixStream;
    let (relay, mut peer) = UnixStream::pair().unwrap();
    peer.set_nonblocking(true).unwrap();
    let (channel, body) = std::sync::mpsc::channel();
    let (send, head) = std::sync::mpsc::channel();
    let pending = Pending {
        done: Some(Box::new(move |answer| send.send(answer).unwrap())),
        proxy: 0,
        stream: Some(Stream::new((channel, Box::new(relay)), &[])),
    };
    let done = Box::into_raw(Box::new(CarrierRequest(None, pending))).cast();
    // SAFETY: One serial delegate borrows the request until its terminal callback.
    unsafe {
        assert!(exact_account_origin_streaming(done));
        assert!(exact_account_origin_part(done, 200, std::ptr::null(), 0));
        assert!(matches!(
            head.try_recv(),
            Ok(Answer::Response { status: 200, .. })
        ));
        let (parts, owner) = body.try_recv().unwrap();
        let bytes = vec![b'a'; 65537];
        assert!(exact_account_origin_part(
            done,
            0,
            bytes.as_ptr(),
            bytes.len()
        ));
        assert_eq!(parts.try_recv().unwrap().len(), 65536);
        assert_eq!(parts.try_recv().unwrap(), b"a");
        assert_eq!(
            peer.read(&mut [0]).unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        drop(owner);
        assert_eq!(peer.read(&mut [0]).unwrap(), 0);
        exact_account_origin_answered(done, -3, std::ptr::null(), 0, std::ptr::null(), 0);
        assert!(parts.recv().is_err());
    }
}
