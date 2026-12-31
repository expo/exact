//! Response handling (`on_send_done`, pollable non-blocking reads, non-pollable `on_read_done`)
//! and background disk completion (`handle_disk_done`) for Linux `libsoup-3.0` (B.21).

use super::soup::{
    drain_cmd_queue, finish_entry_outside_borrow, pump_upload_demand, send_msg_outside_borrow,
    worker_cell, CbCtx, GObj, InFlight, ReadCbCtx, Shared, INITIAL_READ_BUF, STREAM_READ_BUF,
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

fn finish_err(shared: &Arc<Shared>, entry: InFlight, err: HopError) {
    finish_entry_outside_borrow(shared, entry, Some(HopEvent::Failed(err)));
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
        finish_err(shared, entry, err);
    }
}

fn submit_disk_or_fail(shared: &Arc<Shared>, id: u64, gen: u64, job: DiskJob) {
    if shared.submit_disk(job).is_err() {
        if let Some(entry) = worker_cell(shared).borrow_mut().remove_gen(id, gen) {
            finish_err(
                shared,
                entry,
                HopError::new(NetErrorKind::Other, "HTTP disk worker stopped"),
            );
        }
    }
}

fn take_read_buf(entry: &mut InFlight) -> Vec<u8> {
    let mut buf = entry
        .read_buf
        .take()
        .unwrap_or_else(|| vec![0u8; entry.read_buf_target]);
    if buf.len() != entry.read_buf_target {
        buf.resize(entry.read_buf_target, 0);
    }
    buf
}

pub(super) fn begin_read_outside_borrow(shared: &Arc<Shared>, id: u64, gen: u64) {
    let is_pollable = {
        let mut w = worker_cell(shared).borrow_mut();
        let Some(e) = w.get_gen_mut(id, gen) else {
            return;
        };
        if e.read_in_flight
            || e.in_drive_read
            || e.disk_in_flight
            || e.timed_out
            || e.stream.is_null()
        {
            return;
        }
        e.is_pollable
    };
    if is_pollable {
        drive_pollable_read(shared, id, gen);
    } else {
        begin_read_async_outside_borrow(shared, id, gen);
    }
}

fn begin_read_async_outside_borrow(shared: &Arc<Shared>, id: u64, gen: u64) {
    let api = shared.api;
    let (sr, cr, buf) = {
        let mut w = worker_cell(shared).borrow_mut();
        let Some(e) = w.get_gen_mut(id, gen) else {
            return;
        };
        if e.read_in_flight || e.disk_in_flight || e.timed_out || e.stream.is_null() {
            return;
        }
        let buf = take_read_buf(e);
        e.read_in_flight = true;
        let refs = unsafe {
            (
                GObj(api, (api.g_object_ref)(e.stream)),
                GObj(api, (api.g_object_ref)(e.cancellable)),
            )
        };
        w.reset_idle(api, id, gen);
        (refs.0, refs.1, buf)
    };
    let mut boxed = Box::new(ReadCbCtx {
        shared: Arc::downgrade(shared),
        id,
        gen,
        buf,
    });
    let (ptr_b, len_b) = (boxed.buf.as_mut_ptr().cast(), boxed.buf.len());
    unsafe {
        (api.g_input_stream_read_async)(
            sr.1,
            ptr_b,
            len_b,
            G_PRIORITY_DEFAULT,
            cr.1,
            Some(on_read_done),
            Box::into_raw(boxed).cast(),
        );
    }
}

unsafe extern "C" fn destroy_cb_ctx(data: *mut c_void) {
    if !data.is_null() {
        drop(Box::from_raw(data.cast::<CbCtx>()));
    }
}

unsafe extern "C" fn on_pollable_readable(_: *mut c_void, user_data: *mut c_void) -> c_int {
    let cb = &*user_data.cast::<CbCtx>();
    let Some(shared) = cb.shared.upgrade() else {
        return 0;
    };
    drive_pollable_read(&shared, cb.id, cb.gen);
    c_int::from(
        worker_cell(&shared)
            .borrow()
            .inflight
            .get(&cb.id)
            .is_some_and(|e| e.gen == cb.gen && !e.read_src.is_null()),
    )
}

enum DataStep {
    Continue,
    EmitChunk(OnHopEvent, Vec<u8>),
    DiskWrite(DiskJob),
    Finish(InFlight, HopEvent),
}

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
    let e = w.get_gen_mut(id, gen)?;
    e.read_in_flight = false;
    if e.timed_out {
        return Some(DataStep::Finish(
            w.remove_gen(id, gen).unwrap(),
            HopEvent::Failed(timeout_err()),
        ));
    }
    e.received_bytes = e.received_bytes.saturating_add(filled as u64);
    if filled == buf.len() && e.read_buf_target < STREAM_READ_BUF {
        e.read_buf_target = (e.read_buf_target * 4).min(STREAM_READ_BUF);
    }
    let (expected_len, received_bytes) = (e.expected_len, e.received_bytes);
    if matches!(e.dest, DestMode::File { .. }) {
        e.disarm_read_src(api);
    }
    let next = match &mut e.dest {
        DestMode::File { staging, .. } => match staging.take() {
            Some(sf) => {
                e.disk_in_flight = true;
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
            e.read_buf = Some(buf);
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
                    e.pause_idle();
                    e.disarm_read_src(api);
                }
                DataStep::EmitChunk(e.on_event.clone(), bytes)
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
        let Some(e) = w.get_gen_mut(id, gen) else {
            return;
        };
        e.read_buf = Some(buf);
        if e.timed_out {
            let removed = w.remove_gen(id, gen).unwrap();
            drop(w);
            finish_err(shared, removed, timeout_err());
            return;
        }
        e.read_src.is_null().then(|| unsafe {
            (
                ctx,
                GObj(api, (api.g_object_ref)(e.stream)),
                GObj(api, (api.g_object_ref)(e.cancellable)),
            )
        })
    };
    let Some((ctx, sr, cr)) = attach else { return };
    let src = unsafe { (api.g_pollable_input_stream_create_source)(sr.1, cr.1) };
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
        )
    };
    let attached = {
        let mut w = worker_cell(shared).borrow_mut();
        w.get_gen_mut(id, gen)
            .filter(|e| e.read_src.is_null() && !e.timed_out)
            .is_some_and(|e| {
                e.read_src = src;
                unsafe { (api.g_source_attach)(src, ctx) };
                true
            })
    };
    if !attached {
        unsafe {
            (api.g_source_destroy)(src);
            (api.g_source_unref)(src);
        }
    }
}

fn emit_chunk_and_drain(
    shared: &Arc<Shared>,
    id: u64,
    gen: u64,
    on_event: OnHopEvent,
    bytes: Vec<u8>,
) -> bool {
    if shared.is_live(id, gen) {
        on_event(HopEvent::Chunk { bytes, done: false });
    }
    drain_cmd_queue(shared);
    if !shared.is_live(id, gen) {
        if let Some(mut e) = worker_cell(shared).borrow_mut().remove_gen(id, gen) {
            e.cleanup(shared);
        }
        return false;
    }
    true
}

fn drive_pollable_read(shared: &Arc<Shared>, id: u64, gen: u64) {
    {
        let mut w = worker_cell(shared).borrow_mut();
        let Some(e) = w.get_gen_mut(id, gen) else {
            return;
        };
        if e.in_drive_read {
            return;
        }
        e.in_drive_read = true;
    }
    drive_pollable_read_inner(shared, id, gen);
    if let Some(e) = worker_cell(shared).borrow_mut().get_gen_mut(id, gen) {
        e.in_drive_read = false;
    }
}

fn drive_pollable_read_inner(shared: &Arc<Shared>, id: u64, gen: u64) {
    let api = shared.api;
    let mut chunks = 0usize;
    loop {
        let (sr, cr, mut buf) = {
            let mut w = worker_cell(shared).borrow_mut();
            let Some(e) = w.get_gen_mut(id, gen) else {
                return;
            };
            if e.timed_out {
                let removed = w.remove_gen(id, gen).unwrap();
                drop(w);
                finish_err(shared, removed, timeout_err());
                return;
            }
            if e.disk_in_flight
                || e.stream.is_null()
                || matches!(e.dest, DestMode::Stream { credits: 0, .. })
            {
                e.disarm_read_src(api);
                return;
            }
            let buf = take_read_buf(e);
            unsafe {
                (
                    GObj(api, (api.g_object_ref)(e.stream)),
                    GObj(api, (api.g_object_ref)(e.cancellable)),
                    buf,
                )
            }
        };

        let (mut filled, mut hit_eof, mut hit_wb, mut io_err) = (0usize, false, false, None);
        while filled < buf.len() {
            let mut err = ptr::null_mut();
            let n = unsafe {
                (api.g_pollable_input_stream_read_nonblocking)(
                    sr.1,
                    buf.as_mut_ptr().add(filled).cast(),
                    buf.len() - filled,
                    cr.1,
                    &mut err,
                )
            };
            if n > 0 {
                filled += n as usize;
            } else if n == 0 {
                hit_eof = true;
                break;
            } else if !err.is_null() && unsafe { (*err).code } == G_IO_ERROR_WOULD_BLOCK {
                unsafe { (api.g_error_free)(err) };
                hit_wb = true;
                break;
            } else {
                io_err = Some(take_gerror(api, err));
                break;
            }
        }
        drop((sr, cr));

        if let Some((kind, detail)) = io_err {
            return finish_with_error(shared, id, gen, kind, detail);
        }
        if filled == 0 && hit_wb {
            return attach_pollable_watch_outside_borrow(shared, id, gen, buf);
        }
        if filled == 0 && hit_eof {
            return finish_eof_outside_borrow(shared, id, gen);
        }
        let Some(step) = process_read_bytes(shared, id, gen, buf, filled, hit_eof) else {
            return;
        };
        match step {
            DataStep::Continue => continue,
            DataStep::Finish(e, ev) => return finish_entry_outside_borrow(shared, e, Some(ev)),
            DataStep::DiskWrite(job) => return submit_disk_or_fail(shared, id, gen, job),
            DataStep::EmitChunk(on_event, bytes) => {
                if !emit_chunk_and_drain(shared, id, gen, on_event, bytes) {
                    return;
                }
                chunks += 1;
                if chunks >= MAX_READ_BURST_CHUNKS {
                    let mut w = worker_cell(shared).borrow_mut();
                    if let Some(e) = w.get_gen_mut(id, gen) {
                        e.disarm_read_src(api);
                        if matches!(e.dest, DestMode::Stream { credits, .. } if credits > 0) {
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
    let step = {
        let mut w = worker_cell(shared).borrow_mut();
        let Some(e) = w.get_gen_mut(id, gen) else {
            return;
        };
        e.read_in_flight = false;
        e.disarm_read_src(shared.api);
        if e.timed_out {
            Err((
                w.remove_gen(id, gen).unwrap(),
                HopEvent::Failed(timeout_err()),
            ))
        } else if e.expected_len.is_some_and(|exp| exp != e.received_bytes) {
            let err = HopError::new(
                NetErrorKind::NoConnection,
                "Connection terminated unexpectedly",
            );
            Err((w.remove_gen(id, gen).unwrap(), HopEvent::Failed(err)))
        } else {
            match &mut e.dest {
                DestMode::Stream {
                    pending_eof_chunk, ..
                } => {
                    let bytes = pending_eof_chunk.take().unwrap_or_default();
                    Err((
                        w.remove_gen(id, gen).unwrap(),
                        HopEvent::Chunk { bytes, done: true },
                    ))
                }
                DestMode::File { staging, .. } => match staging.take() {
                    Some(sf) => {
                        e.disk_in_flight = true;
                        Ok(DiskJob::CommitStaging {
                            id,
                            gen,
                            staging: sf,
                        })
                    }
                    None => Err((
                        w.remove_gen(id, gen).unwrap(),
                        HopEvent::FileDone { bytes_written: 0 },
                    )),
                },
            }
        }
    };
    match step {
        Ok(job) => submit_disk_or_fail(shared, id, gen, job),
        Err((e, ev)) => finish_entry_outside_borrow(shared, e, Some(ev)),
    }
}

pub(super) fn handle_disk_done(shared: &Arc<Shared>, id: u64, gen: u64, res: DiskResult) {
    let api = shared.api;
    match res {
        DiskResult::OpenedUpload(open_res) => {
            let next = {
                let mut w = worker_cell(shared).borrow_mut();
                let Some(e) = w.get_gen_mut(id, gen) else {
                    if let Ok((f, _, _)) = open_res {
                        shared.drop_file_off_loop(f);
                    }
                    return;
                };
                e.disk_in_flight = false;
                let attached = if e.timed_out {
                    if let Ok((f, _, _)) = open_res {
                        shared.drop_file_off_loop(f);
                    }
                    Err(timeout_err())
                } else {
                    open_res
                        .map_err(|why| HopError::new(NetErrorKind::InvalidInput, why))
                        .and_then(|(f, len, _)| {
                            attach_opened_file_body(
                                api,
                                e.msg,
                                f,
                                len,
                                e.report_progress,
                                shared.make_upload_drain_notifier(id, gen),
                            )
                        })
                };
                match attached {
                    Err(err) => Err((w.remove_gen(id, gen).unwrap(), err)),
                    Ok(upload) => {
                        let pump = upload.is_some();
                        e.upload = upload;
                        e.send_started = true;
                        e.connect_signals(shared);
                        let refs = unsafe {
                            (
                                (api.g_object_ref)(e.msg),
                                (api.g_object_ref)(e.cancellable),
                                pump,
                            )
                        };
                        w.reset_idle(api, id, gen);
                        Ok(refs)
                    }
                }
            };
            match next {
                Err((e, err)) => finish_err(shared, e, err),
                Ok((mr, cr, pump)) => {
                    send_msg_outside_borrow(shared, id, gen, mr, cr);
                    if pump {
                        pump_upload_demand(shared, id, gen);
                    }
                }
            }
        }
        DiskResult::ReadUpload { file, buf, res } => {
            let (fail, cancel_ref) = {
                let mut w = worker_cell(shared).borrow_mut();
                let Some(e) = w.get_gen_mut(id, gen) else {
                    shared.drop_file_off_loop(file);
                    return;
                };
                if e.timed_out {
                    shared.drop_file_off_loop(file);
                    let rem = w.remove_gen(id, gen).unwrap();
                    let cr = GObj(api, unsafe { (api.g_object_ref)(rem.cancellable) });
                    (Some((rem, timeout_err())), Some(cr))
                } else if let Some(UploadState::FileRange {
                    mem,
                    file: slot,
                    disk_read_in_flight,
                    remaining,
                    buf: spare,
                }) = e.upload.as_mut()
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
                            *spare = buf;
                            w.reset_idle(api, id, gen);
                            (None, None)
                        }
                        Err(why) => {
                            shared.drop_file_off_loop(file);
                            mem.mark_cancelled();
                            let rem = w.remove_gen(id, gen).unwrap();
                            let cr = GObj(api, unsafe { (api.g_object_ref)(rem.cancellable) });
                            (
                                Some((rem, HopError::new(NetErrorKind::Other, why))),
                                Some(cr),
                            )
                        }
                    }
                } else {
                    shared.drop_file_off_loop(file);
                    (None, None)
                }
            };
            if let Some(cr) = cancel_ref {
                unsafe { (api.g_cancellable_cancel)(cr.1) };
            }
            match fail {
                Some((e, err)) => finish_err(shared, e, err),
                None => pump_upload_demand(shared, id, gen),
            }
        }
        DiskResult::FileCommitted(res) => {
            let Some((e, prog, ev)) =
                worker_cell(shared)
                    .borrow_mut()
                    .remove_gen(id, gen)
                    .map(|e| {
                        if e.timed_out {
                            (e, None, HopEvent::Failed(timeout_err()))
                        } else {
                            match res {
                                Ok(n) => {
                                    let p = (n > 0 && e.report_progress)
                                        .then_some((n, e.expected_len.or(Some(n))));
                                    (e, p, HopEvent::FileDone { bytes_written: n })
                                }
                                Err(why) => (
                                    e,
                                    None,
                                    HopEvent::Failed(HopError::new(NetErrorKind::Other, why)),
                                ),
                            }
                        }
                    })
            else {
                return;
            };
            if let Some((bytes_done, bytes_total)) = prog {
                if shared.is_live(id, gen) {
                    (e.on_event)(HopEvent::Progress {
                        upload: false,
                        bytes_done,
                        bytes_total,
                    });
                }
            }
            finish_entry_outside_borrow(shared, e, Some(ev));
        }
        DiskResult::CreatedStaging(res) => {
            let fail = {
                let mut w = worker_cell(shared).borrow_mut();
                let Some(e) = w.get_gen_mut(id, gen) else {
                    if let Ok(sf) = res {
                        shared.drop_staging_off_loop(sf);
                    }
                    return;
                };
                e.disk_in_flight = false;
                match (e.timed_out, res) {
                    (true, Ok(sf)) => {
                        shared.drop_staging_off_loop(sf);
                        Some((w.remove_gen(id, gen).unwrap(), timeout_err()))
                    }
                    (true, Err(_)) => Some((w.remove_gen(id, gen).unwrap(), timeout_err())),
                    (false, Ok(sf)) => {
                        if let DestMode::File { staging, .. } = &mut e.dest {
                            *staging = Some(sf);
                        }
                        None
                    }
                    (false, Err(why)) => Some((
                        w.remove_gen(id, gen).unwrap(),
                        HopError::new(NetErrorKind::Other, why),
                    )),
                }
            };
            match fail {
                Some((e, err)) => finish_err(shared, e, err),
                None => begin_read_outside_borrow(shared, id, gen),
            }
        }
        DiskResult::WroteStaging { staging, buf, res } => {
            let next = {
                let mut w = worker_cell(shared).borrow_mut();
                let Some(e) = w.get_gen_mut(id, gen) else {
                    shared.drop_staging_off_loop(staging);
                    return;
                };
                e.disk_in_flight = false;
                e.read_buf = Some(buf);
                if e.timed_out {
                    shared.drop_staging_off_loop(staging);
                    Err((w.remove_gen(id, gen).unwrap(), timeout_err()))
                } else if let Err(why) = res {
                    shared.drop_staging_off_loop(staging);
                    Err((
                        w.remove_gen(id, gen).unwrap(),
                        HopError::new(NetErrorKind::Other, why),
                    ))
                } else {
                    let (written, expected, rp) =
                        (staging.written(), e.expected_len, e.report_progress);
                    let mut prog = None;
                    if let DestMode::File {
                        staging: slot,
                        written: wslot,
                        last_prog_bytes,
                        last_prog_at,
                        ..
                    } = &mut e.dest
                    {
                        *slot = Some(staging);
                        *wslot = written;
                        if rp
                            && (written.saturating_sub(*last_prog_bytes) >= PROGRESS_MIN_BYTES
                                || last_prog_at.elapsed() >= PROGRESS_MIN_INTERVAL)
                        {
                            *last_prog_bytes = written;
                            *last_prog_at = Instant::now();
                            prog = Some((e.on_event.clone(), written, expected));
                        }
                    }
                    Ok(prog)
                }
            };
            match next {
                Err((e, err)) => finish_err(shared, e, err),
                Ok(prog) => {
                    if let Some((on_event, bytes_done, bytes_total)) = prog {
                        if shared.is_live(id, gen) {
                            on_event(HopEvent::Progress {
                                upload: false,
                                bytes_done,
                                bytes_total,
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
    let cb = Box::from_raw(user_data.cast::<CbCtx>());
    let Some(shared) = cb.shared.upgrade() else {
        return;
    };
    let api = shared.api;
    let mut err = ptr::null_mut();
    let stream = GObj(
        api,
        (api.soup_session_send_finish)(session, result, &mut err),
    );
    if !err.is_null() {
        let (kind, detail) = take_gerror(api, err);
        return finish_with_error(&shared, cb.id, cb.gen, kind, detail);
    }
    let is_pollable = !stream.1.is_null()
        && (api.g_type_check_instance_is_a)(stream.1, (api.g_pollable_input_stream_get_type)())
            != 0
        && (api.g_pollable_input_stream_can_poll)(stream.1) != 0;

    let head = {
        let mut w = worker_cell(&shared).borrow_mut();
        let Some(e) = w.get_gen_mut(cb.id, cb.gen) else {
            return;
        };
        if e.timed_out {
            Err(w.remove_gen(cb.id, cb.gen).unwrap())
        } else {
            if e.upload.is_none() {
                e.disconnect_signals(api);
            }
            let status = (api.soup_message_get_status)(e.msg) as u16;
            let mut headers = Vec::new();
            let rh = (api.soup_message_get_response_headers)(e.msg);
            if !rh.is_null() {
                (api.soup_message_headers_foreach)(rh, collect_header, (&raw mut headers).cast());
            }
            e.expected_len = (!e.head)
                .then(|| declared_length(status, &headers))
                .flatten();
            e.read_buf_target = match e.expected_len {
                Some(n) if n <= 4096 => (n as usize).max(64),
                Some(n) => (n as usize).min(STREAM_READ_BUF),
                None => INITIAL_READ_BUF,
            };
            let final_up = e
                .report_progress
                .then_some(e.direct_upload_total)
                .flatten()
                .filter(|&tot| e.direct_upload_prog_bytes < tot)
                .inspect(|&tot| e.direct_upload_prog_bytes = tot);
            let on_event = e.on_event.clone();
            w.reset_idle(api, cb.id, cb.gen);
            Ok((on_event, status, headers, final_up))
        }
    };
    let (on_event, status, headers, final_up) = match head {
        Err(e) => return finish_err(&shared, e, timeout_err()),
        Ok(v) => v,
    };
    if let Some(total) = final_up {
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
    let post = {
        let mut w = worker_cell(&shared).borrow_mut();
        let Some(e) = w.get_gen_mut(cb.id, cb.gen) else {
            return;
        };
        if e.timed_out {
            PostHead::Finish(
                w.remove_gen(cb.id, cb.gen).unwrap(),
                HopEvent::Failed(timeout_err()),
            )
        } else if let DestMode::File { path, .. } = &e.dest {
            if !(200..300).contains(&status) {
                PostHead::Finish(
                    w.remove_gen(cb.id, cb.gen).unwrap(),
                    HopEvent::FileDone { bytes_written: 0 },
                )
            } else if stream.1.is_null() {
                let p = path.clone();
                e.disk_in_flight = true;
                PostHead::Disk(DiskJob::WriteEmptyFile {
                    id: cb.id,
                    gen: cb.gen,
                    path: p,
                })
            } else {
                let p = path.clone();
                e.stream = stream.into_raw();
                e.is_pollable = is_pollable;
                e.disk_in_flight = true;
                PostHead::Disk(DiskJob::CreateStaging {
                    id: cb.id,
                    gen: cb.gen,
                    path: p,
                })
            }
        } else if stream.1.is_null() {
            PostHead::Finish(
                w.remove_gen(cb.id, cb.gen).unwrap(),
                HopEvent::Chunk {
                    bytes: Vec::new(),
                    done: true,
                },
            )
        } else {
            e.stream = stream.into_raw();
            e.is_pollable = is_pollable;
            PostHead::Read
        }
    };
    match post {
        PostHead::Read => begin_read_outside_borrow(&shared, cb.id, cb.gen),
        PostHead::Disk(job) => submit_disk_or_fail(&shared, cb.id, cb.gen, job),
        PostHead::Finish(e, ev) => finish_entry_outside_borrow(&shared, e, Some(ev)),
    }
}

unsafe extern "C" fn on_read_done(
    stream: *mut c_void,
    result: *mut c_void,
    user_data: *mut c_void,
) {
    let cb = Box::from_raw(user_data.cast::<ReadCbCtx>());
    let Some(shared) = cb.shared.upgrade() else {
        return;
    };
    let mut err = ptr::null_mut();
    let n = (shared.api.g_input_stream_read_finish)(stream, result, &mut err);
    if n < 0 || !err.is_null() {
        let (kind, detail) = take_gerror(shared.api, err);
        return finish_with_error(&shared, cb.id, cb.gen, kind, detail);
    }
    if n == 0 {
        return finish_eof_outside_borrow(&shared, cb.id, cb.gen);
    }
    let Some(step) = process_read_bytes(&shared, cb.id, cb.gen, cb.buf, n as usize, false) else {
        return;
    };
    match step {
        DataStep::Continue => begin_read_outside_borrow(&shared, cb.id, cb.gen),
        DataStep::DiskWrite(job) => submit_disk_or_fail(&shared, cb.id, cb.gen, job),
        DataStep::Finish(e, ev) => finish_entry_outside_borrow(&shared, e, Some(ev)),
        DataStep::EmitChunk(on_event, bytes) => {
            if !emit_chunk_and_drain(&shared, cb.id, cb.gen, on_event, bytes) {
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
