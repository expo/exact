//! Interface values to Direct3D 11 values.
use exact_gpu_device::*;
use windows::Win32::Graphics::{Direct3D::*, Direct3D11::*, Dxgi::Common::*};

/// The formats of the pictures that a flat page draws and reads.
pub(crate) fn format(format: Format) -> Option<DXGI_FORMAT> {
    match format {
        Format::Rgba8Unorm => Some(DXGI_FORMAT_R8G8B8A8_UNORM),
        Format::Rgba8UnormSrgb => Some(DXGI_FORMAT_R8G8B8A8_UNORM_SRGB),
        Format::Bgra8Unorm => Some(DXGI_FORMAT_B8G8R8A8_UNORM),
        Format::Bgra8UnormSrgb => Some(DXGI_FORMAT_B8G8R8A8_UNORM_SRGB),
        Format::R8Unorm => Some(DXGI_FORMAT_R8_UNORM),
        Format::Rgba16Float => Some(DXGI_FORMAT_R16G16B16A16_FLOAT),
        _ => None,
    }
}

pub(crate) fn vertex_format(format: VertexFormat) -> DXGI_FORMAT {
    match format {
        VertexFormat::Float32 => DXGI_FORMAT_R32_FLOAT,
        VertexFormat::Float32x2 => DXGI_FORMAT_R32G32_FLOAT,
        VertexFormat::Float32x3 => DXGI_FORMAT_R32G32B32_FLOAT,
        VertexFormat::Float32x4 => DXGI_FORMAT_R32G32B32A32_FLOAT,
        VertexFormat::Uint32 => DXGI_FORMAT_R32_UINT,
        VertexFormat::Unorm8x4 => DXGI_FORMAT_R8G8B8A8_UNORM,
    }
}

pub(crate) fn topology(topology: Topology) -> D3D_PRIMITIVE_TOPOLOGY {
    match topology {
        Topology::PointList => D3D_PRIMITIVE_TOPOLOGY_POINTLIST,
        Topology::LineList => D3D_PRIMITIVE_TOPOLOGY_LINELIST,
        Topology::LineStrip => D3D_PRIMITIVE_TOPOLOGY_LINESTRIP,
        Topology::TriangleList => D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
        Topology::TriangleStrip => D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
    }
}

/// A blend factor; in an alpha slot the colour factors read alpha, as the API requires.
fn factor(factor: BlendFactor, alpha: bool) -> D3D11_BLEND {
    match (factor, alpha) {
        (BlendFactor::Zero, _) => D3D11_BLEND_ZERO,
        (BlendFactor::One, _) => D3D11_BLEND_ONE,
        (BlendFactor::Src, false) => D3D11_BLEND_SRC_COLOR,
        (BlendFactor::OneMinusSrc, false) => D3D11_BLEND_INV_SRC_COLOR,
        (BlendFactor::Src | BlendFactor::SrcAlpha, _) => D3D11_BLEND_SRC_ALPHA,
        (BlendFactor::OneMinusSrc | BlendFactor::OneMinusSrcAlpha, _) => D3D11_BLEND_INV_SRC_ALPHA,
        (BlendFactor::Dst, false) => D3D11_BLEND_DEST_COLOR,
        (BlendFactor::OneMinusDst, false) => D3D11_BLEND_INV_DEST_COLOR,
        (BlendFactor::Dst | BlendFactor::DstAlpha, _) => D3D11_BLEND_DEST_ALPHA,
        (BlendFactor::OneMinusDst | BlendFactor::OneMinusDstAlpha, _) => D3D11_BLEND_INV_DEST_ALPHA,
        (BlendFactor::Constant, _) => D3D11_BLEND_BLEND_FACTOR,
        (BlendFactor::OneMinusConstant, _) => D3D11_BLEND_INV_BLEND_FACTOR,
    }
}

fn operation(op: BlendOp) -> D3D11_BLEND_OP {
    match op {
        BlendOp::Add => D3D11_BLEND_OP_ADD,
        BlendOp::Subtract => D3D11_BLEND_OP_SUBTRACT,
        BlendOp::ReverseSubtract => D3D11_BLEND_OP_REV_SUBTRACT,
        BlendOp::Min => D3D11_BLEND_OP_MIN,
        BlendOp::Max => D3D11_BLEND_OP_MAX,
    }
}

pub(crate) fn blend(targets: &[ColorTarget]) -> D3D11_BLEND_DESC {
    let mut desc = D3D11_BLEND_DESC {
        AlphaToCoverageEnable: false.into(),
        IndependentBlendEnable: true.into(),
        ..Default::default()
    };
    for (out, target) in desc.RenderTarget.iter_mut().zip(targets) {
        *out = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: target.blend.is_some().into(),
            SrcBlend: D3D11_BLEND_ONE,
            DestBlend: D3D11_BLEND_ZERO,
            BlendOp: D3D11_BLEND_OP_ADD,
            SrcBlendAlpha: D3D11_BLEND_ONE,
            DestBlendAlpha: D3D11_BLEND_ZERO,
            BlendOpAlpha: D3D11_BLEND_OP_ADD,
            RenderTargetWriteMask: (target.write_mask & 0xf) as u8,
        };
        if let Some(b) = &target.blend {
            out.SrcBlend = factor(b.color.src, false);
            out.DestBlend = factor(b.color.dst, false);
            out.BlendOp = operation(b.color.operation);
            out.SrcBlendAlpha = factor(b.alpha.src, true);
            out.DestBlendAlpha = factor(b.alpha.dst, true);
            out.BlendOpAlpha = operation(b.alpha.operation);
        }
    }
    desc
}

/// Every pipeline is cut at the scissor, which is the whole target until a pass sets another.
pub(crate) fn rasterizer(desc: &PipelineDesc) -> D3D11_RASTERIZER_DESC {
    D3D11_RASTERIZER_DESC {
        FillMode: D3D11_FILL_SOLID,
        CullMode: match desc.cull {
            Cull::None => D3D11_CULL_NONE,
            Cull::Front => D3D11_CULL_FRONT,
            Cull::Back => D3D11_CULL_BACK,
        },
        FrontCounterClockwise: (desc.front == FrontFace::Ccw).into(),
        DepthClipEnable: true.into(),
        ScissorEnable: true.into(),
        ..Default::default()
    }
}

fn address(mode: AddressMode) -> D3D11_TEXTURE_ADDRESS_MODE {
    match mode {
        AddressMode::ClampToEdge => D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressMode::Repeat => D3D11_TEXTURE_ADDRESS_WRAP,
        AddressMode::MirrorRepeat => D3D11_TEXTURE_ADDRESS_MIRROR,
    }
}

/// `D3D11_ENCODE_BASIC_FILTER`: the filters of minification, magnification and mips.
pub(crate) fn sampler(desc: &SamplerDesc) -> D3D11_SAMPLER_DESC {
    let bit = |filter: Filter| i32::from(filter == Filter::Linear);
    D3D11_SAMPLER_DESC {
        Filter: D3D11_FILTER((bit(desc.min) << 4) | (bit(desc.mag) << 2) | bit(desc.mipmap)),
        AddressU: address(desc.address),
        AddressV: address(desc.address),
        AddressW: address(desc.address),
        MaxAnisotropy: 1,
        ComparisonFunc: D3D11_COMPARISON_NEVER,
        MaxLOD: 32.,
        ..Default::default()
    }
}
