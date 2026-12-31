//! Hostless `exact test` Step 5b transports for compiled app code (LLP 1279 step 5b, P12):
//! - Streaming [`TestClient`] (`AsyncHttpClient`) supporting pull-based chunked replies
//!   (`answer fetch ... parts [...]`), slow-reader backpressure, streaming request bodies, and
//!   direct file uploads/downloads.
//! - Persisted [`TestTransferBackend`] (`BackgroundTransferBackend`) surviving `reload` inside
//!   the test's isolated directory while running over `TestClient` / `answer fetch`.
//! - Credit-gated [`TestWsClient`] (`AsyncWebSocketClient`) reusing `faults.lock().servers`
//!   (`answer socket` / `expect sent`) with slow-reader backpressure.

use crate::scripts::sockets::Schedule;
use crate::test_faults::Faults;
use contract_syntax::StreamEvent;
use exact_engine_api::Reply;
use exact_js_ibex::actor::sockets::SocketMessage;
use exact_library_session::abi;
use exact_library_session::network::MakeClient;
use exact_service_http::{
    AsyncHttpClient, BackgroundTransferBackend, HopBody, HopDest, HopEvent, HopRequest, HopTimeout,
    HttpMethod, OnHopEvent, OnTransferUpdate, Origin, TransferDirection, TransferEventKind,
    TransferInfo, TransferSpec, TransferState, TransferUpdate,
};
use exact_service_sockets::{
    AsyncWebSocketClient, OnWsEvent, SocketOpenRequest, WsEvent, WsFrame, WsMessageKind, WsOpened,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex,
};

pub(crate) struct PendingHop {
    pub hop_id: u64,
    pub req: HopRequest,
    pub body_bytes: Vec<u8>,
}

struct LiveHop {
    on_event: OnHopEvent,
    dest: HopDest,
    tag: u64,
    stream_body: Option<StreamBodyCollector>,
}

struct StreamBodyCollector {
    req: HopRequest,
    bytes: Vec<u8>,
}

struct ActiveStream {
    on_event: OnHopEvent,
    tag: u64,
    start_ms: f64,
    events: Vec<(u32, StreamEvent)>,
    next: usize,
    credits: u32,
}

#[derive(Default)]
pub(crate) struct HttpInbox {
    pub incoming: VecDeque<PendingHop>,
    live: BTreeMap<u64, LiveHop>,
    streams: BTreeMap<u64, ActiveStream>,
    early_credits: BTreeMap<u64, u32>,
}

impl HttpInbox {
    pub fn is_live(&self, hop_id: u64) -> bool {
        self.live.contains_key(&hop_id)
    }

    pub fn take_live(&mut self, hop_id: u64) -> Option<OnHopEvent> {
        self.streams.remove(&hop_id);
        self.early_credits.remove(&hop_id);
        self.live.remove(&hop_id).map(|h| h.on_event)
    }

    pub fn has_pending(&self, now_ms: f64) -> bool {
        if !self.incoming.is_empty() {
            return true;
        }
        self.streams.values().any(|s| {
            let Some((at, ev)) = s.events.get(s.next) else {
                return false;
            };
            let due = s.start_ms + f64::from(*at) <= now_ms;
            due && (s.credits > 0 || !matches!(ev, StreamEvent::Value(_)))
        })
    }

    pub fn parked_call_ids(&self, now_ms: f64) -> Vec<u64> {
        let mut out = Vec::new();
        for s in self.streams.values() {
            if s.tag == abi::SESSION {
                continue;
            }
            if let Some((at, _)) = s.events.get(s.next) {
                if s.start_ms + f64::from(*at) > now_ms && s.credits > 0 {
                    out.push(s.tag);
                }
            }
        }
        out
    }

    pub fn next_deadline_ms(&self) -> Option<f64> {
        self.streams
            .values()
            .filter_map(|s| {
                let (at, ev) = s.events.get(s.next)?;
                if s.credits == 0 && matches!(ev, StreamEvent::Value(_)) {
                    return None;
                }
                Some(s.start_ms + f64::from(*at))
            })
            .reduce(f64::min)
    }

    pub fn deliver_reply(
        &mut self,
        hop_id: u64,
        reply: Reply,
        parts: Option<Vec<(u32, StreamEvent)>>,
        now_ms: f64,
    ) -> Vec<(OnHopEvent, HopEvent)> {
        let Some(live) = self.live.remove(&hop_id) else {
            return Vec::new();
        };
        let extra_credits = self.early_credits.remove(&hop_id).unwrap_or(0);
        match reply {
            Reply::Failed { message, .. } => vec![(live.on_event, HopEvent::Failed(message))],
            Reply::Response {
                status,
                headers,
                body,
            } => match live.dest {
                HopDest::File { path } => {
                    let mut out = vec![(live.on_event.clone(), HopEvent::Head { status, headers })];
                    if !(200..300).contains(&status) {
                        out.push((live.on_event, HopEvent::FileDone { bytes_written: 0 }));
                        return out;
                    }
                    let has_err = parts.as_ref().is_some_and(|evs| {
                        evs.iter().any(|(_, e)| matches!(e, StreamEvent::Error))
                    });
                    if has_err {
                        out.push((live.on_event, HopEvent::Failed("Stream interrupted".into())));
                        return out;
                    }
                    let final_ev = match write_file_atomic(&path, &body) {
                        Ok(n) => HopEvent::FileDone { bytes_written: n },
                        Err(why) => HopEvent::Failed(why),
                    };
                    out.push((live.on_event, final_ev));
                    out
                }
                HopDest::Stream => {
                    let mut out = vec![(live.on_event.clone(), HopEvent::Head { status, headers })];
                    match parts {
                        None => {
                            out.push((
                                live.on_event,
                                HopEvent::Chunk {
                                    bytes: body,
                                    done: true,
                                },
                            ));
                        }
                        Some(events) if events.is_empty() => {
                            out.push((
                                live.on_event,
                                HopEvent::Chunk {
                                    bytes: Vec::new(),
                                    done: true,
                                },
                            ));
                        }
                        Some(events) => {
                            self.streams.insert(
                                hop_id,
                                ActiveStream {
                                    on_event: live.on_event,
                                    tag: live.tag,
                                    start_ms: now_ms,
                                    events,
                                    next: 0,
                                    credits: 1u32.saturating_add(extra_credits),
                                },
                            );
                            out.extend(self.pump_streams(now_ms));
                        }
                    }
                    out
                }
            },
            _ => unreachable!("an HTTP request gets a response or a failure"),
        }
    }

    pub fn pump_streams(&mut self, now_ms: f64) -> Vec<(OnHopEvent, HopEvent)> {
        let mut emitted = Vec::new();
        let mut finished = Vec::new();
        for (&hop_id, stream) in &mut self.streams {
            while let Some((at, ev)) = stream.events.get(stream.next) {
                if stream.start_ms + f64::from(*at) > now_ms {
                    break;
                }
                match ev {
                    StreamEvent::Value(text) => {
                        if stream.credits == 0 {
                            break;
                        }
                        stream.credits -= 1;
                        stream.next += 1;
                        let done = stream.next >= stream.events.len();
                        emitted.push((
                            stream.on_event.clone(),
                            HopEvent::Chunk {
                                bytes: text.as_bytes().to_vec(),
                                done,
                            },
                        ));
                        if done {
                            finished.push(hop_id);
                            break;
                        }
                    }
                    StreamEvent::Close => {
                        stream.next = stream.events.len();
                        emitted.push((
                            stream.on_event.clone(),
                            HopEvent::Chunk {
                                bytes: Vec::new(),
                                done: true,
                            },
                        ));
                        finished.push(hop_id);
                        break;
                    }
                    StreamEvent::Error => {
                        stream.next = stream.events.len();
                        emitted.push((
                            stream.on_event.clone(),
                            HopEvent::Failed("Stream interrupted".into()),
                        ));
                        finished.push(hop_id);
                        break;
                    }
                }
            }
        }
        for id in finished {
            self.streams.remove(&id);
        }
        emitted
    }

    pub fn clear(&mut self) {
        self.incoming.clear();
        self.live.clear();
        self.streams.clear();
        self.early_credits.clear();
    }
}

/// Asynchronous test streaming HTTP client used by hostless `exact test`.
pub(crate) struct TestClient {
    pub inbox: Arc<Mutex<HttpInbox>>,
    pub owned: Mutex<BTreeSet<u64>>,
    pub wake: Arc<dyn Fn() + Send + Sync>,
}

impl AsyncHttpClient for TestClient {
    fn start(&self, id: u64, req: HopRequest, on_event: OnHopEvent) {
        match &req.body {
            HopBody::Stream { .. } => {
                let dest = req.dest.clone();
                let tag = req.tag;
                {
                    let mut inbox = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
                    inbox.live.insert(
                        id,
                        LiveHop {
                            on_event: on_event.clone(),
                            dest,
                            tag,
                            stream_body: Some(StreamBodyCollector {
                                req,
                                bytes: Vec::new(),
                            }),
                        },
                    );
                }
                self.owned
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(id);
                on_event(HopEvent::BodyWant { max_bytes: 65_536 });
                (self.wake)();
            }
            HopBody::File {
                path,
                start,
                length,
            } => match read_file_slice(path, *start, *length) {
                Ok(body_bytes) => {
                    let dest = req.dest.clone();
                    let tag = req.tag;
                    {
                        let mut inbox = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
                        inbox.live.insert(
                            id,
                            LiveHop {
                                on_event,
                                dest,
                                tag,
                                stream_body: None,
                            },
                        );
                        inbox.incoming.push_back(PendingHop {
                            hop_id: id,
                            req,
                            body_bytes,
                        });
                    }
                    self.owned
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(id);
                    (self.wake)();
                }
                Err(why) => {
                    on_event(HopEvent::Failed(why));
                }
            },
            HopBody::Empty | HopBody::Bytes(_) => {
                let body_bytes = req.body.as_bytes().to_vec();
                let dest = req.dest.clone();
                let tag = req.tag;
                {
                    let mut inbox = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
                    inbox.live.insert(
                        id,
                        LiveHop {
                            on_event,
                            dest,
                            tag,
                            stream_body: None,
                        },
                    );
                    inbox.incoming.push_back(PendingHop {
                        hop_id: id,
                        req,
                        body_bytes,
                    });
                }
                self.owned
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(id);
                (self.wake)();
            }
        }
    }

    fn read_next(&self, id: u64) {
        {
            let mut inbox = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(stream) = inbox.streams.get_mut(&id) {
                stream.credits = stream.credits.saturating_add(1);
            } else if inbox.live.contains_key(&id) {
                *inbox.early_credits.entry(id).or_default() += 1;
            }
        }
        (self.wake)();
    }

    fn push_body(&self, id: u64, bytes: Vec<u8>, eof: bool) {
        let ask_more = {
            let mut inbox = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
            let mut finish_pending = None;
            let mut want = None;
            if let Some(live) = inbox.live.get_mut(&id) {
                if let Some(collector) = live.stream_body.as_mut() {
                    collector.bytes.extend_from_slice(&bytes);
                    if eof {
                        let done = live.stream_body.take().unwrap();
                        finish_pending = Some(PendingHop {
                            hop_id: id,
                            req: done.req,
                            body_bytes: done.bytes,
                        });
                    } else {
                        want = Some(live.on_event.clone());
                    }
                }
            }
            if let Some(pending) = finish_pending {
                inbox.incoming.push_back(pending);
            }
            want
        };
        if let Some(cb) = ask_more {
            cb(HopEvent::BodyWant { max_bytes: 65_536 });
        }
        (self.wake)();
    }

    fn cancel(&self, id: u64) {
        let removed = {
            let mut inbox = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
            inbox.streams.remove(&id);
            inbox.early_credits.remove(&id);
            inbox.live.remove(&id)
        };
        self.owned
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
        if removed.is_some() {
            drop(removed);
            (self.wake)();
        }
    }
}

impl Drop for TestClient {
    fn drop(&mut self) {
        let ids = std::mem::take(&mut *self.owned.lock().unwrap_or_else(|e| e.into_inner()));
        if ids.is_empty() {
            return;
        }
        let mut inbox = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
        for id in ids {
            inbox.live.remove(&id);
            inbox.streams.remove(&id);
            inbox.early_credits.remove(&id);
        }
    }
}

fn read_file_slice(path: &str, start: u64, length: Option<u64>) -> Result<Vec<u8>, String> {
    let mut f = File::open(Path::new(path)).map_err(|e| format!("open upload file {path}: {e}"))?;
    let meta = f
        .metadata()
        .map_err(|e| format!("stat upload file {path}: {e}"))?;
    let total = meta.len();
    if start > total {
        return Err(format!("upload start {start} exceeds file length {total}"));
    }
    let avail = total - start;
    let len = match length {
        Some(n) if n > avail => {
            return Err(format!("upload length {n} exceeds remaining bytes {avail}"));
        }
        Some(n) => n,
        None => avail,
    };
    if start > 0 {
        f.seek(SeekFrom::Start(start))
            .map_err(|e| format!("seek upload file {path}: {e}"))?;
    }
    let mut buf = vec![0u8; len as usize];
    if len > 0 {
        f.read_exact(&mut buf)
            .map_err(|e| format!("read upload file {path}: {e}"))?;
    }
    Ok(buf)
}

fn write_file_atomic(path: &str, bytes: &[u8]) -> Result<u64, String> {
    let dest = Path::new(path);
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("create dir {}: {e}", parent.display()))?;
        }
    }
    let tmp = PathBuf::from(format!("{path}.exact-test-tmp"));
    fs::write(&tmp, bytes).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, dest)
        .or_else(|_| {
            let _ = fs::remove_file(dest);
            fs::rename(&tmp, dest)
        })
        .map_err(|e| format!("publish {}: {e}", dest.display()))?;
    Ok(bytes.len() as u64)
}

// ---------------------------------------------------------------------------
// Persisted hostless test background transfers (survive `reload`)
// ---------------------------------------------------------------------------

struct TransferStore {
    file: PathBuf,
    records: BTreeMap<String, TransferInfo>,
    active: BTreeMap<String, (u64, Arc<dyn AsyncHttpClient>)>,
    listener: Option<OnTransferUpdate>,
}

pub(crate) struct TestTransferBackend {
    store: Arc<Mutex<TransferStore>>,
    make_client: Arc<MakeClient>,
    next_hop: AtomicU64,
}

impl TestTransferBackend {
    pub fn open(store_dir: PathBuf, make_client: Arc<MakeClient>) -> Arc<Self> {
        let _ = fs::create_dir_all(&store_dir);
        let file = store_dir.join("bg-transfers.tsv");
        let records = load_transfers(&file);
        Arc::new(Self {
            store: Arc::new(Mutex::new(TransferStore {
                file,
                records,
                active: BTreeMap::new(),
                listener: None,
            })),
            make_client,
            next_hop: AtomicU64::new(1 << 40),
        })
    }
}

impl BackgroundTransferBackend for TestTransferBackend {
    fn set_listener(&self, on_update: OnTransferUpdate) {
        self.store
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .listener = Some(on_update);
    }

    fn start(&self, spec: TransferSpec) -> Result<TransferInfo, String> {
        let total = if spec.direction == TransferDirection::Upload {
            let meta = fs::metadata(&spec.file_path)
                .map_err(|e| format!("upload file {}: {e}", spec.file_path))?;
            Some(meta.len())
        } else {
            None
        };
        let client = (self.make_client)()?;
        let info = TransferInfo {
            id: spec.id.clone(),
            direction: spec.direction,
            url: spec.url.clone(),
            file_path: spec.file_path.clone(),
            state: TransferState::Running,
            bytes_done: 0,
            bytes_total: total,
            status: None,
            error: None,
        };
        let hop_id = self.next_hop.fetch_add(1, Ordering::Relaxed);
        {
            let mut st = self.store.lock().unwrap_or_else(|e| e.into_inner());
            st.records.insert(spec.id.clone(), info.clone());
            st.active.insert(spec.id.clone(), (hop_id, client.clone()));
            save_transfers(&st.file, &st.records);
        }

        let (body, dest, writes) = match spec.direction {
            TransferDirection::Upload => (
                HopBody::File {
                    path: spec.file_path.clone(),
                    start: 0,
                    length: None,
                },
                HopDest::Stream,
                true,
            ),
            TransferDirection::Download => (
                HopBody::Empty,
                HopDest::File {
                    path: spec.file_path.clone(),
                },
                !matches!(spec.method, HttpMethod::Get | HttpMethod::Head),
            ),
        };
        let origin = parse_origin(&spec.url)?;
        let req = HopRequest {
            url: spec.url,
            origin,
            method: spec.method,
            headers: spec.headers,
            body,
            dest,
            timeout: HopTimeout::Idle,
            writes,
            tag: abi::SESSION,
        };
        let store = self.store.clone();
        let id = spec.id;
        let client_ref = client.clone();
        let status_slot = Arc::new(Mutex::new(None::<u16>));
        client.start(
            hop_id,
            req,
            Arc::new(move |ev| match ev {
                HopEvent::Head { status, .. } => {
                    *status_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(status);
                }
                HopEvent::Chunk { done, .. } => {
                    if !done {
                        client_ref.read_next(hop_id);
                        return;
                    }
                    if spec.direction == TransferDirection::Upload {
                        let status = *status_slot.lock().unwrap_or_else(|e| e.into_inner());
                        finish_bg(
                            &store,
                            &id,
                            TransferState::Completed,
                            total.unwrap_or(0),
                            total,
                            status,
                            None,
                        );
                    }
                }
                HopEvent::FileDone { bytes_written } => {
                    let status = *status_slot.lock().unwrap_or_else(|e| e.into_inner());
                    finish_bg(
                        &store,
                        &id,
                        TransferState::Completed,
                        bytes_written,
                        Some(bytes_written),
                        status,
                        None,
                    );
                }
                HopEvent::Failed(err) => {
                    let status = *status_slot.lock().unwrap_or_else(|e| e.into_inner());
                    finish_bg(
                        &store,
                        &id,
                        TransferState::Failed,
                        0,
                        total,
                        status,
                        Some(err),
                    );
                }
                HopEvent::BodyWant { .. } => {}
            }),
        );
        Ok(info)
    }

    fn list(&self) -> Result<Vec<TransferInfo>, String> {
        let st = self.store.lock().unwrap_or_else(|e| e.into_inner());
        Ok(st.records.values().cloned().collect())
    }

    fn status(&self, id: &str) -> Result<Option<TransferInfo>, String> {
        let st = self.store.lock().unwrap_or_else(|e| e.into_inner());
        Ok(st.records.get(id).cloned())
    }

    fn cancel(&self, id: &str) -> Result<bool, String> {
        let (hop, cb, update) = {
            let mut st = self.store.lock().unwrap_or_else(|e| e.into_inner());
            let Some(rec) = st.records.get_mut(id) else {
                return Ok(false);
            };
            if matches!(rec.state, TransferState::Queued | TransferState::Running) {
                rec.state = TransferState::Cancelled;
            }
            let done = rec.bytes_done;
            let total = rec.bytes_total;
            let status = rec.status;
            save_transfers(&st.file, &st.records);
            let hop = st.active.remove(id);
            (
                hop,
                st.listener.clone(),
                TransferUpdate {
                    id: id.to_owned(),
                    kind: TransferEventKind::Cancelled,
                    bytes_done: done,
                    bytes_total: total,
                    status,
                    error: None,
                },
            )
        };
        if let Some((hop_id, client)) = hop {
            client.cancel(hop_id);
        }
        if let Some(cb) = cb {
            cb(update);
        }
        Ok(true)
    }
}

fn finish_bg(
    store: &Mutex<TransferStore>,
    id: &str,
    state: TransferState,
    bytes_done: u64,
    bytes_total: Option<u64>,
    status: Option<u16>,
    error: Option<String>,
) {
    let (cb, update) = {
        let mut st = store.lock().unwrap_or_else(|e| e.into_inner());
        st.active.remove(id);
        let Some(rec) = st.records.get_mut(id) else {
            return;
        };
        if rec.state == TransferState::Cancelled {
            return;
        }
        rec.state = state;
        rec.bytes_done = bytes_done;
        if bytes_total.is_some() {
            rec.bytes_total = bytes_total;
        }
        if status.is_some() {
            rec.status = status;
        }
        rec.error = error.clone();
        let done = rec.bytes_done;
        let total = rec.bytes_total;
        let st_code = rec.status;
        save_transfers(&st.file, &st.records);
        let kind = match state {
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
                bytes_done: done,
                bytes_total: total,
                status: st_code,
                error,
            },
        )
    };
    if let Some(cb) = cb {
        cb(update);
    }
}

fn parse_origin(url: &str) -> Result<Origin, String> {
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| format!("invalid transfer URL: {url}"))?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let (host, port) = if let Some((h, p)) = authority.rsplit_once(':') {
        if let Ok(port) = p.parse::<u16>() {
            (h, port)
        } else {
            (authority, if scheme == "https" { 443 } else { 80 })
        }
    } else {
        (authority, if scheme == "https" { 443 } else { 80 })
    };
    Ok(Origin::new(scheme, host, port))
}

fn save_transfers(path: &Path, map: &BTreeMap<String, TransferInfo>) {
    let mut text = String::new();
    for t in map.values() {
        text.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            t.id,
            t.direction.as_str(),
            t.url,
            t.file_path,
            t.state.as_str(),
            t.bytes_done,
            t.bytes_total.map(|n| n.to_string()).unwrap_or_default(),
            t.status.map(|n| n.to_string()).unwrap_or_default(),
            t.error.as_deref().unwrap_or(""),
        ));
    }
    let _ = fs::write(path, text);
}

fn load_transfers(path: &Path) -> BTreeMap<String, TransferInfo> {
    let mut map = BTreeMap::new();
    let Ok(text) = fs::read_to_string(path) else {
        return map;
    };
    for raw in text.lines() {
        let p: Vec<&str> = raw.trim_end_matches(['\r', '\n']).split('\t').collect();
        if p.len() < 9 {
            continue;
        }
        let (Some(dir), Some(state)) = (TransferDirection::parse(p[1]), TransferState::parse(p[4]))
        else {
            continue;
        };
        map.insert(
            p[0].to_owned(),
            TransferInfo {
                id: p[0].to_owned(),
                direction: dir,
                url: p[2].to_owned(),
                file_path: p[3].to_owned(),
                state,
                bytes_done: p[5].parse().unwrap_or(0),
                bytes_total: p[6].parse().ok(),
                status: p[7].parse().ok(),
                error: (!p[8].is_empty()).then(|| p[8].to_owned()),
            },
        );
    }
    map
}

// ---------------------------------------------------------------------------
// Credit-gated hostless test WebSockets reusing `answer socket` / `expect sent`
// ---------------------------------------------------------------------------

enum WsCmd {
    Connect {
        id: u64,
        req: SocketOpenRequest,
        on_event: OnWsEvent,
    },
    Send {
        id: u64,
        seq: u64,
        frame: WsFrame,
    },
    Read {
        id: u64,
        credits: u32,
    },
    Close {
        id: u64,
        code: u16,
        reason: String,
    },
    Drop {
        id: u64,
    },
}

struct TestWsConn {
    url: String,
    schedule: Arc<Schedule>,
    start_ms: f64,
    next: usize,
    credits: u32,
    pongs: VecDeque<Vec<u8>>,
    on_event: OnWsEvent,
}

#[derive(Default)]
pub(crate) struct TestWsHub {
    cmds: VecDeque<WsCmd>,
    open: BTreeMap<u64, TestWsConn>,
}

impl TestWsHub {
    pub fn clear(&mut self) {
        self.cmds.clear();
        self.open.clear();
    }

    pub fn has_pending(&self, now_ms: f64) -> bool {
        if !self.cmds.is_empty() {
            return true;
        }
        self.open.values().any(|c| {
            if c.credits > 0 && !c.pongs.is_empty() {
                return true;
            }
            let Some((at, ev)) = c.schedule.events.get(c.next) else {
                return false;
            };
            let due = c.start_ms + f64::from(*at) <= now_ms;
            due && (c.credits > 0 || !matches!(ev, StreamEvent::Value(_)))
        })
    }

    pub fn has_clock_waiter(&self, now_ms: f64) -> bool {
        self.open.values().any(|c| {
            c.credits > 0
                && match c.schedule.events.get(c.next) {
                    Some((at, _)) => c.start_ms + f64::from(*at) > now_ms,
                    None => true,
                }
        })
    }

    pub fn next_deadline_ms(&self) -> Option<f64> {
        self.open
            .values()
            .filter_map(|c| {
                let (at, ev) = c.schedule.events.get(c.next)?;
                if c.credits == 0 && matches!(ev, StreamEvent::Value(_)) {
                    return None;
                }
                Some(c.start_ms + f64::from(*at))
            })
            .reduce(f64::min)
    }

    pub fn advance(&mut self, now_ms: f64, faults: Option<&Faults>) -> Vec<(OnWsEvent, WsEvent)> {
        let mut out = Vec::new();
        while let Some(cmd) = self.cmds.pop_front() {
            match cmd {
                WsCmd::Connect { id, req, on_event } => {
                    let found = faults.and_then(|f| f.lock().servers.schedule(&req.url).cloned());
                    let Some(schedule) = found else {
                        let why = format!("No server for {}. Add `answer socket`.", req.url);
                        if let Some(f) = faults {
                            f.lock().error(why.clone());
                        }
                        out.push((on_event, WsEvent::Failed(why)));
                        continue;
                    };
                    let protocol = req.protocols.into_iter().next().unwrap_or_default();
                    self.open.insert(
                        id,
                        TestWsConn {
                            url: req.url,
                            schedule,
                            start_ms: now_ms,
                            next: 0,
                            credits: 0,
                            pongs: VecDeque::new(),
                            on_event: on_event.clone(),
                        },
                    );
                    out.push((
                        on_event,
                        WsEvent::Opened(WsOpened {
                            protocol,
                            headers: Vec::new(),
                        }),
                    ));
                }
                WsCmd::Send { id, seq, frame } => {
                    let Some(conn) = self.open.get_mut(&id) else {
                        continue;
                    };
                    match frame.kind {
                        WsMessageKind::Text => {
                            let text = String::from_utf8_lossy(&frame.payload).into_owned();
                            if let Some(f) = faults {
                                f.lock()
                                    .servers
                                    .record_sent(conn.url.clone(), SocketMessage::Text(text));
                            }
                        }
                        WsMessageKind::Binary => {
                            if let Some(f) = faults {
                                f.lock().servers.record_sent(
                                    conn.url.clone(),
                                    SocketMessage::Binary(frame.payload),
                                );
                            }
                        }
                        WsMessageKind::Ping => {
                            conn.pongs.push_back(frame.payload);
                        }
                        WsMessageKind::Pong => {}
                    }
                    out.push((
                        conn.on_event.clone(),
                        WsEvent::Sent {
                            seq,
                            ok: true,
                            reason: String::new(),
                        },
                    ));
                }
                WsCmd::Read { id, credits } => {
                    if let Some(conn) = self.open.get_mut(&id) {
                        conn.credits = conn.credits.saturating_add(credits);
                    }
                }
                WsCmd::Close { id, code, reason } => {
                    if let Some(conn) = self.open.remove(&id) {
                        out.push((
                            conn.on_event,
                            WsEvent::Closed {
                                code,
                                reason,
                                clean: true,
                            },
                        ));
                    }
                }
                WsCmd::Drop { id } => {
                    self.open.remove(&id);
                }
            }
        }

        // Adopt updated schedules armed mid-test, matching `scripts/sockets.rs`.
        if let Some(faults) = faults {
            let table = faults.lock();
            for conn in self.open.values_mut() {
                if let Some(given) = table.servers.schedule(&conn.url) {
                    if !Arc::ptr_eq(given, &conn.schedule) {
                        conn.schedule = given.clone();
                        conn.start_ms = now_ms;
                        conn.next = 0;
                    }
                }
            }
        }

        let mut closed = Vec::new();
        for (&id, conn) in &mut self.open {
            while conn.credits > 0 {
                let Some(pong) = conn.pongs.pop_front() else {
                    break;
                };
                conn.credits -= 1;
                out.push((
                    conn.on_event.clone(),
                    WsEvent::Message(WsFrame {
                        kind: WsMessageKind::Pong,
                        payload: pong,
                    }),
                ));
            }
            while let Some((at, ev)) = conn.schedule.events.get(conn.next) {
                if conn.start_ms + f64::from(*at) > now_ms {
                    break;
                }
                match ev {
                    StreamEvent::Value(text) => {
                        if conn.credits == 0 {
                            break;
                        }
                        conn.credits -= 1;
                        conn.next += 1;
                        out.push((
                            conn.on_event.clone(),
                            WsEvent::Message(WsFrame {
                                kind: WsMessageKind::Text,
                                payload: text.as_bytes().to_vec(),
                            }),
                        ));
                    }
                    StreamEvent::Close => {
                        conn.next = conn.schedule.events.len();
                        out.push((
                            conn.on_event.clone(),
                            WsEvent::Closed {
                                code: conn.schedule.code,
                                reason: String::new(),
                                clean: true,
                            },
                        ));
                        closed.push(id);
                        break;
                    }
                    StreamEvent::Error => {
                        conn.next = conn.schedule.events.len();
                        out.push((
                            conn.on_event.clone(),
                            WsEvent::Failed("The server dropped the connection".into()),
                        ));
                        closed.push(id);
                        break;
                    }
                }
            }
        }
        for id in closed {
            self.open.remove(&id);
        }
        out
    }
}

pub(crate) struct TestWsClient {
    pub hub: Arc<Mutex<TestWsHub>>,
    pub owned: Mutex<BTreeSet<u64>>,
    pub wake: Arc<dyn Fn() + Send + Sync>,
}

impl AsyncWebSocketClient for TestWsClient {
    fn connect(&self, id: u64, req: SocketOpenRequest, on_event: OnWsEvent) {
        self.owned
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id);
        self.hub
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cmds
            .push_back(WsCmd::Connect { id, req, on_event });
        (self.wake)();
    }

    fn send(&self, id: u64, seq: u64, frame: WsFrame) {
        self.hub
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cmds
            .push_back(WsCmd::Send { id, seq, frame });
        (self.wake)();
    }

    fn read(&self, id: u64, credits: u32) {
        self.hub
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cmds
            .push_back(WsCmd::Read { id, credits });
        (self.wake)();
    }

    fn close(&self, id: u64, code: u16, reason: String) {
        self.owned
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
        self.hub
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cmds
            .push_back(WsCmd::Close { id, code, reason });
        (self.wake)();
    }

    fn drop_socket(&self, id: u64) {
        self.owned
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
        self.hub
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cmds
            .push_back(WsCmd::Drop { id });
        (self.wake)();
    }
}

impl Drop for TestWsClient {
    fn drop(&mut self) {
        let ids = std::mem::take(&mut *self.owned.lock().unwrap_or_else(|e| e.into_inner()));
        if ids.is_empty() {
            return;
        }
        let mut hub = self.hub.lock().unwrap_or_else(|e| e.into_inner());
        for id in ids {
            hub.open.remove(&id);
        }
    }
}
