//! Per-client background disk I/O worker for Linux `libsoup-3.0` HTTP (LLP 1279 step 5d B.21,
//! finding #18).
//!
//! Offloads blocking file operations (`open_upload_file`, `read_upload_exact`, `write_empty_file`,
//! `StagingFile::create`/`write_chunk`/`commit`, and temp-file cleanup) off the single `GMainLoop`
//! thread so slow disks or `fsync` never stall sibling HTTP requests, cancellations, or timeouts.

use super::staging::{open_upload_file, read_upload_exact, write_empty_file, StagingFile};
#[cfg(test)]
use std::time::Duration;
use std::{
    fs::File,
    sync::{mpsc, Mutex},
    thread::{self, JoinHandle},
};

pub(super) enum DiskJob {
    OpenUpload {
        id: u64,
        gen: u64,
        path: String,
        start: u64,
        length: Option<u64>,
    },
    ReadUpload {
        id: u64,
        gen: u64,
        file: File,
        remaining: u64,
        buf: Vec<u8>,
    },
    WriteEmptyFile {
        id: u64,
        gen: u64,
        path: String,
    },
    CreateStaging {
        id: u64,
        gen: u64,
        path: String,
    },
    WriteStaging {
        id: u64,
        gen: u64,
        staging: StagingFile,
        buf: Vec<u8>,
        len: usize,
    },
    CommitStaging {
        id: u64,
        gen: u64,
        staging: StagingFile,
    },
    DropStaging(StagingFile),
    DropFile(File),
}

pub(super) enum DiskResult {
    OpenedUpload(Result<(File, u64, u64), String>),
    ReadUpload {
        file: File,
        buf: Vec<u8>,
        res: Result<usize, String>,
    },
    WroteEmptyFile(Result<u64, String>),
    CreatedStaging(Result<StagingFile, String>),
    WroteStaging {
        staging: StagingFile,
        buf: Vec<u8>,
        res: Result<(), String>,
    },
    CommittedStaging(Result<u64, String>),
}

type OnDiskDone = Box<dyn Fn(u64, u64, DiskResult) + Send + Sync>;

struct Inner {
    tx: Option<mpsc::Sender<DiskJob>>,
    handle: Option<JoinHandle<()>>,
}

/// Lazily spawned per-`SoupClient` background disk I/O worker (P12: no process-wide state).
pub(super) struct DiskWorker {
    inner: Mutex<Inner>,
    #[cfg(test)]
    test_delay: Duration,
}

impl DiskWorker {
    pub(super) fn new(#[cfg(test)] test_delay: Duration) -> Self {
        Self {
            inner: Mutex::new(Inner {
                tx: None,
                handle: None,
            }),
            #[cfg(test)]
            test_delay,
        }
    }

    /// Submits a blocking disk job, lazily starting the `"exact-soup-io"` thread on first use.
    pub(super) fn submit(
        &self,
        job: DiskJob,
        on_done: impl Fn() -> OnDiskDone,
    ) -> Result<(), DiskJob> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner.tx.is_none() {
            let (tx, rx) = mpsc::channel::<DiskJob>();
            let deliver = on_done();
            #[cfg(test)]
            let delay = self.test_delay;
            let handle =
                match thread::Builder::new()
                    .name("exact-soup-io".into())
                    .spawn(move || {
                        while let Ok(job) = rx.recv() {
                            run_job(
                                job,
                                &deliver,
                                #[cfg(test)]
                                delay,
                            );
                        }
                    }) {
                    Ok(h) => h,
                    Err(_) => return Err(job),
                };
            inner.tx = Some(tx);
            inner.handle = Some(handle);
        }
        let Some(tx) = inner.tx.as_ref() else {
            return Err(job);
        };
        tx.send(job).map_err(|e| e.0)
    }

    /// Closes the channel and joins the disk worker thread if it was started.
    pub(super) fn shutdown(&self) {
        let handle = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.tx = None;
            inner.handle.take()
        };
        if let Some(h) = handle {
            if h.thread().id() != thread::current().id() {
                let _ = h.join();
            }
        }
    }
}

impl Drop for DiskWorker {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn run_job(job: DiskJob, deliver: &OnDiskDone, #[cfg(test)] delay: Duration) {
    #[cfg(test)]
    let sleep_if = || {
        if !delay.is_zero() {
            thread::sleep(delay);
        }
    };
    match job {
        DiskJob::OpenUpload {
            id,
            gen,
            path,
            start,
            length,
        } => {
            #[cfg(test)]
            sleep_if();
            let res = open_upload_file(&path, start, length);
            deliver(id, gen, DiskResult::OpenedUpload(res));
        }
        DiskJob::ReadUpload {
            id,
            gen,
            mut file,
            remaining,
            mut buf,
        } => {
            #[cfg(test)]
            sleep_if();
            let res = read_upload_exact(&mut file, &mut buf, remaining);
            deliver(id, gen, DiskResult::ReadUpload { file, buf, res });
        }
        DiskJob::WriteEmptyFile { id, gen, path } => {
            #[cfg(test)]
            sleep_if();
            let res = write_empty_file(&path, id);
            deliver(id, gen, DiskResult::WroteEmptyFile(res));
        }
        DiskJob::CreateStaging { id, gen, path } => {
            let res = StagingFile::create(&path, id);
            deliver(id, gen, DiskResult::CreatedStaging(res));
        }
        DiskJob::WriteStaging {
            id,
            gen,
            mut staging,
            buf,
            len,
        } => {
            let res = staging.write_chunk(&buf[..len]);
            deliver(id, gen, DiskResult::WroteStaging { staging, buf, res });
        }
        DiskJob::CommitStaging { id, gen, staging } => {
            #[cfg(test)]
            sleep_if();
            let res = staging.commit();
            deliver(id, gen, DiskResult::CommittedStaging(res));
        }
        DiskJob::DropStaging(staging) => drop(staging),
        DiskJob::DropFile(file) => drop(file),
    }
}
