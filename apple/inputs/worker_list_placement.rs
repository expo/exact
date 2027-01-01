//! The AppKit worker reads and answers list placement requests (LLP 1172.002.001).
use super::*;
#[cfg(exact_list_text)]
use std::sync::mpsc::SyncSender;

worker_ffi! {
    /// # Safety
    /// Supply the live worker session for the presenting window and a null
    /// or writable end tolerance.
    unsafe fn exact_worker_list_rows(&s, node: u32, end_slack: *mut f64) -> usize {
        let rows =
            s.frame_value(|frame| lookup(&frame.list_rows, node).copied().unwrap_or_default());
        if !end_slack.is_null() {
            *end_slack = rows.end_slack;
        }
        rows.count
    }

    /// # Safety
    /// The main thread owns the live session. Pass points per display pixel or zero if unknown.
    #[cfg(exact_native)]
    unsafe fn exact_worker_place_lists(&mut session, pixel: f64) -> bool {
        session.post_required("list placement", |worker| worker.place_lists(pixel))
    }

    /// # Safety
    /// The main thread owns the live session and supplies a readable target.
    /// Sequence zero reports a gesture epoch (LLP 1172.002.001 D2, D3).
    /// On a full queue the worker wakes the host to retry, even after a quiet turn.
    #[cfg(exact_native)]
    unsafe fn exact_worker_placed(
        &mut s,
        session: u64,
        publication_generation: u32,
        target: *const Target,
        sequence: u32,
        epoch: u32,
        run: u32,
        applied: f64,
        offset: f64,
        cancelled: bool,
    ) -> bool {
        let (record, value) = exact_engine_api::placement_observation(
            session,
            publication_generation,
            *target,
            [sequence, epoch, run],
            applied,
            offset,
            cancelled,
        );
        s.post_window("placement answer", (0, 0), |worker| {
            worker.post_scroll_or_wake(Event::Observed { record, value })
        }) == 1
    }
}

/// A question about the rows of a list that is selected as one text (LLP 1252.000 D4).
#[cfg(exact_list_text)]
pub(in super::super) enum RowSignal {
    Hold(u32),
    Words(u32, core::ops::Range<usize>, SyncSender<Vec<RowWords>>),
}

/// A row, the `white-space` of a paragraph in it, and its words.
#[cfg(exact_list_text)]
type RowWords = (usize, u32, String);

/// How many holds main asked for, the last one that the engine took, and the last one whose rows
/// changed.
#[cfg(exact_list_text)]
#[derive(Default)]
pub(super) struct Holds {
    asked: u64,
    taken: u64,
    lost: u64,
}

#[cfg(exact_list_text)]
impl WorkerCore {
    pub(in super::super) fn answer_rows(&mut self, signal: RowSignal) -> Verdict {
        let engine = &mut self.loaded.engine;
        match signal {
            RowSignal::Hold(list) => {
                engine.hold_rows((list != 0).then_some(list));
                self.meta.0.lock().unwrap().appkit.holds.taken += 1;
            }
            RowSignal::Words(list, rows, answer) => {
                let mut found = Vec::new();
                let whole = engine.row_words(list, rows, &mut |row, words| {
                    found.extend(
                        words
                            .into_iter()
                            .map(|w| (row, w.white_space as u32, w.text)),
                    );
                });
                // Without an answer the host learns that a row cannot be read.
                if whole {
                    let _ = answer.send(found);
                }
            }
        }
        Verdict::Accepted
    }

    pub(super) fn check_rows(&mut self) {
        if self.loaded.engine.holds_rows() == Some(false) {
            self.loaded.engine.hold_rows(None);
            let holds = &mut self.meta.0.lock().unwrap().appkit.holds;
            holds.lost = holds.taken;
        }
    }
}

#[cfg(exact_list_text)]
worker_ffi! {
    /// # Safety
    /// Supply the live worker session. One more than the place of a row, or zero.
    unsafe fn exact_worker_row_place(&s, row: u32) -> usize {
        s.frame_value(|frame| lookup(&frame.row_places, row).map_or(0, |place| place + 1))
    }

    /// # Safety
    /// Supply the live worker session. `found` gets `context` and each paragraph: its row, its
    /// `white-space` and its UTF-8 bytes, which it copies. Main waits for the engine, which never
    /// waits for main.
    unsafe fn exact_worker_row_words(
        &s,
        list: u32,
        first: usize,
        end: usize,
        context: *mut c_void,
        found: unsafe extern "C" fn(*mut c_void, usize, u32, *const u8, usize),
    ) -> bool {
        let (answer, words) = std::sync::mpsc::sync_channel(1);
        let asked = s.queue_signal(WorkerSignal::Rows(RowSignal::Words(list, first..end, answer)));
        let limit = std::time::Duration::from_secs(10);
        let Some(words) = asked.ok().and_then(|_| words.recv_timeout(limit).ok()) else {
            return false;
        };
        for (row, white_space, text) in words {
            found(context, row, white_space, text.as_ptr(), text.len());
        }
        true
    }

    /// # Safety
    /// Supply the live worker session. Watches the rows of a list, or none for zero.
    unsafe fn exact_worker_hold_rows(&s, list: u32) {
        if s.queue_signal(WorkerSignal::Rows(RowSignal::Hold(list))).is_ok() {
            s.meta.0.lock().unwrap().appkit.holds.asked += 1;
        }
    }

    /// # Safety
    /// Supply the live worker session. Whether each held row still has its item, as far as the
    /// engine has told.
    unsafe fn exact_worker_holds_rows(&s) -> bool {
        let holds = &s.meta.0.lock().unwrap().appkit.holds;
        holds.lost < holds.asked
    }
}
