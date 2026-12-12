// [Diubah oleh Gemini - 2026-12-12] Fasade gambar Direct2D 1 + DirectWrite (+ desain ulang garis cahaya bloom hijau murni berlapis optik responsif beat)

use crate::device::GraphicsDevice;
use notch_core::dock::BgraBitmap;
use notch_core::layout::RectF;
use notch_core::theme::Rgba;
use std::f32::consts::PI;
use windows::core::{HSTRING, Result};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT,
    D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Factory, ID2D1SolidColorBrush, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT,
    D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1,
    D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_INTERPOLATION_MODE_LINEAR, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_numerics::Vector2;

#[inline]
fn pt(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_REGULAR,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_READING_DIRECTION_LEFT_TO_RIGHT,
    DWRITE_READING_DIRECTION_RIGHT_TO_LEFT, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextWeight {
    Regular,
    Medium,
    SemiBold,
    Bold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

pub struct Canvas<'a> {
    pub dev: &'a GraphicsDevice,
    pub rtl: bool,
}

impl<'a> Canvas<'a> {
    pub fn new(dev: &'a GraphicsDevice, rtl: bool) -> Self {
        unsafe {
            dev.d2d_context
                .SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            dev.d2d_context
                .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }
        Self { dev, rtl }
    }

    pub fn clear_transparent(&self) {
        unsafe {
            self.dev.d2d_context.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
        }
    }

    pub fn clear_color(&self, color: Rgba) {
        unsafe {
            self.dev.d2d_context.Clear(Some(&to_d2d_color(color)));
        }
    }

    pub fn brush(&self, color: Rgba) -> Result<ID2D1SolidColorBrush> {
        unsafe {
            self.dev
                .d2d_context
                .CreateSolidColorBrush(&to_d2d_color(color), None)
        }
    }

    pub fn fill_rounded_rect(&self, rect: RectF, radius: f32, color: Rgba) {
        if let Ok(b) = self.brush(color) {
            let rr = D2D1_ROUNDED_RECT {
                rect: to_d2d_rect(rect),
                radiusX: radius,
                radiusY: radius,
            };
            unsafe {
                self.dev.d2d_context.FillRoundedRectangle(&rr, &b);
            }
        }
    }

    pub fn stroke_rounded_rect(&self, rect: RectF, radius: f32, width: f32, color: Rgba) {
        if let Ok(b) = self.brush(color) {
            let inset = width * 0.5;
            let rr = D2D1_ROUNDED_RECT {
                rect: to_d2d_rect(rect.inset(inset)),
                radiusX: (radius - inset).max(0.0),
                radiusY: (radius - inset).max(0.0),
            };
            unsafe {
                self.dev
                    .d2d_context
                    .DrawRoundedRectangle(&rr, &b, width, None);
            }
        }
    }

    pub fn fill_circle(&self, cx: f32, cy: f32, radius: f32, color: Rgba) {
        if let Ok(b) = self.brush(color) {
            let el = D2D1_ELLIPSE {
                point: pt(cx, cy),
                radiusX: radius,
                radiusY: radius,
            };
            unsafe {
                self.dev.d2d_context.FillEllipse(&el, &b);
            }
        }
    }

    pub fn stroke_circle(&self, cx: f32, cy: f32, radius: f32, width: f32, color: Rgba) {
        if let Ok(b) = self.brush(color) {
            let el = D2D1_ELLIPSE {
                point: pt(cx, cy),
                radiusX: radius,
                radiusY: radius,
            };
            unsafe {
                self.dev.d2d_context.DrawEllipse(&el, &b, width, None);
            }
        }
    }

    pub fn draw_line(&self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: Rgba) {
        if let Ok(b) = self.brush(color) {
            let style = self.round_stroke_style().ok();
            unsafe {
                self.dev.d2d_context.DrawLine(
                    pt(x0, y0),
                    pt(x1, y1),
                    &b,
                    width,
                    style.as_ref(),
                );
            }
        }
    }

    /// Menggambar bitmap premultiplied-BGRA8 (sampul album GSMTC atau ikon Windows asli) dengan potongan sudut membulat.
    pub fn draw_bgra_bitmap(&self, bmp: &BgraBitmap, dest: RectF, corner_radius: f32) -> bool {
        if !bmp.is_valid() || dest.w <= 1.0 || dest.h <= 1.0 {
            return false;
        }
        self.draw_raw_bgra_clipped(bmp.width, bmp.height, &bmp.pixels, dest, corner_radius)
    }

    /// Menggambar piksel BGRA8 mentah (termasuk tangkapan layar penuh untuk Snip & Color Loupe).
    pub fn draw_raw_bgra_clipped(
        &self,
        width: u32,
        height: u32,
        pixels: &[u8],
        dest: RectF,
        corner_radius: f32,
    ) -> bool {
        let expected = (width as usize) * (height as usize) * 4;
        if width == 0 || height == 0 || pixels.len() < expected {
            return false;
        }
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            colorContext: std::mem::ManuallyDrop::new(None),
        };
        let d2d_bmp = unsafe {
            self.dev.d2d_context.CreateBitmap(
                D2D_SIZE_U { width, height },
                Some(pixels.as_ptr().cast()),
                width * 4,
                &props,
            )
        };
        let Ok(d2d_bmp) = d2d_bmp else {
            return false;
        };
        let dst_rect = to_d2d_rect(dest);
        if corner_radius > 0.5 {
            let rr = D2D1_ROUNDED_RECT {
                rect: dst_rect,
                radiusX: corner_radius,
                radiusY: corner_radius,
            };
            if let Ok(geom) = unsafe { self.dev.d2d_factory.CreateRoundedRectangleGeometry(&rr) } {
                let params = D2D1_LAYER_PARAMETERS1 {
                    contentBounds: dst_rect,
                    geometricMask: std::mem::ManuallyDrop::new(Some(geom.into())),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: windows_numerics::Matrix3x2::identity(),
                    opacity: 1.0,
                    opacityBrush: std::mem::ManuallyDrop::new(None),
                    layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                };
                unsafe {
                    self.dev.d2d_context.PushLayer(&params, None);
                    self.dev.d2d_context.DrawBitmap(
                        &d2d_bmp,
                        Some(&dst_rect),
                        1.0,
                        D2D1_INTERPOLATION_MODE_LINEAR,
                        None,
                        None,
                    );
                    self.dev.d2d_context.PopLayer();
                    // Lepas referensi COM pada ManuallyDrop
                    let _ = std::mem::ManuallyDrop::into_inner(params.geometricMask);
                    let _ = std::mem::ManuallyDrop::into_inner(params.opacityBrush);
                }
                return true;
            }
        }
        unsafe {
            self.dev.d2d_context.DrawBitmap(
                &d2d_bmp,
                Some(&dst_rect),
                1.0,
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
        }
        true
    }

    /// Menggambar busur cincin status (0.0..=1.0) searah jarum jam dimulai dari jam 12.
    pub fn draw_arc_ring(
        &self,
        cx: f32,
        cy: f32,
        radius: f32,
        fraction: f32,
        stroke_width: f32,
        color: Rgba,
    ) {
        let f = fraction.clamp(0.0, 1.0);
        if f <= 0.005 {
            return;
        }
        if f >= 0.995 {
            self.stroke_circle(cx, cy, radius, stroke_width, color);
            return;
        }
        let start_angle = -PI * 0.5;
        let sweep = f * 2.0 * PI;
        let end_angle = start_angle + sweep;
        let start = pt(
            cx + radius * start_angle.cos(),
            cy + radius * start_angle.sin(),
        );
        let end = pt(
            cx + radius * end_angle.cos(),
            cy + radius * end_angle.sin(),
        );
        let Ok(geo) = (unsafe { self.dev.d2d_factory.CreatePathGeometry() }) else {
            return;
        };
        let Ok(sink) = (unsafe { geo.Open() }) else {
            return;
        };
        unsafe {
            sink.BeginFigure(start, D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: end,
                size: D2D_SIZE_F {
                    width: radius,
                    height: radius,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if f > 0.5 {
                    D2D1_ARC_SIZE_LARGE
                } else {
                    D2D1_ARC_SIZE_SMALL
                },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            let _ = sink.Close();
        }
        if let Ok(b) = self.brush(color) {
            let style = self.round_stroke_style().ok();
            unsafe {
                self.dev
                    .d2d_context
                    .DrawGeometry(&geo, &b, stroke_width, style.as_ref());
            }
        }
    }

    /// Menggambar bulan sabit vektor murni (2 busur berlawanan, bebas artefak warna latar di Tema Gelap/Terang).
    pub fn draw_crescent(&self, cx: f32, cy: f32, radius: f32, color: Rgba) {
        let r = radius.max(2.0);
        let top = pt(cx + r * 0.25, cy - r * 0.92);
        let bottom = pt(cx + r * 0.25, cy + r * 0.92);
        let Ok(geo) = (unsafe { self.dev.d2d_factory.CreatePathGeometry() }) else {
            return;
        };
        let Ok(sink) = (unsafe { geo.Open() }) else {
            return;
        };
        unsafe {
            sink.BeginFigure(top, D2D1_FIGURE_BEGIN_FILLED);
            // Busur luar sisi kiri (counter-clockwise, besar)
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: bottom,
                size: D2D_SIZE_F {
                    width: r,
                    height: r,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_LARGE,
            });
            // Busur cekung dalam (clockwise, kecil)
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: top,
                size: D2D_SIZE_F {
                    width: r * 0.88,
                    height: r * 0.88,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            let _ = sink.Close();
        }
        if let Ok(b) = self.brush(color) {
            unsafe {
                self.dev.d2d_context.FillGeometry(&geo, &b, None);
            }
        }
    }

    /// Menggambar kontur Apple MacBook Notch dengan kuping cekung 4-busur menyatu bezel atas.
    pub fn draw_attached_notch(
        &self,
        rect: RectF,
        bottom_radius: f32,
        ear_radius: f32,
        fill: Rgba,
        border: Rgba,
    ) {
        let ear = ear_radius.clamp(0.0, rect.h * 0.45);
        let br = bottom_radius.clamp(0.0, rect.h * 0.6);
        let Ok(geo) = (unsafe { self.dev.d2d_factory.CreatePathGeometry() }) else {
            return;
        };
        let Ok(sink) = (unsafe { geo.Open() }) else {
            return;
        };

        let left_ear_start = pt(rect.x - ear, rect.y);
        unsafe {
            sink.BeginFigure(left_ear_start, D2D1_FIGURE_BEGIN_FILLED);
            // Kuping cekung kiri atas (kurva halus ke sisi kiri notch)
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: pt(rect.x, rect.y),
                point2: pt(rect.x, rect.y + ear * 0.45),
                point3: pt(rect.x, rect.y + ear),
            });
            sink.AddLine(pt(rect.x, rect.bottom() - br));
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: pt(rect.x, rect.bottom()),
                point2: pt(rect.x + br * 0.45, rect.bottom()),
                point3: pt(rect.x + br, rect.bottom()),
            });
            sink.AddLine(pt(rect.right() - br, rect.bottom()));
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: pt(rect.right(), rect.bottom()),
                point2: pt(rect.right(), rect.bottom() - br * 0.45),
                point3: pt(rect.right(), rect.bottom() - br),
            });
            sink.AddLine(pt(rect.right(), rect.y + ear));
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: pt(rect.right(), rect.y + ear * 0.45),
                point2: pt(rect.right(), rect.y),
                point3: pt(rect.right() + ear, rect.y),
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            let _ = sink.Close();
        }

        if let Ok(bf) = self.brush(fill) {
            unsafe {
                self.dev.d2d_context.FillGeometry(&geo, &bf, None);
            }
        }
        if let Ok(bs) = self.brush(border) {
            unsafe {
                self.dev.d2d_context.DrawGeometry(&geo, &bs, 1.0, None);
            }
        }
    }

    /// Menggambar garis cahaya bloom hijau murni berlapis falloff Gaussian optik (0 cangkang hitam, 0 tepi keras, 0 titik bawah)
    /// yang memanjang & memendek elastis mengikuti beat lagu dan bernapas halus saat hening.
    pub fn draw_bloom_line(
        &self,
        rect: RectF,
        beat_level: f32,
        breath_phase: f32,
        opacity: f32,
    ) {
        let op = opacity.clamp(0.0, 1.0);
        if op <= 0.01 || rect.w <= 4.0 {
            return;
        }
        let boost = beat_level.clamp(0.0, 1.0);
        let breath = 0.5 + 0.5 * breath_phase.sin();
        let pulse = (0.82 + 0.18 * breath).max(0.86 + 0.14 * boost);
        let breath_w = if boost < 0.05 { (breath - 0.5) * 10.0 } else { 0.0 };

        let bw = (rect.w + breath_w).max(24.0);
        let cx = rect.center_x();
        let cy = rect.center_y();
        let max_half_y = (cy - 0.5).max(3.0);

        // 9 lapisan falloff eksponensial hijau neon murni -> menciptakan cahaya bloom optik lembut tanpa tepi kapsul kaku
        const STEPS: usize = 9;
        let max_spread_x = 8.0 + 13.0 * boost;
        let max_spread_y = (3.6 + 2.4 * boost).min((max_half_y - 1.4).max(1.8));
        for i in 0..STEPS {
            let u = (i as f32) / ((STEPS - 1) as f32); // 0.0 = halo terluar, 1.0 = tepat mengelilingi sinar inti
            let inv = 1.0 - u;
            let sx = inv.powf(1.35) * max_spread_x;
            let sy = inv.powf(1.45) * max_spread_y;
            let lw = bw + sx * 2.0;
            let lh = (2.6 + 0.9 * boost + sy * 2.0).min(max_half_y * 2.0);
            let lr = RectF::new(cx - lw * 0.5, cy - lh * 0.5, lw, lh);
            let layer_a = (0.018 + 0.072 * u.powf(2.2)) * (0.72 + 0.42 * boost) * pulse * op;
            let color = if u < 0.55 {
                Rgba::from_hex(0x00FF6A, layer_a)
            } else {
                Rgba::from_hex(0x2EFF88, layer_a)
            };
            self.fill_rounded_rect(lr, lh * 0.5, color);
        }

        // Berkas sinar hijau neon utama
        let beam_h = (2.6 + 1.05 * boost).min(rect.h.max(3.2));
        let beam_r = RectF::new(cx - bw * 0.5, cy - beam_h * 0.5, bw, beam_h);
        self.fill_rounded_rect(
            beam_r,
            beam_h * 0.5,
            Rgba::from_hex(0x28FF7E, (0.94 + 0.06 * boost) * op),
        );

        // Inti kilau hijau-mint pusat (efek cahaya laser/OLED murni)
        let core_w = (bw * (0.56 + 0.24 * boost)).max(14.0).min(bw);
        let core_h = (1.15 + 0.45 * boost).min(beam_h * 0.55);
        let core_r = RectF::new(cx - core_w * 0.5, cy - core_h * 0.5, core_w, core_h);
        self.fill_rounded_rect(
            core_r,
            core_h * 0.5,
            Rgba::from_hex(0xD8FFEA, (0.76 + 0.24 * boost) * op),
        );
    }

    /// Menggambar teks tajam DirectWrite dengan dukungan ellipsis & center vertikal.
    pub fn draw_text(
        &self,
        text: &str,
        rect: RectF,
        size_dip: f32,
        weight: TextWeight,
        align: TextAlign,
        color: Rgba,
    ) {
        self.draw_text_with_valign(text, rect, size_dip, weight, align, true, color);
    }

    pub fn draw_text_top(
        &self,
        text: &str,
        rect: RectF,
        size_dip: f32,
        weight: TextWeight,
        align: TextAlign,
        color: Rgba,
    ) {
        self.draw_text_with_valign(text, rect, size_dip, weight, align, false, color);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text_with_valign(
        &self,
        text: &str,
        rect: RectF,
        size_dip: f32,
        weight: TextWeight,
        align: TextAlign,
        center_v: bool,
        color: Rgba,
    ) {
        if text.is_empty() || rect.w <= 1.0 || rect.h <= 1.0 {
            return;
        }
        let dwrite_weight = match weight {
            TextWeight::Regular => DWRITE_FONT_WEIGHT_REGULAR,
            TextWeight::Medium => DWRITE_FONT_WEIGHT_MEDIUM,
            TextWeight::SemiBold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
            TextWeight::Bold => DWRITE_FONT_WEIGHT_BOLD,
        };
        let Ok(format) = self.create_text_format("Segoe UI", dwrite_weight, size_dip, align, center_v) else {
            return;
        };
        let Ok(brush) = self.brush(color) else {
            return;
        };
        let utf16: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            self.dev.d2d_context.DrawText(
                &utf16,
                &format,
                &to_d2d_rect(rect),
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    fn create_text_format(
        &self,
        family: &str,
        weight: DWRITE_FONT_WEIGHT,
        size_dip: f32,
        align: TextAlign,
        center_v: bool,
    ) -> Result<windows::Win32::Graphics::DirectWrite::IDWriteTextFormat> {
        let family_w = HSTRING::from(family);
        let locale_w = HSTRING::from("id-ID");
        unsafe {
            let fmt = self.dev.dwrite_factory.CreateTextFormat(
                &family_w,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size_dip.max(8.0),
                &locale_w,
            )?;
            let h_align = match (align, self.rtl) {
                (TextAlign::Center, _) => DWRITE_TEXT_ALIGNMENT_CENTER,
                (TextAlign::Left, false) | (TextAlign::Right, true) => {
                    DWRITE_TEXT_ALIGNMENT_LEADING
                }
                (TextAlign::Right, false) | (TextAlign::Left, true) => {
                    DWRITE_TEXT_ALIGNMENT_TRAILING
                }
            };
            fmt.SetTextAlignment(h_align)?;
            fmt.SetParagraphAlignment(if center_v {
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER
            } else {
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            })?;
            fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            fmt.SetReadingDirection(if self.rtl {
                DWRITE_READING_DIRECTION_RIGHT_TO_LEFT
            } else {
                DWRITE_READING_DIRECTION_LEFT_TO_RIGHT
            })?;
            if let Ok(ellipsis) = self.dev.dwrite_factory.CreateEllipsisTrimmingSign(&fmt) {
                let trimming = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                let _ = fmt.SetTrimming(&trimming, &ellipsis);
            }
            Ok(fmt)
        }
    }

    fn round_stroke_style(&self) -> Result<windows::Win32::Graphics::Direct2D::ID2D1StrokeStyle> {
        let props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            ..Default::default()
        };
        unsafe { ID2D1Factory::CreateStrokeStyle(&self.dev.d2d_factory, &props, None) }
    }
}

pub fn to_d2d_color(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

pub fn to_d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}
