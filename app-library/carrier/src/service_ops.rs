//! Carrier wire types and encoding/decoding for Step 5a host services (timers, app life,
//! secrets & hardware keys, app folders/picked/watch/private files, and background work)
//! (LLP 1279, LLP 1279.000 D3, P15).

use crate::{
    net_ops::{
        HttpOpenRequest, HttpStreamEvent, TransferReply, TransferRequest, WsConnectRequest,
        WsEventWire,
    },
    Replies, Table, Token,
};
use exact_library_abi::{event, work};
use exact_plan::Value;
use std::{rc::Rc, time::Duration};

/// Wall clock, monotonic clock, and 256 bits of per-turn entropy delivered in `EXACT_CLOCK`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockSample {
    pub wall_secs: u64,
    pub wall_nanos: u32,
    pub mono_secs: u64,
    pub mono_nanos: u32,
    pub entropy: [u32; 8],
}

/// Lifecycle notification pushed from the host to open libraries (`EXACT_LIFE`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LifeEvent {
    pub kind: u8,
    pub task_id: u64,
}

/// Successful reply to `EXACT_LIFE_BEGIN_TASK`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LifeTaskReply {
    pub task_id: u64,
    pub remaining_ms: Option<u64>,
}

/// Structured failure returned for any service request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceError {
    pub code: String,
    pub message: String,
}

impl ServiceError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::new("E_UNSUPPORTED", message)
    }
}

/// Decoded store/key options carried in `EXACT_SECRET`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SecretOptionsWire {
    pub accessible: u8,
    pub unlock: u8,
    pub prompt: Option<String>,
    pub access_group: Option<String>,
    pub require_hardware: bool,
}

/// Decoded `EXACT_SECRET` work record.
#[derive(Clone)]
pub struct SecretRequest {
    pub action: u8,
    pub key: String,
    pub data: Option<Table>,
    pub options: SecretOptionsWire,
}

/// Reply payload for `EXACT_SECRET_RESULT`.
#[derive(Clone)]
pub struct SecretReply {
    pub data: Option<Table>,
    /// Encoded `exact_plan::Value` bytes (sendable across threads).
    pub meta: Vec<u8>,
}

/// Decoded `EXACT_FILE` work record.
#[derive(Clone)]
pub struct FileRequest {
    pub action: u8,
    pub arg: String,
    pub data: Option<Table>,
    /// Encoded `exact_plan::Value` bytes (sendable across threads).
    pub extra: Vec<u8>,
}

/// Reply payload for `EXACT_FILE_RESULT`.
#[derive(Clone)]
pub struct FileReply {
    pub data: Option<Table>,
    /// Encoded `exact_plan::Value` bytes (sendable across threads).
    pub meta: Vec<u8>,
}

/// File change notification delivered in `EXACT_FILE_CHANGED`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileChangeEvent {
    pub watch_id: u64,
    pub kind: u8,
    pub path: String,
}

/// Decoded `EXACT_BG` work record.
#[derive(Clone)]
pub struct BgRequest {
    pub action: u8,
    pub task_id: String,
    /// Encoded `exact_plan::Value` bytes (sendable across threads).
    pub extra: Vec<u8>,
}

/// Reply payload for `EXACT_BG_RESULT`.
#[derive(Clone)]
pub struct BgReply {
    /// Encoded `exact_plan::Value` bytes (sendable across threads).
    pub value: Vec<u8>,
}

/// Service operation dispatched from the carrier thread to [`crate::Services::service`].
pub enum ServiceOp {
    TimerSet {
        opening: u64,
        call: u64,
        timer_id: u64,
        delay: Duration,
    },
    TimerClear {
        opening: u64,
        timer_id: u64,
    },
    LifeBeginTask {
        token: Token,
        name: String,
    },
    LifeEndTask {
        opening: u64,
        task_id: u64,
    },
    Secret {
        token: Token,
        req: SecretRequest,
    },
    File {
        token: Token,
        req: FileRequest,
    },
    Bg {
        token: Token,
        req: BgRequest,
    },
    HttpOpen {
        token: Token,
        req: HttpOpenRequest,
    },
    HttpRead {
        opening: u64,
        request: u64,
    },
    HttpBodyChunk {
        opening: u64,
        request: u64,
        bytes: Option<Table>,
        eof: bool,
    },
    HttpCancel {
        opening: u64,
        request: u64,
    },
    Transfer {
        token: Token,
        req: TransferRequest,
    },
    WsConnect {
        opening: u64,
        call: u64,
        socket: u64,
        req: WsConnectRequest,
    },
    WsSend {
        opening: u64,
        socket: u64,
        seq: u64,
        kind: u8,
        payload: Option<Table>,
    },
    WsRead {
        opening: u64,
        socket: u64,
        credits: u32,
    },
    WsClose {
        opening: u64,
        socket: u64,
        code: u16,
        reason: String,
    },
}

/// Result delivered back to the carrier via [`Replies::give_service`].
pub enum ServiceReply {
    LifeTask(Result<LifeTaskReply, ServiceError>),
    Secret(Result<SecretReply, ServiceError>),
    File(Result<FileReply, ServiceError>),
    Bg(Result<BgReply, ServiceError>),
    Transfer(Result<TransferReply, ServiceError>),
}

/// Helper for minimal [`crate::Services`] implementations that do not provide optional services.
pub fn refuse_unsupported_service(replies: &Replies, op: ServiceOp, reason: &str) {
    let err = || ServiceError::unsupported(reason);
    match op {
        ServiceOp::LifeBeginTask { token, .. } => {
            replies.give_service(token, ServiceReply::LifeTask(Err(err())));
        }
        ServiceOp::Secret { token, .. } => {
            replies.give_service(token, ServiceReply::Secret(Err(err())));
        }
        ServiceOp::File { token, .. } => {
            replies.give_service(token, ServiceReply::File(Err(err())));
        }
        ServiceOp::Bg { token, .. } => {
            replies.give_service(token, ServiceReply::Bg(Err(err())));
        }
        ServiceOp::HttpOpen { token, .. } => {
            replies.push_http(
                token,
                HttpStreamEvent::Failed {
                    kind: exact_library_abi::net_error_kind::OTHER,
                    reason: reason.to_owned(),
                },
            );
        }
        ServiceOp::Transfer { token, .. } => {
            replies.give_service(token, ServiceReply::Transfer(Err(err())));
        }
        ServiceOp::WsConnect {
            opening, socket, ..
        } => {
            replies.push_ws(
                opening,
                socket,
                WsEventWire::Failed {
                    kind: exact_library_abi::net_error_kind::OTHER,
                    reason: reason.to_owned(),
                    status: None,
                    headers: Vec::new(),
                },
            );
        }
        ServiceOp::WsSend {
            opening,
            socket,
            seq,
            ..
        } => {
            replies.push_ws(
                opening,
                socket,
                WsEventWire::Sent {
                    seq,
                    ok: false,
                    reason: reason.to_owned(),
                },
            );
        }
        ServiceOp::TimerSet { .. }
        | ServiceOp::TimerClear { .. }
        | ServiceOp::LifeEndTask { .. }
        | ServiceOp::HttpRead { .. }
        | ServiceOp::HttpBodyChunk { .. }
        | ServiceOp::HttpCancel { .. }
        | ServiceOp::WsRead { .. }
        | ServiceOp::WsClose { .. } => {}
    }
}

pub(crate) enum ServiceWork {
    TimerSet {
        call: u64,
        timer_id: u64,
        delay: Duration,
    },
    TimerClear {
        timer_id: u64,
    },
    LifeBeginTask {
        call: u64,
        request: u64,
        name: String,
    },
    LifeEndTask {
        task_id: u64,
    },
    Secret {
        call: u64,
        request: u64,
        req: SecretRequest,
    },
    File {
        call: u64,
        request: u64,
        req: FileRequest,
    },
    Bg {
        call: u64,
        request: u64,
        req: BgRequest,
    },
}

fn whole(value: &Value) -> Option<u64> {
    match value {
        Value::Number(n) if *n >= 0.0 && *n < 9e15 && n.fract() == 0.0 => Some(*n as u64),
        _ => None,
    }
}

fn opt_text(value: &Value) -> Option<Option<String>> {
    match value {
        Value::Option(None) => Some(None),
        Value::Option(Some(inner)) => Some(Some(inner.as_str()?.to_owned())),
        _ => None,
    }
}

fn opt_view(value: &Value, views: &[Table]) -> Option<Option<Table>> {
    match value {
        Value::Option(None) => Some(None),
        Value::Option(Some(at)) => {
            let idx = usize::try_from(whole(at)?).ok()?;
            Some(Some(views.get(idx)?.clone()))
        }
        _ => None,
    }
}

fn decode_secret_options(value: &Value) -> Option<SecretOptionsWire> {
    let Value::List(items) = value else {
        return None;
    };
    if items.is_empty() {
        return Some(SecretOptionsWire::default());
    }
    if items.len() != 4 && items.len() != 5 {
        return None;
    }
    let accessible = u8::try_from(whole(&items[0])?).ok()?;
    let unlock = u8::try_from(whole(&items[1])?).ok()?;
    let prompt = opt_text(&items[2])?;
    let access_group = opt_text(&items[3])?;
    let require_hardware = match items.get(4) {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return None,
    };
    Some(SecretOptionsWire {
        accessible,
        unlock,
        prompt,
        access_group,
        require_hardware,
    })
}

pub(crate) fn decode_service_work(
    kind: u8,
    fields: &[Value],
    views: &[Table],
) -> Option<ServiceWork> {
    let text = |v: &Value| v.as_str().map(str::to_owned);
    Some(match (kind, fields) {
        (work::TIMER_SET, [call, timer_id, delay_secs, delay_nanos]) => {
            let timer_id = whole(timer_id)?;
            if timer_id == 0 {
                return None;
            }
            let secs = whole(delay_secs)?;
            let nanos = u32::try_from(whole(delay_nanos)?).ok()?;
            if nanos >= 1_000_000_000 {
                return None;
            }
            ServiceWork::TimerSet {
                call: whole(call)?,
                timer_id,
                delay: Duration::new(secs, nanos),
            }
        }
        (work::TIMER_CLEAR, [timer_id]) => ServiceWork::TimerClear {
            timer_id: whole(timer_id)?,
        },
        (work::LIFE_BEGIN_TASK, [call, request, name]) => ServiceWork::LifeBeginTask {
            call: whole(call)?,
            request: whole(request)?,
            name: text(name)?,
        },
        (work::LIFE_END_TASK, [task_id]) => ServiceWork::LifeEndTask {
            task_id: whole(task_id)?,
        },
        (work::SECRET, [call, request, action, key, data, options]) => ServiceWork::Secret {
            call: whole(call)?,
            request: whole(request)?,
            req: SecretRequest {
                action: u8::try_from(whole(action)?).ok()?,
                key: text(key)?,
                data: opt_view(data, views)?,
                options: decode_secret_options(options)?,
            },
        },
        (work::FILE, [call, request, action, arg, data, extra]) => ServiceWork::File {
            call: whole(call)?,
            request: whole(request)?,
            req: FileRequest {
                action: u8::try_from(whole(action)?).ok()?,
                arg: text(arg)?,
                data: opt_view(data, views)?,
                extra: extra.to_bytes(),
            },
        },
        (work::BG, [call, request, action, task_id, extra]) => ServiceWork::Bg {
            call: whole(call)?,
            request: whole(request)?,
            req: BgRequest {
                action: u8::try_from(whole(action)?).ok()?,
                task_id: text(task_id)?,
                extra: extra.to_bytes(),
            },
        },
        _ => return None,
    })
}

/// Encodes one `EXACT_CLOCK` record payload (without outer batch list header).
pub(crate) fn encode_clock_record(sample: ClockSample) -> Vec<u8> {
    let entropy = sample
        .entropy
        .into_iter()
        .map(|w| Value::Number(f64::from(w)))
        .collect();
    Value::list(vec![
        Value::Number(f64::from(event::CLOCK)),
        Value::Number(sample.wall_secs as f64),
        Value::Number(f64::from(sample.wall_nanos)),
        Value::Number(sample.mono_secs as f64),
        Value::Number(f64::from(sample.mono_nanos)),
        Value::List(entropy),
    ])
    .to_bytes()
}

pub(crate) fn encode_service_reply(
    request: u64,
    reply: ServiceReply,
    add_view: &mut impl FnMut(Table) -> u64,
) -> Vec<u8> {
    let opt_view = |data: Option<Table>, add: &mut dyn FnMut(Table) -> u64| match data {
        Some(table) => Value::Option(Some(Rc::new(Value::Number(add(table) as f64)))),
        None => Value::Option(None),
    };
    let decode_or_unit = |bytes: &[u8]| Value::from_bytes(bytes).unwrap_or(Value::Unit);
    match reply {
        ServiceReply::LifeTask(res) => match res {
            Ok(ok) => Value::list(vec![
                Value::Number(f64::from(event::LIFE_TASK_RESULT)),
                Value::Number(request as f64),
                Value::Bool(true),
                Value::Number(ok.task_id as f64),
                match ok.remaining_ms {
                    Some(ms) => Value::Option(Some(Rc::new(Value::Number(ms as f64)))),
                    None => Value::Option(None),
                },
                Value::str(""),
                Value::str(""),
            ])
            .to_bytes(),
            Err(err) => Value::list(vec![
                Value::Number(f64::from(event::LIFE_TASK_RESULT)),
                Value::Number(request as f64),
                Value::Bool(false),
                Value::Number(0.0),
                Value::Option(None),
                Value::str(&err.code),
                Value::str(&err.message),
            ])
            .to_bytes(),
        },
        ServiceReply::Secret(res) => match res {
            Ok(ok) => Value::list(vec![
                Value::Number(f64::from(event::SECRET_RESULT)),
                Value::Number(request as f64),
                Value::Bool(true),
                opt_view(ok.data, add_view),
                decode_or_unit(&ok.meta),
                Value::str(""),
                Value::str(""),
            ])
            .to_bytes(),
            Err(err) => Value::list(vec![
                Value::Number(f64::from(event::SECRET_RESULT)),
                Value::Number(request as f64),
                Value::Bool(false),
                Value::Option(None),
                Value::Unit,
                Value::str(&err.code),
                Value::str(&err.message),
            ])
            .to_bytes(),
        },
        ServiceReply::File(res) => match res {
            Ok(ok) => Value::list(vec![
                Value::Number(f64::from(event::FILE_RESULT)),
                Value::Number(request as f64),
                Value::Bool(true),
                opt_view(ok.data, add_view),
                decode_or_unit(&ok.meta),
                Value::str(""),
                Value::str(""),
            ])
            .to_bytes(),
            Err(err) => Value::list(vec![
                Value::Number(f64::from(event::FILE_RESULT)),
                Value::Number(request as f64),
                Value::Bool(false),
                Value::Option(None),
                Value::Unit,
                Value::str(&err.code),
                Value::str(&err.message),
            ])
            .to_bytes(),
        },
        ServiceReply::Bg(res) => match res {
            Ok(ok) => Value::list(vec![
                Value::Number(f64::from(event::BG_RESULT)),
                Value::Number(request as f64),
                Value::Bool(true),
                decode_or_unit(&ok.value),
                Value::str(""),
                Value::str(""),
            ])
            .to_bytes(),
            Err(err) => Value::list(vec![
                Value::Number(f64::from(event::BG_RESULT)),
                Value::Number(request as f64),
                Value::Bool(false),
                Value::Unit,
                Value::str(&err.code),
                Value::str(&err.message),
            ])
            .to_bytes(),
        },
        ServiceReply::Transfer(res) => match res {
            Ok(ok) => Value::list(vec![
                Value::Number(f64::from(event::TRANSFER_RESULT)),
                Value::Number(request as f64),
                Value::Bool(true),
                decode_or_unit(&ok.value),
                Value::str(""),
                Value::str(""),
            ])
            .to_bytes(),
            Err(err) => Value::list(vec![
                Value::Number(f64::from(event::TRANSFER_RESULT)),
                Value::Number(request as f64),
                Value::Bool(false),
                Value::Unit,
                Value::str(&err.code),
                Value::str(&err.message),
            ])
            .to_bytes(),
        },
    }
}
