// [Diubah oleh Gemini - 2026-12-08] Primitif widget Direct2D bergaya Aya Notch (flat borderless cards, iOS toggles, nav icons, HitMap 0-overlap)

use crate::canvas::{Canvas, TextAlign, TextWeight};
use crate::icons::{draw_icon, IconKind};
use notch_core::layout::{has_any_overlap, RectF};
use notch_core::navigation::UiAction;
use notch_core::theme::{Rgba, ThemePalette};

/// Target interaktif yang dicatat setiap frame agar klik/hover presisi 1:1 dengan hasil render.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitTarget {
    pub rect: RectF,
    pub action: UiAction,
}

#[derive(Debug, Default, Clone)]
pub struct HitMap {
    pub items: Vec<HitTarget>,
}

impl HitMap {
    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn push(&mut self, rect: RectF, action: UiAction) {
        self.items.push(HitTarget { rect, action });
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<UiAction> {
        self.items
            .iter()
            .rev()
            .find(|t| t.rect.contains(x, y))
            .map(|t| t.action)
    }

    pub fn has_overlap(&self) -> bool {
        let rects: Vec<RectF> = self.items.iter().map(|t| t.rect).collect();
        has_any_overlap(&rects)
    }
}

/// Menggambar kartu modul datar bergaya Aya Notch (tanpa garis border tebal yang berisik).
pub fn draw_card(c: &Canvas<'_>, rect: RectF, radius: f32, p: &ThemePalette, hovered: bool) {
    c.fill_rounded_rect(
        rect,
        radius,
        if hovered { p.card_hover_bg } else { p.card_bg },
    );
    if p.card_border.a > 0.08 {
        c.stroke_rounded_rect(rect, radius, 0.8, p.card_border);
    }
}

/// Menggambar tombol pil teks (mendukung gaya aktif putih, biru, atau amber).
#[allow(clippy::too_many_arguments)]
pub fn draw_pill_button(
    c: &Canvas<'_>,
    hits: &mut HitMap,
    rect: RectF,
    label: &str,
    icon: Option<IconKind>,
    active: bool,
    hovered: bool,
    action: UiAction,
    p: &ThemePalette,
) {
    let bg = if active {
        p.pill_active_bg
    } else if hovered {
        p.card_hover_bg
    } else {
        p.card_bg
    };
    let fg = if active {
        p.pill_active_fg
    } else {
        p.text_primary
    };
    draw_colored_pill(c, hits, rect, label, icon, bg, fg, action);
}

/// Menggambar tombol pil dengan warna latar & teks khusus (mis. biru `+250 ml` atau amber `Mulai`).
#[allow(clippy::too_many_arguments)]
pub fn draw_colored_pill(
    c: &Canvas<'_>,
    hits: &mut HitMap,
    rect: RectF,
    label: &str,
    icon: Option<IconKind>,
    bg: Rgba,
    fg: Rgba,
    action: UiAction,
) {
    let radius = rect.h * 0.5;
    c.fill_rounded_rect(rect, radius, bg);
    if let Some(kind) = icon {
        let icon_sz = (rect.h * 0.52).clamp(10.0, 14.0);
        let icon_box = RectF::new(
            rect.x + 8.0,
            rect.center_y() - icon_sz * 0.5,
            icon_sz,
            icon_sz,
        );
        draw_icon(c, kind, icon_box, fg);
        let text_r = RectF::new(
            icon_box.right() + 4.0,
            rect.y,
            (rect.right() - icon_box.right() - 10.0).max(8.0),
            rect.h,
        );
        c.draw_text(label, text_r, 11.0, TextWeight::SemiBold, TextAlign::Left, fg);
    } else {
        c.draw_text(
            label,
            rect.inset(2.0),
            11.0,
            TextWeight::SemiBold,
            TextAlign::Center,
            fg,
        );
    }
    hits.push(rect, action);
}

/// Menggambar tombol ikon bundar halus (gaya header kanan Aya: tanpa border keras).
#[allow(clippy::too_many_arguments)]
pub fn draw_icon_button(
    c: &Canvas<'_>,
    hits: &mut HitMap,
    rect: RectF,
    icon: IconKind,
    active: bool,
    hovered: bool,
    action: UiAction,
    p: &ThemePalette,
) {
    let bg = if active {
        p.accent_blue.with_alpha(0.28)
    } else if hovered {
        p.card_hover_bg
    } else {
        p.card_bg.with_alpha(0.85)
    };
    let fg = if active {
        p.accent_blue
    } else if hovered {
        p.text_primary
    } else {
        p.text_secondary
    };
    c.fill_rounded_rect(rect, rect.h * 0.5, bg);
    let pad = (rect.w.min(rect.h) * 0.24).clamp(3.5, 6.0);
    draw_icon(c, icon, rect.inset(pad), fg);
    hits.push(rect, action);
}

/// Menggambar satu ikon navigasi bawah ala Aya Notch (lingkaran biru lembut di ikon aktif).
#[allow(clippy::too_many_arguments)]
pub fn draw_nav_icon_item(
    c: &Canvas<'_>,
    hits: &mut HitMap,
    rect: RectF,
    icon: IconKind,
    active: bool,
    hovered: bool,
    action: UiAction,
    p: &ThemePalette,
) {
    if active {
        c.fill_rounded_rect(rect, rect.h * 0.5, p.accent_blue.with_alpha(0.26));
    } else if hovered {
        c.fill_rounded_rect(rect, rect.h * 0.5, p.card_hover_bg.with_alpha(0.85));
    }
    let fg = if active {
        p.accent_blue
    } else if hovered {
        p.text_primary
    } else {
        p.text_secondary.with_alpha(0.82)
    };
    let icon_sz = (rect.w.min(rect.h) * 0.58).clamp(10.0, 14.0);
    let icon_r = RectF::new(
        rect.center_x() - icon_sz * 0.5,
        rect.center_y() - icon_sz * 0.5,
        icon_sz,
        icon_sz,
    );
    draw_icon(c, icon, icon_r, fg);
    hits.push(rect, action);
}

/// Menggambar saklar geser iOS/Aya (biru saat ON, abu gelap saat OFF, kenop putih bulat).
pub fn draw_ios_toggle(
    c: &Canvas<'_>,
    hits: &mut HitMap,
    rect: RectF,
    on: bool,
    action: UiAction,
    p: &ThemePalette,
) {
    let radius = rect.h * 0.5;
    let track_color = if on {
        p.accent_blue
    } else {
        p.card_hover_bg
    };
    c.fill_rounded_rect(rect, radius, track_color);
    let knob_r = (rect.h * 0.5 - 2.2).max(4.0);
    let knob_x = if on {
        rect.right() - radius
    } else {
        rect.x + radius
    };
    c.fill_circle(knob_x, rect.center_y(), knob_r, Rgba::from_hex(0xFFFFFF, 1.0));
    hits.push(rect, action);
}

/// Menggambar bar progres horizontal tipis tajam.
pub fn draw_progress_bar(c: &Canvas<'_>, rect: RectF, fraction: f32, track: Rgba, fill: Rgba) {
    let r = rect.h * 0.5;
    c.fill_rounded_rect(rect, r, track);
    let fw = (rect.w * fraction.clamp(0.0, 1.0)).max(rect.h);
    if fraction > 0.01 {
        c.fill_rounded_rect(RectF::new(rect.x, rect.y, fw.min(rect.w), rect.h), r, fill);
    }
}

/// Menggambar 5-bar equalizer musik hidup (ciri khas Live Wings & Media Cockpit).
pub fn draw_equalizer_bars(c: &Canvas<'_>, rect: RectF, level: f32, color: Rgba) {
    let weights = [0.44_f32, 0.86, 1.0, 0.72, 0.52];
    let gap = 2.2;
    let bar_w = ((rect.w - gap * 4.0) / 5.0).clamp(1.8, 2.6);
    let total_w = bar_w * 5.0 + gap * 4.0;
    let start_x = rect.x + (rect.w - total_w).max(0.0) * 0.5;
    let energy = level.clamp(0.45, 1.0);
    for (i, &w) in weights.iter().enumerate() {
        let h = (rect.h * (0.28 + 0.72 * w * energy)).max(3.5);
        let x = start_x + (i as f32) * (bar_w + gap);
        let y = rect.center_y() - h * 0.5;
        c.fill_rounded_rect(RectF::new(x, y, bar_w, h), bar_w * 0.5, color);
    }
}
