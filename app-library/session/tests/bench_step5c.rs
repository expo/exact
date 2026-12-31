//! Release measurements for Step 5c of LLP 1279:
//! 1. Package call (`exact_app::packages::call`) vs direct OS call (`getifaddrs` network state,
//!    matching `@exact/device`'s `getNetwork`), plus pure carrier dispatch overhead.
//! 2. Streams to a screen at 1, 100, and 10,000 values/s: send-to-frame latency (p50/p95/max),
//!    dropped 60 Hz frames, and exact heap allocations & bytes per value via a counting allocator
//!    (`latest-value`, `every-value`, and zero-copy 64 KiB `Bytes`).

#![cfg(all(
    unix,
    feature = "packages",
    feature = "platform",
    feature = "streams",
    feature = "refresh"
))]

use exact_app::{packages, Bytes, Error, EveryStream, Stream};
use exact_library_session::{
    abi,
    services::{PackageBackend, ServiceBundle},
    AppLibraries, Libraries, NoNetwork, PackageCallRequest, PackageReply, PackageSubscribeRequest,
    Replies, ServiceError, ServiceReply, StreamNotice, StreamSampleData, Token,
};
use exact_plan::Value;
use std::alloc::{GlobalAlloc, Layout, System};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

struct CountingAlloc;

static TRACKING: AtomicBool = AtomicBool::new(false);
static ALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        System.alloc_zeroed(layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
        }
        System.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

fn reset_allocs() {
    ALLOC_COUNT.store(0, Ordering::SeqCst);
    ALLOC_BYTES.store(0, Ordering::SeqCst);
    TRACKING.store(true, Ordering::SeqCst);
}

fn finish_allocs() -> (u64, u64) {
    TRACKING.store(false, Ordering::SeqCst);
    (
        ALLOC_COUNT.load(Ordering::SeqCst),
        ALLOC_BYTES.load(Ordering::SeqCst),
    )
}

/// Real POSIX network interface inspection (`getifaddrs`), matching the OS work of
/// `@exact/device`'s `getNetwork` provider.
fn direct_network_probe() -> (bool, &'static str, bool) {
    let mut addrs: *mut libc::ifaddrs = std::ptr::null_mut();
    let mut connected = false;
    let mut wifi = false;
    unsafe {
        if libc::getifaddrs(&mut addrs) == 0 && !addrs.is_null() {
            let mut cur = addrs;
            while !cur.is_null() {
                let ifa = &*cur;
                let flags = ifa.ifa_flags as i32;
                let up = (flags & libc::IFF_UP) != 0
                    && (flags & libc::IFF_RUNNING) != 0
                    && (flags & libc::IFF_LOOPBACK) == 0;
                if up && !ifa.ifa_addr.is_null() {
                    let family = (*ifa.ifa_addr).sa_family as i32;
                    if family == libc::AF_INET || family == libc::AF_INET6 {
                        connected = true;
                        if !ifa.ifa_name.is_null() {
                            let name = std::ffi::CStr::from_ptr(ifa.ifa_name).to_bytes();
                            if name.starts_with(b"en") || name.starts_with(b"wl") {
                                wifi = true;
                            }
                        }
                    }
                }
                cur = ifa.ifa_next;
            }
            libc::freeifaddrs(addrs);
        }
    }
    let kind = if !connected {
        "none"
    } else if wifi {
        "wifi"
    } else {
        "other"
    };
    (connected, kind, false)
}

fn encode_net_state(connected: bool, conn: &str, metered: bool) -> Vec<u8> {
    Value::record(vec![
        Value::Bool(connected),
        Value::str(conn),
        Value::Bool(metered),
    ])
    .to_bytes()
}

struct DirectOsPackageBackend;

impl PackageBackend for DirectOsPackageBackend {
    fn call(&mut self, token: Token, req: PackageCallRequest, replies: &Replies) {
        let reply = match req.operation.as_str() {
            "getNetwork" => {
                let (connected, conn, metered) = direct_network_probe();
                Ok(PackageReply {
                    value: encode_net_state(connected, conn, metered),
                    views: Vec::new(),
                })
            }
            "noop" => Ok(PackageReply {
                value: Value::Number(1.0).to_bytes(),
                views: Vec::new(),
            }),
            other => Err(ServiceError::new("E_UNKNOWN", other)),
        };
        replies.give_service(token, ServiceReply::Package(reply));
    }

    fn stop(&mut self, _: Token) {}
    fn subscribe(&mut self, _: u64, _: u64, _: u64, _: PackageSubscribeRequest, _: &Replies) {}
    fn unsubscribe(&mut self, _: u64, _: u64) {}
    fn close_opening(&mut self, _: u64) {}
}

#[derive(Default)]
struct BenchStep5cApp;

impl exact_app::__private::App for BenchStep5cApp {
    fn call(
        self: Rc<Self>,
        source: &str,
        args: Vec<exact_app::__private::Value>,
        _tables: Vec<exact_app::__private::RawTable>,
    ) -> exact_app::__private::Answering {
        let source = source.to_owned();
        Box::pin(async move {
            match source.as_str() {
                "pkg_network" => {
                    let (val, _) = packages::call(
                        "@exact/device",
                        "getNetwork",
                        exact_app::__private::Value::List(vec![]),
                        vec![],
                    )
                    .await?;
                    Ok(val.into())
                }
                "pkg_noop" => {
                    let (val, _) = packages::call(
                        "@exact/device",
                        "noop",
                        exact_app::__private::Value::List(vec![]),
                        vec![],
                    )
                    .await?;
                    Ok(val.into())
                }
                "stream_latest_rate" => {
                    let rate_hz = args.first().and_then(|v| v.number()).unwrap_or(100.0) as u64;
                    let count = args.get(1).and_then(|v| v.number()).unwrap_or(100.0) as u64;
                    let out = Stream::<f64>::open_for_current_call();
                    thread::spawn(move || {
                        let start = Instant::now();
                        let interval_ns = 1_000_000_000u64 / rate_hz.max(1);
                        for i in 0..count {
                            let due = start + Duration::from_nanos(i * interval_ns);
                            let now = Instant::now();
                            if due > now {
                                let rem = due - now;
                                if rem > Duration::from_millis(2) {
                                    thread::sleep(rem - Duration::from_millis(1));
                                }
                                while Instant::now() < due {
                                    std::hint::spin_loop();
                                }
                            }
                            // Stamp exact monotonic send time (ns since stream start) in sample value.
                            let send_ns = start.elapsed().as_nanos() as f64;
                            if out.try_send(send_ns).is_err() {
                                break;
                            }
                        }
                        out.close();
                    });
                    Ok(exact_app::__private::Answer::StreamDone)
                }
                "stream_every_burst" => {
                    let count = args.first().and_then(|v| v.number()).unwrap_or(2_000.0) as u64;
                    let out = EveryStream::<f64>::open_with_capacity(64);
                    thread::spawn(move || {
                        for i in 1..=count {
                            if out.send_blocking(i as f64).is_err() {
                                break;
                            }
                        }
                        out.close();
                    });
                    Ok(exact_app::__private::Answer::StreamDone)
                }
                "stream_bytes_64k" => {
                    let count = args.first().and_then(|v| v.number()).unwrap_or(50.0) as u64;
                    let out = Stream::<Bytes>::open_for_current_call();
                    thread::spawn(move || {
                        for i in 0..count {
                            let payload = vec![(i & 0xff) as u8; 64 * 1024];
                            if out.try_send(Bytes::from_vec(payload)).is_err() {
                                break;
                            }
                            thread::sleep(Duration::from_millis(2));
                        }
                        out.close();
                    });
                    Ok(exact_app::__private::Answer::StreamDone)
                }
                other => Err(Error::code("E_UNKNOWN", other)),
            }
        })
    }
}

extern "C" fn bench_entry(_: *const abi::Platform) -> *const abi::Library {
    static LIB: std::sync::OnceLock<abi::Library> = std::sync::OnceLock::new();
    LIB.get_or_init(|| {
        exact_app::__private::library::<BenchStep5cApp>(
            exact_app::__private::exports(&[
                "pkg_network",
                "pkg_noop",
                "stream_latest_rate",
                "stream_every_burst",
                "stream_bytes_64k",
            ]),
            &[],
        )
    })
}

fn bench_app_libs() -> AppLibraries {
    static ENTRIES: [abi::Entry; 1] = [bench_entry];
    AppLibraries::linked(&ENTRIES, "")
}

fn pct(sorted: &[u128], num: usize, den: usize) -> u128 {
    if sorted.is_empty() {
        return 0;
    }
    sorted[(sorted.len() - 1) * num / den]
}

#[test]
#[ignore = "benchmarks package call vs direct OS call in --release"]
fn bench_package_call_vs_direct_platform() {
    let (wake_tx, wake_rx) = mpsc::channel::<()>();
    let mut libs = Libraries::<u64>::new(move || {
        let _ = wake_tx.send(());
    });
    let app = bench_app_libs();
    unsafe {
        libs.install(&app, &abi::Platform::NONE, |_| {
            Ok((
                move |replies: Replies| {
                    ServiceBundle::new(NoNetwork(replies.clone()), replies)
                        .with_packages(DirectOsPackageBackend)
                },
                (),
            ))
        })
        .unwrap();
    }

    let mut next_id = 1u64;
    let mut call_exact = |source: &str| -> u128 {
        let id = next_id;
        next_id += 1;
        let t0 = Instant::now();
        assert!(libs.ask(id, id, source, Value::list(vec![]).to_bytes()));
        loop {
            for (got_id, rep) in libs.answers() {
                if got_id == id {
                    assert!(matches!(rep, exact_engine_api::Reply::Called(Ok(_))));
                    return t0.elapsed().as_nanos();
                }
            }
            let _ = wake_rx.recv_timeout(Duration::from_millis(5));
        }
    };

    // Warmup
    for _ in 0..50 {
        std::hint::black_box(direct_network_probe());
        let _ = call_exact("pkg_network");
        let _ = call_exact("pkg_noop");
    }

    let iters = 500usize;
    let mut direct_ns = Vec::with_capacity(iters);
    let mut exact_ns = Vec::with_capacity(iters);
    let mut noop_ns = Vec::with_capacity(iters);

    for _ in 0..iters {
        let t0 = Instant::now();
        let res = std::hint::black_box(direct_network_probe());
        let _ = std::hint::black_box(encode_net_state(res.0, res.1, res.2));
        direct_ns.push(t0.elapsed().as_nanos());

        exact_ns.push(call_exact("pkg_network"));
        noop_ns.push(call_exact("pkg_noop"));
    }

    direct_ns.sort_unstable();
    exact_ns.sort_unstable();
    noop_ns.sort_unstable();

    let d_p50 = pct(&direct_ns, 50, 100);
    let d_p95 = pct(&direct_ns, 95, 100);
    let e_p50 = pct(&exact_ns, 50, 100);
    let e_p95 = pct(&exact_ns, 95, 100);
    let n_p50 = pct(&noop_ns, 50, 100);
    let n_p95 = pct(&noop_ns, 95, 100);
    let overhead_pct = if d_p50 > 0 {
        ((e_p50 as f64 - d_p50 as f64) / d_p50 as f64) * 100.0
    } else {
        0.0
    };
    println!(
        "BENCH_PACKAGE iters={iters} direct_p50={:.2}us direct_p95={:.2}us exact_p50={:.2}us exact_p95={:.2}us noop_dispatch_p50={:.2}us noop_p95={:.2}us overhead_pct={:.2}%",
        d_p50 as f64 / 1000.0,
        d_p95 as f64 / 1000.0,
        e_p50 as f64 / 1000.0,
        e_p95 as f64 / 1000.0,
        n_p50 as f64 / 1000.0,
        n_p95 as f64 / 1000.0,
        overhead_pct,
    );
    drop(libs);
}

#[test]
#[ignore = "benchmarks 1, 100, and 10,000 values/s streams into 60Hz frames with exact allocation counts"]
fn bench_streams_rates_1_100_10000_hz() {
    let (wake_tx, wake_rx) = mpsc::channel::<()>();
    let mut libs = Libraries::<u64>::new(move || {
        let _ = wake_tx.send(());
    });
    let app = bench_app_libs();
    unsafe {
        libs.install(&app, &abi::Platform::NONE, |_| {
            Ok((
                move |replies: Replies| ServiceBundle::new(NoNetwork(replies.clone()), replies),
                (),
            ))
        })
        .unwrap();
    }

    let frame_budget = Duration::from_nanos(16_666_667); // 60 Hz
    let mut call_id = 1u64;

    // Warmup the allocator and stream state before taking allocation counts.
    assert!(libs.ask(
        call_id,
        call_id,
        "stream_latest_rate",
        Value::list(vec![Value::Number(1000.0), Value::Number(20.0)]).to_bytes()
    ));
    call_id += 1;
    let mut done = false;
    while !done {
        libs.drain_streams(true, |n| {
            if matches!(n, StreamNotice::Ended { .. }) {
                done = true;
            }
        });
        let _ = wake_rx.recv_timeout(Duration::from_millis(5));
    }

    for &(rate_hz, count) in &[(1u64, 3u64), (100u64, 200u64), (10_000u64, 20_000u64)] {
        let id = call_id;
        call_id += 1;
        let stream_start = Instant::now();
        let mut latencies_us: Vec<u128> = Vec::with_capacity(256);
        let mut committed_frames = 0u64;
        let mut dropped_frames = 0u64;
        let mut ended = false;

        reset_allocs();
        assert!(libs.ask(
            id,
            id,
            "stream_latest_rate",
            Value::list(vec![
                Value::Number(rate_hz as f64),
                Value::Number(count as f64)
            ])
            .to_bytes()
        ));

        let mut next_vsync = Instant::now() + frame_budget;
        while !ended {
            let now = Instant::now();
            if now < next_vsync {
                let wait = next_vsync - now;
                let _ = wake_rx.recv_timeout(wait);
                if Instant::now() < next_vsync {
                    continue;
                }
            }
            let frame_start = Instant::now();
            let mut newest_send_ns: Option<f64> = None;
            libs.drain_streams(true, |n| match n {
                StreamNotice::Sample {
                    sample: StreamSampleData::Bytes(b),
                    ..
                } => {
                    if let Ok(Value::Number(ts)) = Value::from_bytes(&b) {
                        newest_send_ns = Some(ts);
                    }
                }
                StreamNotice::Ended { .. } => ended = true,
                StreamNotice::Failed { failure, .. } => panic!("stream failed: {failure:?}"),
                _ => {}
            });
            if let Some(send_ns) = newest_send_ns {
                let commit_ns = stream_start.elapsed().as_nanos() as f64;
                let delta_ns = (commit_ns - send_ns).max(0.0) as u128;
                latencies_us.push(delta_ns / 1000);
                committed_frames += 1;
            }
            let frame_dur = frame_start.elapsed();
            if frame_dur > frame_budget {
                dropped_frames += 1;
            }
            next_vsync += frame_budget;
            let after = Instant::now();
            while next_vsync + frame_budget < after {
                dropped_frames += 1;
                next_vsync += frame_budget;
            }
        }
        let (allocs, bytes) = finish_allocs();
        latencies_us.sort_unstable();
        let p50 = pct(&latencies_us, 50, 100);
        let p95 = pct(&latencies_us, 95, 100);
        let max = latencies_us.last().copied().unwrap_or(0);
        println!(
            "BENCH_STREAM_LATEST rate={rate_hz}/s sent={count} committed_frames={committed_frames} dropped_frames={dropped_frames} send_to_frame_p50={p50}us p95={p95}us max={max}us allocs_per_value={:.2} bytes_per_value={:.1}",
            allocs as f64 / count as f64,
            bytes as f64 / count as f64,
        );
    }

    // Every-value lossless burst (2,000 values with bounded capacity 64).
    let every_count = 2_000u64;
    let id = call_id;
    call_id += 1;
    let mut got_every = 0u64;
    let mut every_ended = false;
    reset_allocs();
    let t0 = Instant::now();
    assert!(libs.ask(
        id,
        id,
        "stream_every_burst",
        Value::list(vec![Value::Number(every_count as f64)]).to_bytes()
    ));
    while !every_ended {
        libs.drain_streams(true, |n| match n {
            StreamNotice::Sample {
                sample: StreamSampleData::Bytes(b),
                ..
            } => {
                if Value::from_bytes(&b).is_ok() {
                    got_every += 1;
                }
            }
            StreamNotice::Ended { .. } => every_ended = true,
            StreamNotice::Failed { failure, .. } => panic!("every failed: {failure:?}"),
            _ => {}
        });
        if !every_ended {
            let _ = wake_rx.recv_timeout(Duration::from_millis(1));
        }
    }
    let every_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let (ev_allocs, ev_bytes) = finish_allocs();
    assert_eq!(got_every, every_count);
    println!(
        "BENCH_STREAM_EVERY count={every_count} elapsed_ms={every_ms:.2} throughput={:.0}/s allocs_per_value={:.2} bytes_per_value={:.1}",
        every_count as f64 / (every_ms / 1000.0),
        ev_allocs as f64 / every_count as f64,
        ev_bytes as f64 / every_count as f64,
    );

    // Zero-copy 64 KiB Bytes stream.
    let bytes_count = 50u64;
    let id = call_id;
    let mut got_bytes = 0u64;
    let mut bytes_ended = false;
    reset_allocs();
    assert!(libs.ask(
        id,
        id,
        "stream_bytes_64k",
        Value::list(vec![Value::Number(bytes_count as f64)]).to_bytes()
    ));
    while !bytes_ended {
        libs.drain_streams(true, |n| match n {
            StreamNotice::Sample {
                sample: StreamSampleData::RawBytes(b),
                ..
            } => {
                assert_eq!(b.as_slice().len(), 64 * 1024);
                got_bytes += 1;
            }
            StreamNotice::Ended { .. } => bytes_ended = true,
            StreamNotice::Failed { failure, .. } => panic!("bytes failed: {failure:?}"),
            _ => {}
        });
        if !bytes_ended {
            let _ = wake_rx.recv_timeout(Duration::from_millis(2));
        }
    }
    let (by_allocs, by_bytes) = finish_allocs();
    println!(
        "BENCH_STREAM_BYTES_64K sent={bytes_count} received={got_bytes} allocs_per_sample={:.2} bytes_per_sample={:.1} (includes 65536B producer vec)",
        by_allocs as f64 / bytes_count as f64,
        by_bytes as f64 / bytes_count as f64,
    );

    drop(libs);
    let _ = (AtomicUsize::new(0), Arc::new(()), Mutex::new(()));
}
