//! Request body attachment (`HopBody::Bytes`, `HopBody::File`, `HopBody::Stream`) and response
//! destination state for Linux `libsoup-3.0` (LLP 1279 step 5b & step 5d).

use super::soup_ffi::*;
use super::soup_stream::MemUploadStream;
use super::staging::{open_upload_file, StagingFile};
use exact_service_http::{HopBody, HopError, HopRequest, NetErrorKind};
use std::{
    ffi::c_void,
    os::fd::IntoRawFd,
    ptr,
    sync::Arc,
    time::{Duration, Instant},
};

pub(super) const UPLOAD_WINDOW_BYTES: usize = 1024 * 1024;
pub(super) const UPLOAD_CHUNK_BYTES: usize = 256 * 1024;
pub(super) const PROGRESS_MIN_BYTES: u64 = 256 * 1024;
pub(super) const PROGRESS_MIN_INTERVAL: Duration = Duration::from_millis(100);

pub(super) enum DestMode {
    Stream {
        credits: u32,
        pending_eof_chunk: Option<Vec<u8>>,
        buf_cap: usize,
    },
    File {
        path: String,
        staging: Option<StagingFile>,
        last_prog_bytes: u64,
        last_prog_at: Instant,
    },
}

pub(super) struct PreparedBody {
    pub(super) upload_stream: Option<Arc<MemUploadStream>>,
    pub(super) initial_body_want: bool,
    pub(super) direct_upload_total: Option<u64>,
    pub(super) has_large_direct_body: bool,
}

unsafe extern "C" fn destroy_arc_slice(data: *mut c_void) {
    if !data.is_null() {
        drop(unsafe { Box::from_raw(data.cast::<Arc<[u8]>>()) });
    }
}

pub(super) fn attach_request_body(
    api: SoupApi,
    msg: *mut c_void,
    req: &HopRequest,
    on_upload_notify: impl Fn() -> Arc<dyn Fn() + Send + Sync>,
) -> Result<PreparedBody, HopError> {
    let mut upload_stream = None;
    let mut initial_body_want = false;
    let mut direct_upload_total = None;
    let mut has_large_direct_body = false;

    match &req.body {
        HopBody::Empty => {}
        HopBody::Bytes(bytes) if bytes.is_empty() => {}
        HopBody::Bytes(bytes) => {
            direct_upload_total = Some(bytes.len() as u64);
            has_large_direct_body = bytes.len() > 64 * 1024;
            let boxed = Box::new(bytes.clone());
            let data_ptr = boxed.as_ptr().cast();
            let data_len = boxed.len();
            let user_data = Box::into_raw(boxed).cast();
            let gbytes = unsafe {
                (api.g_bytes_new_with_free_func)(
                    data_ptr,
                    data_len,
                    Some(destroy_arc_slice),
                    user_data,
                )
            };
            unsafe {
                (api.soup_message_set_request_body_from_bytes)(msg, ptr::null(), gbytes);
                (api.g_bytes_unref)(gbytes);
            }
        }
        HopBody::File {
            path,
            start,
            length,
        } => {
            let (file, upload_len, total_len) = open_upload_file(path, *start, *length)
                .map_err(|why| HopError::new(NetErrorKind::InvalidInput, why))?;
            let upload_isize = isize::try_from(upload_len).map_err(|_| {
                HopError::new(
                    NetErrorKind::InvalidInput,
                    "upload file size exceeds platform limit",
                )
            })?;
            if upload_len > 0 {
                if *start == 0 && upload_len == total_len && !req.report_progress {
                    has_large_direct_body = upload_len > 64 * 1024;
                    let fd = file.into_raw_fd();
                    let gstream = unsafe { (api.g_unix_input_stream_new)(fd, 1) };
                    unsafe {
                        (api.soup_message_set_request_body)(
                            msg,
                            ptr::null(),
                            gstream,
                            upload_isize,
                        );
                        (api.g_object_unref)(gstream);
                    }
                } else {
                    let stream_state = MemUploadStream::new_file_range(
                        api,
                        file,
                        upload_len,
                        req.report_progress,
                        on_upload_notify(),
                    );
                    let gstream = stream_state.into_gstream(api);
                    unsafe {
                        (api.soup_message_set_request_body)(
                            msg,
                            ptr::null(),
                            gstream,
                            upload_isize,
                        );
                        (api.g_object_unref)(gstream);
                    }
                    upload_stream = Some(stream_state);
                }
            }
        }
        HopBody::Stream { length } => {
            let content_len = match length {
                None => -1isize,
                Some(n) => isize::try_from(*n).map_err(|_| {
                    HopError::new(
                        NetErrorKind::InvalidInput,
                        "upload length exceeds platform limit",
                    )
                })?,
            };
            let stream_state =
                MemUploadStream::new_stream(api, *length, req.report_progress, on_upload_notify());
            let gstream = stream_state.into_gstream(api);
            unsafe {
                (api.soup_message_set_request_body)(msg, ptr::null(), gstream, content_len);
                (api.g_object_unref)(gstream);
            }
            upload_stream = Some(stream_state);
            initial_body_want = true;
        }
    }

    Ok(PreparedBody {
        upload_stream,
        initial_body_want,
        direct_upload_total,
        has_large_direct_body,
    })
}
