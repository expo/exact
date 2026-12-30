//! Android frame scheduling for the game mount (LLP 1187.001 B4).
use crate::GlesDevice;
use exact_gpu_device::{
    Capabilities, Device, FrameExecutor, NoticeWake, Reply, SubmissionId, SurfaceId, Wait,
};
use exact_gpu_vulkan::{AndroidUpdateSource, VulkanFrameExecutor, monotonic_ns};
use std::num::NonZeroU32;

/// The Android display clock starts only when the mount requests updates.
/// Only the clock is shared with Vulkan. No Vulkan device is opened.
pub struct GlesFrameExecutor {
    clock: VulkanFrameExecutor<AndroidUpdateSource>,
    generation: u32,
    retired: Vec<Reply>,
}

impl Default for GlesFrameExecutor {
    fn default() -> Self {
        Self {
            clock: VulkanFrameExecutor::android(Capabilities::BASE_INSTANCE, false),
            generation: 0,
            retired: Vec::new(),
        }
    }
}

impl FrameExecutor<GlesDevice> for GlesFrameExecutor {
    type Binding = ();

    fn wait(
        &mut self,
        wake: &NoticeWake,
        deadline: Option<u64>,
        bound_ns: u64,
    ) -> Result<Wait<()>, String> {
        self.clock.wait(wake, deadline, bound_ns)
    }

    fn updates(&mut self, enabled: bool) -> Result<(), String> {
        self.clock.updates(enabled)
    }

    fn poll_by(&self, d: &GlesDevice) -> Option<u64> {
        if !d.replies.is_empty() || (d.cx.lost.get() && !d.lost) {
            return Some(0);
        }
        if d.flight.is_empty() {
            return None;
        }
        // A wake between polls must not push the next fence check back.
        let at = d
            .poll_deadline
            .get()
            .unwrap_or_else(|| monotonic_ns().saturating_add(1_000_000));
        d.poll_deadline.set(Some(at));
        Some(at)
    }

    fn expires(&self, _: &GlesDevice, _: SubmissionId, began: u64) -> u64 {
        // submit queues the swap outcome synchronously.
        began
    }

    fn visible(&mut self, d: &mut GlesDevice, shown: bool) -> Result<(), String> {
        d.set_android_visible(shown)
    }

    fn rate(
        &mut self,
        d: &mut GlesDevice,
        surface: SurfaceId,
        hz: NonZeroU32,
    ) -> Result<(), String> {
        if d.lost || d.window.as_ref().is_none_or(|w| w.id != surface) {
            return Err(format!(
                "OpenGL ES surface {} is unavailable. Attach a live window before requesting a rate.",
                surface.0
            ));
        }
        self.clock.set_rate_cap(hz);
        Ok(())
    }

    fn register(&mut self, d: &mut GlesDevice, bundle: &[u8]) -> Result<(), String> {
        d.register_shaders(bundle)
    }

    fn end_generation(&mut self, device: &mut GlesDevice) -> Vec<Reply> {
        self.generation = self.generation.max(device.generation());
        device.poll()
    }

    fn close_retained_generation(&mut self) -> Vec<Reply> {
        std::mem::take(&mut self.retired)
    }

    fn recover(&mut self, old: Option<GlesDevice>, generation: u32) -> Result<GlesDevice, String> {
        if let Some(mut old) = old {
            let replies = self.end_generation(&mut old);
            self.retired.extend(replies);
        }
        let previous = self.generation;
        let refused = |why: String| {
            format!(
                "OpenGL ES generation {previous} cannot serve generation {generation} ({why}). Open the next generation with a fresh context."
            )
        };
        self.clock.retire_display_updates().map_err(refused)?;
        if generation == 0 || (previous != 0 && previous.checked_add(1) != Some(generation)) {
            return Err(refused("generation mismatch".into()));
        }
        let mut device = GlesDevice::open_at(generation).map_err(refused)?;
        device.replies = self.close_retained_generation();
        self.generation = generation;
        Ok(device)
    }
}
