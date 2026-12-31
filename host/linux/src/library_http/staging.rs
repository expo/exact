//! Shared file-staging, upload-slice, and response-length helpers for Linux (`libsoup-3.0`) and
//! Windows (`WinHTTP`) streaming HTTP clients (LLP 1279 step 5b).

use std::{
    fs::{self, File},
    io::{Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

/// Staged file writer for [`exact_service_http::HopDest::File`]. Writes into a sibling temp file
/// and atomically publishes at `final_path` on EOF; cleans up the temp file on drop if uncommitted.
pub struct StagingFile {
    tmp_path: PathBuf,
    final_path: PathBuf,
    file: Option<File>,
    written: u64,
}

impl StagingFile {
    pub fn create(final_path: &str, id: u64) -> Result<Self, String> {
        let dest = PathBuf::from(final_path);
        if let Some(parent) = dest.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("create directory {}: {e}", parent.display()))?;
            }
        }
        let pid = std::process::id();
        let tmp_path = PathBuf::from(format!("{final_path}.exact-part-{pid}-{id}"));
        let file = File::create(&tmp_path)
            .map_err(|e| format!("create staging file {}: {e}", tmp_path.display()))?;
        Ok(Self {
            tmp_path,
            final_path: dest,
            file: Some(file),
            written: 0,
        })
    }

    pub fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), String> {
        if bytes.is_empty() {
            return Ok(());
        }
        let Some(file) = self.file.as_mut() else {
            return Err("staging file already closed".into());
        };
        file.write_all(bytes)
            .map_err(|e| format!("write staging file {}: {e}", self.tmp_path.display()))?;
        self.written = self.written.saturating_add(bytes.len() as u64);
        Ok(())
    }

    pub fn commit(mut self) -> Result<u64, String> {
        if let Some(mut file) = self.file.take() {
            file.flush()
                .map_err(|e| format!("flush staging file {}: {e}", self.tmp_path.display()))?;
        }
        let res = fs::rename(&self.tmp_path, &self.final_path).or_else(|_| {
            // Windows `MoveFile` fails when destination exists; replace after removing existing.
            let _ = fs::remove_file(&self.final_path);
            fs::rename(&self.tmp_path, &self.final_path)
        });
        match res {
            Ok(()) => {
                self.tmp_path = PathBuf::new();
                Ok(self.written)
            }
            Err(e) => Err(format!(
                "publish downloaded file {}: {e}",
                self.final_path.display()
            )),
        }
    }
}

impl Drop for StagingFile {
    fn drop(&mut self) {
        self.file = None;
        if !self.tmp_path.as_os_str().is_empty() {
            let _ = fs::remove_file(&self.tmp_path);
        }
    }
}

/// Writes an empty file atomically at `final_path` for 2xx zero-length `HopDest::File` responses.
pub fn write_empty_file(final_path: &str, id: u64) -> Result<u64, String> {
    StagingFile::create(final_path, id)?.commit()
}

/// Opens `path` for upload starting at `start`, returning `(file, upload_len, total_file_len)`
/// positioned at `start`.
pub fn open_upload_file(
    path: &str,
    start: u64,
    length: Option<u64>,
) -> Result<(File, u64, u64), String> {
    let mut file =
        File::open(Path::new(path)).map_err(|e| format!("open upload file {path}: {e}"))?;
    let meta = file
        .metadata()
        .map_err(|e| format!("stat upload file {path}: {e}"))?;
    if !meta.is_file() {
        return Err(format!("upload path is not a regular file: {path}"));
    }
    let file_len = meta.len();
    if start > file_len {
        return Err(format!(
            "upload byte range start ({start}) exceeds file size ({file_len})"
        ));
    }
    let avail = file_len - start;
    let upload_len = match length {
        Some(n) => {
            if n > avail {
                return Err(format!(
                    "upload byte range length ({n}) exceeds remaining file bytes ({avail})"
                ));
            }
            n
        }
        None => avail,
    };
    if start > 0 {
        file.seek(SeekFrom::Start(start))
            .map_err(|e| format!("seek upload file {path}: {e}"))?;
    }
    Ok((file, upload_len, file_len))
}

/// Declared uncompressed `Content-Length` if the response body must match it exactly.
pub fn declared_length(status: u16, headers: &[(String, String)]) -> Option<u64> {
    let value = |name: &str| {
        headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    };
    if status == 204 || status == 304 || value("transfer-encoding").is_some() {
        return None;
    }
    match value("content-encoding") {
        Some(coding) if !coding.eq_ignore_ascii_case("identity") => None,
        _ => value("content-length")?.trim().parse().ok(),
    }
}
