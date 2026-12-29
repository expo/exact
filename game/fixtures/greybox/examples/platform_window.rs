use exact_game_greybox::{hosted, Args};
use exact_game_hosted::exact_game_host::{
    Event, Format, Frame, FrameClock, HostTime, Input, ViewFacts, WallTime, World,
};
use exact_game_hosted::{DeviceEvent, HostedWorld};
use exact_gpu_device::{
    Command, Device, Handle, PresentTarget, ReplyBody, Size, Submissions, SurfaceId,
};
use exact_gpu_wgpu::WgpuDevice;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

const SURFACE: SurfaceId = SurfaceId(1);
const PERIOD: u64 = 16_666_667;

fn instance() -> wgpu::Instance {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        desc.backends = wgpu::Backends::DX12;
    }
    wgpu::Instance::new(desc)
}

struct Game {
    world: HostedWorld,
    gpu: WgpuDevice,
    ids: Submissions,
    record: String,
}

impl Game {
    fn new(
        instance: &wgpu::Instance,
        adapter: &wgpu::Adapter,
        raw: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Self {
        let gpu = pollster::block_on(WgpuDevice::from_device(
            instance.clone(),
            adapter.clone(),
            raw.clone(),
            queue.clone(),
        ))
        .unwrap();
        let mut world = hosted(Args::default()).unwrap();
        world
            .shaders(Format::Rgba8Unorm, gpu.generation(), &mut |_| Ok(()))
            .unwrap();
        Self {
            world,
            gpu,
            ids: Default::default(),
            record: String::new(),
        }
    }

    fn attach(&mut self, width: u32, height: u32) {
        self.gpu
            .attach(
                SURFACE,
                Handle::new(0, self.gpu.generation()),
                Size { width, height },
            )
            .unwrap();
        self.world
            .view(ViewFacts {
                points: [width as f32, height as f32],
                scale: 1.,
                safe: [0.; 4],
            })
            .unwrap();
    }

    fn poll(&mut self) {
        let replies = self.gpu.poll();
        for r in &replies {
            if matches!(
                r.body,
                ReplyBody::Refused(_) | ReplyBody::Fault { .. } | ReplyBody::DeviceLost { .. }
            ) {
                panic!("{r:?}")
            }
        }
        self.world.replies(&replies);
    }

    fn draw(&mut self, now: u64) -> Option<wgpu::TextureView> {
        let mut frame = Frame {
            commands: vec![],
            bytes: vec![],
        };
        let answer = self
            .world
            .frame(
                FrameClock {
                    began: HostTime(now),
                    target: HostTime(now + PERIOD),
                    period: PERIOD,
                },
                &mut frame,
            )
            .unwrap();
        if let Some(texture) = answer.picture {
            frame.commands.push(Command::Present {
                target: PresentTarget::Surface {
                    surface: SURFACE,
                    texture,
                },
            });
        }
        if !frame.commands.is_empty() {
            self.ids.submit(&mut self.gpu, &frame);
            self.poll();
        }
        let update = self.world.record(&mut self.record).unwrap();
        assert!(update.refused.is_empty());
        if update.sequence.is_some() {
            println!("{}", self.record);
        }
        answer
            .picture
            .map(|_| self.gpu.presented_view().expect("sampleable picture"))
    }
}

fn compose(
    raw: &wgpu::Device,
    blit: &wgpu::util::TextureBlitter,
    picture: &wgpu::TextureView,
    target: &wgpu::Texture,
) {
    let mut encoder = raw.create_command_encoder(&Default::default());
    blit.copy(
        raw,
        &mut encoder,
        picture,
        &target.create_view(&Default::default()),
    );
    raw.queue().submit([encoder.finish()]);
}

#[test]
fn picture_on_callers_queue() {
    let instance = instance();
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (raw, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let mut game = Game::new(&instance, &adapter, &raw, &queue);
    assert!(game.gpu.presented_view().is_none());
    game.attach(320, 180);
    let view = game.draw(0).unwrap();
    assert_eq!(view.texture().width(), 320);
    assert_eq!(view.texture().height(), 180);
    let format = wgpu::TextureFormat::Bgra8Unorm;
    let target = raw.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: view.texture().size(),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        texture_binding_view_dimension: None,
        view_formats: &[],
    });
    compose(
        &raw,
        &wgpu::util::TextureBlitter::new(&raw, format),
        &view,
        &target,
    );
    let pixels = raw.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 320 * 180 * 4,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = raw.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &pixels,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(320 * 4),
                rows_per_image: None,
            },
        },
        target.size(),
    );
    raw.queue().submit([encoder.finish()]);
    pixels
        .slice(..)
        .map_async(wgpu::MapMode::Read, |result| result.unwrap());
    raw.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: Some(Duration::from_secs(10)),
    })
    .unwrap();
    game.poll();
    let bytes = pixels.slice(..).get_mapped_range().unwrap();
    assert!(bytes.chunks_exact(4).any(|pixel| pixel[..3] != bytes[..3]));
}

struct WindowHost {
    window: Arc<Window>,
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    raw: wgpu::Device,
    queue: wgpu::Queue,
    surface: Option<wgpu::Surface<'static>>,
    blit: wgpu::util::TextureBlitter,
    size: (u32, u32),
    game: Game,
    start: Instant,
    paused: bool,
    repaint: bool,
}

impl WindowHost {
    fn open(events: &ActiveEventLoop) -> Self {
        let window = Arc::new(
            events
                .create_window(
                    Window::default_attributes()
                        .with_title("Grey Box")
                        .with_inner_size(winit::dpi::PhysicalSize::new(960, 540)),
                )
                .unwrap(),
        );
        let instance = instance();
        let surface = instance.create_surface(window.clone()).unwrap();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .unwrap();
        let (raw, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let game = Game::new(&instance, &adapter, &raw, &queue);
        let blit = wgpu::util::TextureBlitter::new(&raw, wgpu::TextureFormat::Bgra8Unorm);
        let mut host = Self {
            window,
            instance,
            adapter,
            raw,
            queue,
            surface: None,
            blit,
            size: (0, 0),
            game,
            start: Instant::now(),
            paused: false,
            repaint: false,
        };
        host.attach(surface);
        host
    }

    fn now(&self) -> u64 {
        self.start.elapsed().as_nanos() as u64
    }

    fn attach(&mut self, surface: wgpu::Surface<'static>) {
        let (width, height) = self.window.inner_size().into();
        let mut config = surface
            .get_default_config(&self.adapter, width, height)
            .unwrap();
        config.format = wgpu::TextureFormat::Bgra8Unorm;
        config.present_mode = wgpu::PresentMode::Fifo;
        surface.configure(&self.raw, &config);
        self.game.attach(width, height);
        self.size = (width, height);
        self.surface = Some(surface);
        self.repaint = true;
    }

    fn hide(&mut self) {
        self.game
            .world
            .state(Event::Hide, WallTime(self.now()))
            .unwrap();
        self.raw
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(10)),
            })
            .unwrap();
        self.game.poll();
        self.game.gpu.detach(SURFACE).unwrap();
        self.surface = None;
    }

    fn turn(&mut self) -> bool {
        self.game.poll();
        let size = self.window.inner_size();
        let hidden =
            self.window.is_minimized() == Some(true) || size.width == 0 || size.height == 0;
        if self.surface.is_some() && (hidden || self.size != (size.width, size.height)) {
            self.hide();
        }
        if hidden {
            return false;
        }
        if self.surface.is_none() {
            self.attach(self.instance.create_surface(self.window.clone()).unwrap());
            self.game
                .world
                .state(Event::Show, WallTime(self.now()))
                .unwrap();
        }
        let fresh = if self.paused {
            None
        } else {
            self.game.draw(self.now())
        };
        let Some(view) = fresh.or_else(|| {
            if self.repaint {
                self.game.gpu.presented_view()
            } else {
                None
            }
        }) else {
            return false;
        };
        use wgpu::CurrentSurfaceTexture as Got;
        let target = match self.surface.as_ref().unwrap().get_current_texture() {
            Got::Success(t) | Got::Suboptimal(t) => t,
            Got::Outdated | Got::Lost => {
                self.hide();
                return false;
            }
            Got::Timeout | Got::Occluded => {
                self.repaint = true;
                return false;
            }
            other => panic!("swap chain acquisition failed: {other:?}"),
        };

        compose(&self.raw, &self.blit, &view, &target.texture);
        self.window.pre_present_notify();
        self.queue.present(target);
        self.repaint = false;
        true
    }

    fn key(&mut self, code: KeyCode, down: bool) {
        let now = self.now();
        if code == KeyCode::KeyP && down {
            self.paused = !self.paused;
            self.game
                .world
                .state(
                    if self.paused {
                        Event::Interrupt
                    } else {
                        Event::Restore
                    },
                    WallTime(now),
                )
                .unwrap();
        } else if !self.paused && self.surface.is_some() {
            self.game
                .world
                .admit(Input::Device {
                    at: HostTime(now),
                    event: DeviceEvent::Key(format!("{code:?}"), down),
                })
                .unwrap();
        }
    }
}

struct App {
    host: Option<WindowHost>,
    smoke: Option<Smoke>,
}
impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        self.host.get_or_insert_with(|| WindowHost::open(events));
    }
    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(host) = self.host.as_mut() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => {
                assert!(self.smoke.is_none(), "window closed during smoke test");
                events.exit()
            }
            WindowEvent::RedrawRequested => host.repaint = true,
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } if !event.repeat && (!is_synthetic || !event.state.is_pressed()) => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    host.key(code, event.state.is_pressed());
                }
            }
            _ => {}
        }
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let Some(host) = self.host.as_mut() else {
            return;
        };
        // Pump platform callbacks here, even while the world is interrupted or hidden.
        let next = Instant::now() + Duration::from_nanos(PERIOD);
        let shown = host.turn();
        if let Some(check) = &mut self.smoke {
            check.step(host, shown, events);
        }
        events.set_control_flow(ControlFlow::WaitUntil(next));
    }
}

#[derive(Default)]
struct Smoke {
    frames: u32,
    hidden: bool,
    callbacks: u32,
    tick: u64,
}

impl Smoke {
    fn step(&mut self, host: &mut WindowHost, shown: bool, events: &ActiveEventLoop) {
        assert!(
            host.start.elapsed() < Duration::from_secs(45),
            "window stalled after {} pictures",
            self.frames
        );
        if shown {
            self.frames += 1;
        }
        let tick = host.game.world.session().sim().unwrap().tick().0;
        match self.frames {
            1 if shown => {
                host.key(KeyCode::KeyP, true);
                self.tick = tick;
            }
            1 if host.paused => {
                assert_eq!(tick, self.tick);
                self.callbacks += 1;
                if self.callbacks == 10 {
                    host.key(KeyCode::KeyP, true);
                }
            }
            2 if shown => host.key(KeyCode::KeyD, true),
            12 if shown => {
                assert!(tick > self.tick);
                assert!(speed(host) > 0.);
                host.window.set_minimized(true);
            }
            _ if host.surface.is_none() && host.window.is_minimized() == Some(true) => {
                self.hidden = true;
                host.window.set_minimized(false);
            }
            _ if self.hidden && shown && speed(host).abs() <= f32::EPSILON => {
                println!(
                    "{} presents, {} callbacks while paused, movement stopped after restore",
                    self.frames, self.callbacks
                );
                events.exit();
            }
            _ => {}
        }
    }
}

fn speed(host: &WindowHost) -> f32 {
    let mut speed = None;
    host.game
        .world
        .session()
        .sim()
        .unwrap()
        .world()
        .query::<&exact_game_greybox::Walker>()
        .for_each(|w| speed = Some(w.velocity.x));
    speed.unwrap()
}

fn main() {
    let mut app = App {
        host: None,
        smoke: std::env::args()
            .any(|arg| arg == "--smoke")
            .then(Smoke::default),
    };
    EventLoop::new().unwrap().run_app(&mut app).unwrap();
}
