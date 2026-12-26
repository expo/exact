//! Play `transition` and `animation` on the window's frame clock. A step moves the widget
//! that layout has placed, so it draws again and takes the pointer there without a layout.
use super::*;
use exact_motion::{Animations, Change, Engine, Property as Slot, Transitions, Value};
use gtk4::graphene::Point;
use std::fmt::Write;
use std::rc::Weak;

/// The values a box is styled with, and how it comes to them.
#[derive(Clone, PartialEq)]
pub(super) struct Motion {
    translate: Value,
    scale: Value,
    rotate: Value,
    transitions: Transitions,
    animations: Animations,
}

impl Motion {
    pub fn read(
        style: exact_core_engine::MotionStyle,
        plan: &exact_plan::Plan,
    ) -> Result<Box<Self>, String> {
        let [x, y, across, down] = style.translate.map(f64::from);
        let [wide, high] = style.scale.map(f64::from);
        let transitions = style.transition.map(|text| Transitions::parse(&text));
        let animations = style.animation.map(|text| {
            exact_core_plan::named_animations(plan, &text)
                .ok_or_else(|| format!("Linux cannot read the animation {text:?}"))
        });
        Ok(Box::new(Self {
            translate: Value::four(x, y, across, down),
            scale: Value::new(wide, high),
            rotate: Value::scalar(style.degrees.into()),
            transitions: transitions
                .transpose()
                .map_err(|e| e.to_string())?
                .unwrap_or(Transitions::NONE),
            animations: animations.transpose()?.unwrap_or(Animations::NONE),
        }))
    }
}

/// Only a presenter with the motion runner links the player.
pub(super) trait Play {
    /// Take the box's new values, and draw it where it is on the way there.
    fn place(&self, c: &Control, widget: &Widget);
    /// Every box of the frame is placed.
    fn commit(&self);
}

struct Moved {
    widget: Widget,
    size: (i32, i32),
    animations: Animations,
    paint: exact_scene::Paint,
    shown: [Value; 5],
    cover: native::Background,
    /// GTK last placed the widget away from its layout.
    posed: Cell<bool>,
    kept: bool,
}

const SLOTS: [Slot; 5] = [
    Slot::Opacity,
    Slot::Translate,
    Slot::Scale,
    Slot::Rotate,
    Slot::BackgroundColor,
];

impl Moved {
    fn show(&mut self, slot: Slot, value: Value) {
        self.shown[SLOTS.iter().position(|s| *s == slot).unwrap()] = value;
        match slot {
            Slot::Opacity => self.widget.set_opacity(value.x.clamp(0., 1.)),
            Slot::BackgroundColor => {
                let fill = u32::from_be_bytes(value.to_rgba8());
                let mut cover = String::new();
                if fill != self.paint.background_light {
                    write!(cover, "background: #{fill:08x}; transition: none;").unwrap();
                    // A box at rest without a fill has no corners of its own.
                    native::push_radii(&mut cover, &self.paint);
                }
                self.cover.cover(&self.widget, cover);
            }
            // GTK still picks a box that a zero factor leaves no area.
            Slot::Scale => self
                .widget
                .set_child_visible(value.x != 0. && value.y != 0.),
            _ => {}
        }
    }

    fn rests(&self) -> bool {
        self.shown[1..4] == [Value::ZERO, Value::new(1., 1.), Value::ZERO]
    }

    /// GTK draws and picks with the transform of the last allocation.
    #[allow(deprecated)]
    fn pose(&self) {
        let rests = self.rests();
        if rests && !self.posed.get() {
            return;
        }
        self.posed.set(!rests);
        let w = &self.widget;
        let Some(parent) = w.parent().and_downcast::<Fixed>() else {
            return;
        };
        let [_, by, scale, turn, _] = self.shown;
        let (wide, high) = (self.size.0 as f32, self.size.1 as f32);
        let part = |pixels: f64, percent: f64, side: f32| {
            pixels as f32 + percent as f32 / 100. * side + side / 2.
        };
        let placed = parent.child_transform(w).unwrap_or_default();
        let transform = placed
            .translate(&Point::new(part(by.x, by.z, wide), part(by.y, by.w, high)))
            .rotate(turn.x as f32)
            .scale(scale.x as f32, scale.y as f32)
            .translate(&Point::new(-wide / 2., -high / 2.));
        let (width, height) = (w.allocated_width(), w.allocated_height());
        w.allocate(width, height, w.allocated_baseline(), Some(transform));
        parent.queue_draw();
    }
}

struct State {
    engine: Engine,
    boxes: HashMap<u64, Moved>,
    still: bool,
}

impl State {
    /// With animations off, a list that ends is over at once, and an endless one never starts.
    fn animate(&mut self, key: u64) {
        let mut list = self.boxes[&key].animations.clone();
        if self.still {
            list.0.retain(|a| a.end_time().is_finite());
            for animation in &mut list.0 {
                (animation.duration, animation.delay) = (0., 0.);
            }
        }
        // `exact check` admits only the lists that the engine reads.
        let _ = self.engine.set_animations(key, &list);
    }

    fn show(&mut self, key: u64) {
        let Some(moved) = self.boxes.get_mut(&key) else {
            return;
        };
        for slot in SLOTS {
            if let Some(value) = self.engine.sampled_value(key, slot) {
                moved.show(slot, value);
            }
        }
    }
}

pub(super) struct Player {
    window: glib::WeakRef<Window>,
    state: RefCell<State>,
    tick: Cell<Option<gtk4::TickCallbackId>>,
    wake: Cell<Option<glib::SourceId>>,
    /// A test steps the clock itself.
    #[cfg(test)]
    pub(super) held: Cell<bool>,
    settings: Cell<Option<(gtk4::Settings, glib::SignalHandlerId)>>,
}

pub(super) fn install(window: &Window) -> Box<dyn Play> {
    Box::new(player(window))
}

pub(super) fn player(window: &Window) -> Rc<Player> {
    let settings = window.settings();
    let mut engine = Engine::new();
    engine
        .set_start_on_frame(true, 0.)
        .expect("zero is a finite time");
    let still = !settings.is_gtk_enable_animations();
    engine.set_still(still);
    let player = Rc::new(Player {
        window: window.downgrade(),
        state: RefCell::new(State {
            engine,
            boxes: HashMap::new(),
            still,
        }),
        tick: Cell::default(),
        wake: Cell::default(),
        #[cfg(test)]
        held: Cell::default(),
        settings: Cell::default(),
    });
    let on = |act: fn(&Rc<Player>)| {
        let weak = Rc::downgrade(&player);
        move || {
            if let Some(player) = Weak::upgrade(&weak) {
                act(&player);
            }
        }
    };
    let setting = on(Player::settle);
    let (shown, hidden) = (on(Player::run), on(Player::stop));
    window.connect_map(move |_| shown());
    window.connect_unmap(move |_| hidden());
    let changed = settings.connect_gtk_enable_animations_notify(move |_| setting());
    player.settings.set(Some((settings, changed)));
    // The window has a clock once it is realized, and GTK gives it its own handlers first.
    let watch = {
        let weak = Rc::downgrade(&player);
        move |window: &Window| {
            let Some(clock) = window.frame_clock() else {
                return;
            };
            let pose = weak.clone();
            clock.connect_local("layout", true, move |_| {
                pose.upgrade()?.pose();
                None
            });
        }
    };
    if window.is_realized() {
        watch(window);
    } else {
        window.connect_realize(watch);
    }
    player
}

impl Player {
    fn pose(&self) {
        self.state.borrow().boxes.values().for_each(Moved::pose);
    }

    /// Draw what moves at `now`, in seconds. Returns when it changes next.
    pub(super) fn step(&self, now: f64) -> Option<f64> {
        let mut state = self.state.borrow_mut();
        let state = &mut *state;
        let now = now.max(state.engine.now());
        state.engine.present_frame(now).ok()?;
        state.engine.advance(now).ok()?;
        let mut moved = false;
        for value in state.engine.frame() {
            if let Some(shown) = state.boxes.get_mut(&value.node) {
                shown.show(value.property, value.value);
                moved |= shown.posed.get() || !shown.rests();
            }
        }
        if moved {
            self.request_pose();
        }
        state.engine.next_change()
    }

    #[cfg(test)]
    pub(super) fn ticks(&self) -> bool {
        let tick = self.tick.take();
        let ticks = tick.is_some();
        self.tick.set(tick);
        ticks
    }

    #[cfg(test)]
    pub(super) fn idle(&self) -> bool {
        let wake = self.wake.take();
        let sleeps = wake.is_some();
        self.wake.set(wake);
        !sleeps && !self.ticks()
    }

    fn request_pose(&self) {
        if let Some(clock) = self.window.upgrade().and_then(|w| w.frame_clock()) {
            clock.request_phase(gdk::FrameClockPhase::LAYOUT);
        }
    }

    fn stop(self: &Rc<Self>) {
        if let Some(tick) = self.tick.take() {
            tick.remove();
        }
        if let Some(wake) = self.wake.take() {
            wake.remove();
        }
    }

    fn run(self: &Rc<Self>) {
        self.stop();
        #[cfg(test)]
        if self.held.get() {
            return;
        }
        let window = self.window.upgrade().filter(|w| w.is_mapped());
        let Some(window) = window.filter(|_| !self.state.borrow().engine.quiescent()) else {
            return;
        };
        let weak = Rc::downgrade(self);
        let tick = window.add_tick_callback(move |_, clock| {
            let Some(player) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let now = clock.frame_time() as f64 / 1e6;
            match player.step(now) {
                Some(next) if next <= now => return glib::ControlFlow::Continue,
                Some(next) => player.sleep(next - now),
                None => {}
            }
            player.tick.take();
            glib::ControlFlow::Break
        });
        self.tick.set(Some(tick));
    }

    /// A delay and the hold between two steps need no frames.
    fn sleep(self: &Rc<Self>, seconds: f64) {
        let weak = Rc::downgrade(self);
        let wait = std::time::Duration::from_secs_f64(seconds.min(3600.));
        let wake = glib::timeout_add_local_once(wait, move || {
            if let Some(player) = weak.upgrade() {
                player.wake.take();
                player.run();
            }
        });
        self.wake.set(Some(wake));
    }

    /// The person turned animations off or on.
    fn settle(self: &Rc<Self>) {
        let mut state = self.state.borrow_mut();
        let Some(window) = self.window.upgrade() else {
            return;
        };
        state.still = !window.settings().is_gtk_enable_animations();
        let still = state.still;
        state.engine.set_still(still);
        let keys: Vec<_> = state.boxes.keys().copied().collect();
        for key in keys {
            for slot in SLOTS {
                if let Some(target) = state.engine.target(key, slot).filter(|_| still) {
                    let _ = state.engine.snap(key, slot, target);
                }
            }
            state.animate(key);
            state.show(key);
        }
        drop(state);
        self.commit_poses();
    }

    fn commit_poses(self: &Rc<Self>) {
        self.request_pose();
        self.run();
    }
}

impl Play for Rc<Player> {
    fn place(&self, c: &Control, widget: &Widget) {
        let Some(motion) = &c.motion else { return };
        let key = u64::from(c.target.generation) << 32 | u64::from(c.target.node);
        let mut state = self.state.borrow_mut();
        let state = &mut *state;
        let paint = c.background.unwrap_or_default();
        let size = (c.rect.w, c.rect.h);
        let before = state.boxes.remove(&key).filter(|m| m.widget == *widget);
        state.boxes.insert(
            key,
            Moved {
                widget: widget.clone(),
                size,
                animations: motion.animations.clone(),
                paint,
                posed: Cell::new(before.as_ref().is_some_and(|m| m.posed.get())),
                cover: before.map(|m| m.cover).unwrap_or_default(),
                shown: [
                    Value::scalar(1.),
                    Value::ZERO,
                    Value::new(1., 1.),
                    Value::ZERO,
                    Value::ZERO,
                ],
                kept: true,
            },
        );
        let _ = state
            .engine
            .set_transitions(key, motion.transitions.clone());
        let sides = (f64::from(size.0), f64::from(size.1));
        state.engine.set_translate_box(key, Some(sides));
        let [r, g, b, a] = paint.background_light.to_be_bytes();
        for (property, value) in SLOTS.into_iter().zip([
            Value::scalar(c.meta.opacity.clamp(0., 1.).into()),
            motion.translate,
            motion.scale,
            motion.rotate,
            Value::rgba8(r, g, b, a),
        ]) {
            let _ = state.engine.observe(Change {
                node: key,
                property,
                value,
                velocity: None,
            });
        }
        // An animation takes its `light-dark()` colors when it starts.
        let dark = Some(c.palette.dark);
        state.engine.set_node_dark(key, dark, false);
        state.animate(key);
        state.show(key);
    }

    fn commit(&self) {
        let mut state = self.state.borrow_mut();
        let State { engine, boxes, .. } = &mut *state;
        boxes.retain(|key, moved| {
            let kept = std::mem::take(&mut moved.kept);
            if !kept {
                engine.remove(*key);
                moved.cover.cover(&moved.widget, String::new());
                moved.widget.set_child_visible(true);
                if let Some(parent) = moved.widget.parent().filter(|_| moved.posed.get()) {
                    parent.queue_allocate();
                }
            }
            kept
        });
        // `place` has drawn these values.
        engine.frame();
        drop(state);
        self.commit_poses();
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        if let Some((settings, changed)) = self.settings.take() {
            settings.disconnect(changed);
        }
        if let Some(tick) = self.tick.take() {
            tick.remove();
        }
        if let Some(wake) = self.wake.take() {
            wake.remove();
        }
    }
}
