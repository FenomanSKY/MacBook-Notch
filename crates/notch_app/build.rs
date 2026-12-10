// [Diubah oleh Gemini - 2026-12-09] Build script murni Rust (0 crate tambahan): menghasilkan ikon aplikasi .ico multi-ukuran clean-room + VERSIONINFO lewat MSVC rc.exe

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let ico_path = out_dir.join("macbook-notch.ico");
    let rc_path = out_dir.join("app.rc");
    let res_path = out_dir.join("app.res");

    let ico_bytes = generate_cleanroom_ico(&[32, 48, 64]);
    if fs::write(&ico_path, ico_bytes).is_err() {
        return;
    }

    let ico_escaped = ico_path.to_string_lossy().replace('\\', "\\\\");
    let rc_src = format!(
        r#"1 ICON "{ico_escaped}"

1 VERSIONINFO
FILEVERSION 2,0,0,0
PRODUCTVERSION 2,0,0,0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "MacBook Notch Contributors"
      VALUE "FileDescription", "MacBook Notch v2 — Pure Native Rust Desktop Island"
      VALUE "FileVersion", "2.0.0.0"
      VALUE "InternalName", "macbook-notch"
      VALUE "LegalCopyright", "MIT License"
      VALUE "OriginalFilename", "macbook-notch.exe"
      VALUE "ProductName", "MacBook Notch"
      VALUE "ProductVersion", "2.0.0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );

    if fs::write(&rc_path, rc_src).is_err() {
        return;
    }

    if let Some(rc_exe) = find_rc_exe() {
        let status = Command::new(rc_exe)
            .args(["/nologo", "/fo"])
            .arg(&res_path)
            .arg(&rc_path)
            .status();
        if matches!(status, Ok(s) if s.success()) && res_path.is_file() {
            println!("cargo:rustc-link-arg-bin=macbook-notch={}", res_path.display());
        }
    }
}

fn find_rc_exe() -> Option<PathBuf> {
    if Command::new("rc.exe").arg("/?").output().is_ok() {
        return Some(PathBuf::from("rc.exe"));
    }
    let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(rd) = fs::read_dir(kits) {
        let mut versions: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        versions.sort();
        for dir in versions.into_iter().rev() {
            let cand = dir.join("x64").join("rc.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

/// Membuat berkas `.ico` Windows valid (DIB 32-bit BGRA + AND mask) dengan desain squircle OLED + kapsul notch modern clean-room.
fn generate_cleanroom_ico(sizes: &[u32]) -> Vec<u8> {
    let mut images: Vec<(u32, Vec<u8>)> = Vec::with_capacity(sizes.len());
    for &sz in sizes {
        images.push((sz, render_icon_dib(sz)));
    }

    let count = images.len() as u16;
    let mut out = Vec::new();
    // ICONDIR header (6 bytes)
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // Type 1 = ICO
    out.extend_from_slice(&count.to_le_bytes());

    let mut offset = 6u32 + (images.len() as u32) * 16;
    for (sz, dib) in &images {
        let dim = if *sz >= 256 { 0u8 } else { *sz as u8 };
        out.push(dim); // width
        out.push(dim); // height
        out.push(0); // color count
        out.push(0); // reserved
        out.extend_from_slice(&1u16.to_le_bytes()); // planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bpp
        out.extend_from_slice(&(dib.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += dib.len() as u32;
    }
    for (_, dib) in images {
        out.extend_from_slice(&dib);
    }
    out
}

fn render_icon_dib(sz: u32) -> Vec<u8> {
    let w = sz as usize;
    let h = sz as usize;
    let mut dib = Vec::with_capacity(40 + w * h * 4 + (w.div_ceil(32) * 4) * h);

    // BITMAPINFOHEADER (height = 2 * h untuk XOR + AND mask)
    dib.extend_from_slice(&40u32.to_le_bytes());
    dib.extend_from_slice(&(sz as i32).to_le_bytes());
    dib.extend_from_slice(&((sz * 2) as i32).to_le_bytes());
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&32u16.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    dib.extend_from_slice(&((w * h * 4) as u32).to_le_bytes());
    dib.extend_from_slice(&0i32.to_le_bytes());
    dib.extend_from_slice(&0i32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());

    let fsz = sz as f32;
    // Bottom-up BGRA rows
    for y in (0..h).rev() {
        let fy = (y as f32 + 0.5) / fsz;
        for x in 0..w {
            let fx = (x as f32 + 0.5) / fsz;
            let (r, g, b, a) = sample_notch_icon_pixel(fx, fy);
            dib.push(b);
            dib.push(g);
            dib.push(r);
            dib.push(a);
        }
    }
    // AND mask (semua 0, memakai kanal alpha 32-bit)
    let mask_stride = w.div_ceil(32) * 4;
    dib.resize(dib.len() + mask_stride * h, 0u8);
    dib
}

fn sample_notch_icon_pixel(fx: f32, fy: f32) -> (u8, u8, u8, u8) {
    // 1. Squircle latar gelap dengan gradien biru-obsidian elegan
    let dx = (fx - 0.5).abs();
    let dy = (fy - 0.5).abs();
    let rad = 0.22_f32;
    let half = 0.46_f32;
    let qx = (dx - (half - rad)).max(0.0);
    let qy = (dy - (half - rad)).max(0.0);
    let dist_outer = (qx * qx + qy * qy).sqrt() - rad;
    if dist_outer > 0.015 {
        return (0, 0, 0, 0);
    }
    let aa = ((0.015 - dist_outer) / 0.03).clamp(0.0, 1.0);

    // Latar belakang obsidian + cahaya atas halus
    let glow = (1.0 - ((fx - 0.5).powi(2) + (fy - 0.22).powi(2)).sqrt() * 1.4).max(0.0);
    let mut r = 14.0 + glow * 20.0;
    let mut g = 18.0 + glow * 44.0;
    let mut b = 28.0 + glow * 88.0;

    // Bingkai tipis perak
    if dist_outer > -0.025 {
        r = r * 0.65 + 255.0 * 0.22;
        g = g * 0.65 + 255.0 * 0.24;
        b = b * 0.65 + 255.0 * 0.30;
    }

    // 2. Kapsul Notch OLED pekat di bagian atas tengah
    let nx = (fx - 0.5).abs();
    let ny = (fy - 0.38).abs();
    let pill_r = 0.125_f32;
    let pill_half_w = 0.34_f32;
    let px = (nx - (pill_half_w - pill_r)).max(0.0);
    let py = ny;
    let d_pill = (px * px + py * py).sqrt() - pill_r;
    if d_pill < 0.0 {
        r = 4.0;
        g = 5.0;
        b = 8.0;
        // Cincin hijau kiri di dalam kapsul
        let ring_d = ((fx - 0.28).powi(2) + (fy - 0.38).powi(2)).sqrt();
        if (ring_d - 0.052).abs() < 0.018 {
            r = 48.0;
            g = 209.0;
            b = 88.0;
        }
        // Equalizer biru/hijau kanan di dalam kapsul
        if (0.64..=0.77).contains(&fx) && (0.33..=0.43).contains(&fy) {
            let slot = ((fx - 0.64) / 0.034).floor() as i32;
            let bar_h = match slot {
                0 => 0.028,
                1 => 0.048,
                2 => 0.036,
                _ => 0.022,
            };
            if (fy - 0.38).abs() <= bar_h && ((fx - 0.64) % 0.034) < 0.018 {
                r = 10.0;
                g = 132.0;
                b = 255.0;
            }
        }
    } else if d_pill < 0.016 {
        r = 76.0;
        g = 148.0;
        b = 240.0;
    }

    // 3. Garis Bloom aksen di bawah (ciri khas Glass Island / MacBook Notch)
    if (0.28..=0.72).contains(&fx) && (0.67..=0.73).contains(&fy) {
        let bx = (fx - 0.5).abs();
        let by = (fy - 0.70).abs();
        if by < 0.022 && bx < 0.20 {
            r = 10.0;
            g = 132.0;
            b = 255.0;
        }
    }

    (
        r.clamp(0.0, 255.0) as u8,
        g.clamp(0.0, 255.0) as u8,
        b.clamp(0.0, 255.0) as u8,
        (aa * 255.0).round() as u8,
    )
}
