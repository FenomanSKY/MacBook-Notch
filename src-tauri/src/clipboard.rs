// [Diubah oleh Gemini - 2026-11-29] Modul v5 pembaca clipboard Windows (teks CF_UNICODETEXT & gambar PNG/CF_DIBV5/CF_DIB -> PNG) sesuai CONTRACT.md v5.
use crate::notes::{validate_png, MAX_IMAGE_BYTES};
use image::{codecs::png::PngEncoder, ColorType, ImageEncoder};
use serde::{Deserialize, Serialize};

const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;
const BI_ALPHABITFIELDS: u32 = 6;
const MAX_DIB_DIM: u32 = 16_384;
const MAX_DIB_PIXELS: u64 = 64_000_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardContent {
    pub text: Option<String>,
    pub image_png: Option<String>,
}

#[tauri::command]
pub async fn clipboard_read() -> Result<ClipboardContent, String> {
    tokio::task::spawn_blocking(read_clipboard_blocking)
        .await
        .map_err(|e| format!("Gagal membaca clipboard: {e}"))?
}

fn read_clipboard_blocking() -> Result<ClipboardContent, String> {
    #[cfg(windows)]
    {
        win_impl::read_clipboard_windows()
    }
    #[cfg(not(windows))]
    {
        Ok(ClipboardContent {
            text: None,
            image_png: None,
        })
    }
}

fn read_u16_le(buf: &[u8], off: usize) -> Option<u16> {
    let bytes: [u8; 2] = buf.get(off..off + 2)?.try_into().ok()?;
    Some(u16::from_le_bytes(bytes))
}

fn read_u32_le(buf: &[u8], off: usize) -> Option<u32> {
    let bytes: [u8; 4] = buf.get(off..off + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

fn read_i32_le(buf: &[u8], off: usize) -> Option<i32> {
    let bytes: [u8; 4] = buf.get(off..off + 4)?.try_into().ok()?;
    Some(i32::from_le_bytes(bytes))
}

/// Ekstrak kanal warna dari nilai piksel bermasker bitfield ke rentang 0..=255.
fn extract_channel(pixel: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max_val = mask >> shift;
    if max_val == 0 {
        return 0;
    }
    let raw = (pixel & mask) >> shift;
    if max_val == 255 {
        raw as u8
    } else {
        ((u64::from(raw) * 255 + u64::from(max_val) / 2) / u64::from(max_val)).min(255) as u8
    }
}

/// Konversi payload Windows `CF_DIB` / `CF_DIBV5` menjadi bytes PNG RGBA yang valid.
pub(crate) fn dib_to_png(dib: &[u8]) -> Result<Vec<u8>, String> {
    if dib.len() < 40 {
        return Err("Header DIB terlalu pendek".to_string());
    }
    let header_size = read_u32_le(dib, 0).ok_or("Header DIB tidak valid")? as usize;
    if header_size < 40 || header_size > dib.len() {
        return Err("Ukuran header DIB tidak valid".to_string());
    }
    let width_i = read_i32_le(dib, 4).ok_or("Lebar DIB tidak valid")?;
    let height_i = read_i32_le(dib, 8).ok_or("Tinggi DIB tidak valid")?;
    let planes = read_u16_le(dib, 12).ok_or("Planes DIB tidak valid")?;
    let bit_count = read_u16_le(dib, 14).ok_or("BitCount DIB tidak valid")?;
    let compression = read_u32_le(dib, 16).ok_or("Kompresi DIB tidak valid")?;
    let clr_used = read_u32_le(dib, 32).ok_or("ClrUsed DIB tidak valid")? as usize;

    if planes != 1 || width_i <= 0 || height_i == 0 || height_i == i32::MIN {
        return Err("Dimensi DIB tidak valid".to_string());
    }
    let width = width_i as u32;
    let height = height_i.unsigned_abs();
    let top_down = height_i < 0;
    if width > MAX_DIB_DIM
        || height > MAX_DIB_DIM
        || u64::from(width) * u64::from(height) > MAX_DIB_PIXELS
    {
        return Err("Dimensi gambar clipboard terlalu besar".to_string());
    }

    // Tentukan bitfield mask (bila ada) dan offset tabel warna / data piksel.
    let mut masks = (0u32, 0u32, 0u32, 0u32);
    let mut extra_masks_bytes = 0usize;
    if compression == BI_BITFIELDS || compression == BI_ALPHABITFIELDS {
        let has_alpha_mask = compression == BI_ALPHABITFIELDS || header_size >= 56;
        let r = read_u32_le(dib, 40).ok_or("Mask R DIB tidak lengkap")?;
        let g = read_u32_le(dib, 44).ok_or("Mask G DIB tidak lengkap")?;
        let b = read_u32_le(dib, 48).ok_or("Mask B DIB tidak lengkap")?;
        let a = if has_alpha_mask {
            read_u32_le(dib, 52).unwrap_or(0)
        } else {
            0
        };
        masks = (r, g, b, a);
        if header_size == 40 {
            extra_masks_bytes = if compression == BI_ALPHABITFIELDS {
                16
            } else {
                12
            };
        }
    } else if compression == BI_RGB && header_size >= 56 {
        // Pada BITMAPV4/V5 dengan BI_RGB, bV5AlphaMask mungkin tetap menandai keberadaan kanal alpha.
        masks.3 = read_u32_le(dib, 52).unwrap_or(0);
    }

    let palette_entries = if bit_count <= 8 {
        if clr_used > 0 {
            clr_used.min(256)
        } else {
            1usize << bit_count
        }
    } else {
        clr_used
    };
    let palette_offset = header_size
        .checked_add(extra_masks_bytes)
        .ok_or("Offset palet DIB overflow")?;
    let palette_bytes = palette_entries
        .checked_mul(4)
        .ok_or("Ukuran palet DIB overflow")?;
    let pixel_offset = palette_offset
        .checked_add(palette_bytes)
        .ok_or("Offset piksel DIB overflow")?;
    if pixel_offset > dib.len() {
        return Err("Data DIB terpotong sebelum piksel".to_string());
    }

    let bits_per_row = u64::from(width) * u64::from(bit_count);
    let row_stride = bits_per_row.div_ceil(32) as usize * 4;
    let needed_pixel_bytes = row_stride
        .checked_mul(height as usize)
        .ok_or("Ukuran piksel DIB overflow")?;
    let pixel_end = pixel_offset
        .checked_add(needed_pixel_bytes)
        .ok_or("Batas piksel DIB overflow")?;
    if pixel_end > dib.len() {
        return Err("Data piksel DIB terpotong".to_string());
    }
    let pixels = &dib[pixel_offset..pixel_end];
    let palette = &dib[palette_offset..palette_offset + palette_bytes];

    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    let mut saw_nonzero_alpha = false;
    let mut check_opaque_fixup = false;

    for y in 0..height as usize {
        let src_row_idx = if top_down {
            y
        } else {
            (height as usize) - 1 - y
        };
        let src_row = &pixels[src_row_idx * row_stride..(src_row_idx + 1) * row_stride];
        let dst_row = &mut rgba[y * (width as usize) * 4..(y + 1) * (width as usize) * 4];

        match (bit_count, compression) {
            (32, BI_RGB) => {
                check_opaque_fixup = true;
                for x in 0..width as usize {
                    let s = x * 4;
                    let d = x * 4;
                    let b = src_row[s];
                    let g = src_row[s + 1];
                    let r = src_row[s + 2];
                    let a = src_row[s + 3];
                    if a != 0 {
                        saw_nonzero_alpha = true;
                    }
                    dst_row[d] = r;
                    dst_row[d + 1] = g;
                    dst_row[d + 2] = b;
                    dst_row[d + 3] = a;
                }
            }
            (32, BI_BITFIELDS | BI_ALPHABITFIELDS) => {
                let (rm, gm, bm, am) = masks;
                if am != 0 {
                    check_opaque_fixup = true;
                }
                for x in 0..width as usize {
                    let px = read_u32_le(src_row, x * 4).unwrap_or(0);
                    let d = x * 4;
                    let a = if am != 0 {
                        let av = extract_channel(px, am);
                        if av != 0 {
                            saw_nonzero_alpha = true;
                        }
                        av
                    } else {
                        255
                    };
                    dst_row[d] = extract_channel(px, rm);
                    dst_row[d + 1] = extract_channel(px, gm);
                    dst_row[d + 2] = extract_channel(px, bm);
                    dst_row[d + 3] = a;
                }
            }
            (24, BI_RGB) => {
                for x in 0..width as usize {
                    let s = x * 3;
                    let d = x * 4;
                    dst_row[d] = src_row[s + 2];
                    dst_row[d + 1] = src_row[s + 1];
                    dst_row[d + 2] = src_row[s];
                    dst_row[d + 3] = 255;
                }
            }
            (16, BI_RGB) => {
                for x in 0..width as usize {
                    let px = u32::from(read_u16_le(src_row, x * 2).unwrap_or(0));
                    let d = x * 4;
                    dst_row[d] = extract_channel(px, 0x7C00);
                    dst_row[d + 1] = extract_channel(px, 0x03E0);
                    dst_row[d + 2] = extract_channel(px, 0x001F);
                    dst_row[d + 3] = 255;
                }
            }
            (16, BI_BITFIELDS | BI_ALPHABITFIELDS) => {
                let (rm, gm, bm, am) = masks;
                if am != 0 {
                    check_opaque_fixup = true;
                }
                for x in 0..width as usize {
                    let px = u32::from(read_u16_le(src_row, x * 2).unwrap_or(0));
                    let d = x * 4;
                    let a = if am != 0 {
                        let av = extract_channel(px, am);
                        if av != 0 {
                            saw_nonzero_alpha = true;
                        }
                        av
                    } else {
                        255
                    };
                    dst_row[d] = extract_channel(px, rm);
                    dst_row[d + 1] = extract_channel(px, gm);
                    dst_row[d + 2] = extract_channel(px, bm);
                    dst_row[d + 3] = a;
                }
            }
            (8 | 4 | 1, BI_RGB) => {
                for x in 0..width as usize {
                    let idx = match bit_count {
                        8 => src_row[x] as usize,
                        4 => {
                            let byte = src_row[x / 2];
                            if x % 2 == 0 {
                                (byte >> 4) as usize
                            } else {
                                (byte & 0x0F) as usize
                            }
                        }
                        _ => {
                            let byte = src_row[x / 8];
                            ((byte >> (7 - (x % 8))) & 1) as usize
                        }
                    };
                    let d = x * 4;
                    if let Some(entry) = palette.get(idx * 4..idx * 4 + 4) {
                        dst_row[d] = entry[2];
                        dst_row[d + 1] = entry[1];
                        dst_row[d + 2] = entry[0];
                        dst_row[d + 3] = 255;
                    } else {
                        dst_row[d] = 0;
                        dst_row[d + 1] = 0;
                        dst_row[d + 2] = 0;
                        dst_row[d + 3] = 255;
                    }
                }
            }
            _ => {
                return Err(format!(
                    "Format DIB tidak didukung ({bit_count} bpp, kompresi {compression})"
                ));
            }
        }
    }

    // Banyak aplikasi Win32 mengisi byte alpha = 0 pada 32-bit DIB opaque (RGBX).
    if check_opaque_fixup && !saw_nonzero_alpha {
        for px in rgba.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
    }

    let mut png_bytes = Vec::new();
    PngEncoder::new(&mut png_bytes)
        .write_image(&rgba, width, height, ColorType::Rgba8.into())
        .map_err(|e| format!("Gagal mengodekan PNG clipboard: {e}"))?;
    if png_bytes.len() > MAX_IMAGE_BYTES {
        return Err("Gambar clipboard melebihi batas 5 MB".to_string());
    }
    Ok(png_bytes)
}


#[cfg(windows)]
pub(crate) fn read_history(sequence: u32) -> Option<ClipboardContent> {
    win_impl::read_history(sequence)
}

pub(crate) fn restore_history(window: &tauri::WebviewWindow, content: &ClipboardContent) -> Result<(), String> {
    #[cfg(windows)]
    {
        let hwnd = window.hwnd().map_err(|e| e.to_string())?;
        win_impl::restore(windows::Win32::Foundation::HWND(hwnd.0), content)
    }
    #[cfg(not(windows))]
    {
        let _ = (window, content);
        Err("Clipboard hanya tersedia di Windows.".into())
    }
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};
    use std::time::Duration;
    use windows::core::w;
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, SetClipboardData,
        RegisterClipboardFormatW,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_UNICODETEXT};

    const MAX_CLIPBOARD_RETRIES: usize = 8;
    const CLIPBOARD_RETRY_DELAY: Duration = Duration::from_millis(20);
    const MAX_CLIPBOARD_RAW_BYTES: usize = 64 * 1024 * 1024;

    struct ClipboardGuard;
    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }

    struct GlobalLockGuard(HGLOBAL);
    impl Drop for GlobalLockGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = GlobalUnlock(self.0);
            }
        }
    }

    fn open_clipboard_with_retry(hwnd: Option<HWND>) -> Result<ClipboardGuard, String> {
        for attempt in 0..MAX_CLIPBOARD_RETRIES {
            if unsafe { OpenClipboard(hwnd) }.is_ok() {
                return Ok(ClipboardGuard);
            }
            if attempt + 1 < MAX_CLIPBOARD_RETRIES {
                std::thread::sleep(CLIPBOARD_RETRY_DELAY);
            }
        }
        Err("Clipboard sedang digunakan aplikasi lain".to_string())
    }

    unsafe fn copy_clipboard_bytes(format: u32) -> Option<Vec<u8>> {
        if IsClipboardFormatAvailable(format).is_err() {
            return None;
        }
        let handle = GetClipboardData(format).ok()?;
        if handle.0.is_null() {
            return None;
        }
        let hglobal = HGLOBAL(handle.0);
        let size = GlobalSize(hglobal);
        if size == 0 || size > MAX_CLIPBOARD_RAW_BYTES {
            return None;
        }
        let ptr = GlobalLock(hglobal);
        if ptr.is_null() {
            return None;
        }
        let _unlock = GlobalLockGuard(hglobal);
        let slice = std::slice::from_raw_parts(ptr as *const u8, size);
        Some(slice.to_vec())
    }

    unsafe fn read_unicode_text() -> Option<String> {
        let bytes = copy_clipboard_bytes(u32::from(CF_UNICODETEXT.0))?;
        let u16_len = bytes.len() / 2;
        if u16_len == 0 {
            return None;
        }
        let mut units = Vec::with_capacity(u16_len);
        for chunk in bytes.as_chunks::<2>().0 {
            let unit = u16::from_le_bytes(*chunk);
            if unit == 0 {
                break;
            }
            units.push(unit);
        }
        if units.is_empty() {
            return None;
        }
        Some(String::from_utf16_lossy(&units))
    }

    unsafe fn read_image_png_base64() -> Option<String> {
        // 1. Cek format "PNG" terdaftar bila aplikasi menaruh PNG asli langsung di clipboard.
        let png_fmt = RegisterClipboardFormatW(w!("PNG"));
        if png_fmt != 0 {
            if let Some(raw_png) = copy_clipboard_bytes(png_fmt) {
                if validate_png(&raw_png).is_ok() {
                    return Some(STANDARD.encode(&raw_png));
                }
            }
        }

        // 2. Coba CF_DIBV5 lebih dulu (mendukung alpha & bitfields penuh), lalu fallback CF_DIB.
        for fmt in [u32::from(CF_DIBV5.0), u32::from(CF_DIB.0)] {
            if let Some(dib) = copy_clipboard_bytes(fmt) {
                if let Ok(png) = dib_to_png(&dib) {
                    return Some(STANDARD.encode(&png));
                }
            }
        }

        None
    }

    pub(super) fn read_history(expected: u32) -> Option<ClipboardContent> {
        let _guard = open_clipboard_with_retry(None).ok()?;
        unsafe {
            if GetClipboardSequenceNumber() != expected { return None; }
            let formats = [
                RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")),
                RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")),
                RegisterClipboardFormatW(w!("CanUploadToCloudClipboard")),
            ];
            if formats.contains(&0) { return None; }
            let flag = |format| IsClipboardFormatAvailable(format).is_ok()
                .then(|| copy_clipboard_bytes(format).and_then(|bytes| read_u32_le(&bytes, 0)));
            if crate::clipboard_history::excluded(IsClipboardFormatAvailable(formats[0]).is_ok(),
                flag(formats[1]), flag(formats[2])) { return None; }
            let text = read_unicode_text().filter(|text| text.len() <= 256 * 1024);
            let image_png = read_image_png_base64();
            drop(_guard);
            let image_png = image_png.and_then(|value| {
                use image::ImageDecoder;
                let bytes = STANDARD.decode(value).ok()?;
                let mut decoder = image::codecs::png::PngDecoder::new(std::io::Cursor::new(bytes)).ok()?;
                let mut limits = image::Limits::default();
                limits.max_image_width = Some(MAX_DIB_DIM);
                limits.max_image_height = Some(MAX_DIB_DIM);
                limits.max_alloc = Some(64 * 1024 * 1024);
                decoder.set_limits(limits).ok()?;
                let thumbnail = image::DynamicImage::from_decoder(decoder).ok()?.thumbnail(256, 256);
                let mut out = std::io::Cursor::new(Vec::new());
                thumbnail.write_to(&mut out, image::ImageFormat::Png).ok()?;
                Some(STANDARD.encode(out.into_inner()))
            });
            (text.is_some() || image_png.is_some()).then_some(ClipboardContent { text, image_png })
        }
    }

    pub(super) fn restore(hwnd: HWND, content: &ClipboardContent) -> Result<(), String> {
        let mut payloads = Vec::new();
        if let Some(text) = &content.text {
            let bytes = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
            payloads.push((u32::from(CF_UNICODETEXT.0), bytes));
        }
        if let Some(image) = &content.image_png {
            let bytes = STANDARD.decode(image).map_err(|e| e.to_string())?;
            let rgba = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                .map_err(|e| e.to_string())?.into_rgba8();
            let mut dib = vec![0; 124];
            for (offset, value) in [(0, 124), (4, rgba.width()), (8, (-(rgba.height() as i32)) as u32),
                (16, BI_BITFIELDS), (20, rgba.as_raw().len() as u32),
                (40, 0x00ff0000), (44, 0x0000ff00), (48, 0x000000ff), (52, 0xff000000),
                (56, 0x73524742)] {
                dib[offset..offset+4].copy_from_slice(&value.to_le_bytes());
            }
            dib[12..16].copy_from_slice(&[1, 0, 32, 0]);
            for pixel in rgba.pixels() { dib.extend([pixel.0[2], pixel.0[1], pixel.0[0], pixel.0[3]]); }
            let png = unsafe { RegisterClipboardFormatW(w!("PNG")) };
            if png != 0 { payloads.push((png, bytes)); }
            payloads.push((u32::from(CF_DIBV5.0), dib));
        }
        let exclude = unsafe { RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")) };
        if exclude == 0 { return Err("Format privasi clipboard tidak tersedia.".into()); }
        payloads.insert(0, (exclude, vec![0; 4]));
        let _guard = open_clipboard_with_retry(Some(hwnd))?;
        unsafe {
            EmptyClipboard().map_err(|e| e.to_string())?;
            for (format, bytes) in payloads {
                let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).map_err(|e| e.to_string())?;
                let ptr = GlobalLock(mem).cast::<u8>();
                if ptr.is_null() {
                    let _ = GlobalFree(Some(mem));
                    return Err("Alokasi clipboard gagal dikunci.".into());
                }
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
                let _ = GlobalUnlock(mem);
                if let Err(err) = SetClipboardData(format, Some(HANDLE(mem.0))) {
                    let _ = GlobalFree(Some(mem));
                    return Err(err.to_string());
                }
            }
        }
        Ok(())
    }

    pub(super) fn read_clipboard_windows() -> Result<ClipboardContent, String> {
        let _guard = open_clipboard_with_retry(None)?;
        unsafe {
            let text = read_unicode_text();
            let image_png = read_image_png_base64();
            Ok(ClipboardContent { text, image_png })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_u16(buf: &mut Vec<u8>, v: u16) {
        buf.extend_from_slice(&v.to_le_bytes());
    }

    fn push_u32(buf: &mut Vec<u8>, v: u32) {
        buf.extend_from_slice(&v.to_le_bytes());
    }

    fn push_i32(buf: &mut Vec<u8>, v: i32) {
        buf.extend_from_slice(&v.to_le_bytes());
    }

    fn build_dib_header(
        header_size: u32,
        width: i32,
        height: i32,
        bit_count: u16,
        compression: u32,
    ) -> Vec<u8> {
        let mut buf = Vec::with_capacity(header_size as usize);
        push_u32(&mut buf, header_size);
        push_i32(&mut buf, width);
        push_i32(&mut buf, height);
        push_u16(&mut buf, 1); // planes
        push_u16(&mut buf, bit_count);
        push_u32(&mut buf, compression);
        push_u32(&mut buf, 0); // size_image
        push_i32(&mut buf, 0); // x_pels
        push_i32(&mut buf, 0); // y_pels
        push_u32(&mut buf, 0); // clr_used
        push_u32(&mut buf, 0); // clr_important
        buf.resize(header_size as usize, 0);
        buf
    }

    #[test]
    fn dib_24bit_bottom_up_with_row_padding_converts_to_png() {
        // 3x2 bottom-up 24bpp BGR (stride = 12 byte: 9 byte piksel + 3 byte padding).
        let mut dib = build_dib_header(40, 3, 2, 24, BI_RGB);
        // Baris bawah (y=1): merah, hijau, biru
        dib.extend_from_slice(&[
            0, 0, 255, // (0,1) R=255
            0, 255, 0, // (1,1) G=255
            255, 0, 0, // (2,1) B=255
            0, 0, 0, // padding 3 byte
        ]);
        // Baris atas (y=0): kuning, cyan, putih
        dib.extend_from_slice(&[
            0, 255, 255, // (0,0) R=255, G=255
            255, 255, 0, // (1,0) G=255, B=255
            255, 255, 255, // (2,0) putih
            0, 0, 0, // padding 3 byte
        ]);

        let png = dib_to_png(&dib).expect("convert 24bpp dib");
        validate_png(&png).expect("valid png");
        let decoded = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
            .unwrap()
            .to_rgba8();
        assert_eq!(decoded.dimensions(), (3, 2));
        assert_eq!(decoded.get_pixel(0, 0).0, [255, 255, 0, 255]);
        assert_eq!(decoded.get_pixel(1, 0).0, [0, 255, 255, 255]);
        assert_eq!(decoded.get_pixel(2, 0).0, [255, 255, 255, 255]);
        assert_eq!(decoded.get_pixel(0, 1).0, [255, 0, 0, 255]);
        assert_eq!(decoded.get_pixel(1, 1).0, [0, 255, 0, 255]);
        assert_eq!(decoded.get_pixel(2, 1).0, [0, 0, 255, 255]);
    }

    #[test]
    fn dib_32bit_zero_alpha_becomes_opaque_and_dibv5_preserves_alpha() {
        // 1. CF_DIB 32bpp BI_RGB dengan byte alpha 0 (RGBX opaque).
        let mut dib = build_dib_header(40, 2, -1, 32, BI_RGB);
        dib.extend_from_slice(&[10, 20, 30, 0, 40, 50, 60, 0]);
        let png = dib_to_png(&dib).expect("convert 32bpp rgbx");
        let img = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(img.get_pixel(0, 0).0, [30, 20, 10, 255]);
        assert_eq!(img.get_pixel(1, 0).0, [60, 50, 40, 255]);

        // 2. CF_DIBV5 (124 byte) top-down BI_BITFIELDS dengan kanal alpha asli.
        let mut dibv5 = build_dib_header(124, 2, -1, 32, BI_BITFIELDS);
        dibv5[40..44].copy_from_slice(&0x00FF_0000u32.to_le_bytes()); // R
        dibv5[44..48].copy_from_slice(&0x0000_FF00u32.to_le_bytes()); // G
        dibv5[48..52].copy_from_slice(&0x0000_00FFu32.to_le_bytes()); // B
        dibv5[52..56].copy_from_slice(&0xFF00_0000u32.to_le_bytes()); // A
        dibv5.extend_from_slice(&0x8011_2233u32.to_le_bytes());
        dibv5.extend_from_slice(&0xFFAA_BBCCu32.to_le_bytes());

        let png5 = dib_to_png(&dibv5).expect("convert dibv5");
        let img5 = image::load_from_memory(&png5).unwrap().to_rgba8();
        assert_eq!(img5.get_pixel(0, 0).0, [0x11, 0x22, 0x33, 0x80]);
        assert_eq!(img5.get_pixel(1, 0).0, [0xAA, 0xBB, 0xCC, 0xFF]);
    }

    #[test]
    fn dib_rejects_corrupt_or_truncated_buffers() {
        assert!(dib_to_png(&[]).is_err());
        assert!(dib_to_png(&[0u8; 39]).is_err());
        // Header menyatakan 10x10 32bpp tetapi tanpa piksel.
        let truncated = build_dib_header(40, 10, 10, 32, BI_RGB);
        assert!(dib_to_png(&truncated).is_err());
        // Dimensi negatif lebar tidak valid.
        let bad_w = build_dib_header(40, -4, 4, 32, BI_RGB);
        assert!(dib_to_png(&bad_w).is_err());
    }

    #[test]
    fn clipboard_content_serde_matches_contract_v5() {
        let c = ClipboardContent {
            text: Some("Halo".to_string()),
            image_png: Some("AAAA".to_string()),
        };
        let v = serde_json::to_value(&c).unwrap();
        assert_eq!(v["text"], "Halo");
        assert_eq!(v["imagePng"], "AAAA");
        assert_eq!(v.as_object().unwrap().len(), 2);
    }
}
