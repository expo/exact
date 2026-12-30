/// The placement entries of a session or an origin view (LLP 1172.002.001). `$post` queues an
/// observation behind waiting input and runs it.
#[doc(hidden)]
#[macro_export]
macro_rules! list_entries {
    ($prefix:literal, $session:ty, |$s:ident, $record:ident, $value:ident| $post:expr) => {
        /// # Safety
        /// Call on the owning thread with a live, exclusive session of this constructor family
        /// and a readable, aligned target record outside the session's storage. Answers a
        /// list's placement request, or with sequence 0 reports a gesture's input epoch.
        #[export_name = concat!($prefix, "placed")]
        pub unsafe extern "C" fn placed(
            raw: *mut core::ffi::c_void,
            session: u64,
            publication_generation: u32,
            target: *const exact_scene::Target,
            sequence: u32,
            epoch: u32,
            run: u32,
            applied: f64,
            offset: f64,
            cancelled: bool,
        ) -> bool {
            let $s = &mut *raw.cast::<$session>();
            let ($record, $value) = exact_engine_api::placement_observation(
                session,
                publication_generation,
                *target,
                [sequence, epoch, run],
                applied,
                offset,
                cancelled,
            );
            $post
        }
        /// # Safety
        /// Session is live and exclusive. The host applies list placement requests;
        /// `pixel` is its points per physical pixel, or zero when unknown.
        #[export_name = concat!($prefix, "place_lists")]
        pub unsafe extern "C" fn place_lists(raw: *mut core::ffi::c_void, pixel: f64) {
            if let Ok(e) = (&mut *raw.cast::<$session>()).engine() {
                e.engine.set_list_placement(true, pixel);
            }
        }
        /// # Safety
        /// Supply the live, exclusive session. A list keeps its window after
        /// the host acknowledges its last placement request.
        #[export_name = concat!($prefix, "windowed_list")]
        pub unsafe extern "C" fn windowed_list(raw: *mut core::ffi::c_void, node: u32) -> bool {
            let s = &mut *raw.cast::<$session>();
            s.engine().is_ok_and(|e| e.engine.holds_window(node))
        }
        /// # Safety
        /// Supply the live, exclusive session and two writable, disjoint bounds.
        #[export_name = concat!($prefix, "list_coast")]
        pub unsafe extern "C" fn list_coast(
            raw: *mut core::ffi::c_void,
            node: u32,
            lo: *mut f64,
            hi: *mut f64,
        ) -> bool {
            let s = &mut *raw.cast::<$session>();
            let bounds = s
                .engine()
                .ok()
                .and_then(|e| e.engine.scroll_coast_interval(node));
            let Some(bounds) = bounds else {
                return false;
            };
            (*lo, *hi) = bounds;
            true
        }
        /// # Safety
        /// Supply the live, exclusive session for this constructor family
        /// and a null or writable end tolerance.
        #[cfg(exact_host_appkit)]
        #[export_name = concat!($prefix, "list_rows")]
        pub unsafe extern "C" fn list_rows(
            raw: *mut core::ffi::c_void,
            node: u32,
            end_slack: *mut f64,
        ) -> usize {
            let s = &mut *raw.cast::<$session>();
            let rows = s.engine().ok().and_then(|e| e.engine.list_rows(node));
            let rows = rows.unwrap_or_default();
            if !end_slack.is_null() {
                *end_slack = rows.end_slack;
            }
            rows.count
        }
    };
}
