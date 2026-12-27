use crate::list::{CARDS, COLUMNS, ROW, WINDOW, offset, photographs, read};
use exact_canonical::{
    CANONICAL_WGSL, Pictures, RasterKey, Renderer, Scheme, lower, vertex_layout,
};
use exact_gpu_device::*;
use exact_gpu_metal::{HostLayer, MetalDevice};
use exact_painted::Read;
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSScreen, NSView,
    NSWindow, NSWindowStyleMask,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_quartz_core::CAMetalLayer;
use std::{
    ops::Range,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

const SURFACE: SurfaceId = SurfaceId(1);

unsafe extern "C" {
    fn clock_gettime_nsec_np(clock: u32) -> u64;
}
/// The CPU time of this thread, in nanoseconds.
fn thread_time() -> u64 {
    // SAFETY: CLOCK_THREAD_CPUTIME_ID, a clock that every thread has.
    unsafe { clock_gettime_nsec_np(16) }
}

/// Threads that resample the pictures the renderer wants.
struct Workers {
    ask: mpsc::Sender<RasterKey>,
    done: mpsc::Receiver<(RasterKey, Vec<u8>)>,
    asked: std::collections::HashSet<RasterKey>,
}

impl Workers {
    fn start() -> Self {
        let photographs = Arc::new(photographs());
        let (ask, asks) = mpsc::channel::<RasterKey>();
        let (give, done) = mpsc::channel();
        let asks = Arc::new(Mutex::new(asks));
        for _ in 0..4 {
            let (asks, give, photographs) = (asks.clone(), give.clone(), photographs.clone());
            std::thread::spawn(move || {
                loop {
                    let Ok(key) = asks.lock().unwrap().recv() else {
                        return;
                    };
                    let photograph = &photographs[key.picture as usize % photographs.len()];
                    let _ = give.send((key, key.resample(photograph)));
                }
            });
        }
        Self {
            ask,
            done,
            asked: Default::default(),
        }
    }

    fn serve(&mut self, renderer: &mut Renderer, wanted: Vec<RasterKey>) {
        for key in wanted {
            if self.asked.insert(key) {
                self.ask.send(key).unwrap();
            }
        }
        for (key, pixels) in self.done.try_iter() {
            self.asked.remove(&key);
            renderer.give(key, pixels);
        }
    }
}

/// How the page is given to the renderer: all of it once, or the rows near the screen each time
/// that they change, as a list that makes its rows while it scrolls does.
#[derive(Clone, Copy, PartialEq)]
enum Rows {
    All,
    Near,
}

/// The drawings of the rows near the screen, which are together in the list.
fn near(read: &Read, starts: &[usize], at: f64) -> (usize, Range<usize>) {
    let first = ((at / ROW) as usize).saturating_sub(2);
    let last = (first + 7).min(starts.len() - 1);
    (first, starts[first]..starts[last].min(read.display.len()))
}

fn baked(file: &std::path::Path) -> exact_gpu_manifest::BakedMetalVariant {
    if !file.exists() {
        let math = exact_gpu_manifest::MetalMathMode::Safe;
        let target = exact_gpu_metal::target();
        let shader =
            exact_gpu_bake::bake_metal(CANONICAL_WGSL, &[vertex_layout()], target, math).unwrap();
        std::fs::write(
            file,
            exact_gpu_manifest::encode_metal_manifest(&[shader]).unwrap(),
        )
        .unwrap();
    }
    let bytes = std::fs::read(file).unwrap();
    exact_gpu_manifest::decode_metal_manifest(&bytes)
        .unwrap()
        .remove(0)
}

fn frames(host: HostLayer, scale: u32, rate: f32, seconds: f64, rows: Rows) {
    let shader = baked(&std::env::current_exe().unwrap().with_extension("shader"));
    let key = shader.reflection.key;
    // Timing the passes costs a little, so it is asked for.
    let timed = std::env::var_os("GPU_TIME").is_some();
    let asked = u32::from(timed) << Capability::TimestampQueries as u32;
    let mut device = MetalDevice::for_host(&host, Capabilities(asked)).unwrap();
    device.register_shaders(vec![shader]).unwrap();
    let pixels = WINDOW.map(|side| side * scale);
    device
        .attach_host_layer(SURFACE, &host, pixels, true)
        .unwrap();
    let pacing = device.pace_metal_layer(SURFACE, Some(rate)).unwrap();
    eprintln!(
        "{}, {pacing:?}, {rate} frames a second, {scale}x",
        device.name()
    );

    let started = Instant::now();
    let read = read();
    let mut pictures = Pictures::default();
    for i in 0..CARDS {
        pictures.insert(&i.to_string(), [600, 800]);
    }
    let scroller = read
        .clippers
        .iter()
        .find(|clipper| clipper.content.is_some())
        .unwrap();
    let reach = f64::from(scroller.content.unwrap().1) - f64::from(WINDOW[1]);
    let node = scroller.node;
    // Where each row starts in the list: at its first picture.
    let images = (0..read.display.len()).filter(|&at| read.display[at].picture.is_some());
    let mut starts: Vec<usize> = images.step_by(COLUMNS).collect();
    starts.push(read.display.len());
    // Some rows, over the boxes behind the list.
    let lowered = |rows: Range<usize>| {
        let list = [&read.display[..starts[0]], &read.display[rows]].concat();
        lower(
            &list,
            &read.clippers,
            &pictures,
            Scheme::Light,
            scale as f32,
        )
        .unwrap()
    };
    let mut renderer = Renderer::new(key, Format::Bgra8Unorm, 16);
    let mut shown = usize::MAX;
    if rows == Rows::All {
        let page = lowered(starts[0]..read.display.len());
        eprintln!("{} items in {} groups", page.items.len(), page.groups.len());
        renderer.show(&page).unwrap();
    }
    eprintln!("laid out in {:?}, reaches {reach}", started.elapsed());

    let size = Size {
        width: pixels[0],
        height: pixels[1],
    };
    let (texture, view) = (Handle::new(1, 1), Handle::new(1, 1));
    let target = TextureDesc {
        size,
        format: Format::Bgra8Unorm,
        usage: TextureUsage::RENDER_ATTACHMENT | TextureUsage::COPY_SRC,
        samples: SampleCount::One,
        layers: 0,
    };
    let mut submissions = Submissions::default();
    let made = Frame {
        bytes: vec![],
        commands: vec![
            Command::CreateTexture(texture, target),
            Command::CreateTextureView(view, texture),
        ],
    };
    submissions.submit(&mut device, &made);

    let mut workers = Workers::start();
    let mut presented: Vec<u64> = vec![];
    let mut costs: Vec<u64> = vec![];
    let mut passes: Vec<u64> = vec![];
    let mut begun: Option<Instant> = None;
    let opened = Instant::now();
    let mut skipped = 0;
    loop {
        if !device
            .acquire_drawable(SURFACE, Duration::from_secs(1))
            .unwrap()
        {
            assert!(
                opened.elapsed().as_secs() < 20 || begun.is_some(),
                "the window is not shown"
            );
            continue;
        }
        let cpu = thread_time();
        // Still for two seconds, so that the first pictures are there.
        if begun.is_none() && opened.elapsed().as_secs_f64() > 2. {
            println!("start");
            begun = Some(Instant::now());
        }
        let t = begun.map_or(0., |begun| begun.elapsed().as_secs_f64());
        let save = begun.is_some() && costs.is_empty();
        if t >= seconds {
            break;
        }
        let at = offset(t, reach);
        let down = -(at * f64::from(scale)).round() as i32;
        let scrolled = |of: u32| [0, if of == node { down } else { 0 }];
        if rows == Rows::Near {
            let (first, range) = near(&read, &starts, at);
            if first != shown {
                renderer.show(&lowered(range)).unwrap();
                shown = first;
            }
        }
        let wanted = renderer.wanted(size, scrolled);
        workers.serve(&mut renderer, wanted);
        let mut frame = renderer.draw(view, size, [255; 3], scrolled);
        let surface = SURFACE;
        let target = PresentTarget::Surface { surface, texture };
        frame.commands.push(Command::Present { target });
        // What the window shows, to be looked at.
        if save && std::env::var_os("PICTURE").is_some() {
            frame
                .commands
                .push(Command::ReadTexture { texture, into: 1 });
        }
        submissions.submit(&mut device, &frame);
        for reply in device.poll() {
            match reply.body {
                ReplyBody::Presentation(Presentation::Presented { at }) if begun.is_some() => {
                    presented.push(at);
                }
                ReplyBody::Presentation(Presentation::PresentSkipped) => skipped += 1,
                ReplyBody::Readback { bytes, .. } => {
                    std::fs::write(std::env::var_os("PICTURE").unwrap(), bytes).unwrap();
                }
                ReplyBody::PassTime {
                    nanos: Some(nanos), ..
                } if begun.is_some() => passes.push(nanos),
                ReplyBody::Committed
                | ReplyBody::Presentation(_)
                | ReplyBody::PassTime { .. }
                | ReplyBody::PipelineReady(_) => {}
                other => panic!("{other:?}"),
            }
        }
        if begun.is_some() {
            costs.push(thread_time() - cpu);
        }
    }
    println!("stop");
    let held = device.current_allocated_size().unwrap() as f64 / 1e6;
    println!("GPU memory {held:.0} MB");
    if !passes.is_empty() {
        let mean = passes.iter().sum::<u64>() as f64 / passes.len() as f64 / 1e6;
        println!("GPU pass {mean:.3} ms, the mean of {}", passes.len());
    }
    report(presented, costs, rate, skipped);
    std::process::exit(0);
}

/// Prints how many refreshes showed no new frame, and what a frame cost its thread.
fn report(mut presented: Vec<u64>, mut costs: Vec<u64>, rate: f32, skipped: usize) {
    presented.sort_unstable();
    let period = 1e9 / f64::from(rate);
    let missed: f64 = presented
        .windows(2)
        .map(|pair| ((pair[1] - pair[0]) as f64 / period).round() - 1.)
        .map(|missed| missed.max(0.))
        .sum();
    costs.sort_unstable();
    let ms = |at: f64| costs[((costs.len() - 1) as f64 * at) as usize] as f64 / 1e6;
    let mean = costs.iter().sum::<u64>() as f64 / costs.len() as f64 / 1e6;
    // A virtual screen shows frames and says so of none.
    let shown = match presented.len() {
        0 => "frames unknown, as the screen reports none shown".to_string(),
        frames => format!("frames {frames} missed {missed} skipped {skipped}"),
    };
    println!(
        "{shown} thread_ms mean {mean:.3} median {:.3} p99 {:.3} most {:.3}",
        ms(0.5),
        ms(0.99),
        ms(1.)
    );
}

fn window(main: MainThreadMarker) -> (Retained<NSWindow>, Retained<CAMetalLayer>, f64) {
    let [width, height] = WINDOW.map(f64::from);
    let frame = CGRect::new(CGPoint::new(40., 40.), CGSize::new(width, height));
    // SAFETY: AppKit's designated initializer, on the main thread.
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(main),
            frame,
            NSWindowStyleMask::Titled,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    window.setBackgroundColor(Some(&NSColor::whiteColor()));
    let view = NSView::new(main);
    let layer = CAMetalLayer::new();
    let scale = window.backingScaleFactor();
    layer.setContentsScale(scale);
    layer.setOpaque(true);
    view.setLayer(Some(&layer));
    view.setWantsLayer(true);
    window.setContentView(Some(&view));
    window.orderFrontRegardless();
    (window, layer, scale)
}

pub fn main() {
    let mut args = std::env::args().skip(1);
    let seconds = args.next().map_or(20., |seconds| seconds.parse().unwrap());
    let rows = match args.next().as_deref() {
        None | Some("all") => Rows::All,
        Some("near") => Rows::Near,
        Some(other) => panic!("rows are \"all\" or \"near\", not {other:?}"),
    };
    let main = MainThreadMarker::new().unwrap();
    let app = NSApplication::sharedApplication(main);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let (window, layer, scale) = window(main);
    let screen = window
        .screen()
        .or_else(|| NSScreen::mainScreen(main))
        .unwrap();
    let rate = screen.maximumFramesPerSecond() as f32;
    let host = HostLayer::new(&layer, main).unwrap();
    let pixels = WINDOW.map(|side| side * scale as u32);
    host.set_pixel_size(pixels, main).unwrap();
    std::thread::spawn(move || {
        exact_gpu_metal::raise_frame_thread();
        let run = std::panic::AssertUnwindSafe(|| frames(host, scale as u32, rate, seconds, rows));
        if std::panic::catch_unwind(run).is_err() {
            std::process::exit(1);
        }
    });
    app.run();
}
