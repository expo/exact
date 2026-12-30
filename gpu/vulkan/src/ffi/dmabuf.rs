//! Memory that a Linux toolkit or compositor shows and the GPU draws into (LLP 1187 D4.2): a
//! [dma-buf](https://docs.kernel.org/driver-api/dma-buf.html).
use super::*;
use ash::{ext::image_drm_format_modifier, khr::external_memory_fd};
use std::{
    os::fd::{AsFd, BorrowedFd, FromRawFd, IntoRawFd, OwnedFd},
    sync::Arc,
};

const DMABUF: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT;
const FORMAT: vk::Format = vk::Format::R8G8B8A8_UNORM;
const PLANES: [vk::ImageAspectFlags; 4] = [
    vk::ImageAspectFlags::MEMORY_PLANE_0_EXT,
    vk::ImageAspectFlags::MEMORY_PLANE_1_EXT,
    vk::ImageAspectFlags::MEMORY_PLANE_2_EXT,
    vk::ImageAspectFlags::MEMORY_PLANE_3_EXT,
];

struct Made {
    fd: OwnedFd,
    size: [u32; 2],
    modifier: u64,
    planes: Vec<vk::SubresourceLayout>,
}

/// A picture of 8-bit red, green, blue and alpha. The host shows it once the GPU has done the frame
/// that draws it, and lets the GPU draw into it again only when nothing of the window system reads it.
#[derive(Clone)]
pub struct LayerMemory(Arc<Made>);

impl LayerMemory {
    /// `DRM_FORMAT_ABGR8888`, which names the bytes from the last to the first.
    pub const FOURCC: u32 = u32::from_le_bytes(*b"AB24");

    pub fn size(&self) -> [u32; 2] {
        self.0.size
    }

    /// One file for all the planes.
    pub fn fd(&self) -> BorrowedFd<'_> {
        self.0.fd.as_fd()
    }

    /// How the driver arranged the pixels.
    pub fn modifier(&self) -> u64 {
        self.0.modifier
    }

    /// Where each plane begins, and the length of its rows, in bytes.
    pub fn planes(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        let planes = self.0.planes.iter();
        planes.map(|plane| (plane.offset as u32, plane.row_pitch as u32))
    }
}

/// The device's own reference to the memory.
pub(super) struct Imported {
    raw: vk::DeviceMemory,
    cx: Rc<Context>,
}

impl Drop for Imported {
    fn drop(&mut self) {
        // SAFETY: The image that is bound to it goes first, and no submission uses it any longer.
        unsafe { self.cx.raw.free_memory(self.raw, None) };
        self.cx.count(false);
    }
}

impl Context {
    /// Memory for a picture of this size, arranged in one of the ways that the window system reads.
    pub fn layer_memory(
        self: &Rc<Self>,
        pixels: [u32; 2],
        read: &[u64],
    ) -> std::result::Result<LayerMemory, Error> {
        if !self.profile.layer_memory {
            return Err(refused());
        }
        let ways: Vec<_> = self.drawn_ways(pixels, read);
        if ways.is_empty() {
            return Err(refused());
        }
        let modifiers: Vec<_> = ways.iter().map(|way| way.drm_format_modifier).collect();
        let mut list = vk::ImageDrmFormatModifierListCreateInfoEXT::default();
        list = list.drm_format_modifiers(&modifiers);
        let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(DMABUF);
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(FORMAT)
            .extent(vk::Extent3D {
                width: pixels[0],
                height: pixels[1],
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
            .usage(usage())
            .push_next(&mut list)
            .push_next(&mut external);
        let files = external_memory_fd::Device::new(&self.instance.raw, &self.raw);
        let layouts = image_drm_format_modifier::Device::new(&self.instance.raw, &self.raw);
        // SAFETY: Each call takes live objects of this device. The image goes before the memory it is
        // bound to, and the file keeps that memory.
        unsafe {
            let image = Owned::new(self.raw.create_image(&info, None)?, self);
            let needs = self.raw.get_image_memory_requirements(image.raw);
            let mut export = vk::ExportMemoryAllocateInfo::default().handle_types(DMABUF);
            let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image.raw);
            let wanted = vk::MemoryAllocateInfo::default()
                .allocation_size(needs.size)
                .memory_type_index(self.nearest(needs.memory_type_bits))
                .push_next(&mut export)
                .push_next(&mut dedicated);
            let raw = self.raw.allocate_memory(&wanted, None)?;
            self.count(true);
            let memory = Imported {
                raw,
                cx: self.clone(),
            };
            self.raw.bind_image_memory(image.raw, raw, 0)?;
            let mut chosen = vk::ImageDrmFormatModifierPropertiesEXT::default();
            layouts.get_image_drm_format_modifier_properties(image.raw, &mut chosen)?;
            let modifier = chosen.drm_format_modifier;
            let way = ways.iter().find(|way| way.drm_format_modifier == modifier);
            let count = way.map_or(1, |way| way.drm_format_modifier_plane_count as usize);
            let layout = |&aspect: &vk::ImageAspectFlags| {
                let plane = vk::ImageSubresource::default().aspect_mask(aspect);
                self.raw.get_image_subresource_layout(image.raw, plane)
            };
            let planes = PLANES[..count].iter().map(layout).collect();
            let ask = vk::MemoryGetFdInfoKHR::default()
                .memory(raw)
                .handle_type(DMABUF);
            let fd = OwnedFd::from_raw_fd(files.get_memory_fd(&ask)?);
            drop(image);
            drop(memory);
            Ok(LayerMemory(Arc::new(Made {
                fd,
                size: pixels,
                modifier,
                planes,
            })))
        }
    }

    /// The arrangements among `read` that this device draws a picture of this size in.
    fn drawn_ways(
        &self,
        pixels: [u32; 2],
        read: &[u64],
    ) -> Vec<vk::DrmFormatModifierPropertiesEXT> {
        let instance = &self.instance.raw;
        let mut count = vk::DrmFormatModifierPropertiesListEXT::default();
        let mut found = vk::FormatProperties2::default().push_next(&mut count);
        // SAFETY: Each call fills values of this one, and the second as many as the first counted.
        let mut ways = unsafe {
            instance.get_physical_device_format_properties2(self.physical, FORMAT, &mut found);
            let len = count.drm_format_modifier_count as usize;
            let mut ways = vec![vk::DrmFormatModifierPropertiesEXT::default(); len];
            let mut list = vk::DrmFormatModifierPropertiesListEXT::default()
                .drm_format_modifier_properties(&mut ways);
            let mut found = vk::FormatProperties2::default().push_next(&mut list);
            instance.get_physical_device_format_properties2(self.physical, FORMAT, &mut found);
            ways
        };
        ways.retain(|way| {
            if !read.contains(&way.drm_format_modifier)
                || way.drm_format_modifier_plane_count as usize > PLANES.len()
            {
                return false;
            }
            let mut arranged = vk::PhysicalDeviceImageDrmFormatModifierInfoEXT::default()
                .drm_format_modifier(way.drm_format_modifier);
            let mut external =
                vk::PhysicalDeviceExternalImageFormatInfo::default().handle_type(DMABUF);
            let image = vk::PhysicalDeviceImageFormatInfo2::default()
                .format(FORMAT)
                .ty(vk::ImageType::TYPE_2D)
                .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
                .usage(usage())
                .push_next(&mut arranged)
                .push_next(&mut external);
            let mut shared = vk::ExternalImageFormatProperties::default();
            let mut found = vk::ImageFormatProperties2::default().push_next(&mut shared);
            // SAFETY: As above.
            let known = unsafe {
                instance.get_physical_device_image_format_properties2(
                    self.physical,
                    &image,
                    &mut found,
                )
            };
            let most = found.image_format_properties.max_extent;
            let features = shared.external_memory_properties.external_memory_features;
            known.is_ok()
                && most.width >= pixels[0]
                && most.height >= pixels[1]
                && features.contains(
                    vk::ExternalMemoryFeatureFlags::EXPORTABLE
                        | vk::ExternalMemoryFeatureFlags::IMPORTABLE,
                )
        });
        ways
    }

    /// The first of these kinds of memory that is the GPU's own, or else the first.
    fn nearest(&self, kinds: u32) -> u32 {
        // SAFETY: The adapter is live.
        let all = unsafe {
            let instance = &self.instance.raw;
            instance.get_physical_device_memory_properties(self.physical)
        };
        let own = |&kind: &u32| {
            let flags = all.memory_types[kind as usize].property_flags;
            kinds & 1 << kind != 0 && flags.contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
        };
        (0..all.memory_type_count)
            .find(own)
            .unwrap_or(kinds.trailing_zeros())
    }

    /// An image of `info`'s description in `memory`, which has its size and format.
    pub fn layer_image(
        self: &Rc<Self>,
        info: vk::ImageCreateInfo<'_>,
        memory: &LayerMemory,
    ) -> std::result::Result<Image, Error> {
        if !self.profile.layer_memory {
            return Err(refused());
        }
        let files = external_memory_fd::Device::new(&self.instance.raw, &self.raw);
        // What only a driver's answer has is zero.
        let planes: Vec<_> = memory
            .0
            .planes
            .iter()
            .map(|plane| vk::SubresourceLayout {
                offset: plane.offset,
                row_pitch: plane.row_pitch,
                ..Default::default()
            })
            .collect();
        let mut arranged = vk::ImageDrmFormatModifierExplicitCreateInfoEXT::default()
            .drm_format_modifier(memory.modifier())
            .plane_layouts(&planes);
        let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(DMABUF);
        let info = info
            .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
            .push_next(&mut arranged)
            .push_next(&mut external);
        let fd = memory.fd().try_clone_to_owned().map_err(|e| {
            Error::Refused(format!(
                "no file for a picture of a view: {e}; fix: close files"
            ))
        })?;
        // SAFETY: The file has the memory of an image of this size, format and arrangement. The driver
        // owns the copy of it once the allocation succeeds.
        unsafe {
            let handle = Owned::new(self.raw.create_image(&info, None)?, self);
            let needs = self.raw.get_image_memory_requirements(handle.raw);
            let mut kinds = vk::MemoryFdPropertiesKHR::default();
            let raw_fd = std::os::fd::AsRawFd::as_raw_fd(&fd);
            files.get_memory_fd_properties(DMABUF, raw_fd, &mut kinds)?;
            let mut import = vk::ImportMemoryFdInfoKHR::default()
                .handle_type(DMABUF)
                .fd(raw_fd);
            let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(handle.raw);
            let wanted = vk::MemoryAllocateInfo::default()
                .allocation_size(needs.size)
                .memory_type_index(self.nearest(needs.memory_type_bits & kinds.memory_type_bits))
                .push_next(&mut import)
                .push_next(&mut dedicated);
            let raw = self.raw.allocate_memory(&wanted, None)?;
            let _ = fd.into_raw_fd();
            self.count(true);
            let memory = Imported {
                raw,
                cx: self.clone(),
            };
            self.raw.bind_image_memory(handle.raw, raw, 0)?;
            Ok(Image {
                handle,
                backing: Backing::Layer(memory),
                shareable: None,
                reused: false,
                pages: None,
            })
        }
    }
}

fn usage() -> vk::ImageUsageFlags {
    vk::ImageUsageFlags::COLOR_ATTACHMENT
        | vk::ImageUsageFlags::TRANSFER_DST
        | vk::ImageUsageFlags::SAMPLED
}

fn refused() -> Error {
    let reason = "the device shares no picture with the window system; fix: read the picture back";
    Error::Refused(reason.into())
}
