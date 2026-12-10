// [Diubah oleh Gemini - 2026-12-08] Surface DirectComposition live (HWND) & Offscreen WARP untuk visual QA headless

use crate::device::GraphicsDevice;
use windows::core::{Error, Interface, Result};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap1, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET,
    D2D1_BITMAP_PROPERTIES1,
};
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Texture2D, D3D11_BIND_RENDER_TARGET, D3D11_CPU_ACCESS_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_READ, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::DirectComposition::{IDCompositionTarget, IDCompositionVisual};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGISurface, IDXGISwapChain1, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

/// Surface DirectComposition premultiplied-alpha yang menempel langsung pada jendela Win32.
pub struct LiveSurface {
    pub width_px: u32,
    pub height_px: u32,
    pub dpi: f32,
    pub swap_chain: IDXGISwapChain1,
    pub target_bitmap: ID2D1Bitmap1,
    _dcomp_target: IDCompositionTarget,
    _dcomp_visual: IDCompositionVisual,
}

impl LiveSurface {
    pub fn new(
        dev: &GraphicsDevice,
        hwnd: HWND,
        width_px: u32,
        height_px: u32,
        dpi: f32,
    ) -> Result<Self> {
        let w = width_px.max(1);
        let h = height_px.max(1);
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: w,
            Height: h,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: 0,
        };

        let swap_chain: IDXGISwapChain1 = unsafe {
            dev.dxgi_factory
                .CreateSwapChainForComposition(&dev.d3d_device, &desc, None)?
        };

        let dcomp = dev.dcomp_device.as_ref().ok_or_else(Error::from_thread)?;
        let dcomp_target = unsafe { dcomp.CreateTargetForHwnd(hwnd, true)? };
        let dcomp_visual = unsafe { dcomp.CreateVisual()? };
        unsafe {
            dcomp_visual.SetContent(&swap_chain)?;
            dcomp_target.SetRoot(&dcomp_visual)?;
            dcomp.Commit()?;
        }

        let target_bitmap = create_swapchain_bitmap(dev, &swap_chain, dpi)?;
        Ok(Self {
            width_px: w,
            height_px: h,
            dpi,
            swap_chain,
            target_bitmap,
            _dcomp_target: dcomp_target,
            _dcomp_visual: dcomp_visual,
        })
    }

    pub fn resize(
        &mut self,
        dev: &GraphicsDevice,
        width_px: u32,
        height_px: u32,
        dpi: f32,
    ) -> Result<()> {
        let w = width_px.max(1);
        let h = height_px.max(1);
        if w == self.width_px && h == self.height_px && (dpi - self.dpi).abs() < 0.1 {
            return Ok(());
        }
        unsafe {
            dev.d2d_context.SetTarget(None);
        }
        // Lepas referensi backbuffer sebelum ResizeBuffers
        drop(std::mem::replace(
            &mut self.target_bitmap,
            create_dummy_bitmap(dev)?,
        ));
        unsafe {
            dev.d2d_context.SetTarget(None);
            self.swap_chain
                .ResizeBuffers(2, w, h, DXGI_FORMAT_B8G8R8A8_UNORM, Default::default())?;
        }
        self.target_bitmap = create_swapchain_bitmap(dev, &self.swap_chain, dpi)?;
        self.width_px = w;
        self.height_px = h;
        self.dpi = dpi;
        Ok(())
    }

    pub fn begin_draw(&self, dev: &GraphicsDevice) {
        unsafe {
            dev.d2d_context.SetTarget(&self.target_bitmap);
            dev.d2d_context.SetDpi(self.dpi, self.dpi);
            dev.d2d_context.BeginDraw();
        }
    }

    pub fn end_draw_and_present(&self, dev: &GraphicsDevice) -> Result<()> {
        unsafe {
            dev.d2d_context.EndDraw(None, None)?;
            self.swap_chain.Present(0, DXGI_PRESENT(0)).ok()?;
        }
        Ok(())
    }
}

/// Surface offscreen D3D11 (biasanya WARP) untuk merender frame headless dan membaca piksel BGRA.
pub struct OffscreenSurface {
    pub width_px: u32,
    pub height_px: u32,
    pub dpi: f32,
    rt_texture: ID3D11Texture2D,
    staging_texture: ID3D11Texture2D,
    target_bitmap: ID2D1Bitmap1,
}

impl OffscreenSurface {
    pub fn new(dev: &GraphicsDevice, width_px: u32, height_px: u32, dpi: f32) -> Result<Self> {
        let w = width_px.max(1);
        let h = height_px.max(1);

        let rt_desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut rt_texture: Option<ID3D11Texture2D> = None;
        unsafe {
            dev.d3d_device
                .CreateTexture2D(&rt_desc, None, Some(&mut rt_texture))?;
        }
        let rt_texture = rt_texture.ok_or_else(Error::from_thread)?;

        let staging_desc = D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..rt_desc
        };
        let mut staging_texture: Option<ID3D11Texture2D> = None;
        unsafe {
            dev.d3d_device
                .CreateTexture2D(&staging_desc, None, Some(&mut staging_texture))?;
        }
        let staging_texture = staging_texture.ok_or_else(Error::from_thread)?;

        let surface: IDXGISurface = rt_texture.cast()?;
        let props = bitmap_props(dpi);
        let target_bitmap = unsafe {
            dev.d2d_context
                .CreateBitmapFromDxgiSurface(&surface, Some(&props))?
        };

        Ok(Self {
            width_px: w,
            height_px: h,
            dpi,
            rt_texture,
            staging_texture,
            target_bitmap,
        })
    }

    pub fn begin_draw(&self, dev: &GraphicsDevice) {
        unsafe {
            dev.d2d_context.SetTarget(&self.target_bitmap);
            dev.d2d_context.SetDpi(self.dpi, self.dpi);
            dev.d2d_context.BeginDraw();
        }
    }

    pub fn end_draw(&self, dev: &GraphicsDevice) -> Result<()> {
        unsafe {
            dev.d2d_context.EndDraw(None, None)?;
            dev.d2d_context.SetTarget(None);
        }
        Ok(())
    }

    /// Membaca hasil render sebagai buffer BGRA8 padat (`width_px * height_px * 4`).
    pub fn read_bgra(&self, dev: &GraphicsDevice) -> Result<Vec<u8>> {
        unsafe {
            dev.d3d_context
                .CopyResource(&self.staging_texture, &self.rt_texture);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            dev.d3d_context.Map(
                &self.staging_texture,
                0,
                D3D11_MAP_READ,
                0,
                Some(&mut mapped),
            )?;

            let row_bytes = (self.width_px as usize) * 4;
            let stride = mapped.RowPitch as usize;
            let mut out = vec![0u8; row_bytes * (self.height_px as usize)];
            let src = mapped.pData as *const u8;
            for y in 0..(self.height_px as usize) {
                let src_row = std::slice::from_raw_parts(src.add(y * stride), row_bytes);
                let dst_row = &mut out[y * row_bytes..(y + 1) * row_bytes];
                dst_row.copy_from_slice(src_row);
            }
            dev.d3d_context.Unmap(&self.staging_texture, 0);
            Ok(out)
        }
    }
}

fn bitmap_props(dpi: f32) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: dpi,
        dpiY: dpi,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        colorContext: std::mem::ManuallyDrop::new(None),
    }
}

fn create_swapchain_bitmap(
    dev: &GraphicsDevice,
    swap_chain: &IDXGISwapChain1,
    dpi: f32,
) -> Result<ID2D1Bitmap1> {
    let backbuf: IDXGISurface = unsafe { swap_chain.GetBuffer(0)? };
    let props = bitmap_props(dpi);
    unsafe {
        dev.d2d_context
            .CreateBitmapFromDxgiSurface(&backbuf, Some(&props))
    }
}

fn create_dummy_bitmap(dev: &GraphicsDevice) -> Result<ID2D1Bitmap1> {
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
        colorContext: std::mem::ManuallyDrop::new(None),
    };
    unsafe {
        dev.d2d_context.CreateBitmap(
            windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                width: 1,
                height: 1,
            },
            None,
            0,
            &props,
        )
    }
}
