//! Measure stream delivery at 1, 100 and 10,000 values per second (LLP 1279).
#![cfg(feature = "streams")]

use exact_app::{Bytes, Error, EveryStream, Stream};
use exact_library_session::{
    abi, services::ServiceBundle, AppLibraries, Libraries, NoNetwork, Replies, StreamNotice,
    StreamSampleData,
};
use exact_plan::Value;
use std::alloc::{GlobalAlloc, Layout, System};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

struct CountingAlloc;

static TRACKING: AtomicBool = AtomicBool::new(false);
static ALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);

fn record_alloc(size: usize) {
    if TRACKING.load(Ordering::Relaxed) {
        let s = size as u64;
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(s, Ordering::Relaxed);
    }
}

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record_alloc(layout.size());
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record_alloc(layout.size());
        System.alloc_zeroed(layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        record_alloc(new_size);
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
}
