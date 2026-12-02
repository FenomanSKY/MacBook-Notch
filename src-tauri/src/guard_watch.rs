// [Diubah oleh Gemini - 2026-11-29] Modul deteksi foreground v7: SetWinEventHook, UIA omnibox throttled >=500ms, pencocokan domain/kata kunci, masking, debounce 30 dtk, dan guard_close_tab.
// [Diubah oleh Gemini - 2026-12-01] Aturan ketat v16+: deteksi domain terlarang dalam query pencarian/judul, bedakan pengetikan omnibox vs navigasi committed, StrictCloseGate anti-double-close, dan flag GuardAlert.auto_closed.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AlertKind {
    Site,
    Keyword,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuardAlert {
    pub kind: AlertKind,
    pub app: String,
    #[serde(rename = "match")]
    pub matched: String,
    pub at: u64,
    #[serde(default)]
    pub auto_closed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lock_until: Option<u64>,
}

/// Durasi jeda kunci akses browser pada mode `StrictMode::Lock` (45 detik).
pub const ACCESS_LOCK_DURATION_MS: u64 = 45_000;

// [Astra 2026-11-29]
pub fn is_browser_exe(exe: &str) -> bool {
    [
        "chrome.exe",
        "msedge.exe",
        "firefox.exe",
        "opera.exe",
        "brave.exe",
        "vivaldi.exe",
        "chromium.exe",
        "zen.exe",
        "arc.exe",
        "thorium.exe",
        "floorp.exe",
        "waterfox.exe",
        "librewolf.exe",
    ]
    .iter()
    .any(|name| exe.eq_ignore_ascii_case(name))
}

pub fn normalize_for_keyword(input: &str) -> String {
    let decoded = percent_encoding::percent_decode_str(input).decode_utf8_lossy();
    let nfd = icu_normalizer::DecomposingNormalizerBorrowed::new_nfd();
    let mut out = String::new();
    for ch in nfd
        .normalize_iter(decoded.chars())
        .flat_map(char::to_lowercase)
    {
        if ('\u{300}'..='\u{36f}').contains(&ch) {
            continue;
        }
        if ch.is_alphanumeric() {
            out.push(ch)
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ')
        }
    }
    out.trim_end().to_owned()
}

pub fn extract_domain_from_bar(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let url = if raw.contains("://") {
        reqwest::Url::parse(raw).ok()?
    } else {
        reqwest::Url::parse(&format!("https://{raw}")).ok()?
    };
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    crate::guard_hosts::validate_domain(url.host_str()?).ok()
}

pub fn extract_domain_from_title(exe: &str, title: &str) -> Option<String> {
    if !is_browser_exe(exe) {
        return None;
    }
    for part in title.rsplit(" - ").map(str::trim) {
        if part.eq_ignore_ascii_case("youtube") {
            return Some("youtube.com".into());
        }
        if let Ok(domain) = crate::guard_hosts::validate_domain(part) {
            return Some(domain);
        }
    }
    None
}

pub fn match_domain(domain: &str, blocked: &HashSet<String>) -> Option<String> {
    let mut suffix = domain;
    loop {
        if blocked.contains(suffix) {
            return Some(suffix.to_owned());
        }
        suffix = suffix.split_once('.')?.1;
    }
}

/// Pindai domain terlarang yang muncul di dalam teks pencarian, query URL (termasuk percent-encoded),
/// atau judul tab (mis. `google.com/search?q=example.com` atau `example.com - Penelusuran Google`).
pub fn match_domain_in_text(text: &str, blocked: &HashSet<String>) -> Option<String> {
    if blocked.is_empty() || text.trim().is_empty() {
        return None;
    }
    let once = percent_encoding::percent_decode_str(text).decode_utf8_lossy();
    let decoded = percent_encoding::percent_decode_str(&once).decode_utf8_lossy();
    for raw_token in
        decoded.split(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '-'))
    {
        let token = raw_token.trim_matches(|c| c == '.' || c == '-');
        if token.len() < 4 || !token.contains('.') {
            continue;
        }
        if let Ok(domain) = crate::guard_hosts::validate_domain(token) {
            if let Some(matched) = match_domain(&domain, blocked) {
                return Some(matched);
            }
        }
    }
    None
}

pub fn is_committed_bar_url(bar: &str) -> bool {
    let lower = bar.trim().to_ascii_lowercase();
    lower.contains("://")
        || lower.contains("?q=")
        || lower.contains("&q=")
        || lower.contains("?p=")
        || lower.contains("&p=")
        || lower.contains("search_query=")
        || lower.contains("/search?")
        || lower.contains("/search/")
}

/// Evaluasi pelanggaran domain/kata kunci dari tab browser aktif.
/// Judul tab selalu dipercaya (hanya berubah setelah navigasi), sedangkan teks omnibox yang masih
/// difokuskan diabaikan jika belum berupa URL/query pencarian committed agar tidak salah menutup tab saat mengetik.
pub fn detect_violation(
    exe: &str,
    title: &str,
    bar: Option<&str>,
    bar_focused: bool,
    blocked: &HashSet<String>,
    keywords: &[String],
) -> Option<(AlertKind, String)> {
    let committed_bar = bar.filter(|text| !bar_focused || is_committed_bar_url(text));

    let direct_domain = committed_bar
        .and_then(extract_domain_from_bar)
        .or_else(|| extract_domain_from_title(exe, title));
    if let Some(matched) = direct_domain
        .as_deref()
        .and_then(|d| match_domain(d, blocked))
    {
        return Some((AlertKind::Site, matched));
    }
    if let Some(matched) = committed_bar
        .and_then(|s| match_domain_in_text(s, blocked))
        .or_else(|| match_domain_in_text(title, blocked))
    {
        return Some((AlertKind::Site, matched));
    }
    if let Some(matched) = match_keyword(title, keywords)
        .or_else(|| committed_bar.and_then(|s| match_keyword(s, keywords)))
    {
        return Some((AlertKind::Keyword, matched));
    }
    None
}

/// Penjaga jeda singkat per-jendela untuk auto-close tab (default 1.500 ms): mencegah pantulan
/// event penutupan menutup tab sebelah yang bersih, sekaligus tetap langsung menutup jika user
/// membuka tab melanggar lagi beberapa detik kemudian.
pub struct StrictCloseGate {
    cooldown_ms: u64,
    last_close: HashMap<isize, u64>,
}

impl StrictCloseGate {
    pub fn new(cooldown_ms: u64) -> Self {
        Self {
            cooldown_ms,
            last_close: HashMap::new(),
        }
    }

    pub fn can_close(&self, hwnd: isize, now: u64) -> bool {
        match self.last_close.get(&hwnd) {
            Some(&at) => now.saturating_sub(at) >= self.cooldown_ms,
            None => true,
        }
    }

    pub fn record_close(&mut self, hwnd: isize, now: u64) {
        let prune = self.cooldown_ms.saturating_mul(4);
        self.last_close
            .retain(|_, at| now.saturating_sub(*at) < prune);
        self.last_close.insert(hwnd, now);
    }
}

/// Pengunci jeda akses browser (mode `Kunci akses`): menahan browser agar diminimalkan selama
/// `ACCESS_LOCK_DURATION_MS` setelah pelanggaran, tanpa memendekkan jeda yang masih berjalan.
#[derive(Debug, Default)]
pub struct BrowserLockGate {
    until_ms: Option<u64>,
}

impl BrowserLockGate {
    pub fn engage(&mut self, now: u64, duration_ms: u64) -> u64 {
        let next = now.saturating_add(duration_ms);
        let effective = self.until_ms.map_or(next, |cur| cur.max(next));
        self.until_ms = Some(effective);
        effective
    }

    pub fn is_locked(&self, now: u64) -> bool {
        self.until_ms.is_some_and(|until| now < until)
    }

    pub fn remaining_ms(&self, now: u64) -> u64 {
        self.until_ms
            .map(|until| until.saturating_sub(now))
            .unwrap_or(0)
    }

    pub fn clear(&mut self) {
        self.until_ms = None;
    }
}

pub fn match_keyword(text: &str, keywords: &[String]) -> Option<String> {
    let haystack = format!(" {} ", normalize_for_keyword(text));
    keywords
        .iter()
        .find(|key| {
            let word = normalize_for_keyword(key);
            !word.is_empty() && haystack.contains(&format!(" {word} "))
        })
        .cloned()
}

pub fn mask_match(kind: AlertKind, matched: &str) -> String {
    let (label, suffix) = if kind == AlertKind::Site {
        matched.rsplit_once('.').unwrap_or((matched, ""))
    } else {
        (matched, "")
    };
    let prefix: String = label
        .chars()
        .take(if label.chars().count() > 2 { 2 } else { 1 })
        .collect();
    if suffix.is_empty() {
        format!("{prefix}***")
    } else {
        format!("{prefix}***.{suffix}")
    }
}

pub struct AlertDebouncer {
    window: u64,
    last: std::collections::HashMap<(AlertKind, String), u64>,
}
impl AlertDebouncer {
    pub fn new(window: u64) -> Self {
        Self {
            window,
            last: Default::default(),
        }
    }
    pub fn should_emit(&mut self, kind: AlertKind, key: &str, now: u64) -> bool {
        self.last
            .retain(|_, at| now.saturating_sub(*at) < self.window);
        if let std::collections::hash_map::Entry::Vacant(slot) =
            self.last.entry((kind, key.to_owned()))
        {
            slot.insert(now);
            return true;
        }
        false
    }
}

pub fn should_close_target(
    last: Option<isize>,
    fg: isize,
    glass: Option<isize>,
    external: Option<isize>,
    browser: bool,
) -> bool {
    browser && last.is_some_and(|h| h != 0 && (fg == h || (glass == Some(fg) && external == last)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_supported_browsers() {
        for b in [
            "chrome.exe",
            "Chrome.EXE",
            "msedge.exe",
            "firefox.exe",
            "brave.exe",
            "opera.exe",
            "vivaldi.exe",
        ] {
            assert!(is_browser_exe(b), "harus dikenali sebagai browser: {b}");
        }
        for other in ["notepad.exe", "Code.exe", "explorer.exe", "Spotify.exe", ""] {
            assert!(!is_browser_exe(other), "bukan browser: {other}");
        }
    }

    #[test]
    fn extracts_domains_from_address_bar_and_title_fallback() {
        assert_eq!(
            extract_domain_from_bar("https://www.Example.COM/watch?v=123").as_deref(),
            Some("example.com")
        );
        assert_eq!(
            extract_domain_from_bar("sub.site.org/page").as_deref(),
            Some("sub.site.org")
        );
        assert_eq!(
            extract_domain_from_bar("http://blocked.net:8443/abc").as_deref(),
            Some("blocked.net")
        );
        // Abaikan skema internal browser, query pencarian biasa, dan localhost/IP.
        assert_eq!(extract_domain_from_bar("chrome://settings/security"), None);
        assert_eq!(extract_domain_from_bar("edge://newtab"), None);
        assert_eq!(extract_domain_from_bar("about:blank"), None);
        assert_eq!(extract_domain_from_bar("cara belajar rust"), None);
        assert_eq!(extract_domain_from_bar("http://127.0.0.1:8080/"), None);
        assert_eq!(extract_domain_from_bar("http://localhost:3000/"), None);

        // Fallback judul browser.
        assert_eq!(
            extract_domain_from_title("chrome.exe", "Video Seru - YouTube - Google Chrome")
                .as_deref(),
            Some("youtube.com")
        );
        assert_eq!(
            extract_domain_from_title("msedge.exe", "blocked.example.org - Microsoft Edge")
                .as_deref(),
            Some("blocked.example.org")
        );
    }

    #[test]
    fn matches_exact_domain_and_subdomains_without_false_suffix_match() {
        let blocked: HashSet<String> = ["example.com".to_string(), "adult.org".to_string()]
            .into_iter()
            .collect();
        assert_eq!(
            match_domain("example.com", &blocked).as_deref(),
            Some("example.com")
        );
        assert_eq!(
            match_domain("m.sub.example.com", &blocked).as_deref(),
            Some("example.com")
        );
        assert_eq!(match_domain("notexample.com", &blocked), None);
        assert_eq!(match_domain("example.com.safe.net", &blocked), None);
    }

    #[test]
    fn matches_keywords_case_accent_insensitive_with_word_boundaries() {
        let keywords = vec![
            "bokep".to_string(),
            "porn".to_string(),
            "video mesum".to_string(),
        ];
        assert_eq!(
            match_keyword("Nonton BOKEP gratis - Google Search", &keywords).as_deref(),
            Some("bokep")
        );
        assert_eq!(
            match_keyword("Free Pórn Videos", &keywords).as_deref(),
            Some("porn")
        );
        assert_eq!(
            match_keyword("Cari   Video   Mesum  Terbaru", &keywords).as_deref(),
            Some("video mesum")
        );
        // Batas kata: tidak boleh salah cocok di tengah kata lain.
        assert_eq!(
            match_keyword("Edukasi anti pornografi remaja", &keywords),
            None
        );
        assert_eq!(match_keyword("Dokumentasi Rust Cargo", &keywords), None);
    }

    #[test]
    fn masks_matched_site_and_keyword_for_privacy() {
        assert_eq!(mask_match(AlertKind::Site, "pornhub.com"), "po***.com");
        assert_eq!(mask_match(AlertKind::Site, "example.org"), "ex***.org");
        assert_eq!(mask_match(AlertKind::Site, "ab.net"), "a***.net");
        assert_eq!(mask_match(AlertKind::Keyword, "bokep"), "bo***");
        assert_eq!(mask_match(AlertKind::Keyword, "video mesum"), "vi***");
        assert_eq!(mask_match(AlertKind::Keyword, "xx"), "x***");
    }

    #[test]
    fn debounces_alerts_for_30_seconds_per_match() {
        let mut debouncer = AlertDebouncer::new(30_000);
        assert!(debouncer.should_emit(AlertKind::Site, "example.com", 100_000));
        assert!(!debouncer.should_emit(AlertKind::Site, "example.com", 110_000));
        assert!(!debouncer.should_emit(AlertKind::Site, "example.com", 129_999));
        // Kecocokan berbeda tetap langsung terpicu.
        assert!(debouncer.should_emit(AlertKind::Keyword, "bokep", 110_000));
        // Setelah 30 detik, boleh terpicu lagi.
        assert!(debouncer.should_emit(AlertKind::Site, "example.com", 130_000));
    }

    #[test]
    fn close_tab_only_targets_last_alert_browser_when_still_foreground() {
        // Sama persis dengan foreground -> boleh.
        assert!(should_close_target(
            Some(100),
            100,
            Some(999),
            Some(100),
            true
        ));
        // User klik tombol di Glass Island sementara browser alert masih jendela eksternal terakhir -> boleh.
        assert!(should_close_target(
            Some(100),
            999,
            Some(999),
            Some(100),
            true
        ));
        // User sudah pindah ke aplikasi lain (200) -> tolak!
        assert!(!should_close_target(
            Some(100),
            200,
            Some(999),
            Some(200),
            true
        ));
        assert!(!should_close_target(
            Some(100),
            999,
            Some(999),
            Some(200),
            true
        ));
        // Tidak ada alert sebelumnya atau bukan browser valid -> tolak!
        assert!(!should_close_target(None, 100, Some(999), Some(100), true));
        assert!(!should_close_target(
            Some(100),
            100,
            Some(999),
            Some(100),
            false
        ));
    }

    // [Diubah oleh Gemini - 2026-12-01] TDD aturan ketat: deteksi domain terlarang yang dicari + committed check + StrictCloseGate anti-double-close.
    #[test]
    fn matches_blocked_domain_searched_in_query_url_or_title() {
        let blocked: HashSet<String> = ["example.com".to_string(), "adult.org".to_string()]
            .into_iter()
            .collect();
        assert_eq!(
            match_domain_in_text(
                "https://www.google.com/search?q=example.com&oq=example.com",
                &blocked
            )
            .as_deref(),
            Some("example.com")
        );
        assert_eq!(
            match_domain_in_text(
                "https://www.bing.com/search?q=sub%2Eexample%2Ecom",
                &blocked
            )
            .as_deref(),
            Some("example.com")
        );
        assert_eq!(
            match_domain_in_text("cari adult.org - Penelusuran Google - Google Chrome", &blocked)
                .as_deref(),
            Some("adult.org")
        );
        assert_eq!(
            match_domain_in_text("https://web.archive.org/web/*/https://m.adult.org/v", &blocked)
                .as_deref(),
            Some("adult.org")
        );
        assert_eq!(
            match_domain_in_text("https://www.google.com/search?q=notexample.com", &blocked),
            None
        );
        assert_eq!(
            match_domain_in_text("example.com.safe.net - Google Search", &blocked),
            None
        );
    }

    #[test]
    fn detect_violation_distinguishes_committed_navigation_from_mid_typing() {
        let blocked: HashSet<String> = ["example.com".to_string()].into_iter().collect();
        let keywords = vec!["bokep".to_string()];

        // Sedang mengetik di address bar (belum Enter, judul tab masih bersih) -> jangan salah tutup tab lama.
        assert_eq!(
            detect_violation(
                "chrome.exe",
                "New Tab - Google Chrome",
                Some("bokep"),
                true,
                &blocked,
                &keywords
            ),
            None
        );
        // Sudah masuk URL pencarian Google untuk domain terlarang -> langsung cocok Site meski omnibox fokus.
        assert_eq!(
            detect_violation(
                "chrome.exe",
                "Google",
                Some("https://www.google.com/search?q=example.com"),
                true,
                &blocked,
                &keywords
            ),
            Some((AlertKind::Site, "example.com".to_string()))
        );
        // Domain terlarang di judul hasil pencarian Google -> cocok Site.
        assert_eq!(
            detect_violation(
                "msedge.exe",
                "example.com - Penelusuran Google - Microsoft Edge",
                Some("https://www.google.com/search?q=example.com"),
                false,
                &blocked,
                &keywords
            ),
            Some((AlertKind::Site, "example.com".to_string()))
        );
        // Kata kunci terlarang di judul pencarian -> cocok Keyword.
        assert_eq!(
            detect_violation(
                "chrome.exe",
                "video bokep - Penelusuran Google - Google Chrome",
                None,
                false,
                &blocked,
                &keywords
            ),
            Some((AlertKind::Keyword, "bokep".to_string()))
        );
        // Navigasi langsung ke domain terlarang (mis. diblokir hosts) -> cocok Site.
        assert_eq!(
            detect_violation(
                "chrome.exe",
                "example.com - Google Chrome",
                Some("http://example.com/"),
                false,
                &blocked,
                &keywords
            ),
            Some((AlertKind::Site, "example.com".to_string()))
        );
    }

    #[test]
    fn strict_close_gate_prevents_double_close_but_closes_repeated_tabs() {
        let mut gate = StrictCloseGate::new(1_500);
        // Pelanggaran pertama -> boleh langsung tutup.
        assert!(gate.can_close(100, 10_000));
        gate.record_close(100, 10_000);
        // Pantulan event 400 ms kemudian di jendela sama -> tolak agar tab sebelah tidak ikut tertutup!
        assert!(!gate.can_close(100, 10_400));
        assert!(!gate.can_close(100, 11_499));
        // Jendela browser lain boleh langsung ditutup tanpa menunggu.
        assert!(gate.can_close(200, 10_500));
        // Setelah 1.500 ms di jendela yang sama (user buka tab melanggar lagi) -> boleh tutup lagi!
        assert!(gate.can_close(100, 11_500));
    }

    #[test]
    fn browser_lock_gate_enforces_cooldown_without_shortening_active_lock() {
        let mut lock = BrowserLockGate::default();
        assert!(!lock.is_locked(1_000));
        assert_eq!(lock.remaining_ms(1_000), 0);

        lock.engage(1_000, ACCESS_LOCK_DURATION_MS);
        assert!(lock.is_locked(1_000));
        assert_eq!(lock.remaining_ms(20_000), 26_000);
        // Lock lebih pendek tidak memendekkan jeda yang masih berjalan.
        lock.engage(20_000, 5_000);
        assert_eq!(lock.remaining_ms(20_000), 26_000);
        // Selesai setelah 45 detik.
        assert!(!lock.is_locked(1_000 + ACCESS_LOCK_DURATION_MS));
        // Clear segera membuka kunci.
        lock.engage(50_000, ACCESS_LOCK_DURATION_MS);
        lock.clear();
        assert!(!lock.is_locked(50_100));
    }
}
