use crate::state::{IslandAnchor, IslandShape};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Visual {
    pub shape: IslandShape,
    pub color: [u8; 3],
    pub droplet: bool,
}

/// [Claude 2026-11-30] Garis lurus memanjang mengikuti bass (gaya equalizer): ruang ekstra EXTEND x panjang,
/// dibagi REACH_STEPS langkah yang bitmap-nya di-cache overlay.
pub const REACH_STEPS: u8 = 12;
const EXTEND: f64 = 0.8;

pub fn visible(enabled: bool, island: bool, playing: bool, visual: bool, blocked: bool) -> bool {
    enabled && island && playing && visual && !blocked
}

#[derive(Default)]
pub struct Pulse {
    level: f32,
    flash: f32,
    energy: f32,
    floor: Option<f32>,
}

impl Pulse {
    pub fn step(&mut self, level: f32, beat: bool, seconds: f32) -> u8 {
        let target = level.clamp(0.0, 1.0) * 0.74;
        let time = if target > self.level { 0.035 } else { 0.145 };
        self.level += (target - self.level) * (1.0 - (-seconds / time).exp());
        self.flash = if beat {
            0.26
        } else {
            self.flash * (-seconds / 0.085).exp()
        };
        ((self.level + self.flash).min(1.0) * 255.0).round() as u8
    }

    /// Energi pita lebar (vokal, gitar, synth) ikut memanjangkan garis walau bass sedikit. Yang dipakai adalah
    /// kenaikan di atas lantai adaptif (naik 1 dtk, turun 0,25 dtk), jadi garis bergerak mengikuti dinamika lagu.
    pub fn stretch(&mut self, energy: f32, seconds: f32) {
        let energy = energy.clamp(0.0, 1.0);
        let floor = self.floor.get_or_insert(energy);
        let time = if energy > *floor { 1.0 } else { 0.25 };
        *floor += (energy - *floor) * (1.0 - (-seconds / time).exp());
        let target = ((energy - *floor) / (1.0 - *floor).max(1e-3) * 1.2).clamp(0.0, 1.0);
        let time = if target > self.energy { 0.035 } else { 0.145 };
        self.energy += (target - self.energy) * (1.0 - (-seconds / time).exp());
    }

    pub fn reach(&self) -> u8 {
        // Level ternormalisasi jarang di bawah 0,3: bagian itu dianggap dasar agar perubahan panjang terlihat.
        let base = (self.level / 0.74).max(self.energy);
        let energy = ((base - 0.3) / 0.65 + self.flash * 2.0).clamp(0.0, 1.0);
        (energy * f32::from(REACH_STEPS)).round() as u8
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Top,
    Left,
    Right,
    Quarter { right: bool, bottom: bool },
    Droplet,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Raster {
    pub width: i32,
    pub height: i32,
    scale: f64,
    pub kind: Kind,
    pub color: [u8; 3],
    logical_width: f64,
    logical_height: f64,
    reach: u8,
}

impl Visual {
    pub fn layout(self, scale: f64) -> Option<([i32; 2], Raster)> {
        use IslandAnchor::*;
        let IslandShape {
            x, y, w, h, anchor, ..
        } = self.shape;
        if !(0.5..=8.0).contains(&scale)
            || !(-1.0..=8192.0).contains(&x)
            || !(-1.0..=8192.0).contains(&y)
            || !(1.0..=240.0).contains(&w)
            || !(1.0..=240.0).contains(&h)
        {
            return None;
        }
        let (kind, lw, lh, x) = match anchor.unwrap_or_default() {
            Top if self.droplet => (Kind::Droplet, w, h, x),
            Top => (Kind::Top, w * (1.0 + EXTEND), h.min(6.0), x - w * EXTEND / 2.0),
            Left => (Kind::Left, w.min(6.0), h * (1.0 + EXTEND), x),
            Right => (Kind::Right, w.min(6.0), h * (1.0 + EXTEND), x + (w - 6.0).max(0.0)),
            a => (
                Kind::Quarter {
                    right: matches!(a, TopRight | BottomRight),
                    bottom: matches!(a, BottomLeft | BottomRight),
                },
                w,
                h,
                x,
            ),
        };
        let y = match kind {
            Kind::Left | Kind::Right => y - h * EXTEND / 2.0,
            _ => y,
        };
        let px = |v: f64| (v * scale).round() as i32;
        let origin = [px(x), px(y)];
        let raster = Raster {
            width: (px(x + lw) - origin[0]).max(1),
            height: (px(y + lh) - origin[1]).max(1),
            kind,
            scale,
            color: self.color,
            logical_width: lw,
            logical_height: lh,
            reach: 0,
        };
        Some((origin, raster))
    }
}

type Point = [f64; 2];

fn droplet(w: f64, h: f64) -> Vec<Point> {
    let m = w / 2.0;
    let end = (h - 1.5).max(1.4);
    let right = [
        [w, 0.5],
        [w - (w * 0.48).min(15.0), 0.5],
        [w - m * 0.34, h * 0.17],
        [w - m * 0.39, h * 0.37],
        [w - m * 0.17, h * 0.76],
        [w - m * 0.54, end],
        [w - m * 0.78, end],
        [w - m * 0.86, end],
        [w - m * 0.94, end],
        [m, end],
    ];
    let mut points = vec![right[0]];
    for start in [0, 3, 6] {
        let [a, b, c, d] = [
            right[start],
            right[start + 1],
            right[start + 2],
            right[start + 3],
        ];
        for step in 1..=12 {
            let t = f64::from(step) / 12.0;
            let u = 1.0 - t;
            let blend = |i| {
                u * u * u * a[i]
                    + 3.0 * u * u * t * b[i]
                    + 3.0 * u * t * t * c[i]
                    + t * t * t * d[i]
            };
            points.push([blend(0), blend(1)]);
        }
    }
    points
}

fn distance_squared([x, y]: Point, segment: &[Point]) -> f64 {
    let [[ax, ay], [bx, by]] = [segment[0], segment[1]];
    let (dx, dy) = (bx - ax, by - ay);
    let along = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (x - ax - along * dx).powi(2) + (y - ay - along * dy).powi(2)
}

impl Raster {
    pub fn reach(self) -> u8 {
        self.reach
    }

    pub fn with_reach(self, reach: u8) -> Self {
        let reach = match self.kind {
            Kind::Top | Kind::Left | Kind::Right => reach.min(REACH_STEPS),
            _ => 0,
        };
        Self { reach, ..self }
    }

    /// Panjang garis relatif terhadap ruang penuh (1 / (1 + EXTEND) saat diam, 1 saat reach penuh).
    fn span(self) -> f64 {
        (1.0 + EXTEND * f64::from(self.reach) / f64::from(REACH_STEPS)) / (1.0 + EXTEND)
    }

    /// BGRA premultiplied for a top-down 32-bit DIB.
    pub fn bitmap(self) -> Vec<u8> {
        let w = self.logical_width;
        let h = self.logical_height;
        let lip = if self.kind == Kind::Droplet {
            droplet(w, h)
        } else {
            Vec::new()
        };
        let span = self.span();
        let color = self.color;
        let warmed = [255u16, 212, 186].map(|component| component * 18);
        let rgb =
            std::array::from_fn::<_, 3, _>(|i| (u16::from(color[i]) * 82 + warmed[i] + 50) / 100);
        // Garis lurus: batang datar (terang penuh sampai 50% panjang, pudar ke 0 di 90%) ala equalizer.
        let bar = |along: f64, depth: f64| ((0.9 - along.abs()) / 0.4).clamp(0.0, 1.0) * (1.0 - depth).clamp(0.0, 1.0);
        let stroke = |distance: f64| (1.0 - distance / 3.25).clamp(0.0, 1.0);
        let mut pixels = Vec::with_capacity((self.width * self.height * 4) as usize);
        for row in 0..self.height {
            for col in 0..self.width {
                let x = (f64::from(col) + 0.5) * w / f64::from(self.width);
                let y = (f64::from(row) + 0.5) * h / f64::from(self.height);
                let alpha = match self.kind {
                    Kind::Top => bar((x - w / 2.0) / (w / 2.0 * span), y / h),
                    Kind::Left => bar((y - h / 2.0) / (h / 2.0 * span), x / w),
                    Kind::Right => bar((y - h / 2.0) / (h / 2.0 * span), (w - x) / w),
                    Kind::Quarter { right, bottom } => {
                        let rx = (w - 4.0).max(1.0);
                        let ry = (h - 4.0).max(1.0);
                        let sx = if right { w - x } else { x };
                        let sy = if bottom { h - y } else { y };
                        stroke(((sx / rx).hypot(sy / ry) - 1.0).abs() * rx.min(ry))
                    }
                    Kind::Droplet => {
                        let x = x.max(w - x);
                        let d = lip
                            .windows(2)
                            .map(|s| distance_squared([x, y], s))
                            .fold(f64::INFINITY, f64::min);
                        stroke(d.sqrt())
                    }
                };
                let a = (alpha * 255.0).round() as u16;
                for channel in rgb.iter().rev() {
                    pixels.push(((channel * a + 127) / 255) as u8);
                }
                pixels.push(a as u8);
            }
        }
        pixels
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{IdleStyle, IslandPosition};
    use std::path::Path;

    #[test]
    fn visibility_requires_all_gates() {
        for bits in 0..32 {
            let flag = |bit| bits & (1 << bit) != 0;
            assert_eq!(
                visible(flag(0), flag(1), flag(2), flag(3), flag(4)),
                bits == 15
            );
        }
    }

    #[test]
    fn alpha_attacks_faster_than_release_and_flash_fades() {
        let dt = 0.034;
        let mut pulse = Pulse::default();
        let attack = pulse.step(0.8, false, dt);
        let peak = pulse.step(0.8, false, dt);
        let release = pulse.step(0.0, false, dt);
        assert!(peak > attack && peak > release);
        assert!(attack > peak - release);

        let mut accent = Pulse::default();
        let steady = (0..20).map(|_| accent.step(0.8, false, dt)).last().unwrap();
        let flash = accent.step(0.8, true, dt);
        assert!(flash > steady && flash < 255);
        assert!(accent.step(0.8, false, dt) < flash);
        for _ in 0..80 {
            accent.step(0.0, false, dt);
        }
        assert_eq!(accent.step(0.0, false, dt), 0);
    }

    #[test]
    fn nine_positions_and_droplet_at_both_dpis() {
        use IslandPosition::*;
        use Kind::*;
        let tl = Quarter {
            right: false,
            bottom: false,
        };
        let tr = Quarter {
            right: true,
            bottom: false,
        };
        let bl = Quarter {
            right: false,
            bottom: true,
        };
        let br = Quarter {
            right: true,
            bottom: true,
        };
        let cases = [
            // Garis lurus diberi ruang 1 + EXTEND kali panjangnya (simetris) agar bisa memanjang seperti equalizer.
            ("top-left", TopLeft, Top, [-76, 0, 396, 6]),
            ("top-center", TopCenter, Top, [182, 0, 396, 6]),
            ("top-right", TopRight, Top, [440, 0, 396, 6]),
            ("left-center", LeftCenter, Left, [0, 32, 6, 396]),
            ("right-center", RightCenter, Right, [754, 32, 6, 396]),
            ("corner-top-left", CornerTopLeft, tl, [0, 0, 84, 84]),
            ("corner-top-right", CornerTopRight, tr, [676, 0, 84, 84]),
            ("corner-bottom-left", CornerBottomLeft, bl, [0, 376, 84, 84]),
            (
                "corner-bottom-right",
                CornerBottomRight,
                br,
                [676, 376, 84, 84],
            ),
            ("droplet", TopCenter, Droplet, [348, 0, 64, 32]),
        ];
        for (name, position, kind, logical) in cases {
            let style = if kind == Droplet {
                IdleStyle::Droplet
            } else {
                IdleStyle::Glowline
            };
            let mut shape = IslandShape::initial(style, position);
            match position {
                TopLeft => shape.x = 12.0,
                TopRight => shape.x = 528.0,
                _ => {}
            }
            if kind == Droplet {
                shape.h = 32.0;
            }
            let visual = Visual {
                shape,
                color: [74, 183, 240],
                droplet: kind == Droplet,
            };
            for scale in [1.0, 1.5] {
                let ([x, y], raster) = visual.layout(scale).unwrap();
                assert_eq!(
                    [x, y, raster.width, raster.height],
                    logical.map(|p| (f64::from(p) * scale) as i32),
                    "{name}"
                );
                assert_eq!(raster.kind, kind);
                let bgra = raster.bitmap();
                assert_eq!(bgra.len(), (raster.width * raster.height * 4) as usize);
                let (pixels, tail) = bgra.as_chunks::<4>();
                assert!(tail.is_empty());
                assert!(pixels.iter().any(|p| p[3] >= 160), "{name}");
                assert!(pixels.iter().any(|p| p[3] == 0), "{name}");
                assert!(pixels.iter().all(|p| p[..3].iter().all(|c| *c <= p[3])));
                if let Some(dir) = std::env::var_os("GI_V10B_PNG_DIR") {
                    let dir = Path::new(&dir);
                    std::fs::create_dir_all(dir).unwrap();
                    let suffix = if scale == 1.0 { "100" } else { "150" };
                    let unpremultiply = |channel: u8, alpha: u8| {
                        if alpha == 0 {
                            0
                        } else {
                            ((u16::from(channel) * 255 + u16::from(alpha) / 2) / u16::from(alpha))
                                as u8
                        }
                    };
                    let rgba: Vec<_> = pixels
                        .iter()
                        .flat_map(|p| {
                            let a = p[3];
                            [
                                unpremultiply(p[2], a),
                                unpremultiply(p[1], a),
                                unpremultiply(p[0], a),
                                a,
                            ]
                        })
                        .collect();
                    image::save_buffer(
                        dir.join(format!("{name}-{suffix}.png")),
                        &rgba,
                        raster.width as u32,
                        raster.height as u32,
                        image::ColorType::Rgba8,
                    )
                    .unwrap();
                }
            }
        }
    }

    fn lit_span(raster: Raster, along_rows: bool) -> (i32, i32) {
        let bgra = raster.bitmap();
        let alpha = |col: i32, row: i32| bgra[((row * raster.width + col) * 4 + 3) as usize];
        let (len, lit): (i32, Box<dyn Fn(i32) -> bool>) = if along_rows {
            (raster.height, Box::new(|i| (0..raster.width).any(|c| alpha(c, i) > 0)))
        } else {
            (raster.width, Box::new(|i| (0..raster.height).any(|r| alpha(i, r) > 0)))
        };
        let first = (0..len).find(|&i| lit(i)).unwrap();
        let last = (0..len).rev().find(|&i| lit(i)).unwrap();
        (first, last)
    }

    #[test]
    fn line_reach_extends_symmetrically_like_an_equalizer() {
        use IslandPosition::*;
        for (position, along_rows) in [(TopCenter, false), (LeftCenter, true), (RightCenter, true)] {
            let visual = Visual {
                shape: IslandShape::initial(IdleStyle::Glowline, position),
                color: [255, 80, 120],
                droplet: false,
            };
            for scale in [1.0, 1.5] {
                let (_, raster) = visual.layout(scale).unwrap();
                let len = if along_rows { raster.height } else { raster.width };
                let (a0, b0) = lit_span(raster.with_reach(0), along_rows);
                let (a1, b1) = lit_span(raster.with_reach(REACH_STEPS), along_rows);
                let (short, long) = (b0 - a0 + 1, b1 - a1 + 1);
                let ratio = f64::from(long) / f64::from(short);
                assert!((1.7..=1.9).contains(&ratio), "{position:?} {scale}: {short} -> {long}");
                assert!((a0 + b0 - (len - 1)).abs() <= 1 && (a1 + b1 - (len - 1)).abs() <= 1);
                let (am, bm) = lit_span(raster.with_reach(REACH_STEPS / 2), along_rows);
                assert!(bm - am + 1 > short && bm - am + 1 < long);
            }
        }
    }

    #[test]
    fn line_is_a_bar_bright_over_its_middle_half() {
        // Batang ala equalizer: terang penuh sampai setengah panjangnya, baru memudar, agar perubahan panjang terlihat.
        let visual = Visual {
            shape: IslandShape::initial(IdleStyle::Glowline, IslandPosition::TopCenter),
            color: [255, 80, 120],
            droplet: false,
        };
        let (_, raster) = visual.layout(1.0).unwrap();
        for reach in [0, REACH_STEPS] {
            let raster = raster.with_reach(reach);
            let bgra = raster.bitmap();
            let mid = raster.width / 2;
            let (a, b) = lit_span(raster, false);
            let quarter = (b - a) / 4;
            for col in [mid - quarter, mid + quarter] {
                let alpha = bgra[(col * 4 + 3) as usize];
                assert!(alpha >= 220, "reach {reach} kolom {col}: alpha {alpha}");
            }
        }
    }

    #[test]
    fn corners_and_droplet_ignore_reach() {
        use IslandPosition::*;
        for (style, position) in [(IdleStyle::Glowline, CornerTopLeft), (IdleStyle::Droplet, TopCenter)] {
            let visual = Visual {
                shape: IslandShape::initial(style, position),
                color: [255, 80, 120],
                droplet: style == IdleStyle::Droplet,
            };
            let (_, raster) = visual.layout(1.0).unwrap();
            assert_eq!(raster.with_reach(0).bitmap(), raster.with_reach(REACH_STEPS).bitmap());
        }
    }

    #[test]
    fn reach_follows_level_and_beat() {
        let dt = 0.034;
        let steady = |level: f32| {
            let mut pulse = Pulse::default();
            for _ in 0..40 {
                pulse.step(level, false, dt);
            }
            pulse
        };
        let (quiet, loud) = (steady(0.2), steady(0.8));
        assert!(loud.reach() > quiet.reach());
        assert!(loud.reach() <= REACH_STEPS);
        // Kontras ala equalizer: bass pelan kembali ke panjang dasar, bass kuat hampir penuh.
        assert_eq!(quiet.reach(), 0);
        assert!(loud.reach() >= REACH_STEPS * 2 / 3, "{}", loud.reach());
        let mut hit = steady(0.4);
        let before = hit.reach();
        hit.step(0.4, true, dt);
        assert!(hit.reach() > before);
        let mut fading = steady(0.8);
        for _ in 0..80 {
            fading.step(0.0, false, dt);
        }
        assert_eq!(fading.reach(), 0);
    }

    #[test]
    fn reach_follows_full_band_swells_without_bass() {
        // Equalizer: naik-turun energi (vokal/gitar) menggerakkan panjang, energi datar kembali ke dasar.
        let dt = 0.034;
        let mut pulse = Pulse::default();
        let mut seen = [false; 3];
        for i in 0..300 {
            let t = i as f32 * dt;
            let energy = 0.55 + 0.4 * (std::f32::consts::TAU * 1.2 * t).sin();
            pulse.step(0.0, false, dt);
            pulse.stretch(energy, dt);
            if t > 2.0 {
                let r = pulse.reach();
                seen[0] |= r <= 2;
                seen[1] |= (4..=8).contains(&r);
                seen[2] |= r >= 10;
            }
        }
        assert_eq!(seen, [true; 3], "panjang harus menyebar pendek-sedang-panjang");

        let mut flat = Pulse::default();
        for _ in 0..200 {
            flat.step(0.0, false, dt);
            flat.stretch(0.9, dt);
        }
        assert_eq!(flat.reach(), 0, "energi datar kembali ke panjang dasar");
    }

    #[test]
    #[ignore = "performance proxy"]
    fn cached_alpha_cpu_proxy() {
        let mut pulse = Pulse::default();
        let n = 100_000;
        let started = std::time::Instant::now();
        for i in 0..n {
            let beat = i % 15 == 0;
            let level = if beat { 0.9 } else { 0.2 };
            std::hint::black_box(pulse.step(level, beat, 0.034));
        }
        let per_update = started.elapsed().as_secs_f64() / f64::from(n);
        println!(
            "alpha: {:.2} ns/tick, {:.6}% of one core proxy at 34 ms",
            per_update * 1e9,
            per_update / 0.034 * 100.0
        );
    }
}
