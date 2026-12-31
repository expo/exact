//! Linux lifecycle backend for compiled app code (LLP 1279 step 5d, P12).
//!
//! Subscribes to `org.freedesktop.login1.Manager.PrepareForSleep(bool)` on the system D-Bus
//! asynchronously (without blocking startup), and acquires a `logind` sleep delay inhibitor lock
//! (`Inhibit("sleep", ..., "delay")`) off the turn thread for `life::begin_background_task`.

use super::{
    linux_dbus::{close_if_private, connect_bus},
    DesktopLifePusher,
};
use exact_library_session::{
    abi, services::LifeBackend, LifeEvent, LifeTaskReply, Replies, ServiceReply, Token,
};
use gio::{
    glib::{self, prelude::*, variant::Handle},
    prelude::*,
};
use std::{
    collections::BTreeMap,
    os::fd::OwnedFd,
    sync::{mpsc, Arc, Mutex},
    thread::{self, JoinHandle},
};

struct ActiveTask {
    opening: u64,
    inhibit_fd: Option<OwnedFd>,
}

struct SharedLifeState {
    tasks: Mutex<BTreeMap<u64, ActiveTask>>,
    replies: Replies,
    life_pusher: DesktopLifePusher,
}

struct MonitorControl {
    quit_requested: bool,
    cancellable: gio::Cancellable,
    ctx_loop: Option<(glib::MainContext, glib::MainLoop)>,
}

struct LoopHandle {
    control: Arc<Mutex<MonitorControl>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for LoopHandle {
    fn drop(&mut self) {
        let (cancellable, ctx_loop) = {
            let mut st = self.control.lock().unwrap_or_else(|e| e.into_inner());
            st.quit_requested = true;
            (st.cancellable.clone(), st.ctx_loop.clone())
        };
        cancellable.cancel();
        if let Some((ctx, main_loop)) = ctx_loop {
            ctx.invoke(move || main_loop.quit());
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

struct BeginTaskJob {
    token: Token,
    task_id: u64,
    name: String,
    replies: Replies,
}

fn take_sleep_inhibit_fd(
    app_id: &str,
    bus_override: Option<&str>,
    reason: &str,
) -> Option<OwnedFd> {
    let (conn, is_private) =
        connect_bus(gio::BusType::System, bus_override, gio::Cancellable::NONE).ok()?;
    let why = if reason.is_empty() {
        "finishing app work"
    } else {
        reason
    };
    let res = conn
        .call_with_unix_fd_list_sync(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            "Inhibit",
            Some(&("sleep", app_id, why, "delay").to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            2_000,
            gio::UnixFDList::NONE,
            gio::Cancellable::NONE,
        )
        .ok()
        .and_then(|(reply, fds)| {
            let (Handle(idx),) = reply.get::<(Handle,)>()?;
            fds?.get(idx).ok()
        });
    close_if_private(&conn, is_private);
    res
}

/// Per-session Linux `logind` lifecycle & sleep-inhibitor backend (P12).
pub struct LinuxLifeBackend {
    app_id: String,
    bus_override: Option<String>,
    shared: Arc<SharedLifeState>,
    next_id: u64,
    task_tx: Option<mpsc::Sender<BeginTaskJob>>,
    _monitor: Option<LoopHandle>,
}

impl LinuxLifeBackend {
    pub fn new(app_id: String, replies: Replies, life_pusher: DesktopLifePusher) -> Self {
        let bus_override = std::env::var("EXACT_LINUX_LOGIND_BUS")
            .ok()
            .filter(|s| !s.is_empty());
        Self::new_with_bus(app_id, replies, life_pusher, bus_override)
    }

    pub fn new_with_bus(
        app_id: String,
        replies: Replies,
        life_pusher: DesktopLifePusher,
        bus_override: Option<String>,
    ) -> Self {
        let shared = Arc::new(SharedLifeState {
            tasks: Mutex::new(BTreeMap::new()),
            replies,
            life_pusher,
        });
        let monitor = start_logind_monitor(shared.clone(), bus_override.clone());
        Self {
            app_id,
            bus_override,
            shared,
            next_id: 0,
            task_tx: None,
            _monitor: monitor,
        }
    }

    fn task_sender(&mut self) -> Option<&mpsc::Sender<BeginTaskJob>> {
        if self.task_tx.is_none() {
            let (tx, rx) = mpsc::channel::<BeginTaskJob>();
            let app_id = self.app_id.clone();
            let bus_override = self.bus_override.clone();
            let shared = self.shared.clone();
            if thread::Builder::new()
                .name("exact-linux-life-task".into())
                .spawn(move || {
                    while let Ok(job) = rx.recv() {
                        let inhibit_fd =
                            take_sleep_inhibit_fd(&app_id, bus_override.as_deref(), &job.name);
                        let still_live = {
                            let mut tasks = shared.tasks.lock().unwrap_or_else(|e| e.into_inner());
                            if let Some(slot) = tasks
                                .get_mut(&job.task_id)
                                .filter(|t| t.opening == job.token.opening())
                            {
                                slot.inhibit_fd = inhibit_fd;
                                true
                            } else {
                                drop(inhibit_fd);
                                false
                            }
                        };
                        if still_live {
                            job.replies.give_service(
                                job.token,
                                ServiceReply::LifeTask(Ok(LifeTaskReply {
                                    task_id: job.task_id,
                                    remaining_ms: None,
                                })),
                            );
                        }
                    }
                })
                .is_ok()
            {
                self.task_tx = Some(tx);
            }
        }
        self.task_tx.as_ref()
    }
}

impl LifeBackend for LinuxLifeBackend {
    fn begin_task(&mut self, token: Token, name: String, replies: &Replies) {
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let task_id = self.next_id;
        self.shared
            .tasks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                task_id,
                ActiveTask {
                    opening: token.opening(),
                    inhibit_fd: None,
                },
            );
        let job = BeginTaskJob {
            token,
            task_id,
            name,
            replies: replies.clone(),
        };
        if self
            .task_sender()
            .and_then(|tx| tx.send(job).ok())
            .is_none()
        {
            replies.give_service(
                token,
                ServiceReply::LifeTask(Ok(LifeTaskReply {
                    task_id,
                    remaining_ms: None,
                })),
            );
        }
    }

    fn end_task(&mut self, opening: u64, task_id: u64) {
        let mut tasks = self.shared.tasks.lock().unwrap_or_else(|e| e.into_inner());
        if tasks.get(&task_id).is_some_and(|t| t.opening == opening) {
            tasks.remove(&task_id);
        }
    }

    fn close_opening(&mut self, opening: u64) {
        self.shared
            .tasks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|_, t| t.opening != opening);
    }
}

fn start_logind_monitor(
    shared: Arc<SharedLifeState>,
    bus_override: Option<String>,
) -> Option<LoopHandle> {
    let cancellable = gio::Cancellable::new();
    let control = Arc::new(Mutex::new(MonitorControl {
        quit_requested: false,
        cancellable: cancellable.clone(),
        ctx_loop: None,
    }));
    let worker_ctrl = control.clone();
    let thread = thread::Builder::new()
        .name("exact-linux-life".into())
        .spawn(move || {
            let ctx = glib::MainContext::new();
            let _ = ctx.with_thread_default(|| {
                let main_loop = glib::MainLoop::new(Some(&ctx), false);
                let Ok((conn, is_private)) = connect_bus(
                    gio::BusType::System,
                    bus_override.as_deref(),
                    Some(&cancellable),
                ) else {
                    return;
                };
                let state = shared.clone();
                let _sub = conn.subscribe_to_signal(
                    Some("org.freedesktop.login1"),
                    Some("org.freedesktop.login1.Manager"),
                    Some("PrepareForSleep"),
                    Some("/org/freedesktop/login1"),
                    None,
                    gio::DBusSignalFlags::NONE,
                    move |sig| {
                        let Some((starting,)) = sig.parameters.get::<(bool,)>() else {
                            return;
                        };
                        if starting {
                            let expiring: Vec<(u64, u64)> = state
                                .tasks
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .iter()
                                .map(|(&id, t)| (t.opening, id))
                                .collect();
                            for (opening, task_id) in expiring {
                                state.replies.push_life(
                                    Some(opening),
                                    LifeEvent {
                                        kind: abi::life_kind::TASK_EXPIRING,
                                        task_id,
                                    },
                                );
                            }
                            state.life_pusher.set_system_awake(false);
                        } else {
                            state.life_pusher.set_system_awake(true);
                        }
                    },
                );
                let should_run = {
                    let mut st = worker_ctrl.lock().unwrap_or_else(|e| e.into_inner());
                    if st.quit_requested {
                        false
                    } else {
                        st.ctx_loop = Some((ctx.clone(), main_loop.clone()));
                        true
                    }
                };
                if should_run {
                    main_loop.run();
                }
                worker_ctrl
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .ctx_loop = None;
                drop(_sub);
                close_if_private(&conn, is_private);
            });
        })
        .ok()?;
    Some(LoopHandle {
        control,
        thread: Some(thread),
    })
}
