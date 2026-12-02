// [Diubah oleh Gemini - 2026-11-29] Logika murni bagian hosts, validasi domain ketat, dan deteksi DoH untuk Glass Island Guard v7.
#![allow(dead_code)]

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MARK_START: &str = "# >>> Glass Island Guard >>>";
pub const MARK_END: &str = "# <<< Glass Island Guard <<<";
pub const MAX_BLOCKED_DOMAINS: usize = 5000;
pub const DEFAULT_HOSTS_PATH: &str = r"C:\Windows\System32\drivers\etc\hosts";
pub const HELPER_INSTALL_DIR: &str = r"C:\Program Files\Glass Island Guard";
pub const HELPER_EXE_NAME: &str = "glass-island-guard.exe";
pub const SCHEDULED_TASK_NAME: &str = "GlassIslandGuard";

const RAW_DEFAULT_BLOCKLIST: &str = include_str!("../data/default_blocklist.txt");
const RAW_DEFAULT_KEYWORDS: &str = include_str!("../data/default_keywords.txt");

pub fn default_domains() -> Vec<String> {
    RAW_DEFAULT_BLOCKLIST
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| validate_domain(l).ok())
        .collect()
}

pub fn default_keywords() -> Vec<String> {
    RAW_DEFAULT_KEYWORDS
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.to_ascii_lowercase())
        .collect()
}

pub fn resolve_hosts_path() -> PathBuf {
    if let Ok(raw) = std::env::var("GLASS_GUARD_HOSTS_PATH") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    PathBuf::from(DEFAULT_HOSTS_PATH)
}

pub fn is_custom_hosts_path() -> bool {
    std::env::var("GLASS_GUARD_HOSTS_PATH")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
}

pub fn is_dry_run() -> bool {
    std::env::var("GLASS_GUARD_DRY_RUN")
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false)
}

pub fn resolve_guard_dir(default_app_data_dir: &Path) -> PathBuf {
    if let Ok(raw) = std::env::var("GLASS_GUARD_DATA_DIR") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    default_app_data_dir.join("guard")
}

/// Validasi domain ketat sesuai CONTRACT v7: hanya `[a-z0-9.-]`, bukan IP/spasi/komentar/localhost.
pub fn validate_domain(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Domain tidak boleh kosong".to_string());
    }
    if trimmed.len() > 253 {
        return Err("Domain terlalu panjang (maksimal 253 karakter)".to_string());
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
    {
        return Err(format!(
            "Domain '{trimmed}' hanya boleh berisi huruf a-z, angka 0-9, titik, dan tanda hubung"
        ));
    }
    let mut lower = trimmed.to_ascii_lowercase();
    if lower.starts_with('.') || lower.ends_with('.') || lower.contains("..") {
        return Err(format!("Format titik pada domain '{trimmed}' tidak valid"));
    }
    // Normalisasi awalan www. untuk domain >= 3 label agar tidak menghasilkan www.www.
    if let Some(rest) = lower.strip_prefix("www.") {
        if rest.contains('.') {
            lower = rest.to_string();
        }
    }

    let labels: Vec<&str> = lower.split('.').collect();
    if labels.len() < 2 {
        return Err(format!(
            "Domain '{trimmed}' harus memiliki minimal dua label"
        ));
    }
    for label in &labels {
        if label.is_empty() || label.len() > 63 {
            return Err(format!("Panjang label domain '{trimmed}' tidak valid"));
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err(format!(
                "Label domain '{trimmed}' tidak boleh diawali atau diakhiri tanda hubung"
            ));
        }
    }

    // Tolak IPv4 / domain numerik murni.
    if labels.iter().all(|l| l.bytes().all(|b| b.is_ascii_digit())) {
        return Err(format!(
            "Alamat IP tidak diizinkan sebagai domain: '{trimmed}'"
        ));
    }
    let tld = *labels.last().unwrap_or(&"");
    if tld.len() < 2 || tld.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("TLD domain '{trimmed}' tidak valid"));
    }

    // Tolak host lokal / sistem.
    if matches!(
        lower.as_str(),
        "localhost" | "localhost.localdomain" | "local" | "broadcasthost" | "ip6-localhost"
    ) || matches!(tld, "localhost" | "local" | "localdomain" | "arpa")
    {
        return Err(format!("Domain lokal '{trimmed}' tidak boleh diblokir"));
    }

    Ok(lower)
}

pub fn normalize_unique_domains(domains: &[String]) -> Result<Vec<String>, String> {
    let mut unique = BTreeSet::new();
    for raw in domains {
        let valid = validate_domain(raw)?;
        unique.insert(valid);
        if unique.len() > MAX_BLOCKED_DOMAINS {
            return Err(format!(
                "Jumlah domain melebihi batas maksimal {MAX_BLOCKED_DOMAINS} entri"
            ));
        }
    }
    Ok(unique.into_iter().collect())
}

pub fn expand_hosts_entries(domains: &[String]) -> Result<Vec<String>, String> {
    let base = normalize_unique_domains(domains)?;
    let mut hosts = BTreeSet::new();
    for d in base {
        let www = format!("www.{d}");
        hosts.insert(d);
        hosts.insert(www);
    }
    Ok(hosts.into_iter().collect())
}

pub fn render_guard_section(domains: &[String], crlf: bool) -> Result<String, String> {
    let base = normalize_unique_domains(domains)?;
    let eol = if crlf { "\r\n" } else { "\n" };
    let mut out = String::with_capacity(base.len() * 88 + 96);
    out.push_str(MARK_START);
    out.push_str(eol);
    let mut emitted = BTreeSet::new();
    for d in &base {
        for host in [d.as_str(), &format!("www.{d}")] {
            if emitted.insert(host.to_string()) {
                out.push_str("0.0.0.0 ");
                out.push_str(host);
                out.push_str(eol);
                out.push_str(":: ");
                out.push_str(host);
                out.push_str(eol);
            }
        }
    }
    out.push_str(MARK_END);
    out.push_str(eol);
    Ok(out)
}

pub fn replace_guard_section(existing: &str, domains: Option<&[String]>) -> Result<String, String> {
    // [Astra 2026-11-29] Salin irisan asli, termasuk EOL campuran dan footer tanpa newline.
    let mut range = None;
    let mut start = None;
    let mut offset = 0;
    for line in existing.split_inclusive('\n') {
        match line.trim() {
            MARK_START if start.is_none() && range.is_none() => start = Some(offset),
            MARK_END if start.is_some() => {
                range = Some((start.take().unwrap(), offset + line.len()))
            }
            MARK_START | MARK_END => return Err("Penanda Guard ambigu".into()),
            _ => {}
        }
        offset += line.len();
    }
    if start.is_some() {
        return Err("Penanda Guard tidak berpasangan".into());
    }
    let (from, to) = range.unwrap_or((existing.len(), existing.len()));
    let mut out = existing[..from].to_owned();
    if let Some(list) = domains.filter(|v| !v.is_empty()) {
        let crlf = existing.contains("\r\n") || !existing.contains('\n');
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str(if crlf { "\r\n" } else { "\n" })
        }
        out.push_str(&render_guard_section(list, crlf)?);
    }
    out.push_str(&existing[to..]);
    Ok(out)
}

fn parse_section_records(content: &str) -> (bool, BTreeSet<String>, BTreeSet<String>) {
    let mut in_section = false;
    let mut found_markers = false;
    let mut v4 = BTreeSet::new();
    let mut v6 = BTreeSet::new();

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line == MARK_START {
            in_section = true;
            found_markers = true;
            continue;
        }
        if line == MARK_END {
            in_section = false;
            found_markers = true;
            continue;
        }
        if !in_section || line.is_empty() || line.starts_with('#') {
            continue;
        }
        let body = line.split('#').next().unwrap_or("").trim();
        let mut parts = body.split_whitespace();
        let Some(ip) = parts.next() else { continue };
        let Some(host) = parts.next() else { continue };
        let host_lower = host.to_ascii_lowercase();
        if ip == "0.0.0.0" {
            v4.insert(host_lower);
        } else if ip == "::" {
            v6.insert(host_lower);
        }
    }

    (found_markers, v4, v6)
}

pub fn parse_guard_section(content: &str) -> Vec<String> {
    let (_found, v4, v6) = parse_section_records(content);
    let mut all = v4;
    all.extend(v6);
    all.into_iter().collect()
}

pub fn is_hosts_applied(content: &str, enabled: bool, domains: &[String]) -> bool {
    let (found_markers, v4, v6) = parse_section_records(content);
    if !enabled || domains.is_empty() {
        return !found_markers && v4.is_empty() && v6.is_empty();
    }
    let Ok(expected_vec) = expand_hosts_entries(domains) else {
        return false;
    };
    let expected: BTreeSet<String> = expected_vec.into_iter().collect();
    found_markers && v4 == expected && v6 == expected
}

/// Tulis file hosts secara atomik (backup sekali `hosts.glassisland.bak`, temp -> sync -> rename).
pub fn apply_hosts_file_atomic(
    hosts_path: &Path,
    domains: Option<&[String]>,
) -> Result<usize, String> {
    let existing = match fs::read_to_string(hosts_path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("Gagal membaca file hosts: {e}")),
    };

    let normalized = match domains {
        Some(list) if !list.is_empty() => Some(normalize_unique_domains(list)?),
        _ => None,
    };
    let applied_count = normalized.as_ref().map_or(0, Vec::len);
    let updated = replace_guard_section(&existing, normalized.as_deref())?;

    if let Some(parent) = hosts_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Gagal membuat direktori hosts: {e}"))?;
        let bak_path = parent.join("hosts.glassisland.bak");
        if hosts_path.is_file() && !bak_path.exists() {
            fs::write(&bak_path, existing.as_bytes())
                .map_err(|e| format!("Gagal membuat cadangan hosts.glassisland.bak: {e}"))?;
        }
    }

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_name = format!(
        "{}.{}.{}.tmp",
        hosts_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("hosts"),
        std::process::id(),
        nanos
    );
    let tmp_path = hosts_path.with_file_name(tmp_name);

    let write_res = (|| -> std::io::Result<()> {
        let mut f = File::create(&tmp_path)?;
        f.write_all(updated.as_bytes())?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Gagal menulis file sementara hosts: {e}"));
    }

    if let Err(e) = fs::rename(&tmp_path, hosts_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Gagal mengganti file hosts secara atomik: {e}"));
    }

    Ok(applied_count)
}

/// Evaluasi risiko DoH Chromium (Chrome / Edge) dari nilai policy dan isi `Local State`.
pub fn chromium_doh_risk(policy_mode: Option<&str>, local_state_json: Option<&str>) -> bool {
    if let Some(mode) = policy_mode.map(str::trim).filter(|s| !s.is_empty()) {
        if mode.eq_ignore_ascii_case("off") {
            return false;
        }
        return mode.eq_ignore_ascii_case("secure");
    }
    let Some(raw) = local_state_json else {
        return false;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else {
        return false;
    };
    val.get("dns_over_https")
        .and_then(|d| d.get("mode"))
        .and_then(|m| m.as_str())
        .is_some_and(|m| m.trim().eq_ignore_ascii_case("secure"))
}

fn parse_firefox_trr_mode(prefs_js: &str) -> Option<i64> {
    let mut mode: Option<i64> = None;
    for line in prefs_js.lines() {
        let trimmed = line.trim();
        if !trimmed.contains("network.trr.mode") {
            continue;
        }
        // Format: user_pref("network.trr.mode", 2); atau pref("network.trr.mode", 3);
        let Some(after_key) = trimmed.split("\"network.trr.mode\"").nth(1) else {
            continue;
        };
        let Some(after_comma) = after_key.split(',').nth(1) else {
            continue;
        };
        let num_str = after_comma
            .trim()
            .trim_end_matches(';')
            .trim_end_matches(')')
            .trim();
        if let Ok(n) = num_str.parse::<i64>() {
            mode = Some(n);
        }
    }
    mode
}

/// Evaluasi risiko DoH Firefox dari policy registry dan isi `prefs.js`/`user.js` profil.
pub fn firefox_doh_risk(policy_enabled: Option<bool>, prefs_js_contents: &[&str]) -> bool {
    if let Some(enabled) = policy_enabled {
        return enabled;
    }
    for content in prefs_js_contents {
        if matches!(parse_firefox_trr_mode(content), Some(2 | 3)) {
            return true;
        }
    }
    false
}

#[cfg(windows)]
fn reg_read_string(
    root: windows::Win32::System::Registry::HKEY,
    subkey: &str,
    name: &str,
) -> Option<String> {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, KEY_READ, REG_SZ, REG_VALUE_TYPE,
    };

    let sub_h = HSTRING::from(subkey);
    let val_h = HSTRING::from(name);
    let mut hkey = HKEY::default();
    unsafe {
        if RegOpenKeyExW(root, &sub_h, Some(0), KEY_READ, &mut hkey).is_err() {
            return None;
        }
        let mut kind = REG_VALUE_TYPE(0);
        let mut size: u32 = 0;
        let query_len =
            RegQueryValueExW(hkey, &val_h, None, Some(&mut kind), None, Some(&mut size));
        if query_len.is_err() || size == 0 || size > 4096 || kind != REG_SZ {
            let _ = RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let res = RegQueryValueExW(
            hkey,
            &val_h,
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr()),
            Some(&mut size),
        );
        let _ = RegCloseKey(hkey);
        if res.is_err() {
            return None;
        }
        let u16s: Vec<u16> = buf[..size as usize]
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .take_while(|&c| c != 0)
            .collect();
        Some(String::from_utf16_lossy(&u16s))
    }
}

#[cfg(windows)]
fn reg_read_dword(
    root: windows::Win32::System::Registry::HKEY,
    subkey: &str,
    name: &str,
) -> Option<u32> {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, KEY_READ, REG_DWORD, REG_VALUE_TYPE,
    };

    let sub_h = HSTRING::from(subkey);
    let val_h = HSTRING::from(name);
    let mut hkey = HKEY::default();
    unsafe {
        if RegOpenKeyExW(root, &sub_h, Some(0), KEY_READ, &mut hkey).is_err() {
            return None;
        }
        let mut kind = REG_VALUE_TYPE(0);
        let mut val: u32 = 0;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let res = RegQueryValueExW(
            hkey,
            &val_h,
            None,
            Some(&mut kind),
            Some((&mut val as *mut u32).cast()),
            Some(&mut size),
        );
        let _ = RegCloseKey(hkey);
        if res.is_ok() && kind == REG_DWORD {
            Some(val)
        } else {
            None
        }
    }
}

#[cfg(windows)]
fn read_policy_string_hklm_hkcu(subkey: &str, name: &str) -> Option<String> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    reg_read_string(HKEY_LOCAL_MACHINE, subkey, name)
        .or_else(|| reg_read_string(HKEY_CURRENT_USER, subkey, name))
}

#[cfg(windows)]
fn read_firefox_doh_policy() -> Option<bool> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        if let Some(v) = reg_read_dword(
            root,
            r"SOFTWARE\Policies\Mozilla\Firefox\DNSOverHTTPS",
            "Enabled",
        ) {
            return Some(v != 0);
        }
        if let Some(v) = reg_read_dword(root, r"SOFTWARE\Policies\Mozilla\Firefox", "DNSOverHTTPS")
        {
            return Some(v != 0);
        }
    }
    None
}

/// Deteksi browser (Chrome, Edge, Firefox) yang memakai DoH berisiko melewati file hosts.
pub fn detect_doh_warnings() -> Vec<String> {
    let mut warnings = Vec::new();
    #[cfg(windows)]
    {
        let local_app = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let roaming_app = std::env::var_os("APPDATA").map(PathBuf::from);

        // Google Chrome
        let chrome_policy =
            read_policy_string_hklm_hkcu(r"SOFTWARE\Policies\Google\Chrome", "DnsOverHttpsMode");
        let chrome_state = local_app
            .as_ref()
            .and_then(|d| fs::read_to_string(d.join(r"Google\Chrome\User Data\Local State")).ok());
        if chromium_doh_risk(chrome_policy.as_deref(), chrome_state.as_deref()) {
            warnings.push("chrome".to_string());
        }

        // Microsoft Edge
        let edge_policy =
            read_policy_string_hklm_hkcu(r"SOFTWARE\Policies\Microsoft\Edge", "DnsOverHttpsMode");
        let edge_state = local_app
            .as_ref()
            .and_then(|d| fs::read_to_string(d.join(r"Microsoft\Edge\User Data\Local State")).ok());
        if chromium_doh_risk(edge_policy.as_deref(), edge_state.as_deref()) {
            warnings.push("edge".to_string());
        }

        // Mozilla Firefox
        let ff_policy = read_firefox_doh_policy();
        let mut ff_prefs_owned = Vec::new();
        if let Some(roaming) = roaming_app {
            let profiles_dir = roaming.join(r"Mozilla\Firefox\Profiles");
            if let Ok(entries) = fs::read_dir(profiles_dir) {
                for entry in entries.flatten().take(16) {
                    let p = entry.path();
                    if !p.is_dir() {
                        continue;
                    }
                    let mut combined = String::new();
                    if let Ok(prefs) = fs::read_to_string(p.join("prefs.js")) {
                        combined.push_str(&prefs);
                        combined.push('\n');
                    }
                    if let Ok(user_js) = fs::read_to_string(p.join("user.js")) {
                        combined.push_str(&user_js);
                    }
                    if !combined.is_empty() {
                        ff_prefs_owned.push(combined);
                    }
                }
            }
        }
        let ff_refs: Vec<&str> = ff_prefs_owned.iter().map(String::as_str).collect();
        if firefox_doh_risk(ff_policy, &ff_refs) {
            warnings.push("firefox".to_string());
        }
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_default_lists_load_and_validate() {
        let domains = default_domains();
        assert!(
            (300..=800).contains(&domains.len()),
            "count={}",
            domains.len()
        );
        for d in &domains {
            assert_eq!(validate_domain(d).unwrap(), *d);
        }
        let keywords = default_keywords();
        assert!(keywords.len() >= 15);
        assert!(keywords.iter().any(|k| k == "bokep"));
        assert!(keywords.iter().any(|k| k == "porn"));
    }

    #[test]
    fn validate_domain_accepts_valid_and_rejects_injection_or_ip() {
        assert_eq!(validate_domain("Example.COM").unwrap(), "example.com");
        assert_eq!(
            validate_domain("  www.Example.com  ").unwrap(),
            "example.com"
        );
        assert_eq!(
            validate_domain("sub.domain-1.co.uk").unwrap(),
            "sub.domain-1.co.uk"
        );

        for bad in [
            "",
            "   ",
            "localhost",
            "foo.localhost",
            "printer.local",
            "127.0.0.1",
            "0.0.0.0",
            "192.168.1.1",
            "::1",
            "example.com # comment",
            "example.com\n0.0.0.0 google.com",
            "example.com\r\n0.0.0.0 evil.com",
            "bad domain.com",
            "https://example.com",
            "example.com/path",
            "example.com:8080",
            "*.example.com",
            "-bad.com",
            "bad-.com",
            "a..b.com",
            ".example.com",
            "example.com.",
            "under_score.com",
            "singlelabel",
            "123.456",
            "café.com",
        ] {
            assert!(validate_domain(bad).is_err(), "harus ditolak: {bad:?}");
        }
    }

    #[test]
    fn render_and_replace_hosts_preserves_other_lines_crlf_and_is_idempotent() {
        let orig = "# Copyright Microsoft\r\n127.0.0.1 localhost\r\n10.0.0.5 my.dev.local\r\n";
        let domains = vec!["beta.com".to_string(), "alpha.org".to_string()];

        let once = replace_guard_section(orig, Some(&domains)).unwrap();
        assert!(once.starts_with(orig));
        assert!(once.contains("# >>> Glass Island Guard >>>\r\n"));
        assert!(once.contains("0.0.0.0 alpha.org\r\n"));
        assert!(once.contains(":: alpha.org\r\n"));
        assert!(once.contains("0.0.0.0 www.alpha.org\r\n"));
        assert!(once.contains(":: www.alpha.org\r\n"));
        assert!(once.contains("0.0.0.0 beta.com\r\n"));
        assert!(once.contains("# <<< Glass Island Guard <<<\r\n"));
        // Tidak boleh ada bare LF ketika input memakai CRLF.
        assert!(!once.replace("\r\n", "").contains('\n'));

        // Idempoten: terapkan ulang hasilkan output byte-identik.
        let twice = replace_guard_section(&once, Some(&domains)).unwrap();
        assert_eq!(once, twice);

        // Parse & verifikasi applied.
        let parsed = parse_guard_section(&once);
        assert_eq!(
            parsed,
            vec!["alpha.org", "beta.com", "www.alpha.org", "www.beta.com"]
        );
        assert!(is_hosts_applied(&once, true, &domains));
        assert!(!is_hosts_applied(&once, true, &["other.com".to_string()]));
        assert!(!is_hosts_applied(&once, false, &domains));

        // Ubah daftar tidak merusak baris sebelum/sesudah bagian bertanda.
        let with_footer = format!("{once}# User footer\r\n192.168.1.9 nas.home\r\n");
        let updated =
            replace_guard_section(&with_footer, Some(&["gamma.net".to_string()])).unwrap();
        assert!(updated.contains("10.0.0.5 my.dev.local\r\n"));
        assert!(updated.contains("# User footer\r\n192.168.1.9 nas.home\r\n"));
        assert!(!updated.contains("alpha.org"));
        assert!(updated.contains("0.0.0.0 gamma.net\r\n"));
        assert!(is_hosts_applied(&updated, true, &["gamma.net".to_string()]));

        // Hapus bagian bertanda -> kembali ke konten non-guard utuh.
        let removed = replace_guard_section(&with_footer, None).unwrap();
        assert!(!removed.contains(MARK_START));
        assert!(!removed.contains(MARK_END));
        assert!(!removed.contains("alpha.org"));
        assert!(removed.contains("10.0.0.5 my.dev.local\r\n"));
        assert!(removed.contains("# User footer\r\n192.168.1.9 nas.home\r\n"));
        assert!(is_hosts_applied(&removed, false, &domains));
    }

    #[test]
    fn enforces_max_5000_domains() {
        let exact: Vec<String> = (0..MAX_BLOCKED_DOMAINS)
            .map(|i| format!("d{i}.example.org"))
            .collect();
        assert!(render_guard_section(&exact, true).is_ok());

        let too_many: Vec<String> = (0..=MAX_BLOCKED_DOMAINS)
            .map(|i| format!("d{i}.example.org"))
            .collect();
        let err = render_guard_section(&too_many, true).unwrap_err();
        assert!(err.contains("5000"), "err={err}");
    }

    #[test]
    fn atomic_hosts_write_creates_backup_once_and_never_touches_system_hosts() {
        let dir = std::env::temp_dir().join(format!("glass-guard-hosts-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let fake_hosts = dir.join("hosts");
        let orig = "127.0.0.1 localhost\r\n";
        fs::write(&fake_hosts, orig).unwrap();

        let count =
            apply_hosts_file_atomic(&fake_hosts, Some(&["example.com".to_string()])).unwrap();
        assert_eq!(count, 1);

        let bak = dir.join("hosts.glassisland.bak");
        assert!(bak.is_file());
        assert_eq!(fs::read_to_string(&bak).unwrap(), orig);

        // Apply kedua TIDAK menimpa backup pertama!
        let count2 = apply_hosts_file_atomic(
            &fake_hosts,
            Some(&["example.com".to_string(), "test.org".to_string()]),
        )
        .unwrap();
        assert_eq!(count2, 2);
        assert_eq!(fs::read_to_string(&bak).unwrap(), orig);

        let content = fs::read_to_string(&fake_hosts).unwrap();
        assert!(is_hosts_applied(
            &content,
            true,
            &["example.com".to_string(), "test.org".to_string()]
        ));

        // Remove section.
        let count3 = apply_hosts_file_atomic(&fake_hosts, None).unwrap();
        assert_eq!(count3, 0);
        let removed = fs::read_to_string(&fake_hosts).unwrap();
        assert_eq!(removed, orig);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn doh_detection_evaluates_policies_and_browser_prefs() {
        // Chromium: policy "off" overrides local state "secure".
        assert!(!chromium_doh_risk(
            Some("off"),
            Some(r#"{"dns_over_https":{"mode":"secure"}}"#)
        ));
        // Chromium: policy "secure" triggers warning.
        assert!(chromium_doh_risk(Some("secure"), None));
        // Chromium: local state "secure" triggers warning when no policy disables it.
        assert!(chromium_doh_risk(
            None,
            Some(
                r#"{"dns_over_https":{"mode":"secure","templates":"https://dns.google/dns-query"}}"#
            )
        ));
        // Chromium: automatic or off -> no warning.
        assert!(!chromium_doh_risk(
            None,
            Some(r#"{"dns_over_https":{"mode":"automatic"}}"#)
        ));

        // Firefox: policy false overrides prefs.
        assert!(!firefox_doh_risk(
            Some(false),
            &[r#"user_pref("network.trr.mode", 3);"#]
        ));
        // Firefox: policy true triggers warning.
        assert!(firefox_doh_risk(Some(true), &[]));
        // Firefox: prefs mode 2 or 3 triggers warning.
        assert!(firefox_doh_risk(
            None,
            &[r#"user_pref("network.trr.mode", 2);"#]
        ));
        assert!(firefox_doh_risk(
            None,
            &[r#"user_pref("network.trr.mode", 3);"#]
        ));
        // Firefox: mode 0 or 5 (explicitly off) -> no warning.
        assert!(!firefox_doh_risk(
            None,
            &[r#"user_pref("network.trr.mode", 5);"#]
        ));
        assert!(!firefox_doh_risk(None, &[""]));
    }
}

#[cfg(test)]
mod preservation_regressions {
    use super::*;
    // [Astra 2026-11-29]
    #[test]
    fn preserves_mixed_line_endings_and_unterminated_footer() {
        let original = format!("# one\n# two\r\n{MARK_START}\r\n{MARK_END}\r\n# last");
        let edited = replace_guard_section(&original, Some(&["example.org".into()])).unwrap();
        assert!(edited.starts_with("# one\n# two\r\n"));
        assert!(edited.ends_with("# last"));
        assert_eq!(
            replace_guard_section(&edited, None).unwrap(),
            "# one\n# two\r\n# last"
        );
    }
}
