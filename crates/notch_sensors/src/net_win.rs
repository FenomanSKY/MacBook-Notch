// [Diubah oleh Gemini - 2026-12-09] Klien WinHTTP HTTPS terpusat (wajib TLS, 0 crate bloat, 0 soket saat idle): Open-Meteo, LRCLIB, Frankfurter, Gemini BYOK + DPAPI

use notch_core::guard::write_atomic;
use notch_core::navigation::LyricLine;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Networking::WinHttp::{
    WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_ADDREQ_FLAG_ADD,
    WINHTTP_FLAG_SECURE,
};
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};

/// Permintaan HTTPS GET/POST aman via WinHTTP (port 443 wajib TLS, validasi sertifikat tetap aktif).
pub fn https_request(
    host: &str,
    path: &str,
    method: &str,
    extra_headers: &str,
    body: Option<&[u8]>,
) -> Result<String, String> {
    unsafe {
        let session = WinHttpOpen(
            w!("MacBookNotch/2.1"),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return Err("WinHttpOpen gagal".to_string());
        }
        let _ = WinHttpSetTimeouts(session, 5_000, 6_000, 6_000, 8_000);

        let host_h = HSTRING::from(host);
        let connect = WinHttpConnect(session, PCWSTR(host_h.as_ptr()), 443, 0);
        if connect.is_null() {
            let _ = WinHttpCloseHandle(session);
            return Err("WinHttpConnect gagal".to_string());
        }

        let method_h = HSTRING::from(method);
        let path_h = HSTRING::from(path);
        let request = WinHttpOpenRequest(
            connect,
            PCWSTR(method_h.as_ptr()),
            PCWSTR(path_h.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if request.is_null() {
            let _ = WinHttpCloseHandle(connect);
            let _ = WinHttpCloseHandle(session);
            return Err("WinHttpOpenRequest gagal".to_string());
        }

        if !extra_headers.is_empty() {
            let hdr_u16: Vec<u16> = extra_headers.encode_utf16().collect();
            let _ = WinHttpAddRequestHeaders(request, &hdr_u16, WINHTTP_ADDREQ_FLAG_ADD);
        }

        let (ptr, len) = match body {
            Some(b) if !b.is_empty() => (Some(b.as_ptr().cast()), b.len() as u32),
            _ => (None, 0),
        };
        let send_ok = WinHttpSendRequest(request, None, ptr, len, len, 0).is_ok();
        let recv_ok = send_ok && WinHttpReceiveResponse(request, std::ptr::null_mut()).is_ok();

        let mut out = Vec::new();
        if recv_ok {
            loop {
                let mut avail = 0u32;
                if WinHttpQueryDataAvailable(request, &mut avail).is_err() || avail == 0 {
                    break;
                }
                if out.len() > 2 * 1024 * 1024 {
                    break;
                }
                let mut buf = vec![0u8; avail.min(16_384) as usize];
                let mut read = 0u32;
                if WinHttpReadData(request, buf.as_mut_ptr().cast(), buf.len() as u32, &mut read)
                    .is_err()
                    || read == 0
                {
                    break;
                }
                out.extend_from_slice(&buf[..read as usize]);
            }
        }

        let _ = WinHttpCloseHandle(request);
        let _ = WinHttpCloseHandle(connect);
        let _ = WinHttpCloseHandle(session);

        if !recv_ok {
            return Err("Permintaan HTTPS gagal atau timeout".to_string());
        }
        String::from_utf8(out).map_err(|e| format!("Respons bukan UTF-8: {e}"))
    }
}

pub fn url_encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push_str("%20");
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Cuaca live dari Open-Meteo (tanpa API key).
pub fn fetch_weather_open_meteo(lat: f64, lon: f64) -> Result<(i16, String), String> {
    let path = format!(
        "/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,weather_code&timezone=auto"
    );
    let raw = https_request("api.open-meteo.com", &path, "GET", "", None)?;
    let val: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let cur = val.get("current").ok_or("current cuaca kosong")?;
    let temp = cur
        .get("temperature_2m")
        .and_then(|v| v.as_f64())
        .ok_or("suhu kosong")?
        .round() as i16;
    let code = cur.get("weather_code").and_then(|v| v.as_u64()).unwrap_or(0);
    Ok((temp, wmo_code_id(code).to_string()))
}

pub fn wmo_code_id(code: u64) -> &'static str {
    match code {
        0 => "Cerah",
        1 | 2 => "Cerah Berawan",
        3 => "Berawan",
        45 | 48 => "Berkabut",
        51..=57 => "Gerimis",
        61..=67 | 80..=82 => "Hujan",
        95..=99 => "Badai Petir",
        _ => "Berawan",
    }
}

/// Parsing lirik LRC format `[mm:ss.xx] teks`.
pub fn parse_lrc_lines(raw: &str) -> Vec<LyricLine> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('[') {
            continue;
        }
        let Some(end) = trimmed.find(']') else {
            continue;
        };
        let ts = &trimmed[1..end];
        let text = trimmed[end + 1..].trim();
        if text.is_empty() {
            continue;
        }
        let Some((m_str, s_str)) = ts.split_once(':') else {
            continue;
        };
        let Ok(mins) = m_str.trim().parse::<u64>() else {
            continue;
        };
        let Ok(secs) = s_str.trim().parse::<f64>() else {
            continue;
        };
        let at_ms = mins * 60_000 + (secs * 1000.0).round() as u64;
        out.push(LyricLine {
            at_ms,
            text: text.to_string(),
        });
    }
    out.sort_by_key(|l| l.at_ms);
    out
}

/// Ambil lirik tersinkronisasi dari `lrclib.net`.
pub fn fetch_lyrics_lrclib(title: &str, artist: &str) -> Result<Vec<LyricLine>, String> {
    let clean_title = title.trim();
    if clean_title.is_empty() {
        return Ok(Vec::new());
    }
    let q = if artist.trim().is_empty() {
        clean_title.to_string()
    } else {
        format!("{clean_title} {}", artist.trim())
    };
    let path = format!("/api/search?q={}", url_encode_component(&q));
    let raw = https_request("lrclib.net", &path, "GET", "", None)?;
    let arr: Vec<Value> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    for item in arr {
        if let Some(synced) = item.get("syncedLyrics").and_then(|v| v.as_str()) {
            let lines = parse_lrc_lines(synced);
            if !lines.is_empty() {
                return Ok(lines);
            }
        }
        if let Some(plain) = item.get("plainLyrics").and_then(|v| v.as_str()) {
            let lines: Vec<LyricLine> = plain
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .enumerate()
                .map(|(i, t)| LyricLine {
                    at_ms: (i as u64) * 4_000,
                    text: t.to_string(),
                })
                .collect();
            if !lines.is_empty() {
                return Ok(lines);
            }
        }
    }
    Ok(Vec::new())
}

/// Kurs mata uang live dari `api.frankfurter.dev`.
pub fn fetch_rates_frankfurter() -> Result<BTreeMap<String, f64>, String> {
    let raw = https_request(
        "api.frankfurter.dev",
        "/v1/latest?base=USD&symbols=IDR,EUR,JPY,SGD,MYR",
        "GET",
        "",
        None,
    )?;
    let val: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let mut map = BTreeMap::new();
    map.insert("USD".to_string(), 1.0);
    if let Some(obj) = val.get("rates").and_then(|v| v.as_object()) {
        for (k, v) in obj {
            if let Some(num) = v.as_f64() {
                map.insert(k.clone(), num);
            }
        }
    }
    Ok(map)
}

// ---------- Penyimpanan Kunci API BYOK Terenkripsi Windows DPAPI ----------

fn dpapi_key_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("MacBookNotch").join("gemini-byok.dpapi")
}

pub fn has_saved_ai_key() -> bool {
    dpapi_key_path().is_file()
}

pub fn save_ai_key_dpapi(raw_key: &str) -> Result<(), String> {
    let clean = raw_key.trim();
    if clean.len() < 20 || !clean.is_ascii() {
        return Err("API key tidak valid (minimal 20 karakter ASCII)".to_string());
    }
    let mut plain = clean.as_bytes().to_vec();
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: plain.len() as u32,
        pbData: plain.as_mut_ptr(),
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(
            &in_blob,
            w!("MacBookNotch.GeminiBYOK.v1"),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
        .map_err(|e| format!("DPAPI enkripsi gagal: {e}"))?;
        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let res = write_atomic(&dpapi_key_path(), slice);
        let _ = LocalFree(Some(HLOCAL(out_blob.pbData.cast())));
        res
    }
}

pub fn load_ai_key_dpapi() -> Option<String> {
    let mut cipher = fs::read(dpapi_key_path()).ok()?;
    if cipher.is_empty() {
        return None;
    }
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: cipher.len() as u32,
        pbData: cipher.as_mut_ptr(),
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if CryptUnprotectData(
            &in_blob,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
        .is_err()
        {
            return None;
        }
        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let text = String::from_utf8(slice.to_vec()).ok();
        let _ = LocalFree(Some(HLOCAL(out_blob.pbData.cast())));
        text
    }
}

/// Asisten AI BYOK (Gemini 4-Mode: Tanya / Ringkas / Rapikan / Terjemahkan + pilihan model Flash Lite / Flash).
pub fn ask_gemini_byok_mode(
    prompt: &str,
    mode: notch_core::settings::AiPromptMode,
    fast_model: bool,
) -> Result<String, String> {
    let api_key = load_ai_key_dpapi()
        .ok_or_else(|| "API Key Gemini belum diatur (klik + Key di tab AI BYOK)".to_string())?;
    let trimmed = prompt.trim();
    if trimmed.is_empty() {
        return Err("Teks/pertanyaan kosong".to_string());
    }
    let model = if fast_model {
        "gemini-flash-lite-latest"
    } else {
        "gemini-flash-latest"
    };
    let payload = serde_json::json!({
        "systemInstruction": {
            "parts": [{"text": mode.system_instruction()}]
        },
        "contents": [{
            "parts": [{"text": trimmed.chars().take(4000).collect::<String>()}]
        }]
    });
    let body = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    let headers = format!("Content-Type: application/json\r\nx-goog-api-key: {api_key}\r\n");
    let endpoint = format!("/v1beta/models/{model}:generateContent");
    let raw = https_request(
        "generativelanguage.googleapis.com",
        &endpoint,
        "POST",
        &headers,
        Some(&body),
    )?;
    let val: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let reply = val
        .pointer("/candidates/0/content/parts/0/text")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Respons Gemini kosong atau API key ditolak".to_string())?;
    Ok(reply.to_string())
}

pub fn ask_gemini_byok(prompt: &str) -> Result<String, String> {
    ask_gemini_byok_mode(prompt, notch_core::settings::AiPromptMode::Ask, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synced_lrc_timestamps_correctly() {
        let lrc = "[00:05.50] Baris pertama\n[01:02.00] Baris kedua\ninvalid\n";
        let lines = parse_lrc_lines(lrc);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].at_ms, 5_500);
        assert_eq!(lines[1].at_ms, 62_000);
        assert_eq!(lines[1].text, "Baris kedua");
    }
}
