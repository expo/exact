//! Plain fields can defer whole paragraphs. The worker
//! owns no store, TSF object, drawing target or window-thread brush.
use super::require;
use ropey::Rope;
use std::{
    cell::{Cell, RefCell},
    sync::mpsc::{channel, Receiver, Sender, TryRecvError},
    thread::{self, JoinHandle},
};
use windows::Win32::{
    Foundation::*,
    Graphics::{DirectWrite::*, Gdi::InvalidateRect},
    UI::TextServices::TS_E_NOLAYOUT,
};
use windows_core::Result;

pub(super) const SAVED_UNITS: usize = 131_072;

type Shape = (IDWriteTextLayout, f32);

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Key {
    pub revision: u64,
    pub font_epoch: u64,
    pub dpi: u32,
    pub wrap_width: Option<f32>,
}

struct Request {
    key: Key,
    number: usize,
    text: Rope,
    format: IDWriteTextFormat,
}

impl Request {
    fn shape(&self, factory: &IDWriteFactory) -> Result<Shape> {
        unsafe {
            let width = self.key.wrap_width.unwrap_or(f32::MAX);
            let mut text = Vec::with_capacity(self.text.len_utf16_cu());
            text.extend(self.text.chunks().flat_map(str::encode_utf16));
            let layout = factory.CreateTextLayout(&text, &self.format, width, f32::MAX)?;
            let metrics = super::fallback::measure(factory, &layout, &text)?;
            require(metrics.height > 0.)?;
            Ok((layout, metrics.height))
        }
    }
}

struct Worker {
    request: Sender<Request>,
    replies: Receiver<(Request, Result<Shape>)>,
    thread: JoinHandle<()>,
    busy: bool,
    ready: Vec<(Request, Shape)>,
}

impl Worker {
    fn start(hwnd: HWND, factory: IDWriteFactory) -> Result<Self> {
        let (request, jobs) = channel::<Request>();
        let (reply, replies) = channel();
        let window = hwnd.0 as usize;
        let thread = thread::Builder::new()
            .spawn(move || {
                for job in jobs {
                    let result = job.shape(&factory);
                    if reply.send((job, result)).is_err() {
                        break;
                    }
                    unsafe {
                        let _ = InvalidateRect(Some(HWND(window as *mut _)), None, false);
                    }
                }
            })
            .map_err(|_| E_FAIL)?;
        Ok(Self {
            request,
            replies,
            thread,
            busy: false,
            ready: Vec::new(),
        })
    }

    fn collect(&mut self, current: Option<(Key, usize, &Rope)>) -> Result<()> {
        let mut spare = false;
        let mut keep = |job: &mut Request, complete: bool| {
            let Some((key, number, text)) = current else {
                return false;
            };
            if job.key == key {
                return true;
            }
            let updated = Key {
                revision: key.revision,
                ..job.key
            };
            if updated != key {
                return false;
            }
            if &job.text == text {
                job.key = key;
                job.number = number;
                return true;
            }
            // We visit the caret first. The paragraph number can suggest
            // a neighbor to keep, but only identical text can use it.
            if complete && !spare && job.number != number && job.text.len_utf16_cu() <= SAVED_UNITS
            {
                spare = true;
                return true;
            }
            false
        };
        self.ready.retain_mut(|(job, _)| keep(job, true));
        if self.busy {
            match self.replies.try_recv() {
                Ok((mut job, result)) => {
                    self.busy = false;
                    if keep(&mut job, result.is_ok()) {
                        self.ready.push((job, result?));
                    }
                }
                Err(TryRecvError::Empty) => (),
                Err(TryRecvError::Disconnected) => return Err(E_FAIL.into()),
            }
        }
        Ok(())
    }
}

pub(super) struct Preparation {
    pub hwnd: HWND,
    worker: RefCell<Option<Worker>>,
    requested: Cell<Option<Key>>,
}

impl Drop for Preparation {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            // Stop notifications before the field's HWND can be recycled.
            drop(worker.request);
            let _ = worker.thread.join();
        }
    }
}

impl Preparation {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            worker: RefCell::default(),
            requested: Cell::default(),
        }
    }

    pub fn paragraph(
        &self,
        key: Key,
        number: usize,
        text: &Rope,
        factory: &IDWriteFactory,
        format: &IDWriteTextFormat,
        defer: bool,
    ) -> Result<Shape> {
        let mut slot = self.worker.borrow_mut();
        if let Some(worker) = slot.as_mut() {
            worker.collect(Some((key, number, text)))?;
            if let Some((_, shape)) = worker.ready.iter().find(|(job, _)| &job.text == text) {
                return Ok(shape.clone());
            }
        }
        // A paste and the next keystroke can arrive in one input burst.
        // Let the update region collect them before submitting the job.
        if defer && self.requested.replace(Some(key)) != Some(key) {
            drop(slot);
            unsafe { InvalidateRect(Some(self.hwnd), None, false).ok()? };
            return Err(TS_E_NOLAYOUT.into());
        }
        let worker = match slot.as_mut() {
            Some(worker) => worker,
            None => slot.insert(Worker::start(self.hwnd, factory.clone())?),
        };
        // The store already holds the latest edit. Re-read it at the
        // next paint instead of queuing obsolete copies during typing.
        if defer && worker.busy {
            return Err(TS_E_NOLAYOUT.into());
        }
        let job = Request {
            key,
            number,
            text: text.clone(),
            format: format.clone(),
        };
        if !defer {
            drop(slot);
            return job.shape(factory);
        }
        worker.request.send(job).map_err(|_| E_FAIL)?;
        worker.busy = true;
        Err(TS_E_NOLAYOUT.into())
    }

    pub fn finished(&self) -> Result<()> {
        self.requested.take();
        if let Some(worker) = self.worker.borrow_mut().as_mut() {
            worker.collect(None)?;
        }
        Ok(())
    }
}
