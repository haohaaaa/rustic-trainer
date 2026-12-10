use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM_SRGB,
    DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, DXGI_FORMAT_R10G10B10A2_UNORM,
    DXGI_FORMAT_R16G16B16A16_FLOAT,
};

#[derive(Clone, Debug)]
pub(crate) struct ScreenshotInfo {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub bytes: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct PendingScreenshot {
    pub id: u64,
    pub path: PathBuf,
    pub include_ui: bool,
}

struct ScreenshotHub {
    data_dir: Option<PathBuf>,
    next_id: u64,
    pending: Option<PendingScreenshot>,
    completed_id: u64,
    last_result: Option<Result<ScreenshotInfo, String>>,
}

static HUB: OnceLock<(Mutex<ScreenshotHub>, Condvar)> = OnceLock::new();

fn hub() -> &'static (Mutex<ScreenshotHub>, Condvar) {
    HUB.get_or_init(|| {
        (
            Mutex::new(ScreenshotHub {
                data_dir: None,
                next_id: 1,
                pending: None,
                completed_id: 0,
                last_result: None,
            }),
            Condvar::new(),
        )
    })
}

pub(crate) fn initialize(data_dir: Option<&Path>) {
    let (lock, _) = hub();
    if let Ok(mut guard) = lock.lock() {
        guard.data_dir = data_dir.map(Path::to_path_buf);
    }
}

pub(crate) fn cancel_for_reload() {
    let (lock, cvar) = hub();
    if let Ok(mut guard) = lock.lock()
        && let Some(pending) = guard.pending.take()
    {
        guard.completed_id = guard.completed_id.max(pending.id);
        guard.last_result = Some(Err("Trainer is reloading".into()));
        cvar.notify_all();
    }
}

pub(crate) fn shutdown() {
    cancel_for_reload();
    let (lock, _) = hub();
    if let Ok(mut guard) = lock.lock() {
        guard.data_dir = None;
        guard.last_result = None;
    }
}

fn default_screenshot_path(data_dir: Option<&Path>) -> PathBuf {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let filename = format!("re4r_{millis}.png");
    match data_dir {
        Some(dir) => dir.join("screenshots").join(filename),
        None => std::env::temp_dir()
            .join("rustic-trainer")
            .join(filename),
    }
}

pub(crate) fn request_async(custom_path: Option<PathBuf>, include_ui: bool) -> u64 {
    let (lock, _) = hub();
    let Ok(mut guard) = lock.lock() else {
        return 0;
    };
    let id = guard.next_id;
    guard.next_id += 1;
    let path = custom_path.unwrap_or_else(|| default_screenshot_path(guard.data_dir.as_deref()));
    guard.pending = Some(PendingScreenshot {
        id,
        path,
        include_ui,
    });
    id
}

pub(crate) fn capture_and_wait(
    custom_path: Option<PathBuf>,
    include_ui: bool,
    timeout: Duration,
) -> Result<ScreenshotInfo, String> {
    let (lock, cvar) = hub();
    let mut guard = lock
        .lock()
        .map_err(|_| "screenshot lock poisoned".to_string())?;
    let id = guard.next_id;
    guard.next_id += 1;
    let path = custom_path.unwrap_or_else(|| default_screenshot_path(guard.data_dir.as_deref()));
    guard.pending = Some(PendingScreenshot {
        id,
        path,
        include_ui,
    });

    let deadline = std::time::Instant::now() + timeout;
    while guard.completed_id < id {
        let now = std::time::Instant::now();
        if now >= deadline {
            if guard.pending.as_ref().is_some_and(|p| p.id == id) {
                guard.pending = None;
            }
            return Err("Timed out waiting for D3D12 present frame".to_string());
        }
        let (next_guard, wait_res) = cvar
            .wait_timeout(guard, deadline.saturating_duration_since(now))
            .map_err(|_| "screenshot condvar poisoned".to_string())?;
        guard = next_guard;
        if wait_res.timed_out() && guard.completed_id < id {
            if guard.pending.as_ref().is_some_and(|p| p.id == id) {
                guard.pending = None;
            }
            return Err("Timed out waiting for D3D12 present frame".to_string());
        }
    }

    guard
        .last_result
        .clone()
        .unwrap_or_else(|| Err("Screenshot result missing".to_string()))
}

pub(crate) fn peek_pending_include_ui() -> Option<bool> {
    let (lock, _) = hub();
    lock.lock()
        .ok()
        .and_then(|g| g.pending.as_ref().map(|p| p.include_ui))
}

pub(crate) fn take_pending() -> Option<PendingScreenshot> {
    let (lock, _) = hub();
    lock.lock().ok().and_then(|mut g| g.pending.take())
}

pub(crate) fn finish_pending(id: u64, result: Result<ScreenshotInfo, String>) {
    let (lock, cvar) = hub();
    if let Ok(mut guard) = lock.lock() {
        guard.completed_id = guard.completed_id.max(id);
        guard.last_result = Some(result);
        cvar.notify_all();
    }
}

pub(crate) fn last_result() -> Option<Result<ScreenshotInfo, String>> {
    let (lock, _) = hub();
    lock.lock().ok().and_then(|g| g.last_result.clone())
}

pub(crate) fn save_raw_backbuffer_png(
    path: &Path,
    width: u32,
    height: u32,
    row_pitch: usize,
    format: DXGI_FORMAT,
    raw: &[u8],
) -> Result<ScreenshotInfo, String> {
    let rgba = convert_to_rgba8(width, height, row_pitch, format, raw)?;
    let png = encode_rgba8_png(width, height, &rgba);
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
    }
    fs::write(path, &png).map_err(|e| format!("write png failed: {e}"))?;
    Ok(ScreenshotInfo {
        path: path.to_path_buf(),
        width,
        height,
        bytes: png.len(),
    })
}

fn convert_to_rgba8(
    width: u32,
    height: u32,
    row_pitch: usize,
    format: DXGI_FORMAT,
    raw: &[u8],
) -> Result<Vec<u8>, String> {
    let w = width as usize;
    let h = height as usize;
    let mut out = vec![0u8; w * h * 4];

    match format {
        DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => {
            for y in 0..h {
                let src_row = raw
                    .get(y * row_pitch..y * row_pitch + w * 4)
                    .ok_or_else(|| "backbuffer row out of bounds".to_string())?;
                let dst_row = &mut out[y * w * 4..(y + 1) * w * 4];
                dst_row.copy_from_slice(src_row);
                for px in dst_row.as_chunks_mut::<4>().0 {
                    px[3] = 255;
                }
            }
        }
        DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => {
            for y in 0..h {
                let src_row = raw
                    .get(y * row_pitch..y * row_pitch + w * 4)
                    .ok_or_else(|| "backbuffer row out of bounds".to_string())?;
                let dst_row = &mut out[y * w * 4..(y + 1) * w * 4];
                for (src, dst) in src_row
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(dst_row.as_chunks_mut::<4>().0)
                {
                    dst[0] = src[2];
                    dst[1] = src[1];
                    dst[2] = src[0];
                    dst[3] = 255;
                }
            }
        }
        DXGI_FORMAT_R10G10B10A2_UNORM => {
            for y in 0..h {
                let src_row = raw
                    .get(y * row_pitch..y * row_pitch + w * 4)
                    .ok_or_else(|| "backbuffer row out of bounds".to_string())?;
                let dst_row = &mut out[y * w * 4..(y + 1) * w * 4];
                for (src, dst) in src_row
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(dst_row.as_chunks_mut::<4>().0)
                {
                    let v = u32::from_le_bytes(*src);
                    let r10 = (v & 0x3FF) as f32 / 1023.0;
                    let g10 = ((v >> 10) & 0x3FF) as f32 / 1023.0;
                    let b10 = ((v >> 20) & 0x3FF) as f32 / 1023.0;
                    dst[0] = (r10.clamp(0.0, 1.0) * 255.0).round() as u8;
                    dst[1] = (g10.clamp(0.0, 1.0) * 255.0).round() as u8;
                    dst[2] = (b10.clamp(0.0, 1.0) * 255.0).round() as u8;
                    dst[3] = 255;
                }
            }
        }
        DXGI_FORMAT_R16G16B16A16_FLOAT => {
            for y in 0..h {
                let src_row = raw
                    .get(y * row_pitch..y * row_pitch + w * 8)
                    .ok_or_else(|| "backbuffer row out of bounds".to_string())?;
                let dst_row = &mut out[y * w * 4..(y + 1) * w * 4];
                for (src, dst) in src_row
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .zip(dst_row.as_chunks_mut::<4>().0)
                {
                    let r = linear_to_srgb_u8(f16_to_f32(u16::from_le_bytes([src[0], src[1]])));
                    let g = linear_to_srgb_u8(f16_to_f32(u16::from_le_bytes([src[2], src[3]])));
                    let b = linear_to_srgb_u8(f16_to_f32(u16::from_le_bytes([src[4], src[5]])));
                    dst[0] = r;
                    dst[1] = g;
                    dst[2] = b;
                    dst[3] = 255;
                }
            }
        }
        other => return Err(format!("Unsupported backbuffer format: {:?}", other)),
    }

    Ok(out)
}

fn f16_to_f32(bits: u16) -> f32 {
    let sign = u32::from((bits >> 15) & 1) << 31;
    let exp = u32::from((bits >> 10) & 0x1F);
    let mant = u32::from(bits & 0x3FF);
    let f32_bits = if exp == 0 {
        if mant == 0 {
            sign
        } else {
            let mut m = mant;
            let mut e = 127 - 14;
            while (m & 0x400) == 0 {
                m <<= 1;
                e -= 1;
            }
            sign | (e << 23) | ((m & 0x3FF) << 13)
        }
    } else if exp == 0x1F {
        sign | (0xFF << 23) | (mant << 13)
    } else {
        sign | ((exp + (127 - 15)) << 23) | (mant << 13)
    };
    f32::from_bits(f32_bits)
}

fn linear_to_srgb_u8(c: f32) -> u8 {
    let clamped = if c.is_finite() {
        c.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let srgb = if clamped <= 0.003_130_8 {
        clamped * 12.92
    } else {
        1.055 * clamped.powf(1.0 / 2.4) - 0.055
    };
    (srgb.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Minimal dependency-free RGBA8 PNG encoder using uncompressed zlib store blocks.
pub(crate) fn encode_rgba8_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let stride = w * 4 + 1; // 1 filter byte (0) per scanline
    let raw_len = stride * h;

    let mut out = Vec::with_capacity(raw_len + 128);
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 6; // color type: RGBA
    ihdr[10] = 0; // compression
    ihdr[11] = 0; // filter
    ihdr[12] = 0; // interlace
    write_png_chunk(&mut out, b"IHDR", &ihdr);

    // Build zlib stream: CMF/FLG (0x78, 0x01) + store blocks (max 65535 bytes each) + Adler32
    let mut zlib = Vec::with_capacity(raw_len + (raw_len / 65535 + 1) * 5 + 6);
    zlib.push(0x78);
    zlib.push(0x01);

    let mut adler_a: u32 = 1;
    let mut adler_b: u32 = 0;
    let mut scanlines = Vec::with_capacity(raw_len);
    for y in 0..h {
        scanlines.push(0u8); // filter type None
        let row = &rgba[y * w * 4..(y + 1) * w * 4];
        scanlines.extend_from_slice(row);
    }
    for &b in &scanlines {
        adler_a = (adler_a + u32::from(b)) % 65521;
        adler_b = (adler_b + adler_a) % 65521;
    }

    let chunks = scanlines.chunks(65535).len();
    for (idx, block) in scanlines.chunks(65535).enumerate() {
        let is_last = idx + 1 == chunks;
        zlib.push(u8::from(is_last));
        let len = block.len() as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    if scanlines.is_empty() {
        zlib.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    let adler = (adler_b << 16) | adler_a;
    zlib.extend_from_slice(&adler.to_be_bytes());

    write_png_chunk(&mut out, b"IDAT", &zlib);
    write_png_chunk(&mut out, b"IEND", &[]);
    out
}

fn write_png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(tag);
    out.extend_from_slice(data);
    let mut crc = 0xFFFF_FFFFu32;
    for &b in tag.iter().chain(data.iter()) {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    out.extend_from_slice(&(!crc).to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_png_signature_and_chunks() {
        let rgba = [255u8, 0, 0, 255, 0, 255, 0, 255];
        let png = encode_rgba8_png(2, 1, &rgba);
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(&png[png.len() - 12..png.len() - 4], b"\0\0\0\0IEND");
    }
}
