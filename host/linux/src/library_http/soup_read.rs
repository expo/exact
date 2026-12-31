//! Pollable and async response-body reader loop for Linux `libsoup-3.0` (LLP 1279 step 5d).
//!
//! Keeps `soup.rs` below the 1,500-line cap while driving `GPollableInputStream` reads with
//! sub-128 KiB heap chunks (below glibc's `M_MMAP_THRESHOLD` to eliminate `mmap`/`munmap` page
//! faults), lock-free per-hop liveness checks, and zero-mutex inline worker-thread `read_next`.

use super::soup::{
    destroy_box, drain_cmds_on_worker, finish_entry_outside_borrow, handle_cancel, worker_cell,
    CbCtx, InFlight, Shared, WillDrainGuard, INITIAL_READ_BUF,
};
use super::soup_ffi::*;
use super::soup_upload::{DestMode, PROGRESS_MIN_BYTES, PROGRESS_MIN_INTERVAL};
use super::staging::{declared_length, write_empty_file, StagingFile};
use exact_service_http::{HopError, HopEvent, NetErrorKind, OnHopEvent};
use std::{
    ffi::{c_int, c_void},
    ptr,
    sync::{atomic::Ordering, Arc},
    time::Instant,
};

/// Kept strictly below glibc's default 128 KiB `M_MMAP_THRESHOLD` so streaming `Vec<u8>` chunks
/// are served and reused from glibc's fast arena without `mmap`/`munmap` syscalls or page faults.
pub(super) const STREAM_READ_BUF: usize = 112 * 1024;
const MAX_READ_BURST_CHUNKS: usize = 16;

impl InFlight {
    pub(super) fn ensure_read_source(&mut self) {
        if !self.read_source.is_null() || self.stream.is_null() {
            return;
        }
        let api = self.shared.api;
        let src =
            unsafe { (api.g_pollable_input_stream_create_source)(self.stream, self.cancellable) };
        if src.is_null() {
            return;
        }
        let cb: GSourceFunc =
            unsafe { std::mem::transmute::<GPollableSourceFunc, GSourceFunc>(on_read_pollable) };
        let ctx_ptr = CbCtx::into_raw(&self.shared, self.id);
        unsafe {
            (api.g_source_set_callback)(src, Some(cb), ctx_ptr, Some(destroy_box::<CbCtx>));
            (api.g_source_attach)(src, self.shared.ctx.0);
        }
        self.read_source = src;
    }

    pub(super) fn start_read_async(&mut self, api: SoupApi, now_us: i64) -> Option<i64> {
        if self.read_in_flight || self.stream.is_null() {
            return None;
        }
        if self.read_buf.is_empty() {
            self.read_buf = vec![0u8; INITIAL_READ_BUF];
        }
        self.read_in_flight = true;
        let deadline = self.reset_idle_at(now_us);
        let buf_ptr = self.read_buf.as_mut_ptr().cast();
        let buf_len = self.read_buf.len();
        let ctx_ptr = CbCtx::into_raw(&self.shared, self.id);
        unsafe {
            (api.g_input_stream_read_async)(
                self.stream,
                buf_ptr,
                buf_len,
                G_PRIORITY_DEFAULT,
                self.cancellable,
                Some(on_read_done),
                ctx_ptr,
            );
        }
        deadline
    }
}

pub(super) unsafe extern "C" fn on_send_done(
    session: *mut c_void,
    result: *mut c_void,
    user_data: *mut c_void,
) {
    let cb = unsafe { Box::from_raw(user_data.cast::<CbCtx>()) };
    let api = cb.shared.api;
    let mut err: *mut GError = ptr::null_mut();
    let stream = unsafe { (api.soup_session_send_finish)(session, result, &mut err) };

    if !err.is_null() {
        let (kind, detail) = take_gerror(api, err);
        if !stream.is_null() {
            unsafe { (api.g_object_unref)(stream) };
        }
        let finished = worker_cell(&cb.shared).borrow_mut().inflight.remove(&cb.id);
        if let Some(entry) = finished {
            let err_val = if entry.timed_out {
                HopError::new(NetErrorKind::Timeout, "The request timed out.")
            } else if entry.restarted_write {
                HopError::new(
                    NetErrorKind::NoConnection,
                    "Connection terminated unexpectedly",
                )
            } else {
                HopError::new(kind, detail)
            };
            finish_entry_outside_borrow(&cb.shared, entry, Some(HopEvent::Failed(err_val)));
            drain_cmds_on_worker(&cb.shared);
        }
        return;
    }

    let now_us = unsafe { (api.g_get_monotonic_time)() };
    let head_info = {
        let mut w = worker_cell(&cb.shared).borrow_mut();
        let Some(entry) = w.inflight.get_mut(&cb.id) else {
            if !stream.is_null() {
                unsafe { (api.g_object_unref)(stream) };
            }
            return;
        };
        entry.reset_idle_at(now_us);
        if entry.upload.is_none() {
            entry.disconnect_signals(api);
        }
        let status = unsafe { (api.soup_message_get_status)(entry.msg) } as u16;
        let mut headers = Vec::with_capacity(8);
        let resp_headers = unsafe { (api.soup_message_get_response_headers)(entry.msg) };
        if !resp_headers.is_null() {
            unsafe {
                (api.soup_message_headers_foreach)(
                    resp_headers,
                    collect_header,
                    (&raw mut headers).cast(),
                );
            }
        }
        entry.expected_len = (!entry.head)
            .then(|| declared_length(status, &headers))
            .flatten();
        let upload_batch = entry
            .upload
            .as_ref()
            .map(|up| up.take_updates().0)
            .unwrap_or_default();
        let mut final_upload_prog = None;
        if entry.report_progress {
            if let Some(total) = entry.direct_upload_total {
                if entry.direct_upload_prog_bytes < total {
                    entry.direct_upload_prog_bytes = total;
                    final_upload_prog = Some(total);
                }
            }
        }
        (
            entry.on_event.clone(),
            entry.live.clone(),
            status,
            headers,
            upload_batch,
            final_upload_prog,
        )
    };

    let (on_event, live, status, headers, upload_batch, final_upload_prog) = head_info;
    {
        let _g = WillDrainGuard::enter(&cb.shared);
        upload_batch.deliver(&live, &on_event);
        if let Some(total) = final_upload_prog {
            if live.load(Ordering::Acquire) {
                on_event(HopEvent::Progress {
                    upload: true,
                    bytes_done: total,
                    bytes_total: Some(total),
                });
            }
        }
        if live.load(Ordering::Acquire) {
            on_event(HopEvent::Head { status, headers });
        }
    }
    drain_cmds_on_worker(&cb.shared);

    if !live.load(Ordering::Acquire) {
        if !stream.is_null() {
            unsafe { (api.g_object_unref)(stream) };
        }
        if let Some(mut finished) = worker_cell(&cb.shared).borrow_mut().inflight.remove(&cb.id) {
            finished.cleanup(api);
        }
        return;
    }

    enum PostHead {
        Finish(InFlight, HopEvent),
        DrivePollable,
        StartedAsync,
        Gone,
    }

    let post_head = {
        let mut w = worker_cell(&cb.shared).borrow_mut();
        let mut is_pollable = false;
        if !stream.is_null() {
            // SAFETY: every GLib `GTypeInstance` begins with a pointer to `GTypeClass`, whose
            // first field is its `GType`. Caching the first verified pollable stream type avoids
            // repeated GObject interface lookups on every HTTP reply.
            let gtype = unsafe {
                let klass = *stream.cast::<*const usize>();
                if klass.is_null() {
                    0
                } else {
                    *klass
                }
            };
            if gtype != 0 && gtype == w.known_pollable_gtype {
                is_pollable = true;
            } else if unsafe {
                (api.g_type_check_instance_is_a)(stream, api.pollable_input_type) != 0
                    && (api.g_pollable_input_stream_can_poll)(stream) != 0
            } {
                is_pollable = true;
                if gtype != 0 {
                    w.known_pollable_gtype = gtype;
                }
            }
        }
        let Some(entry) = w.inflight.get_mut(&cb.id) else {
            if !stream.is_null() {
                unsafe { (api.g_object_unref)(stream) };
            }
            return;
        };

        if let DestMode::File { path, staging, .. } = &mut entry.dest {
            if !(200..300).contains(&status) {
                if !stream.is_null() {
                    unsafe { (api.g_object_unref)(stream) };
                }
                match w.inflight.remove(&cb.id) {
                    Some(e) => PostHead::Finish(e, HopEvent::FileDone { bytes_written: 0 }),
                    None => PostHead::Gone,
                }
            } else if stream.is_null() {
                let outcome = match write_empty_file(path, cb.id) {
                    Ok(n) => HopEvent::FileDone { bytes_written: n },
                    Err(why) => HopEvent::Failed(HopError::new(NetErrorKind::Other, why)),
                };
                match w.inflight.remove(&cb.id) {
                    Some(e) => PostHead::Finish(e, outcome),
                    None => PostHead::Gone,
                }
            } else {
                match StagingFile::create(path, cb.id) {
                    Ok(sf) => {
                        *staging = Some(sf);
                        entry.stream = stream;
                        entry.is_pollable = is_pollable;
                        if is_pollable {
                            PostHead::DrivePollable
                        } else {
                            if let Some(d) = entry.start_read_async(api, now_us) {
                                w.arm_sweep(api, d);
                            }
                            PostHead::StartedAsync
                        }
                    }
                    Err(why) => {
                        unsafe { (api.g_object_unref)(stream) };
                        match w.inflight.remove(&cb.id) {
                            Some(e) => PostHead::Finish(
                                e,
                                HopEvent::Failed(HopError::new(NetErrorKind::Other, why)),
                            ),
                            None => PostHead::Gone,
                        }
                    }
                }
            }
        } else if stream.is_null() {
            match w.inflight.remove(&cb.id) {
                Some(e) => PostHead::Finish(
                    e,
                    HopEvent::Chunk {
                        bytes: Vec::new(),
                        done: true,
                    },
                ),
                None => PostHead::Gone,
            }
        } else {
            entry.stream = stream;
            entry.is_pollable = is_pollable;
            if is_pollable {
                PostHead::DrivePollable
            } else {
                if let Some(d) = entry.start_read_async(api, now_us) {
                    w.arm_sweep(api, d);
                }
                PostHead::StartedAsync
            }
        }
    };

    match post_head {
        PostHead::Finish(entry, ev) => {
            finish_entry_outside_borrow(&cb.shared, entry, Some(ev));
            drain_cmds_on_worker(&cb.shared);
        }
        PostHead::DrivePollable => {
            drive_read(&cb.shared, cb.id, false);
        }
        PostHead::StartedAsync | PostHead::Gone => {}
    }
}

pub(super) unsafe extern "C" fn on_read_pollable(
    _stream: *mut c_void,
    user_data: *mut c_void,
) -> c_int {
    let cb = unsafe { &*user_data.cast::<CbCtx>() };
    let keep = drive_read(&cb.shared, cb.id, true);
    if !keep {
        let mut w = worker_cell(&cb.shared).borrow_mut();
        if let Some(entry) = w.inflight.get_mut(&cb.id) {
            if !entry.read_source.is_null() {
                unsafe { (cb.shared.api.g_source_unref)(entry.read_source) };
                entry.read_source = ptr::null_mut();
            }
        }
    }
    c_int::from(keep)
}

/// Non-blocking pollable read loop: drains ready bytes straight into uninitialized owned buffers
/// with zero `GTask` overhead, finishing known-length small replies synchronously inside
/// `on_send_done` and attaching one persistent `GPollableSource` only when the socket blocks.
///
/// Returns `true` if a `GPollableSource` should remain attached (`G_SOURCE_CONTINUE`), `false` if
/// finished, errored, cancelled, or paused at `credits == 0`.
pub(super) fn drive_read(shared: &Arc<Shared>, id: u64, from_pollable: bool) -> bool {
    let api = shared.api;
    let mut burst = 0usize;
    loop {
        enum Step {
            Continue,
            WouldBlock,
            Done,
            FinishEof(InFlight),
            Fail(InFlight, HopError),
            EmitChunk(OnHopEvent, Arc<std::sync::atomic::AtomicBool>, Vec<u8>),
            EmitProgress(
                OnHopEvent,
                Arc<std::sync::atomic::AtomicBool>,
                u64,
                Option<u64>,
            ),
        }

        let (step, multi_inflight) = 'step: {
            let mut w = worker_cell(shared).borrow_mut();
            let multi = w.inflight.len() > 1;
            let Some(entry) = w.inflight.get_mut(&id) else {
                return false;
            };
            if entry.timed_out {
                let entry = w.inflight.remove(&id).unwrap();
                break 'step (
                    Step::Fail(
                        entry,
                        HopError::new(NetErrorKind::Timeout, "The request timed out."),
                    ),
                    multi,
                );
            }
            if !entry.live.load(Ordering::Acquire) {
                if let Some(mut entry) = w.inflight.remove(&id) {
                    entry.cleanup(api);
                }
                return false;
            }
            if entry.stream.is_null() {
                return false;
            }
            let eof_probe = match &entry.dest {
                DestMode::Stream {
                    credits,
                    pending_eof_chunk,
                    ..
                } => {
                    if *credits == 0 && pending_eof_chunk.is_none() {
                        if !from_pollable {
                            entry.disarm_read_source(api);
                        }
                        return false;
                    }
                    pending_eof_chunk.is_some()
                }
                DestMode::File { .. } => false,
            };

            let mut err: *mut GError = ptr::null_mut();
            let (n, mut owned_buf, requested_cap) = if eof_probe {
                let mut probe = [0u8; 1];
                let n = unsafe {
                    (api.g_pollable_input_stream_read_nonblocking)(
                        entry.stream,
                        probe.as_mut_ptr().cast(),
                        1,
                        ptr::null_mut(),
                        &mut err,
                    )
                };
                let b = if n > 0 { vec![probe[0]] } else { Vec::new() };
                (n, b, 1usize)
            } else if let DestMode::Stream { buf_cap, .. } = &entry.dest {
                let cap = match entry.expected_len {
                    Some(exp) => exp
                        .saturating_sub(entry.received_bytes)
                        .clamp(1, STREAM_READ_BUF as u64) as usize,
                    None => *buf_cap,
                };
                let mut buf = Vec::<u8>::with_capacity(cap);
                let n = unsafe {
                    (api.g_pollable_input_stream_read_nonblocking)(
                        entry.stream,
                        buf.as_mut_ptr().cast(),
                        cap,
                        ptr::null_mut(),
                        &mut err,
                    )
                };
                if n > 0 {
                    // SAFETY: GIO initialized the first `n` bytes of `buf` (`n <= cap`).
                    unsafe { buf.set_len(n as usize) };
                }
                (n, buf, cap)
            } else {
                if entry.read_buf.len() < STREAM_READ_BUF {
                    entry.read_buf = vec![0u8; STREAM_READ_BUF];
                }
                let n = unsafe {
                    (api.g_pollable_input_stream_read_nonblocking)(
                        entry.stream,
                        entry.read_buf.as_mut_ptr().cast(),
                        entry.read_buf.len(),
                        ptr::null_mut(),
                        &mut err,
                    )
                };
                (n, Vec::new(), STREAM_READ_BUF)
            };

            let s = if n < 0 || !err.is_null() {
                if !err.is_null()
                    && unsafe {
                        (*err).domain == api.io_error_quark
                            && (*err).code == api.io_error_would_block
                    }
                {
                    unsafe { (api.g_error_free)(err) };
                    if !from_pollable {
                        entry.ensure_read_source();
                    }
                    Step::WouldBlock
                } else {
                    let (kind, detail) = take_gerror(api, err);
                    if let Some(entry) = w.inflight.remove(&id) {
                        let err_val = if entry.timed_out {
                            HopError::new(NetErrorKind::Timeout, "The request timed out.")
                        } else if entry.restarted_write {
                            HopError::new(
                                NetErrorKind::NoConnection,
                                "Connection terminated unexpectedly",
                            )
                        } else {
                            HopError::new(kind, detail)
                        };
                        Step::Fail(entry, err_val)
                    } else {
                        Step::Done
                    }
                }
            } else if n == 0 {
                match w.inflight.remove(&id) {
                    Some(entry) => Step::FinishEof(entry),
                    None => Step::Done,
                }
            } else {
                let count = n as usize;
                entry.received_bytes = entry.received_bytes.saturating_add(count as u64);
                if entry.idle_ms.is_some() {
                    let now_us = unsafe { (api.g_get_monotonic_time)() };
                    entry.reset_idle_at(now_us);
                }
                let expected_len = entry.expected_len;
                let received_bytes = entry.received_bytes;
                let report_progress = entry.report_progress;

                match &mut entry.dest {
                    DestMode::File {
                        staging,
                        last_prog_bytes,
                        last_prog_at,
                        ..
                    } => {
                        let write_res = staging.as_mut().map(|sf| {
                            sf.write_chunk(&entry.read_buf[..count])
                                .map(|()| sf.written())
                        });
                        match write_res {
                            Some(Err(why)) => match w.inflight.remove(&id) {
                                Some(e) => Step::Fail(e, HopError::new(NetErrorKind::Other, why)),
                                None => Step::Done,
                            },
                            Some(Ok(written)) => {
                                if report_progress
                                    && (written.saturating_sub(*last_prog_bytes)
                                        >= PROGRESS_MIN_BYTES
                                        || last_prog_at.elapsed() >= PROGRESS_MIN_INTERVAL)
                                {
                                    *last_prog_bytes = written;
                                    *last_prog_at = Instant::now();
                                    Step::EmitProgress(
                                        entry.on_event.clone(),
                                        entry.live.clone(),
                                        written,
                                        expected_len,
                                    )
                                } else {
                                    Step::Continue
                                }
                            }
                            None => Step::Done,
                        }
                    }
                    DestMode::Stream {
                        credits,
                        pending_eof_chunk,
                        buf_cap,
                    } => {
                        if expected_len.is_none()
                            && count == requested_cap
                            && *buf_cap < STREAM_READ_BUF
                        {
                            *buf_cap = (*buf_cap * 4).min(STREAM_READ_BUF);
                        }
                        if let Some(mut prev) = pending_eof_chunk.take() {
                            prev.extend_from_slice(&owned_buf);
                            owned_buf = prev;
                        }
                        if expected_len == Some(received_bytes) {
                            // Probe EOF immediately inside the same borrow so known-length
                            // replies finish in one iteration (releasing the keep-alive
                            // connection cleanly without an extra `RefCell` + `BTreeMap` round).
                            let mut probe = [0u8; 1];
                            let mut probe_err: *mut GError = ptr::null_mut();
                            let pn = unsafe {
                                (api.g_pollable_input_stream_read_nonblocking)(
                                    entry.stream,
                                    probe.as_mut_ptr().cast(),
                                    1,
                                    ptr::null_mut(),
                                    &mut probe_err,
                                )
                            };
                            if pn == 0 && probe_err.is_null() {
                                *pending_eof_chunk = Some(owned_buf);
                                match w.inflight.remove(&id) {
                                    Some(e) => Step::FinishEof(e),
                                    None => Step::Done,
                                }
                            } else if pn < 0
                                && !probe_err.is_null()
                                && unsafe {
                                    (*probe_err).domain == api.io_error_quark
                                        && (*probe_err).code == api.io_error_would_block
                                }
                            {
                                unsafe { (api.g_error_free)(probe_err) };
                                *pending_eof_chunk = Some(owned_buf);
                                if !from_pollable {
                                    entry.ensure_read_source();
                                }
                                Step::WouldBlock
                            } else if pn > 0 && probe_err.is_null() {
                                owned_buf.push(probe[0]);
                                entry.received_bytes = entry.received_bytes.saturating_add(1);
                                *pending_eof_chunk = Some(owned_buf);
                                Step::Continue
                            } else {
                                let (kind, detail) = take_gerror(api, probe_err);
                                match w.inflight.remove(&id) {
                                    Some(e) => Step::Fail(e, HopError::new(kind, detail)),
                                    None => Step::Done,
                                }
                            }
                        } else {
                            *credits = credits.saturating_sub(1);
                            if *credits == 0 {
                                entry.pause_idle();
                            }
                            Step::EmitChunk(entry.on_event.clone(), entry.live.clone(), owned_buf)
                        }
                    }
                }
            };
            (s, multi)
        };

        match step {
            Step::Continue => {}
            Step::WouldBlock => return true,
            Step::Done => return false,
            Step::Fail(entry, err) => {
                finish_entry_outside_borrow(shared, entry, Some(HopEvent::Failed(err)));
                drain_cmds_on_worker(shared);
                return false;
            }
            Step::FinishEof(entry) => {
                finish_eof_outside_borrow(shared, entry);
                drain_cmds_on_worker(shared);
                return false;
            }
            Step::EmitProgress(on_event, live, done, total) => {
                if live.load(Ordering::Acquire) {
                    let _g = WillDrainGuard::enter(shared);
                    on_event(HopEvent::Progress {
                        upload: false,
                        bytes_done: done,
                        bytes_total: total,
                    });
                }
                drain_cmds_on_worker(shared);
                if !live.load(Ordering::Acquire) {
                    handle_cancel(shared, id);
                    return false;
                }
            }
            Step::EmitChunk(on_event, live, bytes) => {
                if live.load(Ordering::Acquire) {
                    let _g = WillDrainGuard::enter(shared);
                    shared.inline_read_id.store(id, Ordering::Relaxed);
                    on_event(HopEvent::Chunk { bytes, done: false });
                    shared.inline_read_id.store(0, Ordering::Relaxed);
                }
                let added_credits = shared.inline_read_credits.swap(0, Ordering::Relaxed);
                let has_pending_cmds = shared.cmds_pending.load(Ordering::Acquire);
                if has_pending_cmds {
                    // Apply inline credits before draining so any queued commands observe them.
                    if added_credits > 0 {
                        let mut w = worker_cell(shared).borrow_mut();
                        if let Some(entry) = w.inflight.get_mut(&id) {
                            if let DestMode::Stream { credits, .. } = &mut entry.dest {
                                *credits = credits.saturating_add(added_credits);
                            }
                        }
                    }
                    drain_cmds_on_worker(shared);
                    if !live.load(Ordering::Acquire) {
                        handle_cancel(shared, id);
                        return false;
                    }
                    let paused = {
                        let mut w = worker_cell(shared).borrow_mut();
                        match w.inflight.get_mut(&id) {
                            Some(entry) => {
                                let is_paused = matches!(
                                    entry.dest,
                                    DestMode::Stream {
                                        credits: 0,
                                        pending_eof_chunk: None,
                                        ..
                                    }
                                );
                                if is_paused && !from_pollable {
                                    entry.disarm_read_source(api);
                                }
                                is_paused
                            }
                            None => return false,
                        }
                    };
                    if paused {
                        return false;
                    }
                } else {
                    if !live.load(Ordering::Acquire) {
                        handle_cancel(shared, id);
                        return false;
                    }
                    let paused = {
                        let mut w = worker_cell(shared).borrow_mut();
                        match w.inflight.get_mut(&id) {
                            Some(entry) => {
                                if added_credits > 0 {
                                    if let DestMode::Stream { credits, .. } = &mut entry.dest {
                                        *credits = credits.saturating_add(added_credits);
                                    }
                                }
                                let is_paused = matches!(
                                    entry.dest,
                                    DestMode::Stream {
                                        credits: 0,
                                        pending_eof_chunk: None,
                                        ..
                                    }
                                );
                                if is_paused && !from_pollable {
                                    entry.disarm_read_source(api);
                                }
                                is_paused
                            }
                            None => return false,
                        }
                    };
                    if paused {
                        return false;
                    }
                }
            }
        }

        burst += 1;
        if burst >= MAX_READ_BURST_CHUNKS
            && (multi_inflight || shared.cmds_pending.load(Ordering::Relaxed))
        {
            shared.signal_read_continue(id);
            return from_pollable;
        }
    }
}

pub(super) fn finish_eof_outside_borrow(shared: &Shared, mut entry: InFlight) {
    if entry
        .expected_len
        .is_some_and(|exp| exp != entry.received_bytes)
    {
        finish_entry_outside_borrow(
            shared,
            entry,
            Some(HopEvent::Failed(HopError::new(
                NetErrorKind::NoConnection,
                "Connection terminated unexpectedly",
            ))),
        );
        return;
    }
    let (dl_prog, final_event) = match &mut entry.dest {
        DestMode::Stream {
            pending_eof_chunk, ..
        } => (
            None,
            HopEvent::Chunk {
                bytes: pending_eof_chunk.take().unwrap_or_default(),
                done: true,
            },
        ),
        DestMode::File { staging, .. } => match staging.take() {
            Some(sf) => match sf.commit() {
                Ok(written) => {
                    let p = entry
                        .report_progress
                        .then_some((written, entry.expected_len.or(Some(written))));
                    (
                        p,
                        HopEvent::FileDone {
                            bytes_written: written,
                        },
                    )
                }
                Err(why) => (
                    None,
                    HopEvent::Failed(HopError::new(NetErrorKind::Other, why)),
                ),
            },
            None => (None, HopEvent::FileDone { bytes_written: 0 }),
        },
    };
    if let Some((done, total)) = dl_prog {
        if entry.live.load(Ordering::Acquire) {
            let _g = WillDrainGuard::enter(shared);
            (entry.on_event)(HopEvent::Progress {
                upload: false,
                bytes_done: done,
                bytes_total: total,
            });
        }
    }
    finish_entry_outside_borrow(shared, entry, Some(final_event));
}

/// Fallback async completion handler for non-pollable GIO response streams.
pub(super) unsafe extern "C" fn on_read_done(
    stream: *mut c_void,
    result: *mut c_void,
    user_data: *mut c_void,
) {
    let cb = unsafe { Box::from_raw(user_data.cast::<CbCtx>()) };
    let api = cb.shared.api;
    let mut err: *mut GError = ptr::null_mut();
    let n = unsafe { (api.g_input_stream_read_finish)(stream, result, &mut err) };

    if n < 0 || !err.is_null() {
        let (kind, detail) = take_gerror(api, err);
        let finished = worker_cell(&cb.shared).borrow_mut().inflight.remove(&cb.id);
        if let Some(entry) = finished {
            let err_val = if entry.timed_out {
                HopError::new(NetErrorKind::Timeout, "The request timed out.")
            } else if entry.restarted_write {
                HopError::new(
                    NetErrorKind::NoConnection,
                    "Connection terminated unexpectedly",
                )
            } else {
                HopError::new(kind, detail)
            };
            finish_entry_outside_borrow(&cb.shared, entry, Some(HopEvent::Failed(err_val)));
            drain_cmds_on_worker(&cb.shared);
        }
        return;
    }

    if n == 0 {
        let finished = worker_cell(&cb.shared).borrow_mut().inflight.remove(&cb.id);
        if let Some(entry) = finished {
            finish_eof_outside_borrow(&cb.shared, entry);
            drain_cmds_on_worker(&cb.shared);
        }
        return;
    }

    enum ReadStep {
        Done,
        Fail(InFlight, HopError),
        EmitProgress(
            OnHopEvent,
            Arc<std::sync::atomic::AtomicBool>,
            u64,
            Option<u64>,
            bool,
        ),
        EmitChunk(OnHopEvent, Arc<std::sync::atomic::AtomicBool>, Vec<u8>),
    }

    let now_us = unsafe { (api.g_get_monotonic_time)() };
    let step = {
        let mut w = worker_cell(&cb.shared).borrow_mut();
        let Some(entry) = w.inflight.get_mut(&cb.id) else {
            return;
        };
        entry.read_in_flight = false;
        let count = n as usize;
        entry.received_bytes = entry.received_bytes.saturating_add(count as u64);
        entry.reset_idle_at(now_us);
        let grow = count == entry.read_buf.len() && entry.read_buf.len() < STREAM_READ_BUF;
        let expected_len = entry.expected_len;
        let received_bytes = entry.received_bytes;
        let report_progress = entry.report_progress;

        let mut next_step = ReadStep::Done;
        let mut should_read_now = false;
        let mut write_err = None;

        match &mut entry.dest {
            DestMode::File {
                staging,
                last_prog_bytes,
                last_prog_at,
                ..
            } => {
                if let Some(sf) = staging.as_mut() {
                    if let Err(why) = sf.write_chunk(&entry.read_buf[..count]) {
                        write_err = Some(why);
                    } else {
                        should_read_now = true;
                        let written = sf.written();
                        if report_progress
                            && (written.saturating_sub(*last_prog_bytes) >= PROGRESS_MIN_BYTES
                                || last_prog_at.elapsed() >= PROGRESS_MIN_INTERVAL)
                        {
                            *last_prog_bytes = written;
                            *last_prog_at = Instant::now();
                            next_step = ReadStep::EmitProgress(
                                entry.on_event.clone(),
                                entry.live.clone(),
                                written,
                                expected_len,
                                true,
                            );
                        }
                    }
                }
            }
            DestMode::Stream {
                credits,
                pending_eof_chunk,
                ..
            } => {
                let mut bytes = entry.read_buf[..count].to_vec();
                if let Some(mut prev) = pending_eof_chunk.take() {
                    prev.extend_from_slice(&bytes);
                    bytes = prev;
                }
                if expected_len == Some(received_bytes) {
                    *pending_eof_chunk = Some(bytes);
                    should_read_now = true;
                } else {
                    *credits = credits.saturating_sub(1);
                    if *credits == 0 {
                        entry.pause_idle();
                    }
                    next_step =
                        ReadStep::EmitChunk(entry.on_event.clone(), entry.live.clone(), bytes);
                }
            }
        }

        if grow {
            let next = (entry.read_buf.len() * 4).min(STREAM_READ_BUF);
            entry.read_buf.resize(next, 0);
        }

        if let Some(why) = write_err {
            if let Some(e) = w.inflight.remove(&cb.id) {
                ReadStep::Fail(e, HopError::new(NetErrorKind::Other, why))
            } else {
                ReadStep::Done
            }
        } else {
            if should_read_now && matches!(next_step, ReadStep::Done) {
                if let Some(d) = entry.start_read_async(api, now_us) {
                    w.arm_sweep(api, d);
                }
            }
            next_step
        }
    };

    match step {
        ReadStep::Done => {}
        ReadStep::Fail(entry, err) => {
            finish_entry_outside_borrow(&cb.shared, entry, Some(HopEvent::Failed(err)));
            drain_cmds_on_worker(&cb.shared);
        }
        ReadStep::EmitProgress(on_event, live, done, total, continue_read) => {
            if live.load(Ordering::Acquire) {
                let _g = WillDrainGuard::enter(&cb.shared);
                on_event(HopEvent::Progress {
                    upload: false,
                    bytes_done: done,
                    bytes_total: total,
                });
            }
            drain_cmds_on_worker(&cb.shared);
            if continue_read && live.load(Ordering::Acquire) {
                let mut w = worker_cell(&cb.shared).borrow_mut();
                if let Some(entry) = w.inflight.get_mut(&cb.id) {
                    let now_us = unsafe { (api.g_get_monotonic_time)() };
                    if let Some(d) = entry.start_read_async(api, now_us) {
                        w.arm_sweep(api, d);
                    }
                }
            }
        }
        ReadStep::EmitChunk(on_event, live, bytes) => {
            if live.load(Ordering::Acquire) {
                let _g = WillDrainGuard::enter(&cb.shared);
                on_event(HopEvent::Chunk { bytes, done: false });
            }
            drain_cmds_on_worker(&cb.shared);
            if !live.load(Ordering::Acquire) {
                handle_cancel(&cb.shared, cb.id);
                return;
            }
            let mut w = worker_cell(&cb.shared).borrow_mut();
            if let Some(entry) = w.inflight.get_mut(&cb.id) {
                if matches!(entry.dest, DestMode::Stream { credits, .. } if credits > 0) {
                    let now_us = unsafe { (api.g_get_monotonic_time)() };
                    if let Some(d) = entry.start_read_async(api, now_us) {
                        w.arm_sweep(api, d);
                    }
                }
            }
        }
    }
}
