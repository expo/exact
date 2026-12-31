//! Response handling (`on_send_done`, pollable non-blocking reads, non-pollable `on_read_done`)
//! and background disk completion (`handle_disk_done`) for Linux `libsoup-3.0` (LLP 1279 step 5b
//! & step 5d B.21).

use super::soup::{
    drain_cmd_queue, finish_entry_outside_borrow, pump_upload_demand, send_msg_outside_borrow,
    worker_cell, CbCtx, InFlight, ReadCbCtx, Shared, INITIAL_READ_BUF, STREAM_READ_BUF,
};
use super::soup_ffi::*;
use super::soup_io::{DiskJob, DiskResult};
use super::soup_upload::{
    attach_opened_file_body, DestMode, UploadState, PROGRESS_MIN_BYTES, PROGRESS_MIN_INTERVAL,
};
use super::staging::declared_length;
use exact_service_http::{HopError, HopEvent, NetErrorKind, OnHopEvent};
use std::{
    ffi::{c_int, c_void},
    ptr,
    sync::Arc,
    time::Instant,
};

const MAX_READ_BURST_CHUNKS: usize = 16;

fn timeout_err() -> HopError {
    HopError::new(NetErrorKind::Timeout, "The request timed out.")
}

fn finish_with_error(shared: &Arc<Shared>, id: u64, gen: u64, kind: NetErrorKind, detail: String) {
    if let Some(entry) = worker_cell(shared).borrow_mut().remove_gen(id, gen) {
        let err = if entry.timed_out {
            timeout_err()
        } else if entry.restarted_write {
            HopError::new(
                NetErrorKind::NoConnection,
                "Connection terminated unexpectedly",
            )
        } else {
            HopError::new(kind, detail)
        };
        finish_entry_outside_borrow(shared, entry, Some(HopEvent::Failed(err)));
    }
}

fn submit_disk_or_fail(shared: &Arc<Shared>, id: u64, gen: u64, job: DiskJob) {
    if shared.submit_disk(job).is_err() {
        if let Some(entry) = worker_cell(shared).borrow_mut().remove_gen(id, gen) {
            finish_entry_outside_borrow(
                shared,
                entry,
                Some(HopEvent::Failed(HopError::new(
                    NetErrorKind::Other,
                    "HTTP disk worker stopped",
                ))),
            );
        }
    }
}

/// Drives the next response read outside any `RefCell<WorkerState>` borrow: uses zero-`GTask`
/// `GPollableInputStream` non-blocking reads when `can_poll(stream)` is true (#21), or owned
/// `ReadCbCtx` `g_input_stream_read_async` otherwise (#5, #10).
pub(super) fn begin_read_outside_borrow(shared: &Arc<Shared>, id: u64, gen: u64) {
    let is_pollable = {
        let mut w = worker_cell(shared).borrow_mut();
        let Some(entry) = w.get_gen_mut(id, gen) else {
            return;
        };
        if entry.read_in_flight
            || entry.in_drive_read
            || entry.disk_in_flight
            || entry.timed_out
            || entry.stream.is_null()
        {
            return;
        }
        entry.is_pollable
    };
    if is_pollable {
        drive_pollable_read(shared, id, gen);
    } else {
        begin_read_async_outside_borrow(shared, id, gen);
    }
}

fn begin_read_async_outside_borrow(shared: &Arc<Shared>, id: u64, gen: u64) {
    let api = shared.api;
    let (stream_ref, cancel_ref, buf) = {
        let mut w = worker_cell(shared).borrow_mut();
        let Some(entry) = w.get_gen_mut(id, gen) else {
            return;
        };
        if entry.read_in_flight || entry.disk_in_flight || entry.timed_out || entry.stream.is_null()
        {
            return;
        }
        let target = entry.read_buf_target;
        let mut buf = entry.read_buf.take().unwrap_or_else(|| vec![0u8; target]);
        if buf.len() != target {
            buf.resize(target, 0);
        }
        entry.read_in_flight = true;
        let sr = unsafe { (api.g_object_ref)(entry.stream) };
        let cr = unsafe { (api.g_object_ref)(entry.cancellable) };
        w.reset_idle(api, id, gen);
        (sr, cr, buf)
    };
    let mut boxed = Box::new(ReadCbCtx {
        shared: Arc::downgrade(shared),
        id,
        gen,
        buf,
    });
    let (ptr_b, len_b) = (boxed.buf.as_mut_ptr().cast(), boxed.buf.len());
    let ctx_ptr = Box::into_raw(boxed).cast();
    unsafe {
        (api.g_input_stream_read_async)(
            stream_ref,
            ptr_b,
            len_b,
            G_PRIORITY_DEFAULT,
            cancel_ref,
            Some(on_read_done),
            ctx_ptr,
        );
        (api.g_object_unref)(stream_ref);
        (api.g_object_unref)(cancel_ref);
    }
}

unsafe extern "C" fn destroy_cb_ctx(data: *mut c_void) {
    if !data.is_null() {
        drop(unsafe { Box::from_raw(data.cast::<CbCtx>()) });
    }
}

unsafe extern "C" fn on_pollable_readable(_stream: *mut c_void, user_data: *mut c_void) -> c_int {
    let cb = unsafe { &*user_data.cast::<CbCtx>() };
    let Some(shared) = cb.shared.upgrade() else {
        return 0;
    };
    drive_pollable_read(&shared, cb.id, cb.gen);
    let keep = worker_cell(&shared)
        .borrow()
        .inflight
        .get(&cb.id)
        .is_some_and(|e| e.gen == cb.gen && !e.read_src.is_null());
    c_int::from(keep)
}

enum DataStep {
    Continue,
    EmitChunk(OnHopEvent, Vec<u8>),
    DiskWrite(DiskJob),
    Finish(InFlight, HopEvent),
}

/// Shared byte-processing step for both pollable and async reads: reuses `buf` on `InFlight`,
/// copies exact `filled` bytes for small-chunk safety (#16), and respects `timed_out` (#11).
fn process_read_bytes(
    shared: &Arc<Shared>,
    id: u64,
    gen: u64,
    buf: Vec<u8>,
    filled: usize,
    hit_eof: bool,
) -> Option<DataStep> {
    let api = shared.api;
    let mut w = worker_cell(shared).borrow_mut();
    let entry = w.get_gen_mut(id, gen)?;
    entry.read_in_flight = false;
    if entry.timed_out {
        return Some(DataStep::Finish(
            w.remove_gen(id, gen).unwrap(),
            HopEvent::Failed(timeout_err()),
        ));
    }
    entry.received_bytes = entry.received_bytes.saturating_add(filled as u64);
    if filled == buf.len() && entry.read_buf_target < STREAM_READ_BUF {
        entry.read_buf_target = (entry.read_buf_target * 4).min(STREAM_READ_BUF);
    }
    let (expected_len, received_bytes) = (entry.expected_len, entry.received_bytes);
    if matches!(entry.dest, DestMode::File { .. }) {
        entry.disarm_read_src(api);
    }
    let next = match &mut entry.dest {
        DestMode::File { staging, .. } => match staging.take() {
            Some(sf) => {
                entry.disk_in_flight = true;
                DataStep::DiskWrite(DiskJob::WriteStaging {
                    id,
                    gen,
                    staging: sf,
                    buf,
                    len: filled,
                })
            }
            None => DataStep::Finish(
                w.remove_gen(id, gen).unwrap(),
                HopEvent::Failed(HopError::new(NetErrorKind::Other, "staging unavailable")),
            ),
        },
        DestMode::Stream {
            credits,
            pending_eof_chunk,
        } => {
            let mut bytes = buf[..filled].to_vec();
            entry.read_buf = Some(buf);
            if let Some(mut prev) = pending_eof_chunk.take() {
                prev.extend_from_slice(&bytes);
                bytes = prev;
            }
            if hit_eof {
                let ev = if expected_len.is_some_and(|exp| exp != received_bytes) {
                    HopEvent::Failed(HopError::new(
                        NetErrorKind::NoConnection,
                        "Connection terminated unexpectedly",
                    ))
                } else {
                    HopEvent::Chunk { bytes, done: true }
                };
                DataStep::Finish(w.remove_gen(id, gen).unwrap(), ev)
            } else if expected_len == Some(received_bytes) {
                *pending_eof_chunk = Some(bytes);
                DataStep::Continue
            } else {
                *credits = credits.saturating_sub(1);
                if *credits == 0 {
                    entry.pause_idle();
                    entry.disarm_read_src(api);
                }
                DataStep::EmitChunk(entry.on_event.clone(), bytes)
            }
        }
    };
    if !matches!(next, DataStep::Finish(..))
        && !matches!(
            w.get_gen_mut(id, gen).map(|e| &e.dest),
            Some(DestMode::Stream { credits: 0, .. })
        )
    {
        w.reset_idle(api, id, gen);
    }
    Some(next)
}

fn attach_pollable_watch_outside_borrow(shared: &Arc<Shared>, id: u64, gen: u64, buf: Vec<u8>) {
    let api = shared.api;
    let attach = {
        let mut w = worker_cell(shared).borrow_mut();
        let ctx = w.ctx;
        let Some(entry) = w.get_gen_mut(id, gen) else {
            return;
        };
        entry.read_buf = Some(buf);
        if entry.timed_out {
            let e = w.remove_gen(id, gen).unwrap();
            drop(w);
            finish_entry_outside_borrow(shared, e, Some(HopEvent::Failed(timeout_err())));
            return;
        }
        entry.read_src.is_null().then(|| unsafe {
            (
                ctx,
                (api.g_object_ref)(entry.stream),
                (api.g_object_ref)(entry.cancellable),
            )
        })
    };
    let Some((ctx, sr, cr)) = attach else {
        return;
    };
    let src = unsafe { (api.g_pollable_input_stream_create_source)(sr, cr) };
    unsafe {
        (api.g_object_unref)(sr);
        (api.g_object_unref)(cr);
    }
    if src.is_null() {
        return;
    }
    let cb_fn: GSourceFunc = unsafe {
        std::mem::transmute::<unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_int, GSourceFunc>(
            on_pollable_readable,
        )
    };
    unsafe {
        (api.g_source_set_callback)(
            src,
            Some(cb_fn),
            CbCtx::into_raw(shared, id, gen),
            Some(destroy_cb_ctx),
        );
    }
    let attached = {
        let mut w = worker_cell(shared).borrow_mut();
        if let Some(entry) = w.get_gen_mut(id, gen) {
            if entry.read_src.is_null() && !entry.timed_out {
                entry.read_src = src;
                unsafe { (api.g_source_attach)(src, ctx) };
                true
            } else {
                false
            }
        } else {
            false
        }
    };
    if !attached {
        unsafe {
            (api.g_source_destroy)(src);
            (api.g_source_unref)(src);
        }
    }
}

/// Non-blocking pollable read loop: drops `worker_cell` borrow before every GLib call (#5a),
/// reuses `entry.read_buf` without allocating on `WOULD_BLOCK` (#16), coalesces immediately-ready
/// TLS/H2 records, and yields at `G_PRIORITY_DEFAULT` after `MAX_READ_BURST_CHUNKS` (#12).
fn drive_pollable_read(shared: &Arc<Shared>, id: u64, gen: u64) {
    {
        let mut w = worker_cell(shared).borrow_mut();
        let Some(entry) = w.get_gen_mut(id, gen) else {
            return;
        };
        if entry.in_drive_read {
            return;
        }
        entry.in_drive_read = true;
    }
    drive_pollable_read_inner(shared, id, gen);
    if let Some(entry) = worker_cell(shared).borrow_mut().get_gen_mut(id, gen) {
        entry.in_drive_read = false;
    }
}

fn drive_pollable_read_inner(shared: &Arc<Shared>, id: u64, gen: u64) {
    let api = shared.api;
    let mut chunks_emitted = 0usize;
    loop {
        let (stream_ref, cancel_ref, mut buf) = {
            let mut w = worker_cell(shared).borrow_mut();
            let Some(entry) = w.get_gen_mut(id, gen) else {
                return;
            };
            if entry.timed_out {
                let e = w.remove_gen(id, gen).unwrap();
                drop(w);
                finish_entry_outside_borrow(shared, e, Some(HopEvent::Failed(timeout_err())));
                return;
            }
            if entry.disk_in_flight
                || entry.stream.is_null()
                || matches!(entry.dest, DestMode::Stream { credits: 0, .. })
            {
                entry.disarm_read_src(api);
                return;
            }
            let target = entry.read_buf_target;
            let mut buf = entry.read_buf.take().unwrap_or_else(|| vec![0u8; target]);
            if buf.len() != target {
                buf.resize(target, 0);
            }
            unsafe {
                (
                    (api.g_object_ref)(entry.stream),
                    (api.g_object_ref)(entry.cancellable),
                    buf,
                )
            }
        };

        let (mut filled, mut hit_eof, mut hit_wb, mut io_err) = (0usize, false, false, None);
        while filled < buf.len() {
            let mut err: *mut GError = ptr::null_mut();
            let n = unsafe {
                (api.g_pollable_input_stream_read_nonblocking)(
                    stream_ref,
                    buf.as_mut_ptr().add(filled).cast(),
                    buf.len() - filled,
                    cancel_ref,
                    &mut err,
                )
            };
            if n > 0 {
                filled += n as usize;
                continue;
            }
            if n == 0 {
                hit_eof = true;
                break;
            }
            if !err.is_null() && unsafe { (*err).code } == G_IO_ERROR_WOULD_BLOCK {
                unsafe { (api.g_error_free)(err) };
                hit_wb = true;
                break;
            }
            io_err = Some(take_gerror(api, err));
            break;
        }
        unsafe {
            (api.g_object_unref)(stream_ref);
            (api.g_object_unref)(cancel_ref);
        }

        if let Some((kind, detail)) = io_err {
            finish_with_error(shared, id, gen, kind, detail);
            return;
        }
        if filled == 0 && hit_wb {
            attach_pollable_watch_outside_borrow(shared, id, gen, buf);
            return;
        }
        if filled == 0 && hit_eof {
            finish_eof_outside_borrow(shared, id, gen);
            return;
        }
        let Some(step) = process_read_bytes(shared, id, gen, buf, filled, hit_eof) else {
            return;
        };
        match step {
            DataStep::Continue => continue,
            DataStep::Finish(entry, ev) => {
                finish_entry_outside_borrow(shared, entry, Some(ev));
                return;
            }
            DataStep::DiskWrite(job) => {
                submit_disk_or_fail(shared, id, gen, job);
                return;
            }
            DataStep::EmitChunk(on_event, bytes) => {
                if shared.is_live(id, gen) {
                    on_event(HopEvent::Chunk { bytes, done: false });
                }
                drain_cmd_queue(shared);
                if !shared.is_live(id, gen) {
                    if let Some(mut e) = worker_cell(shared).borrow_mut().remove_gen(id, gen) {
                        e.cleanup(shared);
                    }
                    return;
                }
                chunks_emitted += 1;
                if chunks_emitted >= MAX_READ_BURST_CHUNKS {
                    let mut w = worker_cell(shared).borrow_mut();
                    if let Some(entry) = w.get_gen_mut(id, gen) {
                        entry.disarm_read_src(api);
                        if matches!(entry.dest, DestMode::Stream { credits, .. } if credits > 0) {
                            drop(w);
                            shared.enqueue_read_continue(id, gen);
                        }
                    }
                    return;
                }
            }
        }
    }
}

fn finish_eof_outside_borrow(shared: &Arc<Shared>, id: u64, gen: u64) {
    enum EofStep {
        Commit(DiskJob),
        Finish(InFlight, HopEvent),
    }
    let step = {
        let mut w = worker_cell(shared).borrow_mut();
        let Some(entry) = w.get_gen_mut(id, gen) else {
            return;
        };
        entry.read_in_flight = false;
        entry.disarm_read_src(shared.api);
        if entry.timed_out {
            EofStep::Finish(
                w.remove_gen(id, gen).unwrap(),
                HopEvent::Failed(timeout_err()),
            )
        } else if entry
            .expected_len
            .is_some_and(|exp| exp != entry.received_bytes)
        {
            EofStep::Finish(
                w.remove_gen(id, gen).unwrap(),
                HopEvent::Failed(HopError::new(
                    NetErrorKind::NoConnection,
                    "Connection terminated unexpectedly",
                )),
            )
        } else {
            match &mut entry.dest {
                DestMode::Stream {
                    pending_eof_chunk, ..
                } => {
                    let bytes = pending_eof_chunk.take().unwrap_or_default();
                    EofStep::Finish(
                        w.remove_gen(id, gen).unwrap(),
                        HopEvent::Chunk { bytes, done: true },
                    )
                }
                DestMode::File { staging, .. } => match staging.take() {
                    Some(sf) => {
                        entry.disk_in_flight = true;
                        EofStep::Commit(DiskJob::CommitStaging {
                            id,
                            gen,
                            staging: sf,
                        })
                    }
                    None => EofStep::Finish(
                        w.remove_gen(id, gen).unwrap(),
                        HopEvent::FileDone { bytes_written: 0 },
                    ),
                },
            }
        }
    };
    match step {
        EofStep::Commit(job) => submit_disk_or_fail(shared, id, gen, job),
        EofStep::Finish(entry, ev) => finish_entry_outside_borrow(shared, entry, Some(ev)),
    }
}

pub(super) fn handle_disk_done(shared: &Arc<Shared>, id: u64, gen: u64, res: DiskResult) {
    let api = shared.api;
    match res {
        DiskResult::OpenedUpload(open_res) => {
            let next: Result<(*mut c_void, *mut c_void, bool), (InFlight, HopError)> = {
                let mut w = worker_cell(shared).borrow_mut();
                let Some(entry) = w.get_gen_mut(id, gen) else {
                    if let Ok((f, _, _)) = open_res {
                        shared.drop_file_off_loop(f);
                    }
                    return;
                };
                entry.disk_in_flight = false;
                if entry.timed_out {
                    if let Ok((f, _, _)) = open_res {
                        shared.drop_file_off_loop(f);
                    }
                    Err((w.remove_gen(id, gen).unwrap(), timeout_err()))
                } else {
                    let attached = open_res
                        .map_err(|why| HopError::new(NetErrorKind::InvalidInput, why))
                        .and_then(|(file, upload_len, _)| {
                            let on_drain = shared.make_upload_drain_notifier(id, gen);
                            attach_opened_file_body(
                                api,
                                entry.msg,
                                file,
                                upload_len,
                                entry.report_progress,
                                on_drain,
                            )
                        });
                    match attached {
                        Err(err) => Err((w.remove_gen(id, gen).unwrap(), err)),
                        Ok(upload) => {
                            let pump = upload.is_some();
                            entry.upload = upload;
                            entry.send_started = true;
                            entry.connect_signals(shared);
                            let refs = unsafe {
                                (
                                    (api.g_object_ref)(entry.msg),
                                    (api.g_object_ref)(entry.cancellable),
                                    pump,
                                )
                            };
                            w.reset_idle(api, id, gen);
                            Ok(refs)
                        }
                    }
                }
            };
            match next {
                Err((entry, err)) => {
                    finish_entry_outside_borrow(shared, entry, Some(HopEvent::Failed(err)));
                }
                Ok((msg_ref, cancel_ref, pump)) => {
                    send_msg_outside_borrow(shared, id, gen, msg_ref, cancel_ref);
                    if pump {
                        pump_upload_demand(shared, id, gen);
                    }
                }
            }
        }
        DiskResult::ReadUpload { file, buf, res } => {
            let (fail_entry, cancel_ref) = {
                let mut w = worker_cell(shared).borrow_mut();
                let Some(entry) = w.get_gen_mut(id, gen) else {
                    shared.drop_file_off_loop(file);
                    return;
                };
                if entry.timed_out {
                    shared.drop_file_off_loop(file);
                    let e = w.remove_gen(id, gen).unwrap();
                    let cr = unsafe { (api.g_object_ref)(e.cancellable) };
                    (Some((e, timeout_err())), Some(cr))
                } else if let Some(UploadState::FileRange {
                    mem,
                    file: slot,
                    disk_read_in_flight,
                    remaining,
                    buf: spare_buf,
                }) = entry.upload.as_mut()
                {
                    *disk_read_in_flight = false;
                    match res {
                        Ok(0) => {
                            shared.drop_file_off_loop(file);
                            *remaining = 0;
                            mem.push_chunk(Vec::new(), true);
                            (None, None)
                        }
                        Ok(n) => {
                            *remaining = remaining.saturating_sub(n as u64);
                            let eof = *remaining == 0;
                            if eof {
                                shared.drop_file_off_loop(file);
                            } else {
                                *slot = Some(file);
                            }
                            mem.push_chunk(buf[..n].to_vec(), eof);
                            *spare_buf = buf;
                            w.reset_idle(api, id, gen);
                            (None, None)
                        }
                        Err(why) => {
                            shared.drop_file_off_loop(file);
                            mem.mark_cancelled();
                            let e = w.remove_gen(id, gen).unwrap();
                            let cr = unsafe { (api.g_object_ref)(e.cancellable) };
                            (Some((e, HopError::new(NetErrorKind::Other, why))), Some(cr))
                        }
                    }
                } else {
                    shared.drop_file_off_loop(file);
                    (None, None)
                }
            };
            if let Some(cr) = cancel_ref {
                unsafe {
                    (api.g_cancellable_cancel)(cr);
                    (api.g_object_unref)(cr);
                }
            }
            if let Some((entry, err)) = fail_entry {
                finish_entry_outside_borrow(shared, entry, Some(HopEvent::Failed(err)));
            } else {
                pump_upload_demand(shared, id, gen);
            }
        }
        DiskResult::WroteEmptyFile(res) | DiskResult::CommittedStaging(res) => {
            let done = worker_cell(shared)
                .borrow_mut()
                .remove_gen(id, gen)
                .map(|e| {
                    if e.timed_out {
                        (e, None, HopEvent::Failed(timeout_err()))
                    } else {
                        match res {
                            Ok(written) => {
                                let p = (written > 0 && e.report_progress)
                                    .then_some((written, e.expected_len.or(Some(written))));
                                (
                                    e,
                                    p,
                                    HopEvent::FileDone {
                                        bytes_written: written,
                                    },
                                )
                            }
                            Err(why) => (
                                e,
                                None,
                                HopEvent::Failed(HopError::new(NetErrorKind::Other, why)),
                            ),
                        }
                    }
                });
            if let Some((entry, dl_prog, final_event)) = done {
                if let Some((done_b, total)) = dl_prog {
                    if shared.is_live(id, gen) {
                        (entry.on_event)(HopEvent::Progress {
                            upload: false,
                            bytes_done: done_b,
                            bytes_total: total,
                        });
                    }
                }
                finish_entry_outside_borrow(shared, entry, Some(final_event));
            }
        }
        DiskResult::CreatedStaging(res) => {
            let fail = {
                let mut w = worker_cell(shared).borrow_mut();
                let Some(entry) = w.get_gen_mut(id, gen) else {
                    if let Ok(sf) = res {
                        shared.drop_staging_off_loop(sf);
                    }
                    return;
                };
                entry.disk_in_flight = false;
                if entry.timed_out {
                    if let Ok(sf) = res {
                        shared.drop_staging_off_loop(sf);
                    }
                    Some((w.remove_gen(id, gen).unwrap(), timeout_err()))
                } else {
                    match res {
                        Ok(sf) => {
                            if let DestMode::File { staging, .. } = &mut entry.dest {
                                *staging = Some(sf);
                            }
                            None
                        }
                        Err(why) => Some((
                            w.remove_gen(id, gen).unwrap(),
                            HopError::new(NetErrorKind::Other, why),
                        )),
                    }
                }
            };
            match fail {
                Some((entry, err)) => {
                    finish_entry_outside_borrow(shared, entry, Some(HopEvent::Failed(err)));
                }
                None => begin_read_outside_borrow(shared, id, gen),
            }
        }
        DiskResult::WroteStaging { staging, buf, res } => {
            let next: Result<Option<(OnHopEvent, u64, Option<u64>)>, (InFlight, HopError)> = {
                let mut w = worker_cell(shared).borrow_mut();
                let Some(entry) = w.get_gen_mut(id, gen) else {
                    shared.drop_staging_off_loop(staging);
                    return;
                };
                entry.disk_in_flight = false;
                entry.read_buf = Some(buf);
                if entry.timed_out {
                    shared.drop_staging_off_loop(staging);
                    Err((w.remove_gen(id, gen).unwrap(), timeout_err()))
                } else if let Err(why) = res {
                    shared.drop_staging_off_loop(staging);
                    Err((
                        w.remove_gen(id, gen).unwrap(),
                        HopError::new(NetErrorKind::Other, why),
                    ))
                } else {
                    let (written, expected_len, report_progress) =
                        (staging.written(), entry.expected_len, entry.report_progress);
                    let mut prog = None;
                    if let DestMode::File {
                        staging: slot,
                        written: wslot,
                        last_prog_bytes,
                        last_prog_at,
                        ..
                    } = &mut entry.dest
                    {
                        *slot = Some(staging);
                        *wslot = written;
                        if report_progress
                            && (written.saturating_sub(*last_prog_bytes) >= PROGRESS_MIN_BYTES
                                || last_prog_at.elapsed() >= PROGRESS_MIN_INTERVAL)
                        {
                            *last_prog_bytes = written;
                            *last_prog_at = Instant::now();
                            prog = Some((entry.on_event.clone(), written, expected_len));
                        }
                    }
                    Ok(prog)
                }
            };
            match next {
                Err((entry, err)) => {
                    finish_entry_outside_borrow(shared, entry, Some(HopEvent::Failed(err)));
                }
                Ok(prog) => {
                    if let Some((on_event, done, total)) = prog {
                        if shared.is_live(id, gen) {
                            on_event(HopEvent::Progress {
                                upload: false,
                                bytes_done: done,
                                bytes_total: total,
                            });
                        }
                    }
                    if shared.is_live(id, gen) {
                        begin_read_outside_borrow(shared, id, gen);
                    }
                }
            }
        }
    }
}

pub(super) unsafe extern "C" fn on_send_done(
    session: *mut c_void,
    result: *mut c_void,
    user_data: *mut c_void,
) {
    let cb = unsafe { Box::from_raw(user_data.cast::<CbCtx>()) };
    let Some(shared) = cb.shared.upgrade() else {
        return;
    };
    let api = shared.api;
    let mut err: *mut GError = ptr::null_mut();
    let stream = unsafe { (api.soup_session_send_finish)(session, result, &mut err) };

    if !err.is_null() {
        let (kind, detail) = take_gerror(api, err);
        if !stream.is_null() {
            unsafe { (api.g_object_unref)(stream) };
        }
        finish_with_error(&shared, cb.id, cb.gen, kind, detail);
        return;
    }

    // Check `can_poll` per instance outside any borrow (#21).
    let stream_is_pollable = !stream.is_null()
        && unsafe {
            (api.g_type_check_instance_is_a)(stream, (api.g_pollable_input_stream_get_type)()) != 0
                && (api.g_pollable_input_stream_can_poll)(stream) != 0
        };

    let head = {
        let mut w = worker_cell(&shared).borrow_mut();
        let Some(entry) = w.get_gen_mut(cb.id, cb.gen) else {
            if !stream.is_null() {
                unsafe { (api.g_object_unref)(stream) };
            }
            return;
        };
        if entry.timed_out {
            if !stream.is_null() {
                unsafe { (api.g_object_unref)(stream) };
            }
            Err(w.remove_gen(cb.id, cb.gen).unwrap())
        } else {
            if entry.upload.is_none() {
                entry.disconnect_signals(api);
            }
            let status = unsafe { (api.soup_message_get_status)(entry.msg) } as u16;
            let mut headers = Vec::new();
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
            entry.read_buf_target = match entry.expected_len {
                Some(n) if n <= 4096 => (n as usize).max(64),
                Some(n) => (n as usize).min(STREAM_READ_BUF),
                None => INITIAL_READ_BUF,
            };
            let final_up_prog = entry.report_progress.then_some(()).and_then(|()| {
                entry.direct_upload_total.and_then(|total| {
                    (entry.direct_upload_prog_bytes < total).then(|| {
                        entry.direct_upload_prog_bytes = total;
                        total
                    })
                })
            });
            let on_event = entry.on_event.clone();
            w.reset_idle(api, cb.id, cb.gen);
            Ok((on_event, status, headers, final_up_prog))
        }
    };

    let (on_event, status, headers, final_up_prog) = match head {
        Err(entry) => {
            finish_entry_outside_borrow(&shared, entry, Some(HopEvent::Failed(timeout_err())));
            return;
        }
        Ok(v) => v,
    };

    if let Some(total) = final_up_prog {
        if shared.is_live(cb.id, cb.gen) {
            on_event(HopEvent::Progress {
                upload: true,
                bytes_done: total,
                bytes_total: Some(total),
            });
        }
    }
    if shared.is_live(cb.id, cb.gen) {
        on_event(HopEvent::Head { status, headers });
    }

    if !shared.is_live(cb.id, cb.gen) {
        if !stream.is_null() {
            unsafe { (api.g_object_unref)(stream) };
        }
        if let Some(mut e) = worker_cell(&shared).borrow_mut().remove_gen(cb.id, cb.gen) {
            e.cleanup(&shared);
        }
        return;
    }

    enum PostHead {
        Read,
        Disk(DiskJob),
        Finish(InFlight, HopEvent),
    }

    let post_head = {
        let mut w = worker_cell(&shared).borrow_mut();
        let Some(entry) = w.get_gen_mut(cb.id, cb.gen) else {
            if !stream.is_null() {
                unsafe { (api.g_object_unref)(stream) };
            }
            return;
        };
        if entry.timed_out {
            if !stream.is_null() {
                unsafe { (api.g_object_unref)(stream) };
            }
            PostHead::Finish(
                w.remove_gen(cb.id, cb.gen).unwrap(),
                HopEvent::Failed(timeout_err()),
            )
        } else if let DestMode::File { path, .. } = &entry.dest {
            if !(200..300).contains(&status) {
                if !stream.is_null() {
                    unsafe { (api.g_object_unref)(stream) };
                }
                PostHead::Finish(
                    w.remove_gen(cb.id, cb.gen).unwrap(),
                    HopEvent::FileDone { bytes_written: 0 },
                )
            } else if stream.is_null() {
                let p = path.clone();
                entry.disk_in_flight = true;
                PostHead::Disk(DiskJob::WriteEmptyFile {
                    id: cb.id,
                    gen: cb.gen,
                    path: p,
                })
            } else {
                let p = path.clone();
                entry.stream = stream;
                entry.is_pollable = stream_is_pollable;
                entry.disk_in_flight = true;
                PostHead::Disk(DiskJob::CreateStaging {
                    id: cb.id,
                    gen: cb.gen,
                    path: p,
                })
            }
        } else if stream.is_null() {
            PostHead::Finish(
                w.remove_gen(cb.id, cb.gen).unwrap(),
                HopEvent::Chunk {
                    bytes: Vec::new(),
                    done: true,
                },
            )
        } else {
            entry.stream = stream;
            entry.is_pollable = stream_is_pollable;
            PostHead::Read
        }
    };

    match post_head {
        PostHead::Read => begin_read_outside_borrow(&shared, cb.id, cb.gen),
        PostHead::Disk(job) => submit_disk_or_fail(&shared, cb.id, cb.gen, job),
        PostHead::Finish(entry, ev) => finish_entry_outside_borrow(&shared, entry, Some(ev)),
    }
}

unsafe extern "C" fn on_read_done(
    stream: *mut c_void,
    result: *mut c_void,
    user_data: *mut c_void,
) {
    let cb = unsafe { Box::from_raw(user_data.cast::<ReadCbCtx>()) };
    let Some(shared) = cb.shared.upgrade() else {
        return;
    };
    let api = shared.api;
    let mut err: *mut GError = ptr::null_mut();
    let n = unsafe { (api.g_input_stream_read_finish)(stream, result, &mut err) };

    if n < 0 || !err.is_null() {
        let (kind, detail) = take_gerror(api, err);
        finish_with_error(&shared, cb.id, cb.gen, kind, detail);
        return;
    }
    if n == 0 {
        finish_eof_outside_borrow(&shared, cb.id, cb.gen);
        return;
    }
    let Some(step) = process_read_bytes(&shared, cb.id, cb.gen, cb.buf, n as usize, false) else {
        return;
    };
    match step {
        DataStep::Continue => begin_read_outside_borrow(&shared, cb.id, cb.gen),
        DataStep::DiskWrite(job) => submit_disk_or_fail(&shared, cb.id, cb.gen, job),
        DataStep::Finish(entry, ev) => finish_entry_outside_borrow(&shared, entry, Some(ev)),
        DataStep::EmitChunk(on_event, bytes) => {
            if shared.is_live(cb.id, cb.gen) {
                on_event(HopEvent::Chunk { bytes, done: false });
            }
            drain_cmd_queue(&shared);
            if !shared.is_live(cb.id, cb.gen) {
                if let Some(mut e) = worker_cell(&shared).borrow_mut().remove_gen(cb.id, cb.gen) {
                    e.cleanup(&shared);
                }
                return;
            }
            let has_credits = worker_cell(&shared)
                .borrow()
                .inflight
                .get(&cb.id)
                .is_some_and(|e| {
                    e.gen == cb.gen
                        && matches!(e.dest, DestMode::Stream { credits, .. } if credits > 0)
                });
            if has_credits {
                begin_read_outside_borrow(&shared, cb.id, cb.gen);
            }
        }
    }
}
