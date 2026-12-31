//! Composable per-session Step 5a services for compiled app libraries (LLP 1279, P9, P12).
//!
//! Each capability sits behind its own Cargo feature (`timers`, `secrets`, `files`, `background`)
//! so hosts and apps link only the backends they declare (P9). All state hangs off the session's
//! [`ServiceBundle`] (P12).

use exact_library_carrier::{
    BgRequest, ClockSample, FileRequest, Replies, Request, SecretRequest, ServiceOp, Services,
    Token, refuse_unsupported_service,
};
use std::time::Duration;

/// Timer + clock backend (OS timers on native hosts, driven clock in `exact test`).
pub trait TimerBackend: Send {
    fn clock(&mut self) -> ClockSample;
    fn set(&mut self, opening: u64, call: u64, timer_id: u64, delay: Duration);
    fn clear(&mut self, opening: u64, timer_id: u64);
    fn close_opening(&mut self, opening: u64);
}

/// Host lifecycle task backend (`UIApplication.beginBackgroundTask`, `ProcessInfo.beginActivity`).
pub trait LifeBackend: Send {
    fn begin_task(&mut self, token: Token, name: String, replies: &Replies);
    fn end_task(&mut self, opening: u64, task_id: u64);
    fn close_opening(&mut self, opening: u64);
}

/// Secrets & hardware keys backend.
pub trait SecretBackend: Send {
    fn handle(&mut self, token: Token, req: SecretRequest, replies: &Replies);
    fn stop(&mut self, token: Token);
    fn close_opening(&mut self, opening: u64);
}

/// App folders, assets, picked files, private storage, and file-watch backend.
pub trait FileBackend: Send {
    fn handle(&mut self, token: Token, req: FileRequest, replies: &Replies);
    fn stop(&mut self, token: Token);
    fn close_opening(&mut self, opening: u64);
}

/// Background work scheduling backend (`BGTaskScheduler`, `WorkManager`, desktop, or test).
pub trait BackgroundBackend: Send {
    fn handle(&mut self, token: Token, req: BgRequest, replies: &Replies);
    fn stop(&mut self, token: Token);
    fn close_opening(&mut self, opening: u64);
}

/// WebSocket backend (`SocketsBackend` on native hosts or test server in `exact test`).
pub trait SocketBackend: Send {
    fn handle(&mut self, op: ServiceOp);
    fn close_opening(&mut self, opening: u64);
}

/// Composes an HTTP [`Services`] core with any subset of Step 5 capability backends.
pub struct ServiceBundle<H> {
    http: H,
    replies: Replies,
    timers: Option<Box<dyn TimerBackend>>,
    life: Option<Box<dyn LifeBackend>>,
    secrets: Option<Box<dyn SecretBackend>>,
    files: Option<Box<dyn FileBackend>>,
    background: Option<Box<dyn BackgroundBackend>>,
    sockets: Option<Box<dyn SocketBackend>>,
}

impl<H: Services> ServiceBundle<H> {
    pub fn new(http: H, replies: Replies) -> Self {
        Self {
            http,
            replies,
            timers: None,
            life: None,
            secrets: None,
            files: None,
            background: None,
            sockets: None,
        }
    }

    pub fn with_timers(mut self, backend: impl TimerBackend + 'static) -> Self {
        self.timers = Some(Box::new(backend));
        self
    }

    pub fn with_life(mut self, backend: impl LifeBackend + 'static) -> Self {
        self.life = Some(Box::new(backend));
        self
    }

    pub fn with_secrets(mut self, backend: impl SecretBackend + 'static) -> Self {
        self.secrets = Some(Box::new(backend));
        self
    }

    pub fn with_files(mut self, backend: impl FileBackend + 'static) -> Self {
        self.files = Some(Box::new(backend));
        self
    }

    pub fn with_background(mut self, backend: impl BackgroundBackend + 'static) -> Self {
        self.background = Some(Box::new(backend));
        self
    }

    pub fn with_sockets(mut self, backend: impl SocketBackend + 'static) -> Self {
        self.sockets = Some(Box::new(backend));
        self
    }
}

impl<H: Services> Services for ServiceBundle<H> {
    fn send(&mut self, token: Token, request: Request) {
        self.http.send(token, request);
    }

    fn stop(&mut self, token: Token) {
        self.http.stop(token);
        if let Some(b) = &mut self.secrets {
            b.stop(token);
        }
        if let Some(b) = &mut self.files {
            b.stop(token);
        }
        if let Some(b) = &mut self.background {
            b.stop(token);
        }
    }

    fn close_opening(&mut self, opening: u64) {
        self.http.close_opening(opening);
        if let Some(b) = &mut self.timers {
            b.close_opening(opening);
        }
        if let Some(b) = &mut self.life {
            b.close_opening(opening);
        }
        if let Some(b) = &mut self.secrets {
            b.close_opening(opening);
        }
        if let Some(b) = &mut self.files {
            b.close_opening(opening);
        }
        if let Some(b) = &mut self.background {
            b.close_opening(opening);
        }
        if let Some(b) = &mut self.sockets {
            b.close_opening(opening);
        }
    }

    fn clock(&mut self) -> Option<ClockSample> {
        self.timers.as_mut().map(|t| t.clock())
    }

    fn service(&mut self, op: ServiceOp) {
        match op {
            ServiceOp::TimerSet {
                opening,
                call,
                timer_id,
                delay,
            } => {
                if let Some(b) = &mut self.timers {
                    b.set(opening, call, timer_id, delay);
                }
            }
            ServiceOp::TimerClear { opening, timer_id } => {
                if let Some(b) = &mut self.timers {
                    b.clear(opening, timer_id);
                }
            }
            ServiceOp::LifeBeginTask { token, name } => {
                if let Some(b) = &mut self.life {
                    b.begin_task(token, name, &self.replies);
                } else {
                    refuse_unsupported_service(
                        &self.replies,
                        ServiceOp::LifeBeginTask { token, name },
                        "this host does not support begin_background_task",
                    );
                }
            }
            ServiceOp::LifeEndTask { opening, task_id } => {
                if let Some(b) = &mut self.life {
                    b.end_task(opening, task_id);
                }
            }
            ServiceOp::Secret { token, req } => {
                if let Some(b) = &mut self.secrets {
                    b.handle(token, req, &self.replies);
                } else {
                    refuse_unsupported_service(
                        &self.replies,
                        ServiceOp::Secret { token, req },
                        "this host has no secret store configured",
                    );
                }
            }
            ServiceOp::File { token, req } => {
                if let Some(b) = &mut self.files {
                    b.handle(token, req, &self.replies);
                } else {
                    refuse_unsupported_service(
                        &self.replies,
                        ServiceOp::File { token, req },
                        "this host has no file service configured",
                    );
                }
            }
            ServiceOp::Bg { token, req } => {
                if let Some(b) = &mut self.background {
                    b.handle(token, req, &self.replies);
                } else {
                    refuse_unsupported_service(
                        &self.replies,
                        ServiceOp::Bg { token, req },
                        "this host has no background scheduler configured",
                    );
                }
            }
            op @ (ServiceOp::HttpOpen { .. }
            | ServiceOp::HttpRead { .. }
            | ServiceOp::HttpBodyChunk { .. }
            | ServiceOp::HttpCancel { .. }
            | ServiceOp::Transfer { .. }) => {
                self.http.service(op);
            }
            op @ (ServiceOp::WsConnect { .. }
            | ServiceOp::WsSend { .. }
            | ServiceOp::WsRead { .. }
            | ServiceOp::WsClose { .. }) => {
                if let Some(b) = &mut self.sockets {
                    b.handle(op);
                } else {
                    refuse_unsupported_service(
                        &self.replies,
                        op,
                        "Add a net.websocket line for this address to grants in app.json",
                    );
                }
            }
        }
    }
}

/// Native OS timer backend using `kqueue` (`NOTE_CRITICAL`) on Apple and `timerfd` on Linux/Android.
#[cfg(feature = "timers")]
pub struct OsTimerBackend {
    clock: exact_service_timers::SystemClock,
    scheduler: exact_service_timers::OsTimerScheduler,
    active: std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<u64, (u64, u64)>>>,
    by_opening: std::collections::BTreeMap<(u64, u64), u64>,
    next_slot: u64,
}

#[cfg(feature = "timers")]
impl OsTimerBackend {
    pub fn new(replies: Replies) -> Self {
        let active: std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<u64, (u64, u64)>>> =
            std::sync::Arc::default();
        let active_fire = active.clone();
        let scheduler = exact_service_timers::OsTimerScheduler::new(move |slot| {
            let entry = active_fire
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&slot);
            if let Some((opening, timer_id)) = entry {
                replies.fire_timer(opening, timer_id);
            }
        });
        Self {
            clock: exact_service_timers::SystemClock::new(),
            scheduler,
            active,
            by_opening: std::collections::BTreeMap::new(),
            next_slot: 0,
        }
    }
}

#[cfg(feature = "timers")]
pub fn clock_sample_from_snapshot(snap: exact_service_timers::ClockSnapshot) -> ClockSample {
    let mut entropy = [0u32; 8];
    if let Some(bytes) = snap.random {
        for (i, chunk) in bytes.chunks_exact(4).enumerate() {
            entropy[i] = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
    }
    ClockSample {
        wall_secs: snap.wall_secs.max(0) as u64,
        wall_nanos: snap.wall_nanos,
        mono_secs: snap.mono_secs,
        mono_nanos: snap.mono_nanos,
        entropy,
    }
}

#[cfg(feature = "timers")]
impl TimerBackend for OsTimerBackend {
    fn clock(&mut self) -> ClockSample {
        clock_sample_from_snapshot(self.clock.snapshot(true))
    }

    fn set(&mut self, opening: u64, _: u64, timer_id: u64, delay: Duration) {
        self.next_slot = self.next_slot.wrapping_add(1).max(1);
        let slot = self.next_slot;
        if let Some(old) = self.by_opening.insert((opening, timer_id), slot) {
            self.active
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&old);
            self.scheduler.clear(old);
        }
        self.active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(slot, (opening, timer_id));
        self.scheduler.set(slot, delay);
    }

    fn clear(&mut self, opening: u64, timer_id: u64) {
        if let Some(slot) = self.by_opening.remove(&(opening, timer_id)) {
            self.active
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&slot);
            self.scheduler.clear(slot);
        }
    }

    fn close_opening(&mut self, opening: u64) {
        let slots: Vec<u64> = self
            .by_opening
            .extract_if(.., |&(op, _), _| op == opening)
            .map(|(_, slot)| slot)
            .collect();
        if slots.is_empty() {
            return;
        }
        let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        for slot in slots {
            active.remove(&slot);
            self.scheduler.clear(slot);
        }
    }
}

/// Grant-checked secrets + hardware keys backend wrapping [`exact_service_secrets::native::GrantedSecrets`].
#[cfg(feature = "secrets")]
pub struct NativeSecretBackend {
    secrets: std::sync::Arc<exact_service_secrets::native::GrantedSecrets>,
    in_flight: std::sync::Arc<std::sync::Mutex<std::collections::BTreeSet<(u64, u64)>>>,
}

#[cfg(feature = "secrets")]
impl NativeSecretBackend {
    pub fn new(secrets: std::sync::Arc<exact_service_secrets::native::GrantedSecrets>) -> Self {
        Self {
            secrets,
            in_flight: std::sync::Arc::default(),
        }
    }

    fn map_accessible(code: u8) -> exact_service_secrets::native::Accessible {
        use exact_library_carrier::abi::secret_accessible as sa;
        use exact_service_secrets::native::Accessible;
        match code {
            sa::AFTER_FIRST_UNLOCK => Accessible::AfterFirstUnlock,
            sa::WHEN_UNLOCKED_THIS_DEVICE_ONLY => Accessible::WhenUnlockedThisDeviceOnly,
            sa::WHEN_UNLOCKED => Accessible::WhenUnlocked,
            sa::WHEN_PASSCODE_SET_THIS_DEVICE_ONLY => Accessible::WhenPasscodeSetThisDeviceOnly,
            _ => Accessible::AfterFirstUnlockThisDeviceOnly,
        }
    }

    fn map_unlock(code: u8) -> exact_service_secrets::native::UnlockPolicy {
        use exact_library_carrier::abi::secret_unlock as su;
        use exact_service_secrets::native::UnlockPolicy;
        match code {
            su::USER_PRESENCE => UnlockPolicy::UserPresence,
            su::BIOMETRY_ANY => UnlockPolicy::BiometryAny,
            su::BIOMETRY_CURRENT_SET => UnlockPolicy::BiometryCurrentSet,
            su::DEVICE_PASSCODE => UnlockPolicy::DevicePasscode,
            _ => UnlockPolicy::None,
        }
    }

    fn run_request(
        secrets: &exact_service_secrets::native::GrantedSecrets,
        scope: (u64, u64),
        req: SecretRequest,
    ) -> exact_library_carrier::ServiceReply {
        use exact_library_carrier::abi::secret_action as act;
        use exact_library_carrier::{SecretReply, ServiceError, ServiceReply, Table};
        use exact_plan::Value;
        use exact_service_secrets::native::{
            KeyAlgorithm, KeyInfo, KeyOptions, SecretError, SecretOptions,
        };

        let opts = SecretOptions {
            accessible: Self::map_accessible(req.options.accessible),
            unlock: Self::map_unlock(req.options.unlock),
            prompt: req.options.prompt.clone(),
            access_group: req.options.access_group.clone(),
            scope,
        };
        let kopts = KeyOptions {
            algorithm: KeyAlgorithm::P256,
            unlock: opts.unlock,
            prompt: opts.prompt.clone(),
            access_group: opts.access_group.clone(),
            require_hardware: req.options.require_hardware,
            scope,
        };
        let map_err = |e: SecretError| ServiceError::new(e.code, e.message);
        let key_meta = |info: &KeyInfo| {
            Value::list(vec![
                Value::str("P-256"),
                Value::Bool(info.hardware_backed),
                Value::Bool(info.strong_box),
            ])
        };

        let res = match req.action {
            act::READ => secrets.read(&req.key, &opts).map(|opt| match opt {
                Some(bytes) => SecretReply {
                    data: Some(Table::new(&bytes)),
                    meta: Value::Bool(true).to_bytes(),
                },
                None => SecretReply {
                    data: None,
                    meta: Value::Bool(false).to_bytes(),
                },
            }),
            act::WRITE => {
                let bytes = req.data.as_ref().map_or(&[][..], Table::bytes);
                secrets.write(&req.key, bytes, &opts).map(|()| SecretReply {
                    data: None,
                    meta: Value::Unit.to_bytes(),
                })
            }
            act::DELETE => secrets.delete(&req.key, &opts).map(|()| SecretReply {
                data: None,
                meta: Value::Unit.to_bytes(),
            }),
            act::KEY_MAKE => secrets.key_make(&req.key, &kopts).map(|info| SecretReply {
                meta: key_meta(&info).to_bytes(),
                data: Some(Table::new(&info.public_key)),
            }),
            act::KEY_PUBLIC => secrets.key_public(&req.key, &kopts).map(|opt| match opt {
                Some(info) => SecretReply {
                    meta: Value::Option(Some(std::rc::Rc::new(key_meta(&info)))).to_bytes(),
                    data: Some(Table::new(&info.public_key)),
                },
                None => SecretReply {
                    meta: Value::Option(None).to_bytes(),
                    data: None,
                },
            }),
            act::KEY_SIGN => {
                let data = req.data.as_ref().map_or(&[][..], Table::bytes);
                secrets
                    .key_sign(&req.key, data, &kopts)
                    .map(|sig| SecretReply {
                        data: Some(Table::new(&sig)),
                        meta: Value::Unit.to_bytes(),
                    })
            }
            act::KEY_DECRYPT => {
                let ct = req.data.as_ref().map_or(&[][..], Table::bytes);
                secrets
                    .key_decrypt(&req.key, ct, &kopts)
                    .map(|pt| SecretReply {
                        data: Some(Table::new(&pt)),
                        meta: Value::Unit.to_bytes(),
                    })
            }
            act::KEY_AGREE => {
                let peer = req.data.as_ref().map_or(&[][..], Table::bytes);
                secrets
                    .key_agree(&req.key, peer, &kopts)
                    .map(|shared| SecretReply {
                        data: Some(Table::new(&shared)),
                        meta: Value::Unit.to_bytes(),
                    })
            }
            act::KEY_DELETE => secrets.key_delete(&req.key, &kopts).map(|()| SecretReply {
                data: None,
                meta: Value::Unit.to_bytes(),
            }),
            other => Err(SecretError::new(
                "E_INVALID",
                format!("unknown secret action {other}"),
            )),
        };
        ServiceReply::Secret(res.map_err(map_err))
    }
}

#[cfg(feature = "secrets")]
impl SecretBackend for NativeSecretBackend {
    fn handle(&mut self, token: Token, req: SecretRequest, replies: &Replies) {
        use exact_library_carrier::abi::secret_unlock as su;
        let scope = (token.opening(), token.request_id());
        // Interactive unlock prompts (biometry/passcode) wait for user action, so run them off
        // the library's turn thread; non-interactive store reads/writes run directly without
        // thread-spawn overhead.
        if req.options.unlock != su::NONE {
            let secrets = self.secrets.clone();
            let replies = replies.clone();
            let in_flight = self.in_flight.clone();
            in_flight
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(scope);
            let _ = std::thread::Builder::new()
                .name("exact-secret-unlock".into())
                .spawn(move || {
                    let reply = Self::run_request(&secrets, scope, req);
                    in_flight
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&scope);
                    replies.give_service(token, reply);
                });
        } else {
            let reply = Self::run_request(&self.secrets, scope, req);
            replies.give_service(token, reply);
        }
    }

    fn stop(&mut self, token: Token) {
        let scope = (token.opening(), token.request_id());
        if self
            .in_flight
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&scope)
        {
            self.secrets.cancel_request(scope.0, scope.1);
        }
    }

    fn close_opening(&mut self, opening: u64) {
        self.in_flight
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|&(op, _)| op != opening);
        self.secrets.cancel_opening(opening);
    }
}

/// Native host file service backend wrapping [`exact_service_files::HostFileService`].
#[cfg(feature = "files")]
pub struct NativeFileBackend {
    service: std::sync::Arc<exact_service_files::HostFileService>,
    watch_owners: std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<u64, u64>>>,
    in_flight_picks: std::sync::Arc<std::sync::Mutex<std::collections::BTreeSet<(u64, u64)>>>,
    opening_leases: std::collections::BTreeMap<u64, Vec<u64>>,
}

#[cfg(feature = "files")]
impl NativeFileBackend {
    pub fn new(
        folders: exact_service_files::AppFolders,
        assets: std::sync::Arc<dyn exact_service_files::AssetBackend>,
        picker: std::sync::Arc<dyn exact_service_files::PickedBackend>,
        replies: Replies,
    ) -> Self {
        let watch_owners: std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<u64, u64>>> =
            std::sync::Arc::default();
        let owners = watch_owners.clone();
        let service = std::sync::Arc::new(exact_service_files::HostFileService::new(
            folders,
            assets,
            picker,
            move |change| {
                let opening = owners
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&change.watch_id)
                    .copied();
                if let Some(opening) = opening {
                    replies.push_file_changed(
                        opening,
                        exact_library_carrier::FileChangeEvent {
                            watch_id: change.watch_id,
                            kind: change.kind as u8,
                            path: change.path.to_string_lossy().into_owned(),
                        },
                    );
                }
            },
        ));
        Self {
            service,
            watch_owners,
            in_flight_picks: std::sync::Arc::default(),
            opening_leases: std::collections::BTreeMap::new(),
        }
    }
}

#[cfg(feature = "files")]
impl FileBackend for NativeFileBackend {
    fn handle(&mut self, token: Token, req: FileRequest, replies: &Replies) {
        use exact_library_carrier::abi::file_action as act;
        use exact_library_carrier::{FileReply, ServiceError, ServiceReply, Table};
        use exact_plan::Value;
        use exact_service_files::PickRequest;

        let map_err = |e: exact_service_files::FileError| ServiceError::new(e.code, e.message);
        let opt_path = |p: Option<std::path::PathBuf>| match p {
            Some(path) => {
                Value::Option(Some(std::rc::Rc::new(Value::str(&path.to_string_lossy()))))
            }
            None => Value::Option(None),
        };
        let extra = Value::from_bytes(&req.extra).unwrap_or(Value::Unit);

        if req.action == act::PICK {
            let mut pick = PickRequest {
                persist: true,
                ..PickRequest::default()
            };
            if let Value::List(items) = &extra {
                if let Some(Value::Bool(dir)) = items.first() {
                    pick.is_dir = *dir;
                }
                if let Some(Value::Bool(multi)) = items.get(1) {
                    pick.multiple = *multi;
                }
                if let Some(Value::List(types)) = items.get(2) {
                    pick.types = types
                        .iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect();
                }
                if let Some(Value::Bool(writable)) = items.get(3) {
                    pick.writable = *writable;
                }
            }
            let service = self.service.clone();
            let replies = replies.clone();
            let in_flight = self.in_flight_picks.clone();
            let opening = token.opening();
            let request_id = token.request_id();
            let scope = (opening, request_id);
            in_flight
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(scope);
            let _ = std::thread::Builder::new()
                .name("exact-file-pick".into())
                .spawn(move || {
                    let res = service.pick_for(opening, request_id, &pick).map(|items| {
                        let encoded = items
                            .into_iter()
                            .map(|item| {
                                Value::list(vec![
                                    Value::str(&item.bookmark),
                                    Value::str(&item.name),
                                    Value::Bool(item.is_dir),
                                    opt_path(item.path),
                                ])
                            })
                            .collect();
                        FileReply {
                            data: None,
                            meta: Value::List(encoded).to_bytes(),
                        }
                    });
                    in_flight
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&scope);
                    replies.give_service(token, ServiceReply::File(res.map_err(map_err)));
                });
            return;
        }

        let res = match req.action {
            act::DIRS => self.service.dirs().map(|dirs| FileReply {
                data: None,
                meta: Value::list(vec![
                    Value::str(&dirs.data.to_string_lossy()),
                    Value::str(&dirs.caches.to_string_lossy()),
                    Value::str(&dirs.temp.to_string_lossy()),
                    opt_path(dirs.shared),
                    opt_path(dirs.assets),
                ])
                .to_bytes(),
            }),
            act::ASSET => self.service.read_asset(&req.arg).map(|bytes| FileReply {
                data: Some(Table::new(&bytes)),
                meta: Value::Unit.to_bytes(),
            }),
            act::OPEN_PICKED => {
                let writable = matches!(extra, Value::Bool(true));
                self.service.open_picked(&req.arg, writable).map(|item| {
                    if item.lease_id != 0 {
                        self.opening_leases
                            .entry(token.opening())
                            .or_default()
                            .push(item.lease_id);
                    }
                    FileReply {
                        data: None,
                        meta: Value::list(vec![
                            Value::Number(item.lease_id as f64),
                            opt_path(item.path),
                            match item.fd {
                                Some(fd) => Value::Option(Some(std::rc::Rc::new(Value::Number(
                                    f64::from(fd),
                                )))),
                                None => Value::Option(None),
                            },
                        ])
                        .to_bytes(),
                    }
                })
            }
            act::CLOSE_PICKED => {
                let lease_id = match extra {
                    Value::Number(n) if n >= 0.0 => n as u64,
                    _ => 0,
                };
                if lease_id != 0 {
                    if let Some(leases) = self.opening_leases.get_mut(&token.opening()) {
                        leases.retain(|&id| id != lease_id);
                    }
                    self.service.release_picked(lease_id);
                }
                Ok(FileReply {
                    data: None,
                    meta: Value::Unit.to_bytes(),
                })
            }
            act::WATCH_START => {
                let recursive = matches!(extra, Value::Bool(true));
                let path = std::path::Path::new(&req.arg);
                self.service.watch(path, recursive).map(|watch_id| {
                    self.watch_owners
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(watch_id, token.opening());
                    FileReply {
                        data: None,
                        meta: Value::Number(watch_id as f64).to_bytes(),
                    }
                })
            }
            act::WATCH_STOP => {
                let watch_id = match extra {
                    Value::Number(n) if n >= 0.0 => n as u64,
                    _ => 0,
                };
                if watch_id != 0 {
                    self.watch_owners
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&watch_id);
                    self.service.unwatch(watch_id);
                }
                Ok(FileReply {
                    data: None,
                    meta: Value::Unit.to_bytes(),
                })
            }
            act::PRIVATE_READ => self.service.private_read(&req.arg).map(|opt| match opt {
                Some(bytes) => FileReply {
                    data: Some(Table::new(&bytes)),
                    meta: Value::Bool(true).to_bytes(),
                },
                None => FileReply {
                    data: None,
                    meta: Value::Bool(false).to_bytes(),
                },
            }),
            act::PRIVATE_WRITE => {
                let bytes = req.data.as_ref().map_or(&[][..], Table::bytes);
                self.service
                    .private_write(&req.arg, bytes)
                    .map(|()| FileReply {
                        data: None,
                        meta: Value::Unit.to_bytes(),
                    })
            }
            act::PRIVATE_REMOVE => self.service.private_remove(&req.arg).map(|()| FileReply {
                data: None,
                meta: Value::Unit.to_bytes(),
            }),
            act::PRIVATE_LIST => self.service.private_list(&req.arg).map(|names| FileReply {
                data: None,
                meta: Value::List(names.into_iter().map(|n| Value::str(&n)).collect()).to_bytes(),
            }),
            other => Err(exact_service_files::FileError::new(
                "E_INVALID",
                format!("unknown file action {other}"),
            )),
        };
        replies.give_service(token, ServiceReply::File(res.map_err(map_err)));
    }

    fn stop(&mut self, token: Token) {
        let scope = (token.opening(), token.request_id());
        if self
            .in_flight_picks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&scope)
        {
            self.service.cancel_pick(scope.0, scope.1);
        }
    }

    fn close_opening(&mut self, opening: u64) {
        self.in_flight_picks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|&(op, _)| op != opening);
        self.service.cancel_opening(opening);
        if let Some(leases) = self.opening_leases.remove(&opening) {
            for lease in leases {
                self.service.release_picked(lease);
            }
        }
        let watches: Vec<u64> = {
            let mut owners = self.watch_owners.lock().unwrap_or_else(|e| e.into_inner());
            owners
                .extract_if(.., |_, &mut op| op == opening)
                .map(|(id, _)| id)
                .collect()
        };
        for watch_id in watches {
            self.service.unwatch(watch_id);
        }
    }
}
