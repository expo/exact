#![cfg(target_os = "macos")]
#[allow(dead_code)]
mod support;
use exact_gpu_device::{Command::*, *};
use exact_gpu_metal::MetalDevice;

#[test]
fn rasterization_rate_map_pass() {
    let mut device = MetalDevice::new(Capabilities::default()).unwrap();
    let size = Size {
        width: 512,
        height: 512,
    };
    let rates = [0.5, 1., 1., 0.5];
    let map = device.set_rasterization_rate_map(7, size, &rates, &rates);
    if !device.supports_rasterization_rate_map() {
        assert!(map.is_err());
        return;
    }
    let physical = map.unwrap();
    assert!(physical.width > 0 && physical.width < size.width);
    let texture = Handle::new(0, device.generation());
    let view = Handle::new(0, device.generation());
    let frame = Frame {
        bytes: vec![],
        commands: vec![
            CreateTexture(
                texture,
                TextureDesc {
                    size,
                    format: Format::Rgba8Unorm,
                    usage: TextureUsage::RENDER_ATTACHMENT | TextureUsage::COPY_SRC,
                    samples: SampleCount::One,
                    layers: 0,
                },
            ),
            CreateTextureView(view, texture),
            BeginRenderPass(PassDesc {
                pass: 7,
                colors: vec![ColorAttachment {
                    view,
                    resolve: None,
                    load: ColorLoad::Clear([Scalar::new(1.); 4]),
                    store: Store::Store,
                }],
                depth: None,
                reads: vec![],
            }),
            EndRenderPass,
            ReadTexture { texture, into: 1 },
        ],
    };
    let replies = support::replay(&mut device, &[frame]);
    assert!(
        replies
            .iter()
            .any(|r| matches!(&r.body,ReplyBody::Readback{bytes,..} if bytes[..4]==[255;4]))
    );
    device.clear_rasterization_rate_map(7);
}
