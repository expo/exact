use super::*;

#[test]
fn timestamp_conversion_handles_period_order_and_invalid_inputs() {
    type Convert = fn(u64, u64, f32) -> Option<u64>;
    let check = |f: Convert| -> Result<(), String> {
        if f(100, 100, 1.0) != Some(0) {
            return Err("equal ticks must yield 0 ns".into());
        }
        if f(0, u64::MAX, 1.0) != Some(u64::MAX) {
            return Err(format!(
                "unit period u64::MAX gave {:?}",
                f(0, u64::MAX, 1.0)
            ));
        }
        if f(100, 200, 41.666_668) != Some(4_167) {
            return Err(format!("scaled ticks gave {:?}", f(100, 200, 41.666_668)));
        }
        if f(200, 100, 1.0).is_some() {
            return Err("inverted ticks must yield None".into());
        }
        if f(0, 1 << 63, 2.0).is_some() || f(0, u64::MAX, 2.0).is_some() {
            return Err("overflowing ticks must yield None".into());
        }
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            if f(10, 20, bad).is_some() {
                return Err(format!("invalid period {bad} must yield None"));
            }
        }
        Ok(())
    };
    check(|start, end, period| execute::ticks_to_nanos(wgpu::Backend::Vulkan, start, end, period))
        .unwrap();
    let seeded_saturating: Convert = |start, end, period| {
        if !period.is_finite() || period <= 0.0 {
            return None;
        }
        if period == 1.0 {
            return Some(end.saturating_sub(start));
        }
        let rounded = ((end.saturating_sub(start) as f64) * f64::from(period)).round();
        (rounded.is_finite() && rounded < 18_446_744_073_709_551_616.0).then_some(rounded as u64)
    };
    assert!(
        check(seeded_saturating)
            .expect_err("inverted tick seed not refused")
            .contains("inverted ticks")
    );
    let seeded_overflow_le: Convert = |start, end, period| {
        if !period.is_finite() || period <= 0.0 {
            return None;
        }
        let delta = end.checked_sub(start)?;
        if period == 1.0 {
            return Some(delta);
        }
        let nanos = (delta as f64) * f64::from(period);
        (nanos.is_finite() && nanos <= u64::MAX as f64).then_some(nanos.round() as u64)
    };
    assert!(
        check(seeded_overflow_le)
            .expect_err("2^64 overflow seed not refused")
            .contains("overflowing ticks")
    );
    let seeded_unscaled: Convert = |start, end, _| end.checked_sub(start);
    assert!(
        check(seeded_unscaled)
            .expect_err("unscaled tick seed not refused")
            .contains("scaled ticks")
    );
}

#[test]
fn metal_counter_errors_are_unavailable() {
    let nanos = |start, end| execute::ticks_to_nanos(wgpu::Backend::Metal, start, end, 1.0);
    assert_eq!(nanos(7, 11), Some(4));
    assert_eq!(nanos(7, u64::MAX), None);
    assert_eq!(nanos(u64::MAX, 11), None);
    assert_eq!(nanos(u64::MAX, u64::MAX), None);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn metal_resolves_pass_times_after_the_draw_completes() {
    let mut device = match pollster::block_on(WgpuDevice::new(Capabilities::TIMESTAMP_QUERIES)) {
        Err(e) if e.starts_with("unavailable capability TimestampQueries") => return,
        result => result.unwrap(),
    };
    // Exercise Metal's submission order on any timestamp-capable adapter.
    device.adapter.backend = wgpu::Backend::Metal;
    let mut frame = exact_gpu_web_fixture::scene(1);
    frame
        .commands
        .retain(|c| !matches!(c, Command::Present { .. } | Command::ReadTexture { .. }));
    device.submit(SubmissionId(1), &frame);
    let completed = |device: &mut WgpuDevice| {
        device
            .raw
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(10)),
            })
            .unwrap();
        device.poll()
    };
    let draw = completed(&mut device);
    assert!(draw.iter().any(|r| matches!(r.body, ReplyBody::Committed)));
    assert!(
        !draw
            .iter()
            .any(|r| matches!(r.body, ReplyBody::PassTime { .. }))
    );
    assert!(device.pending());
    assert!(matches!(
        completed(&mut device).as_slice(),
        [Reply {
            submission: SubmissionId(1),
            generation: 1,
            body: ReplyBody::PassTime {
                pass: 0,
                nanos: Some(_)
            }
        }]
    ));
    assert!(!device.pending());
}
