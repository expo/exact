use super::*;
use std::collections::VecDeque;

const TARGET: u32 = 0;
const TARGET_BYTES: u64 = RUN as u64;
/// The offset that every submission of `steady` overwrites, so the last one must win.
const SHARED: u64 = TARGET_BYTES - 4;

/// A belt whose completions the test holds back, as a slow GPU does.
struct Delayed {
    device: wgpu::Device,
    queue: wgpu::Queue,
    buffers: BTreeMap<u32, wgpu::Buffer>,
    belt: UploadBelt,
    returned: mpsc::Receiver<Returned>,
    held: VecDeque<Returned>,
    deliver: mpsc::Sender<Returned>,
}

impl Delayed {
    fn new() -> Self {
        let gpu = pollster::block_on(crate::WgpuDevice::new(Default::default())).unwrap();
        let (device, queue) = (gpu.raw.clone(), gpu.queue.clone());
        let target = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: TARGET_BYTES,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let mut belt = UploadBelt::new();
        let (tx, returned) = mpsc::channel();
        let deliver = std::mem::replace(&mut belt.tx, tx);
        Self {
            device,
            queue,
            buffers: BTreeMap::from([(TARGET, target)]),
            belt,
            returned,
            held: VecDeque::new(),
            deliver,
        }
    }
    fn write(&mut self, offset: u64, bytes: &[u8]) {
        let target = &self.buffers[&TARGET];
        self.belt.write(&self.queue, TARGET, target, offset, bytes);
    }
    fn submit(&mut self) {
        self.belt.flush(&self.device, &self.queue, &self.buffers);
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        self.held.extend(self.returned.try_iter());
    }
    /// Returns the oldest held chunks to the belt until `keep` are left.
    fn complete(&mut self, keep: usize) {
        while self.held.len() > keep {
            self.deliver.send(self.held.pop_front().unwrap()).unwrap();
        }
    }
    fn contents(&self) -> Vec<u8> {
        let read = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: TARGET_BYTES,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&self.buffers[&TARGET], 0, &read, 0, TARGET_BYTES);
        self.queue.submit([encoder.finish()]);
        read.map_async(wgpu::MapMode::Read, .., |result| result.unwrap());
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        read.get_mapped_range(..).unwrap().to_vec()
    }
}

/// Runs 480 submissions of three small writes, 12 ahead of the GPU, whose completions arrive
/// `batch` at a time. `lose` drops each completion past the first four of a batch.
fn steady(batch: usize, lose: bool) -> Result<(), String> {
    const AHEAD: usize = 12;
    let mut run = Delayed::new();
    let mut expected = vec![0; TARGET_BYTES as usize];
    let mut warm = 0;
    for i in 0..480u32 {
        let bytes = (i + 1).to_le_bytes();
        for offset in [u64::from(i) * 8, u64::from(i) * 8 + 4, SHARED] {
            run.write(offset, &bytes);
            expected[offset as usize..][..4].copy_from_slice(&bytes);
        }
        run.submit();
        if run.held.len() >= AHEAD + batch {
            if lose {
                run.held.truncate(AHEAD + 4);
            }
            run.complete(AHEAD);
        }
        if i == 47 {
            warm = run.belt.stats.allocations;
        }
    }
    let steady = run.belt.stats.allocations - warm;
    if steady != 0 {
        return Err(format!("{steady} chunks allocated after warmup"));
    }
    run.complete(0);
    run.belt.reclaim();
    let bytes: u64 = run.belt.free.iter().map(wgpu::Buffer::size).sum();
    if bytes > 2 * 1024 * 1024 {
        return Err(format!("small writes hold {bytes} bytes"));
    }
    if run.contents() != expected {
        return Err("contents or order differ".into());
    }
    Ok(())
}

#[test]
fn small_uploads_far_ahead_of_the_gpu_reuse_their_chunks() {
    for batch in [1, 12] {
        steady(batch, false).unwrap();
    }
}

#[test]
fn seeded_belt_losing_completions_is_refused() {
    let error = steady(12, true).unwrap_err();
    assert!(error.contains("allocated after warmup"), "{error}");
}

#[test]
fn large_uploads_returning_together_leave_the_free_ceiling_and_room_for_small_ones() {
    let mut run = Delayed::new();
    for _ in 0..12 {
        run.write(0, &vec![7; RUN]);
        run.submit();
    }
    run.write(0, &[9; 4]);
    run.submit();
    run.complete(0);
    run.belt.reclaim();
    assert!(run.belt.free_bytes <= MAX_FREE_BYTES);
    let sizes: Vec<_> = run.belt.free.iter().map(wgpu::Buffer::size).collect();
    assert_eq!(sizes, [RUN, RUN, RUN, MIN_CHUNK].map(|size| size as u64));
    let mut expected = vec![7; RUN];
    expected[..4].fill(9);
    assert!(run.contents() == expected);
}
