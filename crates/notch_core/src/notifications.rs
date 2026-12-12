// [Diubah oleh Gemini - 2026-12-12] Model, parser XML Toast Windows (`wpndatabase.db`), & state Notification Center untuk MacBook Notch v2

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MAX_NOTIFICATION_HISTORY: usize = 30;
const FILETIME_UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;

/// Kategori otomatis notifikasi Windows yang masuk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowsNotifCategory {
    Message,
    Reminder,
    System,
}

impl WindowsNotifCategory {
    pub fn label_id(self) -> &'static str {
        match self {
            Self::Message => "Pesan",
            Self::Reminder => "Pengingat",
            Self::System => "Sistem",
        }
    }
}

/// Tab filter pada halaman Notifikasi Notch ala Aya Notch Pro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum NotifFilterTab {
    #[default]
    All,
    Unread,
    Messages,
    System,
}

impl NotifFilterTab {
    pub const ALL: [Self; 4] = [Self::All, Self::Unread, Self::Messages, Self::System];

    pub fn label_id(self) -> &'static str {
        match self {
            Self::All => "Semua",
            Self::Unread => "Belum dibaca",
            Self::Messages => "Pesan",
            Self::System => "Sistem",
        }
    }
}

/// Satu item notifikasi Toast Windows nyata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowsNotificationItem {
    pub id: u64,
    pub app_id: String,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub arrival_unix_ms: u64,
    pub category: WindowsNotifCategory,
    pub unread: bool,
}

/// State pusat notifikasi Windows di dalam `ShellState`.
#[derive(Debug, Clone, Default)]
pub struct NotificationCenterState {
    pub items: Vec<WindowsNotificationItem>,
    pub filter: NotifFilterTab,
    seen_ids: HashSet<u64>,
    initialized: bool,
}

/// Mendekode entitas XML dasar (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`, `&#...;`, `&#x...;`).
pub fn decode_xml_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';') {
            let ent = &after[..semi];
            let decoded = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                    u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
                }
                _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Memecah payload XML `<toast>...<text>...</text></toast>` dari Windows WPN menjadi `(title, body)`.
pub fn parse_toast_xml(xml: &str) -> (String, String) {
    let mut texts: Vec<String> = Vec::new();
    let lower = xml.to_ascii_lowercase();
    let mut pos = 0;
    while pos < lower.len() {
        let Some(rel_start) = lower[pos..].find("<text") else {
            break;
        };
        let tag_start = pos + rel_start;
        let next_ch = lower.as_bytes().get(tag_start + 5).copied();
        if !matches!(next_ch, Some(b'>') | Some(b' ') | Some(b'\t') | Some(b'\r') | Some(b'\n') | Some(b'/')) {
            pos = tag_start + 5;
            continue;
        }
        let Some(rel_gt) = lower[tag_start..].find('>') else {
            break;
        };
        let open_end = tag_start + rel_gt + 1;
        // Skip self-closing `<text .../>`
        if open_end >= 2 && xml.as_bytes()[open_end - 2] == b'/' {
            pos = open_end;
            continue;
        }
        let Some(rel_close) = lower[open_end..].find("</text>") else {
            break;
        };
        let raw_inner = &xml[open_end..open_end + rel_close];
        let decoded = decode_xml_entities(raw_inner);
        let cleaned = decoded
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !cleaned.is_empty() {
            texts.push(cleaned);
        }
        pos = open_end + rel_close + 7;
    }

    let Some(first) = texts.first().cloned() else {
        return (String::new(), String::new());
    };
    let body = if texts.len() > 1 {
        texts[1..].join(" · ")
    } else {
        String::new()
    };
    (first, body)
}

/// Mengubah AUMID/PrimaryId mentah Windows menjadi nama aplikasi ramah manusia.
pub fn friendly_app_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Windows".to_string();
    }
    let low = trimmed.to_ascii_lowercase();
    if low.contains("whatsapp") {
        return "WhatsApp".to_string();
    }
    if low.contains("telegram") {
        return "Telegram".to_string();
    }
    if low.contains("discord") {
        return "Discord".to_string();
    }
    if low.contains("slack") {
        return "Slack".to_string();
    }
    if low.contains("microsoft.teams") || low.contains("msteams") {
        return "Teams".to_string();
    }
    if low.contains("line.") || low.ends_with(".line") || low == "line" {
        return "LINE".to_string();
    }
    if low.contains("outlook") || low.contains("windowscommunicationsapps") {
        return "Mail".to_string();
    }
    if low.contains("chrome") {
        return "Chrome".to_string();
    }
    if low.contains("msedge") || low.contains("microsoftedge") {
        return "Edge".to_string();
    }
    if low.contains("operagx") || low.contains("opera") {
        return "Opera GX".to_string();
    }
    if low.contains("firefox") {
        return "Firefox".to_string();
    }
    if low.contains("brave") {
        return "Brave".to_string();
    }
    if low.contains("spotify") {
        return "Spotify".to_string();
    }
    if low.contains("windows.defender") || low.contains("securitycenter") {
        return "Windows Security".to_string();
    }
    if low.contains("freedownloadmanager") {
        return "Free Download Manager".to_string();
    }
    if low.contains("stablyai.orca") {
        return "Orca".to_string();
    }
    if low.contains("vscode") || low.contains("visualstudiocode") {
        return "VS Code".to_string();
    }
    if low.contains("powershell") {
        return "PowerShell".to_string();
    }
    if low.contains("windows.systemtoast") || low.contains("microsoft.windows.shell") {
        return "Windows".to_string();
    }

    // Jika sudah berupa DisplayName wajar (mengandung spasi dan tanpa '!' / '\'), pakai langsung.
    if trimmed.contains(' ') && !trimmed.contains('!') && !trimmed.contains('\\') {
        return trimmed.to_string();
    }

    // Ambil bagian sebelum '!' dan sebelum '_' (PackageFamilyName), lalu segmen terakhir setelah '.' atau '\'
    let base = trimmed.split('!').next().unwrap_or(trimmed);
    let base = base.split('_').next().unwrap_or(base);
    let seg = base
        .rsplit(['.', '\\', '/'])
        .find(|s| !s.is_empty() && !s.eq_ignore_ascii_case("exe") && !s.eq_ignore_ascii_case("app"))
        .unwrap_or(base);
    let mut chars = seg.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => "Windows".to_string(),
    }
}

/// Mengklasifikasikan notifikasi Windows ke Pesan / Pengingat / Sistem.
pub fn classify_notification(
    app_name: &str,
    app_id: &str,
    title: &str,
    body: &str,
) -> WindowsNotifCategory {
    let joined = format!("{app_name} {app_id} {title} {body}").to_ascii_lowercase();
    let msg_keys = [
        "whatsapp",
        "telegram",
        "discord",
        "slack",
        "messenger",
        "line",
        "teams",
        "mail",
        "outlook",
        "gmail",
        "pesan",
        "message",
        "chat",
    ];
    if msg_keys.iter().any(|k| joined.contains(k)) {
        return WindowsNotifCategory::Message;
    }
    let rem_keys = [
        "calendar",
        "kalender",
        "alarm",
        "reminder",
        "pengingat",
        "clock",
        "timer",
        "agenda",
        "jadwal",
        "rapat",
        "meeting",
    ];
    if rem_keys.iter().any(|k| joined.contains(k)) {
        return WindowsNotifCategory::Reminder;
    }
    WindowsNotifCategory::System
}

/// Mendeteksi apakah toast Windows adalah panggilan masuk WhatsApp.
pub fn is_whatsapp_call_notification(
    app_id: &str,
    app_name: &str,
    title: &str,
    body: &str,
) -> bool {
    let app_low = format!("{app_id} {app_name}").to_ascii_lowercase();
    if !app_low.contains("whatsapp") {
        return false;
    }
    let text_low = format!("{title} {body}").to_ascii_lowercase();
    let call_hints = [
        "incoming voice call",
        "incoming video call",
        "incoming call",
        "panggilan suara masuk",
        "panggilan video masuk",
        "panggilan masuk",
        "is calling",
        "menelepon",
    ];
    call_hints.iter().any(|h| text_low.contains(h))
}

/// Konversi Windows FILETIME (ticks 100-ns sejak 1601-01-01 UTC) menjadi Unix epoch ms.
pub fn filetime_to_unix_ms(ticks: i64, fallback_ms: u64) -> u64 {
    if ticks <= FILETIME_UNIX_EPOCH_TICKS {
        return fallback_ms;
    }
    let ms = ((ticks - FILETIME_UNIX_EPOCH_TICKS) / 10_000) as u64;
    if ms == 0 {
        fallback_ms
    } else {
        ms
    }
}

impl NotificationCenterState {
    /// Memasukkan batch notifikasi terbaru dari Windows (`incoming` urut terbaru di depan).
    /// - Pada backlog awal (`is_initial_backlog = true`): mengisi riwayat (dengan `unread = false`) agar
    ///   halaman Notifikasi langsung informatif, tetapi mengembalikan `Vec::new()` agar tidak spam popup.
    /// - Pada batch berikutnya: setiap ID baru dimasukkan ke puncak riwayat dengan `unread = true` dan
    ///   dikembalikan untuk memicu popup Notch secara instan.
    pub fn ingest_batch(
        &mut self,
        incoming: Vec<WindowsNotificationItem>,
        is_initial_backlog: bool,
    ) -> Vec<WindowsNotificationItem> {
        let mut newly_arrived = Vec::new();
        if !self.initialized || is_initial_backlog {
            self.initialized = true;
            for mut item in incoming {
                if self.seen_ids.insert(item.id) {
                    item.unread = false;
                    self.items.push(item);
                }
            }
            self.items
                .sort_by(|a, b| b.arrival_unix_ms.cmp(&a.arrival_unix_ms).then_with(|| b.id.cmp(&a.id)));
            self.items.truncate(MAX_NOTIFICATION_HISTORY);
            return newly_arrived;
        }

        // Proses kronologis (lama -> baru) supaya yang paling baru berakhir di indeks 0.
        let mut sorted = incoming;
        sorted.sort_by(|a, b| a.arrival_unix_ms.cmp(&b.arrival_unix_ms).then_with(|| a.id.cmp(&b.id)));
        for mut item in sorted {
            if self.seen_ids.insert(item.id) {
                item.unread = true;
                newly_arrived.push(item.clone());
                self.items.insert(0, item);
            }
        }
        self.items.truncate(MAX_NOTIFICATION_HISTORY);
        newly_arrived
    }

    pub fn unread_count(&self) -> u32 {
        self.items.iter().filter(|i| i.unread).count() as u32
    }

    pub fn mark_all_read(&mut self) {
        for item in &mut self.items {
            item.unread = false;
        }
    }

    pub fn mark_read(&mut self, id: u64) {
        if let Some(it) = self.items.iter_mut().find(|i| i.id == id) {
            it.unread = false;
        }
    }

    pub fn dismiss(&mut self, id: u64) {
        self.items.retain(|i| i.id != id);
    }

    pub fn clear_all(&mut self) {
        self.items.clear();
    }

    pub fn filtered_items(&self) -> Vec<&WindowsNotificationItem> {
        self.items
            .iter()
            .filter(|i| match self.filter {
                NotifFilterTab::All => true,
                NotifFilterTab::Unread => i.unread,
                NotifFilterTab::Messages => i.category == WindowsNotifCategory::Message,
                NotifFilterTab::System => {
                    matches!(
                        i.category,
                        WindowsNotifCategory::System | WindowsNotifCategory::Reminder
                    )
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_toast_generic_and_legacy_xml_with_entities() {
        let xml_wa = r#"<?xml version="1.0"?><toast launch="action=LaunchApp"><visual><binding template="ToastGeneric"><text>Budi &amp; Ani</text><text>Halo &lt;tes&gt; &quot;pagi&quot; &#39;ok&#39;</text></binding></visual></toast>"#;
        let (title, body) = parse_toast_xml(xml_wa);
        assert_eq!(title, "Budi & Ani");
        assert_eq!(body, "Halo <tes> \"pagi\" 'ok'");

        let xml_fdm = r#"<toast><visual><binding template="ToastImageAndText04"><image id="1" src="file:///"/><text id="1">Unduhan selesai</text><text id="2">setup.exe</text><text id="3">42 MB</text></binding></visual></toast>"#;
        let (t2, b2) = parse_toast_xml(xml_fdm);
        assert_eq!(t2, "Unduhan selesai");
        assert_eq!(b2, "setup.exe · 42 MB");
    }

    #[test]
    fn resolves_friendly_app_names_from_windows_aumids() {
        assert_eq!(
            friendly_app_name("5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App"),
            "WhatsApp"
        );
        assert_eq!(
            friendly_app_name("Windows.Defender.SecurityCenter"),
            "Windows Security"
        );
        assert_eq!(friendly_app_name("com.stablyai.orca"), "Orca");
        assert_eq!(
            friendly_app_name("FreeDownloadManager"),
            "Free Download Manager"
        );
        assert_eq!(friendly_app_name("com.squirrel.Discord.Discord"), "Discord");
    }

    #[test]
    fn classifies_messages_reminders_and_whatsapp_calls() {
        assert_eq!(
            classify_notification(
                "WhatsApp",
                "5319275A.WhatsAppDesktop!App",
                "Rina",
                "Lagi di mana?"
            ),
            WindowsNotifCategory::Message
        );
        assert_eq!(
            classify_notification(
                "Calendar",
                "Microsoft.Windows.Calendar",
                "Rapat Tim",
                "15 menit lagi"
            ),
            WindowsNotifCategory::Reminder
        );
        assert_eq!(
            classify_notification(
                "Windows Security",
                "Windows.Defender.SecurityCenter",
                "Scan selesai",
                "0 ancaman"
            ),
            WindowsNotifCategory::System
        );
        assert!(is_whatsapp_call_notification(
            "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App",
            "WhatsApp",
            "Budi",
            "Incoming voice call"
        ));
        assert!(!is_whatsapp_call_notification(
            "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App",
            "WhatsApp",
            "Budi",
            "Nanti aku kabari"
        ));
    }

    #[test]
    fn initial_backlog_populates_history_without_popup_and_new_toast_emits_unread() {
        let mut center = NotificationCenterState::default();
        let old = WindowsNotificationItem {
            id: 100,
            app_id: "FreeDownloadManager".into(),
            app_name: "Free Download Manager".into(),
            title: "Selesai".into(),
            body: "file.zip".into(),
            arrival_unix_ms: 1_700_000_000_000,
            category: WindowsNotifCategory::System,
            unread: true,
        };
        let emitted_init = center.ingest_batch(vec![old.clone()], true);
        assert!(emitted_init.is_empty(), "backlog awal tidak boleh spam popup");
        assert_eq!(
            center.items.len(),
            1,
            "backlog tetap tampil di halaman Notifikasi"
        );
        assert_eq!(
            center.unread_count(),
            0,
            "backlog lama tidak bikin badge unread palsu"
        );

        // Toast baru datang (mis. WhatsApp saat ShowBanner=0 menyembunyikan popup Windows)
        let fresh = WindowsNotificationItem {
            id: 101,
            app_id: "5319275A.WhatsAppDesktop!App".into(),
            app_name: "WhatsApp".into(),
            title: "Budi".into(),
            body: "Sudah makan?".into(),
            arrival_unix_ms: 1_700_000_010_000,
            category: WindowsNotifCategory::Message,
            unread: true,
        };
        let emitted_new = center.ingest_batch(vec![fresh.clone(), old], false);
        assert_eq!(emitted_new.len(), 1);
        assert_eq!(emitted_new[0].id, 101);
        assert_eq!(center.unread_count(), 1);
        assert_eq!(center.items[0].id, 101);

        // Filter Pesan & Belum dibaca
        center.filter = NotifFilterTab::Messages;
        assert_eq!(center.filtered_items().len(), 1);
        center.filter = NotifFilterTab::Unread;
        assert_eq!(center.filtered_items().len(), 1);
        center.mark_all_read();
        assert_eq!(center.unread_count(), 0);
        assert!(center.filtered_items().is_empty());
    }

    #[test]
    fn converts_windows_filetime_to_unix_ms() {
        let unix_ms = 1_795_726_018_000_u64;
        let ticks = 116_444_736_000_000_000_i64 + (unix_ms as i64) * 10_000;
        assert_eq!(filetime_to_unix_ms(ticks, 999), unix_ms);
        assert_eq!(filetime_to_unix_ms(0, 999), 999);
    }
}
