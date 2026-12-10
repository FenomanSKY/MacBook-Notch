// [Diubah oleh Gemini - 2026-12-08] Ekspor PNG native via WIC (0 crate PNG tambahan) + audit piksel QA otomatis

use std::fs;
use std::path::Path;
use windows::core::{HSTRING, Result};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppPBGRA,
    IWICImagingFactory, WICBitmapEncoderNoCache,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::Foundation::GENERIC_WRITE;

/// Hasil audit otomatis terhadap satu frame hasil render offscreen WARP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelAudit {
    pub width_px: u32,
    pub height_px: u32,
    pub non_transparent_pixels: usize,
    pub corner_max_alpha: u8,
}

impl PixelAudit {
    pub fn analyze_bgra(width_px: u32, height_px: u32, bgra: &[u8]) -> Self {
        let mut non_transparent_pixels = 0usize;
        for px in bgra.as_chunks::<4>().0 {
            if px[3] > 8 {
                non_transparent_pixels += 1;
            }
        }
        let w = width_px as usize;
        let h = height_px as usize;
        let mut corner_max_alpha = 0u8;
        if w >= 2 && h >= 2 {
            let coords = [(0, h - 1), (w - 1, h - 1)];
            for (cx, cy) in coords {
                let idx = (cy * w + cx) * 4 + 3;
                if let Some(&a) = bgra.get(idx) {
                    corner_max_alpha = corner_max_alpha.max(a);
                }
            }
        }
        Self {
            width_px,
            height_px,
            non_transparent_pixels,
            corner_max_alpha,
        }
    }
}

/// Menyimpan buffer premultiplied BGRA8 menjadi file PNG valid memakai WIC bawaan Windows.
pub fn save_bgra_png(path: &Path, width_px: u32, height_px: u32, bgra: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        let hpath = HSTRING::from(path.as_os_str());
        stream.InitializeFromFilename(&hpath, GENERIC_WRITE.0)?;

        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;

        let mut frame = None;
        let mut props = None;
        encoder.CreateNewFrame(&mut frame, &mut props)?;
        let frame = frame.ok_or_else(windows::core::Error::from_thread)?;
        frame.Initialize(props.as_ref())?;
        frame.SetSize(width_px, height_px)?;

        let mut pixel_format = GUID_WICPixelFormat32bppPBGRA;
        frame.SetPixelFormat(&mut pixel_format)?;
        let stride = width_px * 4;
        frame.WritePixels(height_px, stride, bgra)?;
        frame.Commit()?;
        encoder.Commit()?;
    }
    Ok(())
}
