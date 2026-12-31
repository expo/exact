use super::*;

#[derive(Default)]
pub(super) struct ClockState {
    pub(super) has_clock: bool,
    pub(super) wall_secs: u64,
    pub(super) wall_nanos: u32,
    pub(super) mono_secs: u64,
    pub(super) mono_nanos: u32,
    pub(super) rng: ChaChaRng,
}

impl Runtime {
    pub fn wall_duration(&self) -> Duration {
        let clock = self.clock.borrow();
        if clock.has_clock {
            return Duration::new(clock.wall_secs, clock.wall_nanos);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
        }
        #[cfg(target_arch = "wasm32")]
        {
            Duration::ZERO
        }
    }

    pub fn mono_duration(&self) -> Duration {
        let clock = self.clock.borrow();
        Duration::new(clock.mono_secs, clock.mono_nanos)
    }

    pub fn fill_random(&self, dest: &mut [u8]) {
        self.clock.borrow_mut().rng.fill(dest);
    }

    pub fn set_timer(&self, delay: Duration) -> (u64, Slot<()>) {
        let call = self.call.get();
        let timer_id = self.next_timer.get() + 1;
        self.next_timer.set(timer_id);
        let slot = Slot::new();
        self.timers
            .borrow_mut()
            .insert(timer_id, (call, slot.clone()));
        let fields = [
            Value::Number(timer_id as f64),
            Value::Number(delay.as_secs() as f64),
            Value::Number(f64::from(delay.subsec_nanos())),
        ];
        self.work.borrow_mut().push_back(self.work(
            call,
            abi::work::TIMER_SET,
            fields,
            WorkPayload::Record,
        ));
        (timer_id, slot)
    }

    pub fn clear_timer(&self, timer_id: u64) {
        if self.timers.borrow_mut().remove(&timer_id).is_some() {
            self.work.borrow_mut().push_back(Work {
                call: abi::SESSION,
                refuse: WasmRefuse::Ignore,
                fields: vec![
                    Value::Number(f64::from(abi::work::TIMER_CLEAR)),
                    Value::Number(timer_id as f64),
                ],
                payload: WorkPayload::Record,
            });
        }
    }

    pub fn life_state(&self) -> life::State {
        match self.life_state.get() {
            abi::life_kind::BACKGROUND => life::State::Background,
            _ => life::State::Foreground,
        }
    }

    pub fn subscribe_life(&self) -> u64 {
        let id = self.next_life_sub.get() + 1;
        self.next_life_sub.set(id);
        self.life_subs
            .borrow_mut()
            .insert(id, (VecDeque::new(), None));
        id
    }

    pub fn unsubscribe_life(&self, sub_id: u64) {
        self.life_subs.borrow_mut().remove(&sub_id);
    }

    pub fn poll_life(&self, sub_id: u64, cx: &mut Context<'_>) -> Poll<Option<life::Event>> {
        let mut subs = self.life_subs.borrow_mut();
        let Some((queue, waker)) = subs.get_mut(&sub_id) else {
            return Poll::Ready(None);
        };
        if let Some(ev) = queue.pop_front() {
            Poll::Ready(Some(ev))
        } else {
            *waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }

    pub fn begin_life_task(
        &self,
        name: String,
    ) -> impl Future<Output = Result<(u64, Option<u64>), Error>> {
        let (call, number) = self.next_request();
        let slot = Slot::new();
        self.service_replies
            .borrow_mut()
            .insert(number, (call, ServiceSlot::LifeTask(slot.clone())));
        let fields = [Value::Number(number as f64), Value::Text(name)];
        self.work.borrow_mut().push_back(Work {
            refuse: WasmRefuse::Service(number),
            ..self.work(
                call,
                abi::work::LIFE_BEGIN_TASK,
                fields,
                WorkPayload::Record,
            )
        });
        slot.wait()
    }

    pub fn end_life_task(&self, task_id: u64) {
        self.work.borrow_mut().push_back(Work {
            call: abi::SESSION,
            refuse: WasmRefuse::Ignore,
            fields: vec![
                Value::Number(f64::from(abi::work::LIFE_END_TASK)),
                Value::Number(task_id as f64),
            ],
            payload: WorkPayload::Record,
        });
    }

    pub fn secret_op(
        &self,
        action: u8,
        key: String,
        data: Option<Vec<u8>>,
        options: Value,
    ) -> impl Future<Output = Result<(Option<Vec<u8>>, Value), Error>> {
        let (call, number) = self.next_request();
        let slot = Slot::new();
        self.service_replies
            .borrow_mut()
            .insert(number, (call, ServiceSlot::Secret(slot.clone())));
        let payload = match data {
            Some(bytes) => WorkPayload::ViewAt { index: 5, bytes },
            None => WorkPayload::Record,
        };
        let fields = [
            Value::Number(number as f64),
            Value::Number(f64::from(action)),
            Value::Text(key),
            Value::Option(None),
            options,
        ];
        self.work.borrow_mut().push_back(Work {
            refuse: WasmRefuse::Service(number),
            ..self.work(call, abi::work::SECRET, fields, payload)
        });
        slot.wait()
    }

    pub fn file_op(
        &self,
        action: u8,
        arg: String,
        data: Option<Vec<u8>>,
        extra: Value,
    ) -> impl Future<Output = Result<(Option<Vec<u8>>, Value), Error>> {
        let (call, number) = self.next_request();
        let slot = Slot::new();
        let service_slot = match action {
            abi::file_action::OPEN_PICKED => ServiceSlot::FileOpenPicked(slot.clone()),
            abi::file_action::WATCH_START => ServiceSlot::FileWatchStart(slot.clone()),
            _ => ServiceSlot::File(slot.clone()),
        };
        self.service_replies
            .borrow_mut()
            .insert(number, (call, service_slot));
        let payload = match data {
            Some(bytes) => WorkPayload::ViewAt { index: 5, bytes },
            None => WorkPayload::Record,
        };
        let fields = [
            Value::Number(number as f64),
            Value::Number(f64::from(action)),
            Value::Text(arg),
            Value::Option(None),
            extra,
        ];
        self.work.borrow_mut().push_back(Work {
            refuse: WasmRefuse::Service(number),
            ..self.work(call, abi::work::FILE, fields, payload)
        });
        slot.wait()
    }

    pub fn close_picked_lease(&self, lease_id: u64) {
        let (_, number) = self.next_request();
        let fields = [
            Value::Number(number as f64),
            Value::Number(f64::from(abi::file_action::CLOSE_PICKED)),
            Value::Text(String::new()),
            Value::Option(None),
            Value::Number(lease_id as f64),
        ];
        self.work.borrow_mut().push_back(Work {
            refuse: WasmRefuse::Ignore,
            ..self.work(abi::SESSION, abi::work::FILE, fields, WorkPayload::Record)
        });
    }

    pub fn register_watch(&self, watch_id: u64) {
        self.watchers
            .borrow_mut()
            .entry(watch_id)
            .or_insert_with(|| (VecDeque::new(), None));
    }

    pub fn poll_watch(&self, watch_id: u64, cx: &mut Context<'_>) -> Poll<Option<files::Change>> {
        let mut watchers = self.watchers.borrow_mut();
        let Some((queue, waker)) = watchers.get_mut(&watch_id) else {
            return Poll::Ready(None);
        };
        if let Some(ev) = queue.pop_front() {
            Poll::Ready(Some(ev))
        } else {
            *waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }

    pub fn stop_watch(&self, watch_id: u64) {
        self.watchers.borrow_mut().remove(&watch_id);
        let (_, number) = self.next_request();
        let fields = [
            Value::Number(number as f64),
            Value::Number(f64::from(abi::file_action::WATCH_STOP)),
            Value::Text(String::new()),
            Value::Option(None),
            Value::Number(watch_id as f64),
        ];
        self.work.borrow_mut().push_back(Work {
            refuse: WasmRefuse::Ignore,
            ..self.work(abi::SESSION, abi::work::FILE, fields, WorkPayload::Record)
        });
    }

    pub fn bg_op(
        &self,
        action: u8,
        task_id: String,
        extra: Value,
    ) -> impl Future<Output = Result<Value, Error>> {
        let (call, number) = self.next_request();
        let slot = Slot::new();
        self.service_replies
            .borrow_mut()
            .insert(number, (call, ServiceSlot::Bg(slot.clone())));
        let fields = [
            Value::Number(number as f64),
            Value::Number(f64::from(action)),
            Value::Text(task_id),
            extra,
        ];
        self.work.borrow_mut().push_back(Work {
            refuse: WasmRefuse::Service(number),
            ..self.work(call, abi::work::BG, fields, WorkPayload::Record)
        });
        slot.wait()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn submit_blocking(
        &self,
        job: Box<dyn FnOnce() + Send + 'static>,
    ) -> Result<(), std::io::Error> {
        let mut pool = self.blocking_pool.borrow_mut();
        pool.get_or_insert_with(crate::blocking::Pool::new)
            .submit(job)
    }
}
