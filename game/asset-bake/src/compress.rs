//! Pre-encoded KTX2 ingestion for the bake.

use crate::Fault;
use exact_game_asset::model_picture::{self, Encoding, CLASSES};

pub use exact_game_glb::compress::*;

/// KTX2 12-byte file identifier (`«KTX 20»\r\n\x1A\n`).
pub const KTX2_MAGIC: [u8; 12] = [
    0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A,
];

const VK_FORMAT_BC7_UNORM_BLOCK: u32 = 145;
const VK_FORMAT_BC7_SRGB_BLOCK: u32 = 146;
const VK_FORMAT_ASTC_4X4_UNORM_BLOCK: u32 = 157;
const VK_FORMAT_ASTC_4X4_SRGB_BLOCK: u32 = 158;
const VK_FORMAT_ASTC_8X8_UNORM_BLOCK: u32 = 171;
const VK_FORMAT_ASTC_8X8_SRGB_BLOCK: u32 = 172;

/// Bounded fail-closed KTX2 ingestion (LLP 1232.006 D1, P13).
///
/// Accepts ONLY uncompressed (`supercompressionScheme == 0`), 2D non-array single-face
/// top-left-origin (`KTXorientation = "rd"` or absent) KTX2 files with complete mip
/// chains for a class of side up to `largest` and exact `VkFormat` matching `Astc4x4`,
/// `Astc8x8`, or `Bc7` with explicit sRGB/linear validation. Refuses everything else.
pub fn ingest_ktx2(
    bytes: &[u8],
    expected_srgb: bool,
    largest: u32,
) -> Result<(Encoding, Vec<u8>), Fault> {
    let fail = |why: &str| {
        Fault::new(
            "A-model-picture",
            format!("KTX2 refused: {why}"),
            "export uncompressed top-left KTX2 with complete ASTC 4x4, ASTC 8x8, or BC7 mips for 256/512/1024, or 2048 with `picture-side 2048`",
        )
    };
    if bytes.len() < 80 {
        return Err(fail("header shorter than 80 bytes"));
    }
    if bytes[..12] != KTX2_MAGIC {
        return Err(fail("bad KTX2 identifier"));
    }
    let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"));
    let u64_at = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().expect("8 bytes"));

    let vk_format = u32_at(12);
    let (encoding, vk_srgb) = match vk_format {
        VK_FORMAT_BC7_UNORM_BLOCK => (Encoding::Bc7, false),
        VK_FORMAT_BC7_SRGB_BLOCK => (Encoding::Bc7, true),
        VK_FORMAT_ASTC_4X4_UNORM_BLOCK => (Encoding::Astc4x4, false),
        VK_FORMAT_ASTC_4X4_SRGB_BLOCK => (Encoding::Astc4x4, true),
        VK_FORMAT_ASTC_8X8_UNORM_BLOCK => (Encoding::Astc8x8, false),
        VK_FORMAT_ASTC_8X8_SRGB_BLOCK => (Encoding::Astc8x8, true),
        _ => return Err(fail("unsupported VkFormat")),
    };
    if vk_srgb != expected_srgb {
        return Err(fail(
            "VkFormat sRGB/linear transfer does not match material slot",
        ));
    }
    if u32_at(16) != 1 {
        return Err(fail("typeSize must be 1 for block-compressed formats"));
    }
    let width = u32_at(20);
    let height = u32_at(24);
    let depth = u32_at(28);
    let layers = u32_at(32);
    let faces = u32_at(36);
    let levels = u32_at(40);
    let supercompression = u32_at(44);
    if !CLASSES.contains(&width) || width != height {
        return Err(fail("dimensions must be square 256, 512, 1024, or 2048"));
    }
    if width > largest {
        return Err(fail(
            "2048 pixels a side needs `picture-side 2048` in the `.import` file of the model or picture",
        ));
    }
    if depth != 0 || layers != 0 || faces != 1 {
        return Err(fail("must be a single-face non-array 2D texture"));
    }
    let expected_levels = u32::BITS - width.leading_zeros();
    if levels != expected_levels {
        return Err(fail("mip chain must be complete down to 1x1"));
    }
    if supercompression != 0 {
        return Err(fail("supercompressionScheme must be 0 (uncompressed)"));
    }
    let dfd_off = u32_at(48) as usize;
    let dfd_len = u32_at(52) as usize;
    let kvd_off = u32_at(56) as usize;
    let kvd_len = u32_at(60) as usize;
    let sgd_off = u64_at(64);
    let sgd_len = u64_at(72);
    if sgd_off != 0 || sgd_len != 0 {
        return Err(fail("supercompression global data must be empty"));
    }

    let level_index_end = 80usize
        .checked_add(
            (levels as usize)
                .checked_mul(24)
                .ok_or_else(|| fail("level index overflow"))?,
        )
        .ok_or_else(|| fail("level index overflow"))?;
    if bytes.len() < level_index_end {
        return Err(fail("truncated level index"));
    }

    // Validate optional DFD section bounds and basic-block transfer function when present.
    if dfd_len > 0 {
        let dfd_end = dfd_off
            .checked_add(dfd_len)
            .ok_or_else(|| fail("DFD offset overflow"))?;
        if dfd_off < level_index_end || dfd_end > bytes.len() || dfd_len < 4 {
            return Err(fail("invalid DFD section bounds"));
        }
        let total_size = u32_at(dfd_off) as usize;
        if total_size != dfd_len {
            return Err(fail("DFD totalSize mismatch"));
        }
        if dfd_len >= 28 {
            // Basic DFD block starts at offset 4: descriptorType bits 17..32 == 0,
            // transferFunction at byte 4 + 10 = byte 14 (1 = linear, 2 = sRGB).
            let vendor_type = u32_at(dfd_off + 4);
            if vendor_type == 0 {
                let transfer = bytes[dfd_off + 14];
                if transfer != 0 && (transfer == 2) != expected_srgb {
                    return Err(fail("DFD transferFunction disagrees with sRGB/linear"));
                }
            }
        }
    } else if dfd_off != 0 {
        return Err(fail("non-zero DFD offset with zero length"));
    }

    // Validate KVD section bounds and enforce top-left orientation (`KTXorientation == "rd"`).
    if kvd_len > 0 {
        let kvd_end = kvd_off
            .checked_add(kvd_len)
            .ok_or_else(|| fail("KVD offset overflow"))?;
        if kvd_off < level_index_end || kvd_end > bytes.len() {
            return Err(fail("invalid KVD section bounds"));
        }
        let mut cursor = kvd_off;
        while cursor < kvd_end {
            if kvd_end - cursor < 4 {
                return Err(fail("truncated KVD entry length"));
            }
            let kv_len = u32_at(cursor) as usize;
            cursor += 4;
            let entry_end = cursor
                .checked_add(kv_len)
                .ok_or_else(|| fail("KVD entry length overflow"))?;
            if entry_end > kvd_end {
                return Err(fail("KVD entry exceeds KVD section"));
            }
            let kv = &bytes[cursor..entry_end];
            let Some(nul) = kv.iter().position(|&b| b == 0) else {
                return Err(fail("KVD key missing NUL terminator"));
            };
            let key = &kv[..nul];
            let val = &kv[nul + 1..];
            if key == b"KTXorientation" {
                let trimmed = val.strip_suffix(b"\0").unwrap_or(val);
                if trimmed != b"rd" {
                    return Err(fail("KTXorientation must be top-left (`rd`)"));
                }
            }
            let padded = (kv_len + 3) & !3;
            cursor = cursor
                .checked_add(padded)
                .ok_or_else(|| fail("KVD padding overflow"))?;
            if cursor > kvd_end {
                return Err(fail("KVD padding exceeds KVD section"));
            }
        }
    } else if kvd_off != 0 {
        return Err(fail("non-zero KVD offset with zero length"));
    }

    // Validate and assemble all mip levels `0..levels` in order.
    let mut payload = Vec::with_capacity(encoding.chain_bytes(width));
    for l in 0..levels {
        let at = 80 + l as usize * 24;
        let off = u64_at(at);
        let len = u64_at(at + 8);
        let uncomp = u64_at(at + 16);
        let expected = encoding.level_bytes(width >> l) as u64;
        if len != expected || uncomp != expected {
            return Err(fail(
                "mip level byte length does not match expected block layout",
            ));
        }
        if off < level_index_end as u64 {
            return Err(fail("mip level overlaps header or level index"));
        }
        let end = off
            .checked_add(len)
            .ok_or_else(|| fail("mip level offset overflow"))?;
        if end > bytes.len() as u64 {
            return Err(fail("mip level extends past end of file"));
        }
        payload.extend_from_slice(&bytes[off as usize..end as usize]);
    }

    let record = model_picture::write_encoded(width, expected_srgb, encoding, &payload)
        .map_err(|_| fail("assembled mip chain failed EXAR validation"))?;
    Ok((encoding, record))
}
