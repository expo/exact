//! Persisted background HTTP transfer manager for Linux and Windows desktop hosts (LLP 1279
//! step 5b, P12).
//!
//! Stores transfer metadata atomically in `<store_dir>/exact-bg-transfers.tsv` so transfers can
//! be discovered again and resumed on a fresh app launch, and executes each transfer directly
//! over the host's own [`AsyncHttpClient`] (`libsoup-3.0` on Linux, `WinHTTP` on Windows) using
//! direct file upload/download so bytes never accumulate in memory.

use exact_service_http::{
    AsyncHttpClient, BackgroundTransferBackend, HopBody, HopDest, HopEvent, HopRequest, HopTimeout,
    HttpMethod, OnTransferUpdate, Origin, TransferDirection, TransferEventKind, TransferInfo,
    TransferSpec, TransferState, TransferUpdate,
};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use url::Url;

#[derive(Clone)]
struct Record {
    info: TransferInfo,
    method: String,
    headers: Vec<(String, String)>,
}

struct State {
    store_file: PathBuf,
    records: BTreeMap<String, Record>,
    /// Active transfer ID -> `(hop_id, client)` so `cancel()` aborts the in-flight hop.
    active: BTreeMap<String, (u64, Arc<dyn AsyncHttpClient>)>,
    listener: Option<OnTransferUpdate>,
}

/// Persisted desktop background transfer backend shared by Linux and Windows.
pub struct DesktopTransferBackend {
    state: Arc<Mutex<State>>,
    make_client: Arc<dyn Fn() -> Result<Arc<dyn AsyncHttpClient>, String> + Send + Sync>,
    next_hop_id: AtomicU64,
}

impl DesktopTransferBackend {
    /// Opens a transfer store at `store_dir`, reloading persisted records and resuming any
    /// unfinished `queued`/`running` transfers in the background.
    pub fn open(
        store_dir: PathBuf,
        make_client: Arc<dyn Fn() -> Result<Arc<dyn AsyncHttpClient>, String> + Send + Sync>,
    ) -> Result<Arc<Self>, String> {
        fs::create_dir_all(&store_dir)
            .map_err(|e| format!("create transfer store {}: {e}", store_dir.display()))?;
        let store_file = store_dir.join("exact-bg-transfers.tsv");
        let records = load_journal(&store_file);
        let to_resume: Vec<Record> = records
            .values()
            .filter(|r| matches!(r.info.state, TransferState::Queued | TransferState::Running))
            .cloned()
            .collect();
        let backend = Arc::new(Self {
            state: Arc::new(Mutex::new(State {
                store_file,
                records,
                active: BTreeMap::new(),
                listener: None,
            })),
            make_client,
            next_hop_id: AtomicU64::new(1),
        });
        for rec in to_resume {
            let _ = backend.launch_record(rec);
        }
        Ok(backend)
    }

    fn launch_record(&self, rec: Record) -> Result<(), String> {
        let client = (self.make_client)()?;
        let parsed = Url::parse(&rec.info.url).map_err(|e| format!("invalid transfer URL: {e}"))?;
        let host = parsed
            .host_str()
            .ok_or_else(|| "transfer URL has no host".to_owned())?;
        let default_port = if parsed.scheme().eq_ignore_ascii_case("https") {
            443
        } else {
            80
        };
        let port = parsed.port().unwrap_or(default_port);
        let origin = Origin::new(parsed.scheme(), host, port);
        let method = HttpMethod::parse(&rec.method)
            .ok_or_else(|| format!("invalid transfer method {}", rec.method))?;
        let hop_id = self.next_hop_id.fetch_add(1, Ordering::Relaxed);
        let (body, dest, writes) = match rec.info.direction {
            TransferDirection::Upload => (
                HopBody::File {
                    path: rec.info.file_path.clone(),
                    start: 0,
                    length: None,
                },
                HopDest::Stream,
                true,
            ),
            TransferDirection::Download => (
                HopBody::Empty,
                HopDest::File {
                    path: rec.info.file_path.clone(),
                },
                !matches!(method, HttpMethod::Get | HttpMethod::Head),
            ),
        };
        let req = HopRequest {
            url: rec.info.url.clone(),
            origin,
            method,
            headers: rec.headers.clone(),
            body,
            dest,
            timeout: HopTimeout::Idle,
            writes,
            tag: 0,
        };
        let id = rec.info.id.clone();
        {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            st.active.insert(id.clone(), (hop_id, client.clone()));
        }

        let state = self.state.clone();
        let client_ref = client.clone();
        let direction = rec.info.direction;
        let expected_total = rec.info.bytes_total;
        let status_slot = Arc::new(Mutex::new(None::<u16>));
        let last_progress = Arc::new(Mutex::new(Instant::now()));

        client.start(
            hop_id,
            req,
            Arc::new(move |ev| match ev {
                HopEvent::Head { status, headers } => {
                    *status_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(status);
                    let total = headers
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                        .and_then(|(_, v)| v.trim().parse::<u64>().ok())
                        .or(expected_total);
                    let listener = {
                        let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(r) = st.records.get_mut(&id) {
                            r.info.status = Some(status);
                            if total.is_some() {
                                r.info.bytes_total = total;
                            }
                            persist_journal(&st.store_file, &st.records);
                        }
                        st.listener.clone()
                    };
                    if let Some(cb) = listener {
                        let mut lp = last_progress.lock().unwrap_or_else(|e| e.into_inner());
                        if lp.elapsed() >= Duration::from_millis(50) {
                            *lp = Instant::now();
                            cb(TransferUpdate {
                                id: id.clone(),
                                kind: TransferEventKind::Progress,
                                bytes_done: 0,
                                bytes_total: total,
                                status: Some(status),
                                error: None,
                            });
                        }
                    }
                }
                HopEvent::Chunk { done, .. } => {
                    if !done {
                        client_ref.read_next(hop_id);
                        return;
                    }
                    if direction == TransferDirection::Upload {
                        let status = *status_slot.lock().unwrap_or_else(|e| e.into_inner());
                        finish_transfer(
                            &state,
                            &id,
                            TransferState::Completed,
                            expected_total.unwrap_or(0),
                            expected_total,
                            status,
                            None,
                        );
                    }
                }
                HopEvent::FileDone { bytes_written } => {
                    let status = *status_slot.lock().unwrap_or_else(|e| e.into_inner());
                    finish_transfer(
                        &state,
                        &id,
                        TransferState::Completed,
                        bytes_written,
                        expected_total.or(Some(bytes_written)),
                        status,
                        None,
                    );
                }
                HopEvent::Failed(err) => {
                    let status = *status_slot.lock().unwrap_or_else(|e| e.into_inner());
                    finish_transfer(
                        &state,
                        &id,
                        TransferState::Failed,
                        0,
                        expected_total,
                        status,
                        Some(err),
                    );
                }
                HopEvent::BodyWant { .. } => {}
            }),
        );
        Ok(())
    }
}

fn finish_transfer(
    state: &Mutex<State>,
    id: &str,
    final_state: TransferState,
    bytes_done: u64,
    bytes_total: Option<u64>,
    status: Option<u16>,
    error: Option<String>,
) {
    let (listener, update) = {
        let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
        st.active.remove(id);
        let Some(rec) = st.records.get_mut(id) else {
            return;
        };
        if rec.info.state == TransferState::Cancelled {
            return;
        }
        rec.info.state = final_state;
        rec.info.bytes_done = bytes_done;
        if bytes_total.is_some() {
            rec.info.bytes_total = bytes_total;
        }
        if status.is_some() {
            rec.info.status = status;
        }
        rec.info.error = error.clone();
        let done_val = rec.info.bytes_done;
        let total_val = rec.info.bytes_total;
        let status_val = rec.info.status;
        persist_journal(&st.store_file, &st.records);
        let kind = match final_state {
            TransferState::Completed => TransferEventKind::Completed,
            TransferState::Failed => TransferEventKind::Failed,
            TransferState::Cancelled => TransferEventKind::Cancelled,
            _ => TransferEventKind::Progress,
        };
        (
            st.listener.clone(),
            TransferUpdate {
                id: id.to_owned(),
                kind,
                bytes_done: done_val,
                bytes_total: total_val,
                status: status_val,
                error,
            },
        )
    };
    if let Some(cb) = listener {
        cb(update);
    }
}

impl BackgroundTransferBackend for DesktopTransferBackend {
    fn set_listener(&self, on_update: OnTransferUpdate) {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .listener = Some(on_update);
    }

    fn start(&self, spec: TransferSpec) -> Result<TransferInfo, String> {
        let total = if spec.direction == TransferDirection::Upload {
            let meta = fs::metadata(&spec.file_path)
                .map_err(|e| format!("upload file {}: {e}", spec.file_path))?;
            if !meta.is_file() {
                return Err(format!("upload path is not a file: {}", spec.file_path));
            }
            Some(meta.len())
        } else {
            None
        };
        let rec = Record {
            info: TransferInfo {
                id: spec.id.clone(),
                direction: spec.direction,
                url: spec.url,
                file_path: spec.file_path,
                state: TransferState::Running,
                bytes_done: 0,
                bytes_total: total,
                status: None,
                error: None,
            },
            method: spec.method.as_str().to_owned(),
            headers: spec.headers,
        };
        {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            st.records.insert(spec.id, rec.clone());
            persist_journal(&st.store_file, &st.records);
        }
        self.launch_record(rec.clone())?;
        Ok(rec.info)
    }

    fn list(&self) -> Result<Vec<TransferInfo>, String> {
        let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        Ok(st.records.values().map(|r| r.info.clone()).collect())
    }

    fn status(&self, id: &str) -> Result<Option<TransferInfo>, String> {
        let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        Ok(st.records.get(id).map(|r| r.info.clone()))
    }

    fn cancel(&self, id: &str) -> Result<bool, String> {
        let (cancelled_hop, listener, update) = {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let Some(rec) = st.records.get_mut(id) else {
                return Ok(false);
            };
            if matches!(
                rec.info.state,
                TransferState::Queued | TransferState::Running
            ) {
                rec.info.state = TransferState::Cancelled;
            }
            let info = rec.info.clone();
            persist_journal(&st.store_file, &st.records);
            let hop = st.active.remove(id);
            (
                hop,
                st.listener.clone(),
                TransferUpdate {
                    id: id.to_owned(),
                    kind: TransferEventKind::Cancelled,
                    bytes_done: info.bytes_done,
                    bytes_total: info.bytes_total,
                    status: info.status,
                    error: None,
                },
            )
        };
        if let Some((hop_id, client)) = cancelled_hop {
            client.cancel(hop_id);
        }
        if let Some(cb) = listener {
            cb(update);
        }
        Ok(true)
    }
}

fn hex_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for &b in s.as_bytes() {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

fn hex_decode(s: &str) -> Option<String> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let nib = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    };
    for pair in bytes.chunks_exact(2) {
        out.push((nib(pair[0])? << 4) | nib(pair[1])?);
    }
    String::from_utf8(out).ok()
}

fn persist_journal(path: &Path, records: &BTreeMap<String, Record>) {
    let mut out = String::new();
    for rec in records.values() {
        let hdrs: Vec<String> = rec
            .headers
            .iter()
            .map(|(k, v)| format!("{}={}", hex_encode(k), hex_encode(v)))
            .collect();
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            hex_encode(&rec.info.id),
            rec.info.direction.as_str(),
            hex_encode(&rec.method),
            hex_encode(&rec.info.url),
            hex_encode(&rec.info.file_path),
            rec.info.state.as_str(),
            rec.info.bytes_done,
            rec.info
                .bytes_total
                .map(|n| n.to_string())
                .unwrap_or_default(),
            rec.info.status.map(|n| n.to_string()).unwrap_or_default(),
            rec.info
                .error
                .as_deref()
                .map(hex_encode)
                .unwrap_or_default(),
            hdrs.join(","),
        ));
    }
    let tmp = path.with_extension("tsv.tmp");
    if fs::write(&tmp, out).is_ok() {
        let _ = fs::rename(&tmp, path).or_else(|_| {
            let _ = fs::remove_file(path);
            fs::rename(&tmp, path)
        });
    }
}

fn load_journal(path: &Path) -> BTreeMap<String, Record> {
    let mut map = BTreeMap::new();
    let Ok(text) = fs::read_to_string(path) else {
        return map;
    };
    for raw in text.lines() {
        let line = raw.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 10 {
            continue;
        }
        let (Some(id), Some(direction), Some(method), Some(url), Some(file_path), Some(state)) = (
            hex_decode(parts[0]),
            TransferDirection::parse(parts[1]),
            hex_decode(parts[2]),
            hex_decode(parts[3]),
            hex_decode(parts[4]),
            TransferState::parse(parts[5]),
        ) else {
            continue;
        };
        let bytes_done = parts[6].parse().unwrap_or(0);
        let bytes_total = parts[7].parse().ok();
        let status = parts[8].parse().ok();
        let error = if parts[9].is_empty() {
            None
        } else {
            hex_decode(parts[9])
        };
        let mut headers = Vec::new();
        if let Some(raw_hdrs) = parts.get(10) {
            if !raw_hdrs.is_empty() {
                for pair in raw_hdrs.split(',') {
                    if let Some((k, v)) = pair.split_once('=') {
                        if let (Some(k), Some(v)) = (hex_decode(k), hex_decode(v)) {
                            headers.push((k, v));
                        }
                    }
                }
            }
        }
        map.insert(
            id.clone(),
            Record {
                info: TransferInfo {
                    id,
                    direction,
                    url,
                    file_path,
                    state,
                    bytes_done,
                    bytes_total,
                    status,
                    error,
                },
                method,
                headers,
            },
        );
    }
    map
}
