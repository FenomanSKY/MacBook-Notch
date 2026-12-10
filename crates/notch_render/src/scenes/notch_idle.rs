// [Diubah oleh Gemini - 2026-12-08] Render 5 bentuk Idle Notch ala Aya OLED + Drag-Aside countdown + Garis Bloom + Fitts top-edge bridge

use crate::canvas::{Canvas, TextAlign, TextWeight};
use crate::icons::{draw_icon, IconKind};
use crate::widgets::draw_equalizer_bars;
use notch_core::interaction::DragDodgePhase;
use notch_core::layout::{solve_idle_geometry, IdleGeometry, RectF};
use notch_core::navigation::ShellState;
use notch_core::settings::{IdleSlot, NotchShape, StatusRingSource};
use notch_core::theme::{Rgba, ThemePalette};

/// Hasil geometri idle aktual (sudah memperhitungkan offset Drag-Aside) untuk hit-testing & `SetWindowRgn` Win32.
#[derive(Debug, Clone)]
pub struct IdleRenderBounds {
    pub primary: RectF,
    pub secondary: Option<RectF>,
    pub extra: Option<RectF>,
    pub corner_radius: f32,
    pub concave_ear_radius: f32,
}

impl IdleRenderBounds {
    /// Daftar kontur interaktif `(RectF, corner_radius)` dalam DIP lokal jendela.
    /// Mencakup jembatan tepi atas (Fitts's Law) HANYA selebar kapsul saat di jangkar atas (`y <= 14 dip`),
    /// sehingga luar kapsul 100% klik-tembus ke aplikasi di bawahnya.
    pub fn hit_shapes(&self) -> Vec<(RectF, f32)> {
        let mut out = Vec::with_capacity(5);
        let push_capsule = |out: &mut Vec<(RectF, f32)>, r: RectF, radius: f32, ear: f32| {
            let x = (r.x - ear).max(0.0);
            let w = r.w + ear * 2.0;
            let eff_h = if r.h <= 10.0 && r.y <= 14.0 {
                (r.bottom().max(14.0) - r.y).max(r.h)
            } else {
                r.h
            };
            let eff_r = if ear > 0.0 { 0.0 } else { radius.min(eff_h * 0.5) };
            out.push((RectF::new(x, r.y, w, eff_h), eff_r));
            // Jembatan tepi atas Fitts's Law HANYA selebar bagian datar atas kapsul
            if r.y > 0.0 && r.y <= 14.0 {
                let inset = (eff_r * 0.35).min(r.w * 0.25);
                let bw = (r.w - inset * 2.0).max(16.0);
                out.push((RectF::new(r.x + inset, 0.0, bw, r.y + 4.0), 0.0));
            }
        };
        push_capsule(&mut out, self.primary, self.corner_radius, self.concave_ear_radius);
        if let Some(sec) = self.secondary {
            push_capsule(&mut out, sec, self.corner_radius, 0.0);
        }
        if let Some(badge) = self.extra {
            out.push((badge, 10.0));
        }
        out
    }

    /// Mencakup jembatan tepi atas (Fitts's Law) saat kapsul berada di jangkar atas layar (`y <= 14 dip`),
    /// sehingga menyentuh tepi paling atas monitor langsung mengenai notch tanpa celah mati.
    pub fn contains(&self, x: f32, y: f32) -> bool {
        self.hit_shapes().into_iter().any(|(r, _)| r.contains(x, y))
    }
}

/// Merender state Idle untuk semua 5 bentuk (Floating, Attached, Minimal/Garis Bloom, Dual, Thin).
pub fn render_idle(
    c: &Canvas<'_>,
    canvas_w: f32,
    state: &ShellState,
    p: &ThemePalette,
) -> IdleRenderBounds {
    render_idle_with_y_offset(c, canvas_w, state, p, 0.0)
}

/// Sama seperti `render_idle`, dengan tambahan pergeseran vertikal untuk pratinjau di jendela Settings.
pub fn render_idle_with_y_offset(
    c: &Canvas<'_>,
    canvas_w: f32,
    state: &ShellState,
    p: &ThemePalette,
    extra_y: f32,
) -> IdleRenderBounds {
    let live_wings = state.music_playing || state.cam_active || state.mic_active;
    let mut geo = solve_idle_geometry(canvas_w, &state.settings, live_wings, state.beat_level);

    let (ox, oy) = state.drag.offset_xy();
    let total_oy = oy + extra_y;
    if ox.abs() > 0.05 || total_oy.abs() > 0.05 {
        geo = translate_idle(geo, ox, total_oy);
    }

    let shape = state.settings.effective_shape();
    match shape {
        NotchShape::Minimal => {
            c.draw_bloom_line(
                geo.primary,
                p.bloom_line,
                p.accent_green,
                state.beat_level,
                state.unread_notifications > 0,
            );
            return IdleRenderBounds {
                primary: geo.primary,
                secondary: None,
                extra: None,
                corner_radius: geo.corner_radius,
                concave_ear_radius: 0.0,
            };
        }
        NotchShape::Attached => {
            c.draw_attached_notch(
                geo.primary,
                geo.corner_radius,
                geo.concave_ear_radius,
                p.shell_bg,
                p.shell_border,
            );
        }
        NotchShape::DualNotch => {
            draw_capsule_shell(c, geo.primary, geo.corner_radius, p);
            if let Some(sec) = geo.secondary {
                draw_capsule_shell(c, sec, geo.corner_radius, p);
                render_secondary_dual(c, sec, state, p);
            }
        }
        NotchShape::Floating | NotchShape::ThinNotch => {
            draw_capsule_shell(c, geo.primary, geo.corner_radius, p);
        }
    }

    // Isi 3 slot bersih bergaya Aya (Kiri: cincin baterai hijau + %, Tengah: jam tebal, Kanan: mata/eq/privasi)
    if shape == NotchShape::DualNotch {
        draw_battery_slot(
            c,
            RectF::new(geo.primary.x + 10.0, geo.primary.y, 76.0, geo.primary.h),
            state,
            p,
        );
        c.draw_text(
            &state.live_clock,
            RectF::new(geo.primary.x + 88.0, geo.primary.y, 76.0, geo.primary.h),
            14.0,
            TextWeight::Bold,
            TextAlign::Right,
            p.text_primary,
        );
    } else if shape == NotchShape::ThinNotch {
        draw_slot(c, state.settings.idle_left, geo.slot_left, state, p, 11.0, TextAlign::Left);
        draw_slot(c, state.settings.idle_center, geo.slot_center, state, p, 12.0, TextAlign::Center);
        draw_slot(c, state.settings.idle_right, geo.slot_right, state, p, 11.0, TextAlign::Right);
    } else {
        draw_slot(c, state.settings.idle_left, geo.slot_left, state, p, 12.0, TextAlign::Left);
        draw_slot(c, state.settings.idle_center, geo.slot_center, state, p, 14.5, TextAlign::Center);
        draw_slot(c, state.settings.idle_right, geo.slot_right, state, p, 11.5, TextAlign::Right);
    }

    // Indikator Drag-Aside saat sedang ditarik atau tertahan menunggu auto-return 3 detik
    let mut extra_badge: Option<RectF> = None;
    match state.drag.phase {
        DragDodgePhase::Dragging { .. } => {
            c.stroke_rounded_rect(
                geo.primary,
                geo.corner_radius,
                1.5,
                p.accent_blue.with_alpha(0.88),
            );
        }
        DragDodgePhase::Holding { remaining_ms, .. } => {
            if let Some(frac) = state.drag.hold_progress() {
                let inset = geo.corner_radius.max(15.0);
                let bar_w = (geo.primary.w - inset * 2.0).max(20.0);
                let bar_x = geo.primary.x + inset;
                let bar_y = geo.primary.bottom() - 2.6;
                c.fill_rounded_rect(
                    RectF::new(bar_x, bar_y, bar_w * frac, 2.0),
                    1.0,
                    p.accent_amber,
                );
                let secs = format!("{:.1}s", (remaining_ms as f32) / 1000.0);
                let badge = RectF::new(
                    geo.primary.right() + 6.0,
                    geo.primary.center_y() - 10.0,
                    38.0,
                    20.0,
                );
                extra_badge = Some(badge);
                c.fill_rounded_rect(badge, 10.0, p.shell_bg);
                c.stroke_rounded_rect(badge, 10.0, 1.0, p.accent_amber.with_alpha(0.65));
                c.draw_text(
                    &secs,
                    badge,
                    10.0,
                    TextWeight::SemiBold,
                    TextAlign::Center,
                    p.accent_amber,
                );
            }
        }
        _ => {}
    }

    IdleRenderBounds {
        primary: geo.primary,
        secondary: geo.secondary,
        extra: extra_badge,
        corner_radius: geo.corner_radius,
        concave_ear_radius: geo.concave_ear_radius,
    }
}

fn draw_capsule_shell(c: &Canvas<'_>, rect: RectF, radius: f32, p: &ThemePalette) {
    // Bayangan mikro ketat di bawah kapsul OLED hitam pekat
    c.fill_rounded_rect(
        RectF::new(rect.x, rect.y + 1.2, rect.w, rect.h + 0.6),
        radius,
        Rgba::from_hex(0x000000, 0.22),
    );
    c.fill_rounded_rect(rect, radius, p.shell_bg);
    if p.shell_border.a > 0.01 {
        c.stroke_rounded_rect(rect, radius, 0.85, p.shell_border);
    }
}

fn render_secondary_dual(c: &Canvas<'_>, sec: RectF, state: &ShellState, p: &ThemePalette) {
    let vinyl = RectF::new(sec.x + 10.0, sec.center_y() - 9.0, 18.0, 18.0);
    draw_icon(c, IconKind::Vinyl, vinyl, p.accent_green);
    draw_privacy_dots(
        c,
        RectF::new(
            vinyl.right() + 6.0,
            sec.y,
            (sec.right() - vinyl.right() - 14.0).max(24.0),
            sec.h,
        ),
        state,
        p,
    );
}

fn draw_slot(
    c: &Canvas<'_>,
    slot: IdleSlot,
    rect: RectF,
    state: &ShellState,
    p: &ThemePalette,
    font_size: f32,
    align: TextAlign,
) {
    match slot {
        IdleSlot::Battery => draw_battery_slot(c, rect, state, p),
        IdleSlot::Clock => {
            c.draw_text(
                &state.live_clock,
                rect,
                font_size,
                TextWeight::Bold,
                align,
                p.text_primary,
            );
        }
        IdleSlot::Weather => {
            let txt = format!("{}°C", state.weather_temp_c);
            c.draw_text(&txt, rect, font_size, TextWeight::SemiBold, align, p.text_primary);
        }
        IdleSlot::CpuRam => {
            let txt = format!("{}%/{}%", state.cpu_pct, state.ram_pct);
            c.draw_text(&txt, rect, font_size - 1.0, TextWeight::SemiBold, align, p.text_secondary);
        }
        IdleSlot::Tasks => {
            let txt = format!("{}★", state.streak_days);
            c.draw_text(&txt, rect, font_size - 0.5, TextWeight::SemiBold, align, p.accent_amber);
        }
        IdleSlot::Prayer => {
            c.draw_text(&state.next_prayer, rect, font_size - 1.5, TextWeight::Medium, align, p.text_secondary);
        }
        IdleSlot::Music => {
            let eq = RectF::new(rect.center_x() - 13.0, rect.center_y() - 7.0, 26.0, 14.0);
            draw_equalizer_bars(c, eq, state.beat_level, p.accent_green);
        }
        IdleSlot::Notifications => {
            if state.unread_notifications > 0 {
                let txt = format!("{}", state.unread_notifications);
                let pill = RectF::new(rect.right() - 24.0, rect.center_y() - 9.0, 22.0, 18.0);
                c.fill_rounded_rect(pill, 9.0, p.accent_blue.with_alpha(0.24));
                c.draw_text(&txt, pill, 10.5, TextWeight::Bold, TextAlign::Center, p.accent_blue);
            }
        }
        IdleSlot::PrivacyDots => {
            draw_privacy_dots(c, rect, state, p);
        }
        IdleSlot::None => {}
    }
}

fn draw_battery_slot(c: &Canvas<'_>, rect: RectF, state: &ShellState, p: &ThemePalette) {
    let ring_r = (rect.h * 0.22).clamp(5.8, 7.6);
    let cx = rect.x + ring_r + 1.0;
    let cy = rect.center_y();
    let frac = match state.settings.status_ring {
        StatusRingSource::Battery => f32::from(state.battery_pct) / 100.0,
        StatusRingSource::Water => (state.wellness.water_pct() as f32) / 100.0,
        StatusRingSource::Tasks => 0.75,
        StatusRingSource::Pomodoro => 0.5,
        StatusRingSource::None => 0.0,
    };
    let ring_color = if state.battery_pct <= 20 && !state.battery_charging {
        p.accent_red
    } else {
        p.accent_green
    };
    c.stroke_circle(cx, cy, ring_r, 1.7, ring_color.with_alpha(0.26));
    if frac > 0.01 {
        c.draw_arc_ring(cx, cy, ring_r, frac, 1.9, ring_color);
    }
    if state.battery_charging {
        draw_icon(
            c,
            IconKind::BatteryBolt,
            RectF::new(cx - 4.4, cy - 4.4, 8.8, 8.8),
            ring_color,
        );
    }
    let label = format!("{}%", state.battery_pct);
    let tx = cx + ring_r + 4.5;
    let text_rect = RectF::new(tx, rect.y, (rect.right() - tx).max(16.0), rect.h);
    c.draw_text(&label, text_rect, 11.5, TextWeight::SemiBold, TextAlign::Left, p.text_primary);
}

fn draw_privacy_dots(c: &Canvas<'_>, rect: RectF, state: &ShellState, p: &ThemePalette) {
    let mut rx = rect.right() - 2.0;
    if state.mic_active {
        c.fill_circle(rx - 3.2, rect.center_y(), 3.0, p.accent_amber);
        rx -= 9.5;
    }
    if state.cam_active {
        c.fill_circle(rx - 3.2, rect.center_y(), 3.0, p.accent_green);
        rx -= 9.5;
    }
    if state.music_playing {
        let eq_w = 18.0_f32.min((rx - rect.x).max(0.0));
        if eq_w >= 11.0 {
            let eq = RectF::new(rx - eq_w - 1.0, rect.center_y() - 5.5, eq_w, 11.0);
            draw_equalizer_bars(c, eq, state.beat_level, p.accent_green);
        }
    } else if state.settings.show_idle_blink {
        // Mikro-ekspresi mata berkedip lembut / tiga titik halus ala kapsul idle Aya
        let h = if state.blink_phase > 0.85 { 2.0 } else { 6.5 };
        c.fill_rounded_rect(
            RectF::new(rx - 13.0, rect.center_y() - h * 0.5, 2.8, h),
            1.4,
            p.text_secondary.with_alpha(0.72),
        );
        c.fill_rounded_rect(
            RectF::new(rx - 6.5, rect.center_y() - h * 0.5, 2.8, h),
            1.4,
            p.text_secondary.with_alpha(0.72),
        );
    }
}

fn translate_idle(geo: IdleGeometry, dx: f32, dy: f32) -> IdleGeometry {
    IdleGeometry {
        primary: geo.primary.translate(dx, dy),
        secondary: geo.secondary.map(|r| r.translate(dx, dy)),
        corner_radius: geo.corner_radius,
        concave_ear_radius: geo.concave_ear_radius,
        slot_left: geo.slot_left.translate(dx, dy),
        slot_center: geo.slot_center.translate(dx, dy),
        slot_right: geo.slot_right.translate(dx, dy),
    }
}
