// [Diubah oleh Gemini - 2026-11-29] Modul Guard v7: streak, pencapaian, pending 10 menit, persist guard.json atomik, dan orkestrasi pemblokir.
// [Diubah oleh Gemini - 2026-12-01] Tambah aturan ketat 3 tingkat `StrictMode` (`warn` | `force_close` | `lock`; naik langsung berlaku, turun lewat PendingOp::LowerStrictness 10 menit).
use crate::guard_hosts::{
    apply_hosts_file_atomic, default_domains, default_keywords, detect_doh_warnings,
    is_custom_hosts_path, is_dry_run, is_hosts_applied, resolve_guard_dir, resolve_hosts_path,
    validate_domain, HELPER_EXE_NAME, HELPER_INSTALL_DIR, MAX_BLOCKED_DOMAINS, SCHEDULED_TASK_NAME,
};
use chrono::{Local, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const EVENT_GUARD_STATE: &str = "guard://state";
pub const EVENT_GUARD_ACHIEVEMENT: &str = "guard://achievement";
pub const EVENT_GUARD_ALERT: &str = "guard://alert";
pub const EVENT_GUARD_BLOCKER: &str = "guard://blocker";

pub const GUARD_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_DELAY_MS: u64 = 10 * 60 * 1000;
pub const MS_PER_DAY: u64 = 86_400_000;

pub const ACHIEVEMENTS: [&str; 15] = [
    "d1", "d3", "d7", "d14", "d21", "d30", "d60", "d90", "d180", "d365", "r1", "r10", "r50",
    "r100", "best",
];

const DAY_ACHIEVEMENTS: [(&str, u64); 10] = [
    ("d1", 1),
    ("d3", 3),
    ("d7", 7),
    ("d14", 14),
    ("d21", 21),
    ("d30", 30),
    ("d60", 60),
    ("d90", 90),
    ("d180", 180),
    ("d365", 365),
];

const RESIST_ACHIEVEMENTS: [(&str, u64); 4] = [("r1", 1), ("r10", 10), ("r50", 50), ("r100", 100)];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreakInfo {
    pub start_at: u64,
    pub days: u64,
    pub best_days: u64,
    pub resets: u64,
    pub last_reset_at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AchievementStatus {
    pub id: String,
    pub unlocked_at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AchievementUnlockedEvent {
    pub id: String,
    pub unlocked_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuardState {
    pub streak: StreakInfo,
    pub achievements: Vec<AchievementStatus>,
    pub resisted_today: u64,
    pub resisted_total: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrictMode {
    Warn,
    #[default]
    ForceClose,
    Lock,
}

impl StrictMode {
    pub fn rank(self) -> u8 {
        match self {
            Self::Warn => 0,
            Self::ForceClose => 1,
            Self::Lock => 2,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Warn => "warn",
            Self::ForceClose => "force_close",
            Self::Lock => "lock",
        }
    }

    pub fn parse_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "warn" => Some(Self::Warn),
            "force_close" => Some(Self::ForceClose),
            "lock" => Some(Self::Lock),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PendingOp {
    Disable,
    RemoveDomain,
    RemoveKeyword,
    DefaultOff,
    AutoCloseOff,
    LowerStrictness,
    Uninstall,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingChange {
    pub id: String,
    pub op: PendingOp,
    pub value: Option<String>,
    pub requested_at: u64,
    pub effective_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockerStatus {
    pub helper_installed: bool,
    pub enabled: bool,
    pub applied: bool,
    pub default_list: bool,
    pub default_count: usize,
    pub auto_close_tab: bool,
    pub strict_mode: StrictMode,
    pub domains: Vec<String>,
    pub keywords: Vec<String>,
    pub pending: Vec<PendingChange>,
    pub doh_warning: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockerSetArgs {
    pub enabled: Option<bool>,
    pub default_list: Option<bool>,
    pub auto_close_tab: Option<bool>,
    pub strict_mode: Option<StrictMode>,
    pub add_domains: Option<Vec<String>>,
    pub remove_domains: Option<Vec<String>>,
    pub add_keywords: Option<Vec<String>>,
    pub remove_keywords: Option<Vec<String>>,
}

fn default_true() -> bool {
    true
}

fn default_schema_version() -> u32 {
    GUARD_SCHEMA_VERSION
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PersistedBlocker {
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub default_list: bool,
    #[serde(default = "default_true")]
    pub auto_close_tab: bool,
    #[serde(default)]
    pub strict_mode: StrictMode,
    pub domains: Vec<String>,
    pub keywords: Vec<String>,
    pub pending: Vec<PendingChange>,
    pub uninstall_requested: bool,
    pub helper_installed_hint: bool,
    // [Astra 2026-11-29] Tersimpan sampai hosts berhasil diverifikasi.
    pub hosts_dirty: bool,
}

impl Default for PersistedBlocker {
    fn default() -> Self {
        Self {
            enabled: false,
            default_list: true,
            auto_close_tab: true,
            strict_mode: StrictMode::ForceClose,
            domains: Vec::new(),
            keywords: Vec::new(),
            pending: Vec::new(),
            uninstall_requested: false,
            helper_installed_hint: false,
            hosts_dirty: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GuardDoc {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub start_at: u64,
    pub best_days: u64,
    pub prev_record_days: u64,
    pub best_celebrated_start_at: Option<u64>,
    pub resets: u64,
    pub last_reset_at: Option<u64>,
    pub achievements: BTreeMap<String, u64>,
    pub resisted_today: u64,
    pub resisted_date: String,
    pub resisted_total: u64,
    pub alerts_today: u64,
    pub alerts_date: String,
    pub blocker: PersistedBlocker,
}

impl Default for GuardDoc {
    fn default() -> Self {
        Self {
            schema_version: GUARD_SCHEMA_VERSION,
            start_at: 0,
            best_days: 0,
            prev_record_days: 0,
            best_celebrated_start_at: None,
            resets: 0,
            last_reset_at: None,
            achievements: BTreeMap::new(),
            resisted_today: 0,
            resisted_date: String::new(),
            resisted_total: 0,
            alerts_today: 0,
            alerts_date: String::new(),
            blocker: PersistedBlocker::default(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SyncDelta {
    pub state_changed: bool,
    pub blocker_changed: bool,
    pub hosts_needs_sync: bool,
    pub uninstall_due: bool,
    pub newly_unlocked: Vec<AchievementUnlockedEvent>,
}

pub fn now_ms() -> u64 {
    Utc::now().timestamp_millis().max(0) as u64
}

pub fn today_local_str() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

pub fn blocker_delay_ms() -> u64 {
    if let Ok(raw) = std::env::var("GLASS_GUARD_DELAY_SEC") {
        if let Ok(sec) = raw.trim().parse::<u64>() {
            return sec.saturating_mul(1000);
        }
    }
    DEFAULT_DELAY_MS
}

fn normalize_keyword(raw: &str) -> Option<String> {
    // [Astra 2026-11-29]
    let collapsed: String = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    if collapsed.is_empty() || collapsed.len() > 120 {
        None
    } else {
        Some(collapsed)
    }
}

impl GuardDoc {
    pub fn new(now_ms: u64, today: &str) -> Self {
        Self {
            schema_version: GUARD_SCHEMA_VERSION,
            start_at: now_ms,
            best_days: 0,
            prev_record_days: 0,
            best_celebrated_start_at: None,
            resets: 0,
            last_reset_at: None,
            achievements: BTreeMap::new(),
            resisted_today: 0,
            resisted_date: today.to_string(),
            resisted_total: 0,
            alerts_today: 0,
            alerts_date: today.to_string(),
            blocker: PersistedBlocker::default(),
        }
    }

    pub fn current_days(&self, now_ms: u64) -> u64 {
        now_ms.saturating_sub(self.start_at) / MS_PER_DAY
    }

    pub fn to_state(&self, now_ms: u64) -> GuardState {
        let days = self.current_days(now_ms);
        let best_days = self.best_days.max(days);
        let achievements = ACHIEVEMENTS
            .iter()
            .map(|id| AchievementStatus {
                id: (*id).to_string(),
                unlocked_at: self.achievements.get(*id).copied(),
            })
            .collect();
        GuardState {
            streak: StreakInfo {
                start_at: self.start_at,
                days,
                best_days,
                resets: self.resets,
                last_reset_at: self.last_reset_at,
            },
            achievements,
            resisted_today: self.resisted_today,
            resisted_total: self.resisted_total,
        }
    }

    fn evaluate_achievements(&mut self, now_ms: u64) -> Vec<AchievementUnlockedEvent> {
        let mut unlocked = Vec::new();
        let days = self.current_days(now_ms);

        for (id, threshold) in DAY_ACHIEVEMENTS {
            if days >= threshold && !self.achievements.contains_key(id) {
                self.achievements.insert(id.to_string(), now_ms);
                unlocked.push(AchievementUnlockedEvent {
                    id: id.to_string(),
                    unlocked_at: now_ms,
                });
            }
        }

        for (id, threshold) in RESIST_ACHIEVEMENTS {
            if self.resisted_total >= threshold && !self.achievements.contains_key(id) {
                self.achievements.insert(id.to_string(), now_ms);
                unlocked.push(AchievementUnlockedEvent {
                    id: id.to_string(),
                    unlocked_at: now_ms,
                });
            }
        }

        // Pencapaian "best": dibuka sekali per streak baru ketika melampaui rekor streak sebelumnya (> 0).
        if self.prev_record_days > 0
            && days > self.prev_record_days
            && self.best_celebrated_start_at != Some(self.start_at)
        {
            self.best_celebrated_start_at = Some(self.start_at);
            self.achievements.insert("best".to_string(), now_ms);
            unlocked.push(AchievementUnlockedEvent {
                id: "best".to_string(),
                unlocked_at: now_ms,
            });
        }

        if days > self.best_days {
            self.best_days = days;
        }

        unlocked
    }

    /// Sinkronkan pergantian hari lokal, streak/pencapaian, serta eksekusi item pending yang jatuh tempo.
    pub fn sync_time(&mut self, now_ms: u64, today: &str) -> SyncDelta {
        let mut delta = SyncDelta::default();
        let prev_best = self.best_days;

        if self.resisted_date != today {
            // [Astra 2026-11-29]
            delta.state_changed = true;
            self.resisted_today = 0;
            self.resisted_date = today.to_string();
        }
        if self.alerts_date != today {
            self.alerts_today = 0;
            self.alerts_date = today.to_string();
        }

        let newly = self.evaluate_achievements(now_ms);
        if !newly.is_empty() || self.best_days != prev_best {
            delta.state_changed = true;
            delta.newly_unlocked = newly;
        }

        // Eksekusi semua item pending yang sudah jatuh tempo.
        let mut remaining = Vec::with_capacity(self.blocker.pending.len());
        let mut due_items = Vec::new();
        for item in self.blocker.pending.drain(..) {
            if item.effective_at <= now_ms {
                due_items.push(item);
            } else {
                remaining.push(item);
            }
        }
        self.blocker.pending = remaining;

        for item in due_items {
            delta.blocker_changed = true;
            match item.op {
                PendingOp::Disable => {
                    if self.blocker.enabled {
                        self.blocker.enabled = false;
                        delta.hosts_needs_sync = true;
                    }
                }
                PendingOp::DefaultOff => {
                    if self.blocker.default_list {
                        self.blocker.default_list = false;
                        delta.hosts_needs_sync = true;
                    }
                }
                PendingOp::AutoCloseOff => {
                    self.blocker.auto_close_tab = false;
                    self.blocker.strict_mode = StrictMode::Warn;
                }
                PendingOp::LowerStrictness => {
                    if let Some(target) = item.value.as_deref().and_then(StrictMode::parse_str) {
                        if target.rank() < self.blocker.strict_mode.rank() {
                            self.blocker.strict_mode = target;
                            self.blocker.auto_close_tab = target != StrictMode::Warn;
                        }
                    }
                }
                PendingOp::RemoveDomain => {
                    if let Some(ref val) = item.value {
                        let before = self.blocker.domains.len();
                        self.blocker.domains.retain(|d| d != val);
                        if self.blocker.domains.len() != before {
                            delta.hosts_needs_sync = true;
                        }
                    }
                }
                PendingOp::RemoveKeyword => {
                    if let Some(ref val) = item.value {
                        self.blocker.keywords.retain(|k| k != val);
                    }
                }
                PendingOp::Uninstall => {
                    self.blocker.enabled = false;
                    self.blocker.uninstall_requested = true;
                    delta.hosts_needs_sync = true;
                    delta.uninstall_due = true;
                }
            }
        }

        self.blocker.hosts_dirty |= delta.hosts_needs_sync;
        delta.hosts_needs_sync = self.blocker.hosts_dirty;
        delta.uninstall_due |= self.blocker.uninstall_requested;
        delta
    }

    pub fn set_start(
        &mut self,
        start_at: u64,
        now_ms: u64,
        today: &str,
    ) -> Result<SyncDelta, String> {
        if start_at > now_ms {
            return Err("Waktu mulai streak tidak boleh di masa depan".to_string());
        }
        self.start_at = start_at;
        let mut delta = self.sync_time(now_ms, today);
        delta.state_changed = true;
        Ok(delta)
    }

    pub fn reset(&mut self, now_ms: u64, today: &str) -> SyncDelta {
        let cur_days = self.current_days(now_ms);
        if cur_days > self.best_days {
            self.best_days = cur_days;
        }
        self.prev_record_days = self.best_days;
        self.resets = self.resets.saturating_add(1);
        self.last_reset_at = Some(now_ms);
        self.start_at = now_ms;
        self.best_celebrated_start_at = None;
        let mut delta = self.sync_time(now_ms, today);
        delta.state_changed = true;
        delta
    }

    pub fn record_resisted(&mut self, now_ms: u64, today: &str) -> SyncDelta {
        let mut delta = self.sync_time(now_ms, today);
        self.resisted_today = self.resisted_today.saturating_add(1);
        self.resisted_total = self.resisted_total.saturating_add(1);
        let more = self.evaluate_achievements(now_ms);
        delta.newly_unlocked.extend(more);
        delta.state_changed = true;
        delta
    }

    fn enqueue_pending(
        &mut self,
        op: PendingOp,
        value: Option<String>,
        now_ms: u64,
        delay_ms: u64,
    ) {
        if self
            .blocker
            .pending
            .iter()
            .any(|p| p.op == op && p.value == value)
        {
            return;
        }
        self.blocker.pending.push(PendingChange {
            id: uuid::Uuid::new_v4().to_string(),
            op,
            value,
            requested_at: now_ms,
            effective_at: now_ms.saturating_add(delay_ms),
        });
    }

    /// Terapkan perubahan pemblokir: operasi menguatkan langsung berlaku, operasi melemahkan masuk pending 10 menit.
    /// Mengembalikan `Ok(true)` bila daftar hosts perlu segera disinkronkan.
    pub fn apply_blocker_set(
        &mut self,
        args: BlockerSetArgs,
        now_ms: u64,
        delay_ms: u64,
    ) -> Result<bool, String> {
        let mut hosts_needs_sync = false;

        // 1. Validasi semua domain tambahan terlebih dahulu (atomik: gagal sebelum mengubah state).
        let mut validated_adds = Vec::new();
        if let Some(adds) = args.add_domains {
            for raw in adds {
                validated_adds.push(validate_domain(&raw)?);
            }
        }

        // Cek batas 5000 domain (bawaan + user).
        let effective_default = args.default_list.unwrap_or(self.blocker.default_list);
        let default_len = if effective_default {
            default_domains().len()
        } else {
            0
        };
        let mut projected: BTreeSet<String> = self.blocker.domains.iter().cloned().collect();
        for d in &validated_adds {
            projected.insert(d.clone());
        }
        if projected.len() + default_len > MAX_BLOCKED_DOMAINS {
            return Err(format!(
                "Total domain blokir melebihi batas maksimal {MAX_BLOCKED_DOMAINS}"
            ));
        }

        // 2. Operasi menguatkan (langsung berlaku + batalkan pending yang bertentangan).
        for d in validated_adds {
            self.blocker
                .pending
                .retain(|p| !(p.op == PendingOp::RemoveDomain && p.value.as_deref() == Some(&d)));
            if !self.blocker.domains.contains(&d) {
                self.blocker.domains.push(d);
                hosts_needs_sync = true;
            }
        }
        self.blocker.domains.sort();
        self.blocker.domains.dedup();

        if let Some(kws) = args.add_keywords {
            for raw in kws {
                if let Some(kw) = normalize_keyword(&raw) {
                    self.blocker.pending.retain(|p| {
                        !(p.op == PendingOp::RemoveKeyword && p.value.as_deref() == Some(&kw))
                    });
                    if !self.blocker.keywords.contains(&kw) {
                        self.blocker.keywords.push(kw);
                    }
                }
            }
            self.blocker.keywords.sort();
            self.blocker.keywords.dedup();
        }

        if args.default_list == Some(true) {
            self.blocker
                .pending
                .retain(|p| p.op != PendingOp::DefaultOff);
            if !self.blocker.default_list {
                self.blocker.default_list = true;
                hosts_needs_sync = true;
            }
        }

        let requested_mode = args.strict_mode.or_else(|| {
            args.auto_close_tab.map(|flag| {
                if flag {
                    if self.blocker.strict_mode == StrictMode::Warn {
                        StrictMode::ForceClose
                    } else {
                        self.blocker.strict_mode
                    }
                } else {
                    StrictMode::Warn
                }
            })
        });

        if let Some(target_mode) = requested_mode {
            let cur_rank = self.blocker.strict_mode.rank();
            let next_rank = target_mode.rank();
            if next_rank >= cur_rank {
                // Menaikkan level (atau mengembalikan ke level aktif saat ini) langsung berlaku & batalkan pending penurunan.
                self.blocker.pending.retain(|p| {
                    !matches!(p.op, PendingOp::AutoCloseOff | PendingOp::LowerStrictness)
                });
                self.blocker.strict_mode = target_mode;
                self.blocker.auto_close_tab = target_mode != StrictMode::Warn;
            } else {
                // Menurunkan level ketat masuk antrean pending 10 menit (ganti target penurunan lama jika ada).
                self.blocker.pending.retain(|p| {
                    !matches!(p.op, PendingOp::AutoCloseOff | PendingOp::LowerStrictness)
                });
                self.enqueue_pending(
                    PendingOp::LowerStrictness,
                    Some(target_mode.as_str().to_string()),
                    now_ms,
                    delay_ms,
                );
            }
        }

        if args.enabled == Some(true) {
            self.blocker
                .pending
                .retain(|p| !matches!(p.op, PendingOp::Disable | PendingOp::Uninstall));
            self.blocker.uninstall_requested = false;
            if !self.blocker.enabled {
                self.blocker.enabled = true;
                hosts_needs_sync = true;
            }
        }

        // 3. Operasi melemahkan -> masuk antrean pending dengan jeda 10 menit.
        if args.enabled == Some(false) && self.blocker.enabled {
            self.enqueue_pending(PendingOp::Disable, None, now_ms, delay_ms);
        }

        if args.default_list == Some(false) && self.blocker.default_list {
            self.enqueue_pending(PendingOp::DefaultOff, None, now_ms, delay_ms);
        }

        if let Some(removes) = args.remove_domains {
            for raw in removes {
                let target =
                    validate_domain(&raw).unwrap_or_else(|_| raw.trim().to_ascii_lowercase());
                if self.blocker.domains.contains(&target) {
                    self.enqueue_pending(PendingOp::RemoveDomain, Some(target), now_ms, delay_ms);
                }
            }
        }

        if let Some(removes) = args.remove_keywords {
            for raw in removes {
                if let Some(target) = normalize_keyword(&raw) {
                    if self.blocker.keywords.contains(&target) {
                        self.enqueue_pending(
                            PendingOp::RemoveKeyword,
                            Some(target),
                            now_ms,
                            delay_ms,
                        );
                    }
                }
            }
        }

        Ok(hosts_needs_sync)
    }

    pub fn cancel_pending(&mut self, id: &str) -> bool {
        let before = self.blocker.pending.len();
        self.blocker.pending.retain(|p| p.id != id);
        self.blocker.pending.len() != before
    }

    /// Meminta uninstall pemblokir. Mengembalikan `true` jika boleh langsung dieksekusi (blokir tidak aktif),
    /// atau `false` jika masuk pending 10 menit (blokir sedang aktif).
    pub fn request_uninstall(
        &mut self,
        hosts_currently_applied: bool,
        now_ms: u64,
        delay_ms: u64,
    ) -> bool {
        if self.blocker.enabled || hosts_currently_applied {
            self.enqueue_pending(PendingOp::Uninstall, None, now_ms, delay_ms);
            false
        } else {
            self.blocker
                .pending
                .retain(|p| p.op != PendingOp::Uninstall);
            self.blocker.enabled = false;
            self.blocker.uninstall_requested = true;
            true
        }
    }

    pub fn next_pending_deadline(&self) -> Option<u64> {
        self.blocker.pending.iter().map(|p| p.effective_at).min()
    }
}

// [Astra 2026-11-29]
pub(crate) fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Gagal membuat direktori guard: {e}"))?;
    }
    let tmp_name = format!(
        "{}.{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("guard.json"),
        uuid::Uuid::new_v4().simple()
    );
    let tmp_path = path.with_file_name(tmp_name);
    let write_res = (|| -> std::io::Result<()> {
        let mut f = File::create(&tmp_path)?;
        f.write_all(data)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Gagal menulis file sementara guard: {e}"));
    }
    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Gagal mengganti guard.json secara atomik: {e}"));
    }
    Ok(())
}

fn load_or_init_doc(guard_dir: &Path, now: u64, today: &str) -> GuardDoc {
    let main_path = guard_dir.join("guard.json");
    let bak_path = guard_dir.join("guard.bak.json");

    let try_parse = |p: &Path| -> Option<GuardDoc> {
        let bytes = fs::read(p).ok()?;
        let mut doc: GuardDoc = serde_json::from_slice(&bytes).ok()?;
        if doc.schema_version == 0 {
            doc.schema_version = GUARD_SCHEMA_VERSION;
        }
        if doc.start_at == 0 {
            doc.start_at = now;
        }
        if doc.resisted_date.is_empty() {
            doc.resisted_date = today.to_string();
        }
        if doc.alerts_date.is_empty() {
            doc.alerts_date = today.to_string();
        }
        Some(doc)
    };

    if let Some(doc) = try_parse(&main_path) {
        return doc;
    }
    if let Some(doc) = try_parse(&bak_path) {
        if let Ok(bytes) = serde_json::to_vec_pretty(&doc) {
            let _ = write_atomic(&main_path, &bytes);
        }
        return doc;
    }
    let fresh = GuardDoc::new(now, today);
    if let Ok(bytes) = serde_json::to_vec_pretty(&fresh) {
        let _ = write_atomic(&main_path, &bytes);
    }
    fresh
}

fn save_doc(guard_dir: &Path, doc: &GuardDoc) -> Result<(), String> {
    let main_path = guard_dir.join("guard.json");
    let bak_path = guard_dir.join("guard.bak.json");
    let encoded =
        serde_json::to_vec_pretty(doc).map_err(|e| format!("Gagal serialisasi guard.json: {e}"))?;
    if let Ok(existing) = fs::read(&main_path) {
        if serde_json::from_slice::<GuardDoc>(&existing).is_ok() {
            let _ = write_atomic(&bak_path, &existing);
        }
    }
    write_atomic(&main_path, &encoded)
}

#[cfg(windows)]
fn run_schtasks_hidden(args: &[&str]) -> Result<(), String> {
    let mut cmd = Command::new("schtasks");
    cmd.args(args);
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd
        .output()
        .map_err(|e| format!("Gagal menjalankan schtasks: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let std_out = String::from_utf8_lossy(&out.stdout);
        let detail = if !err.trim().is_empty() {
            err.trim()
        } else {
            std_out.trim()
        };
        return Err(format!("schtasks gagal: {detail}"));
    }
    Ok(())
}

#[cfg(windows)]
fn run_helper_elevated(helper_exe: &Path, params: &str) -> Result<(), String> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_CANCELLED};
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let verb = HSTRING::from("runas");
    let file = HSTRING::from(helper_exe.as_os_str());
    let args = HSTRING::from(params);

    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: windows::core::PCWSTR(verb.as_ptr()),
        lpFile: windows::core::PCWSTR(file.as_ptr()),
        lpParameters: windows::core::PCWSTR(args.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };

    unsafe {
        if ShellExecuteExW(&mut info).is_err() {
            let err = GetLastError();
            if err == ERROR_CANCELLED {
                return Err("uac_denied".to_string());
            }
            return Err(format!(
                "Gagal menjalankan helper dengan izin admin (kode {})",
                err.0
            ));
        }

        if !info.hProcess.is_invalid() {
            // Tunggu maksimal 30 detik agar helper selesai menyalin & mendaftarkan task.
            let _ = WaitForSingleObject(info.hProcess, 30_000);
            let mut exit_code: u32 = 0;
            let got = GetExitCodeProcess(info.hProcess, &mut exit_code).is_ok();
            let _ = CloseHandle(info.hProcess);
            if got && exit_code != 0 && exit_code != INFINITE {
                return Err(format!("Helper keluar dengan kode error {exit_code}"));
            }
        }
    }
    Ok(())
}

fn locate_bundled_helper_exe() -> Result<PathBuf, String> {
    let cur = std::env::current_exe()
        .map_err(|e| format!("Gagal menentukan lokasi glass-island.exe: {e}"))?;
    let dir = cur
        .parent()
        .ok_or_else(|| "Direktori executable tidak valid".to_string())?;
    let candidate = dir.join(HELPER_EXE_NAME);
    if candidate.is_file() {
        return Ok(candidate);
    }
    // Fallback untuk layout dev/test (mis. target/debug/deps -> target/debug).
    if let Some(parent) = dir.parent() {
        let up = parent.join(HELPER_EXE_NAME);
        if up.is_file() {
            return Ok(up);
        }
    }
    Err(format!(
        "Binary helper {} tidak ditemukan di sebelah executable",
        HELPER_EXE_NAME
    ))
}

pub struct GuardManager {
    guard_dir: PathBuf,
    hosts_path: PathBuf,
    custom_hosts: bool,
    dry_run: bool,
    default_domains: Vec<String>,
    default_keywords: Vec<String>,
    doc: Mutex<GuardDoc>,
    hosts_io: Mutex<()>,
    doh_cache: Mutex<Option<(Instant, Vec<String>)>>,
    wake: Arc<Notify>,
}

impl GuardManager {
    pub fn new(app_data_dir: &Path) -> Self {
        let guard_dir = resolve_guard_dir(app_data_dir);
        let hosts_path = resolve_hosts_path();
        let custom_hosts = is_custom_hosts_path();
        let dry_run = is_dry_run();
        Self::with_paths(guard_dir, hosts_path, custom_hosts, dry_run)
    }

    pub fn with_paths(
        guard_dir: PathBuf,
        hosts_path: PathBuf,
        custom_hosts: bool,
        dry_run: bool,
    ) -> Self {
        let now = now_ms();
        let today = today_local_str();
        let mut doc = load_or_init_doc(&guard_dir, now, &today);
        let delta = doc.sync_time(now, &today);
        if delta.state_changed || delta.blocker_changed {
            let _ = save_doc(&guard_dir, &doc);
        }

        let mgr = Self {
            guard_dir,
            hosts_path,
            custom_hosts,
            dry_run,
            default_domains: default_domains(),
            default_keywords: default_keywords(),
            doc: Mutex::new(doc),
            hosts_io: Mutex::new(()),
            doh_cache: Mutex::new(None),
            wake: Arc::new(Notify::new()),
        };

        // Eksekusi pending yang jatuh tempo saat app sempat mati (restart).
        if delta.uninstall_due {
            let _ = mgr.execute_uninstall_now();
        } else if delta.hosts_needs_sync {
            let _ = mgr.apply_hosts_now();
        }

        mgr
    }

    pub fn guard_dir(&self) -> &Path {
        &self.guard_dir
    }

    pub fn wake_handle(&self) -> Arc<Notify> {
        self.wake.clone()
    }

    pub fn wake_loop(&self) {
        self.wake.notify_one();
    }

    fn config_path(&self) -> PathBuf {
        self.guard_dir.join("guard.json")
    }

    fn status_path(&self) -> PathBuf {
        // [Astra 2026-11-29]
        if self.custom_hosts || self.dry_run {
            self.guard_dir.join("helper-status.json")
        } else {
            Path::new(HELPER_INSTALL_DIR).join("helper-status.json")
        }
    }

    fn effective_domains_for(&self, doc: &GuardDoc) -> Vec<String> {
        let mut set = BTreeSet::new();
        if doc.blocker.default_list {
            for d in &self.default_domains {
                set.insert(d.clone());
            }
        }
        for d in &doc.blocker.domains {
            set.insert(d.clone());
        }
        set.into_iter().collect()
    }

    /// Snapshot domain yang diawasi (bawaan + user) untuk guard_watch & screentime.
    pub fn watched_domains_set(&self) -> HashSet<String> {
        let Ok(doc) = self.doc.lock() else {
            return HashSet::new();
        };
        let mut set = HashSet::new();
        if doc.blocker.default_list {
            for d in &self.default_domains {
                set.insert(d.clone());
            }
        }
        for d in &doc.blocker.domains {
            set.insert(d.clone());
        }
        set
    }

    /// Snapshot kata kunci yang diawasi (bawaan + user) untuk guard_watch.
    pub fn watched_keywords(&self) -> Vec<String> {
        let Ok(doc) = self.doc.lock() else {
            return Vec::new();
        };
        let mut out = self.default_keywords.clone();
        for k in &doc.blocker.keywords {
            if !out.contains(k) {
                out.push(k.clone());
            }
        }
        out
    }

    /// Mode aturan ketat aktif (`warn` | `force_close` | `lock`).
    pub fn strict_mode(&self) -> StrictMode {
        self.doc
            .lock()
            .map(|doc| doc.blocker.strict_mode)
            .unwrap_or(StrictMode::ForceClose)
    }

    /// Catat jumlah peringatan hari ini saja (privasi: tanpa isi judul/URL/kata pencarian).
    pub fn record_alert_count(&self) {
        let today = today_local_str();
        if let Ok(mut doc) = self.doc.lock() {
            if doc.alerts_date != today {
                doc.alerts_today = 0;
                doc.alerts_date = today;
            }
            doc.alerts_today = doc.alerts_today.saturating_add(1);
            let _ = save_doc(&self.guard_dir, &doc);
        }
    }

    fn detect_doh_cached(&self) -> Vec<String> {
        if let Ok(mut cache) = self.doh_cache.lock() {
            if let Some((at, ref list)) = *cache {
                if at.elapsed() < Duration::from_secs(30) {
                    return list.clone();
                }
            }
            let fresh = detect_doh_warnings();
            *cache = Some((Instant::now(), fresh.clone()));
            return fresh;
        }
        detect_doh_warnings()
    }

    fn is_helper_installed(&self, doc: &GuardDoc) -> bool {
        if self.dry_run || self.custom_hosts {
            return doc.blocker.helper_installed_hint;
        }
        let installed_exe = Path::new(HELPER_INSTALL_DIR).join(HELPER_EXE_NAME);
        if !installed_exe.is_file() {
            return false;
        }
        #[cfg(windows)]
        {
            run_schtasks_hidden(&["/query", "/tn", SCHEDULED_TASK_NAME]).is_ok()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    fn check_hosts_applied(&self, doc: &GuardDoc) -> bool {
        let Ok(content) = fs::read_to_string(&self.hosts_path) else {
            return false;
        };
        let expected = self.effective_domains_for(doc);
        is_hosts_applied(&content, doc.blocker.enabled, &expected)
    }

    fn build_blocker_status(&self, doc: &GuardDoc) -> BlockerStatus {
        BlockerStatus {
            helper_installed: self.is_helper_installed(doc),
            enabled: doc.blocker.enabled,
            applied: self.check_hosts_applied(doc),
            default_list: doc.blocker.default_list,
            default_count: self.default_domains.len(),
            auto_close_tab: doc.blocker.strict_mode != StrictMode::Warn,
            strict_mode: doc.blocker.strict_mode,
            domains: doc.blocker.domains.clone(),
            keywords: doc.blocker.keywords.clone(),
            pending: doc.blocker.pending.clone(),
            doh_warning: self.detect_doh_cached(),
        }
    }

    // [Astra 2026-11-29] Serialisasi penulisan dan periksa dokumen terbaru sebelum mengakui hasil.
    fn apply_hosts_now(&self) -> Result<(), String> {
        let _io = self.hosts_io.lock().map_err(|_| "Lock hosts terganggu")?;
        self.run_apply()?;
        let mut doc = self.doc.lock().map_err(|_| "Lock guard terganggu")?;
        if doc.blocker.hosts_dirty && self.check_hosts_applied(&doc) {
            doc.blocker.hosts_dirty = false;
            save_doc(&self.guard_dir, &doc)?;
        }
        Ok(())
    }

    fn run_apply(&self) -> Result<(), String> {
        let (enabled, domains, helper_ok) = {
            let doc = self.doc.lock().map_err(|_| "Lock guard terganggu")?;
            (
                doc.blocker.enabled,
                self.effective_domains_for(&doc),
                self.is_helper_installed(&doc),
            )
        };

        if self.custom_hosts {
            if self.dry_run {
                return Ok(());
            }
            if enabled {
                apply_hosts_file_atomic(&self.hosts_path, Some(&domains))?;
            } else {
                apply_hosts_file_atomic(&self.hosts_path, None)?;
            }
            return Ok(());
        }

        if self.dry_run {
            println!("[glass-island-guard dry-run] schtasks /run /tn {SCHEDULED_TASK_NAME}");
            return Ok(());
        }

        if !helper_ok {
            // Belum dipasang dengan UAC -> status `applied` akan membaca hosts dan bernilai false.
            return Ok(());
        }

        #[cfg(windows)]
        {
            let started = now_ms();
            run_schtasks_hidden(&["/run", "/tn", SCHEDULED_TASK_NAME])?;
            // Tunggu singkat sampai helper selesai memperbarui status atau hosts terverifikasi.
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline {
                if let Ok(raw) = fs::read_to_string(self.status_path()) {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                        if v.get("updatedAt").and_then(|u| u.as_u64()).unwrap_or(0) >= started {
                            if v.get("ok").and_then(|b| b.as_bool()) == Some(false) {
                                let err = v
                                    .get("error")
                                    .and_then(|e| e.as_str())
                                    .unwrap_or("Helper gagal menerapkan hosts");
                                return Err(err.to_string());
                            }
                            break;
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(120));
            }
        }
        Ok(())
    }

    fn execute_uninstall_now(&self) -> Result<(), String> {
        let _io = self.hosts_io.lock().map_err(|_| "Lock hosts terganggu")?;
        if self.custom_hosts {
            if !self.dry_run {
                apply_hosts_file_atomic(&self.hosts_path, None)?;
            }
            if let Ok(mut doc) = self.doc.lock() {
                doc.blocker.enabled = false;
                doc.blocker.uninstall_requested = false;
                doc.blocker.helper_installed_hint = false;
                doc.blocker.hosts_dirty = false;
                let _ = save_doc(&self.guard_dir, &doc);
            }
            return Ok(());
        }

        if self.dry_run {
            println!("[glass-island-guard dry-run] uninstall: remove hosts + schtasks /delete /tn {SCHEDULED_TASK_NAME} /f");
            if let Ok(mut doc) = self.doc.lock() {
                doc.blocker.enabled = false;
                doc.blocker.uninstall_requested = false;
                doc.blocker.helper_installed_hint = false;
                doc.blocker.hosts_dirty = false;
                let _ = save_doc(&self.guard_dir, &doc);
            }
            return Ok(());
        }

        // Jalankan task elevated yang sudah terpasang untuk melepas hosts & menghapus task tanpa UAC ulang.
        let helper_ok = self
            .doc
            .lock()
            .map(|d| self.is_helper_installed(&d))
            .unwrap_or(false);
        if helper_ok {
            #[cfg(windows)]
            {
                self.run_apply()?;
                let doc = self.doc.lock().map_err(|_| "Lock guard terganggu")?;
                if self.is_helper_installed(&doc) || !self.check_hosts_applied(&doc) {
                    return Err("Pelepasan task atau hosts belum terverifikasi".into());
                }
            }
        }
        if let Ok(mut doc) = self.doc.lock() {
            doc.blocker.enabled = false;
            doc.blocker.uninstall_requested = false;
            doc.blocker.helper_installed_hint = false;
            doc.blocker.hosts_dirty = false;
            let _ = save_doc(&self.guard_dir, &doc);
        }
        Ok(())
    }

    pub fn get_state(&self) -> Result<(GuardState, SyncDelta), String> {
        let now = now_ms();
        let today = today_local_str();
        let mut doc = self.doc.lock().map_err(|_| "Lock guard terganggu")?;
        let delta = doc.sync_time(now, &today);
        if delta.state_changed || delta.blocker_changed {
            save_doc(&self.guard_dir, &doc)?;
        }
        self.finish_state_change(doc, now, delta)
    }

    pub fn set_start(&self, start_at: u64) -> Result<(GuardState, SyncDelta), String> {
        let now = now_ms();
        let today = today_local_str();
        let mut doc = self.doc.lock().map_err(|_| "Lock guard terganggu")?;
        let delta = doc.set_start(start_at, now, &today)?;
        save_doc(&self.guard_dir, &doc)?;
        self.finish_state_change(doc, now, delta)
    }

    pub fn reset(&self) -> Result<(GuardState, SyncDelta), String> {
        let now = now_ms();
        let today = today_local_str();
        let mut doc = self.doc.lock().map_err(|_| "Lock guard terganggu")?;
        let delta = doc.reset(now, &today);
        save_doc(&self.guard_dir, &doc)?;
        self.finish_state_change(doc, now, delta)
    }

    pub fn resisted(&self) -> Result<(GuardState, SyncDelta), String> {
        let now = now_ms();
        let today = today_local_str();
        let mut doc = self.doc.lock().map_err(|_| "Lock guard terganggu")?;
        let delta = doc.record_resisted(now, &today);
        save_doc(&self.guard_dir, &doc)?;
        self.finish_state_change(doc, now, delta)
    }

    // [Astra 2026-11-29]
    fn finish_state_change(
        &self,
        doc: std::sync::MutexGuard<'_, GuardDoc>,
        now: u64,
        delta: SyncDelta,
    ) -> Result<(GuardState, SyncDelta), String> {
        let state = doc.to_state(now);
        drop(doc);
        if delta.uninstall_due {
            self.execute_uninstall_now()?;
        } else if delta.hosts_needs_sync {
            self.apply_hosts_now()?;
        }
        Ok((state, delta))
    }

    pub fn blocker_status(&self) -> Result<(BlockerStatus, SyncDelta), String> {
        let now = now_ms();
        let today = today_local_str();
        let delta = {
            let mut doc = self.doc.lock().map_err(|_| "Lock guard terganggu")?;
            let d = doc.sync_time(now, &today);
            if d.state_changed || d.blocker_changed {
                save_doc(&self.guard_dir, &doc)?;
            }
            d
        };
        if delta.uninstall_due {
            let _ = self.execute_uninstall_now();
        } else if delta.hosts_needs_sync {
            let _ = self.apply_hosts_now();
        }
        let doc = self.doc.lock().map_err(|_| "Lock guard terganggu")?;
        Ok((self.build_blocker_status(&doc), delta))
    }

    pub fn blocker_install(&self) -> Result<BlockerStatus, String> {
        // Pastikan guard.json tersimpan dengan enabled=true sebelum helper dijalankan.
        {
            let mut doc = self.doc.lock().map_err(|_| "Lock guard terganggu")?;
            doc.blocker.uninstall_requested = false;
            doc.blocker.enabled = true;
            save_doc(&self.guard_dir, &doc)?;
        }

        if self.dry_run {
            println!(
                "[glass-island-guard dry-run] ShellExecuteExW runas glass-island-guard.exe install --config \"{}\" --status \"{}\"",
                self.config_path().display(),
                self.status_path().display()
            );
            let mut doc = self.doc.lock().map_err(|_| "Lock guard terganggu")?;
            doc.blocker.helper_installed_hint = true;
            save_doc(&self.guard_dir, &doc)?;
            return Ok(self.build_blocker_status(&doc));
        }

        if self.custom_hosts {
            {
                let mut doc = self.doc.lock().map_err(|_| "Lock guard terganggu")?;
                doc.blocker.helper_installed_hint = true;
                save_doc(&self.guard_dir, &doc)?;
            }
            self.apply_hosts_now()?;
            let doc = self.doc.lock().map_err(|_| "Lock guard terganggu")?;
            return Ok(self.build_blocker_status(&doc));
        }

        #[cfg(windows)]
        {
            let helper_exe = locate_bundled_helper_exe()?;
            let params = format!(
                "install --config \"{}\" --status \"{}\"",
                self.config_path().display(),
                self.status_path().display()
            );
            if let Err(err) = run_helper_elevated(&helper_exe, &params) {
                // Jika UAC ditolak, kembalikan enabled ke false bila hosts belum terpasang.
                if err == "uac_denied" {
                    if let Ok(mut doc) = self.doc.lock() {
                        if !self.check_hosts_applied(&doc) {
                            doc.blocker.enabled = false;
                            let _ = save_doc(&self.guard_dir, &doc);
                        }
                    }
                }
                return Err(err);
            }
        }

        let doc = self.doc.lock().map_err(|_| "Lock guard terganggu")?;
        Ok(self.build_blocker_status(&doc))
    }

    pub fn blocker_uninstall(&self) -> Result<BlockerStatus, String> {
        let now = now_ms();
        let delay = blocker_delay_ms();
        let execute_now = {
            let mut doc = self.doc.lock().map_err(|_| "Lock guard terganggu")?;
            // [Astra 2026-11-29] applied juga true ketika hosts sudah bersih.
            let applied_now = fs::read_to_string(&self.hosts_path)
                .map_err(|e| format!("Gagal memeriksa hosts: {e}"))?
                .lines()
                .any(|line| line.trim() == crate::guard_hosts::MARK_START);
            let immediate = doc.request_uninstall(applied_now, now, delay);
            save_doc(&self.guard_dir, &doc)?;
            immediate
        };
        if execute_now {
            self.execute_uninstall_now()?;
        } else {
            self.wake_loop();
        }
        let doc = self.doc.lock().map_err(|_| "Lock guard terganggu")?;
        Ok(self.build_blocker_status(&doc))
    }

    pub fn blocker_set(&self, args: BlockerSetArgs) -> Result<BlockerStatus, String> {
        let now = now_ms();
        let today = today_local_str();
        let delay = blocker_delay_ms();
        let (hosts_sync, due_uninstall) = {
            let mut doc = self.doc.lock().map_err(|_| "Lock guard terganggu")?;
            // [Astra 2026-11-29] Validasi dan simpan sebelum mengganti state yang dibagikan.
            let mut updated = doc.clone();
            let due = updated.sync_time(now, &today);
            let immediate_sync = updated.apply_blocker_set(args, now, delay)?;
            updated.blocker.hosts_dirty |= immediate_sync;
            save_doc(&self.guard_dir, &updated)?;
            *doc = updated;
            (immediate_sync || due.hosts_needs_sync, due.uninstall_due)
        };
        if due_uninstall {
            self.execute_uninstall_now()?;
        } else if hosts_sync {
            self.apply_hosts_now()?;
        }
        self.wake_loop();
        let doc = self.doc.lock().map_err(|_| "Lock guard terganggu")?;
        Ok(self.build_blocker_status(&doc))
    }

    pub fn pending_cancel(&self, id: &str) -> Result<BlockerStatus, String> {
        let mut doc = self.doc.lock().map_err(|_| "Lock guard terganggu")?;
        let changed = doc.cancel_pending(id);
        if changed {
            save_doc(&self.guard_dir, &doc)?;
        }
        let status = self.build_blocker_status(&doc);
        drop(doc);
        if changed {
            self.wake_loop();
        }
        Ok(status)
    }

    pub fn next_timer_wait(&self) -> Duration {
        let now = now_ms();
        let mut wait_ms = 60_000u64;
        if let Ok(doc) = self.doc.lock() {
            if let Some(deadline) = doc.next_pending_deadline() {
                let rem = deadline.saturating_sub(now);
                wait_ms = wait_ms.min(rem.max(100));
            }
        }
        Duration::from_millis(wait_ms)
    }

    pub fn tick_and_emit(&self, app: &AppHandle) {
        let now = now_ms();
        let today = today_local_str();
        let (delta, state_opt, blocker_opt) = {
            let Ok(mut doc) = self.doc.lock() else {
                return;
            };
            let delta = doc.sync_time(now, &today);
            if delta.state_changed || delta.blocker_changed {
                let _ = save_doc(&self.guard_dir, &doc);
            }
            let st = if delta.state_changed {
                Some(doc.to_state(now))
            } else {
                None
            };
            (delta, st, doc.blocker.pending.len())
        };
        let _ = blocker_opt;

        if delta.uninstall_due {
            let _ = self.execute_uninstall_now();
        } else if delta.hosts_needs_sync {
            let _ = self.apply_hosts_now();
        }

        if let Some(state) = state_opt {
            let _ = app.emit(EVENT_GUARD_STATE, &state);
        }
        for ach in delta.newly_unlocked {
            let _ = app.emit(EVENT_GUARD_ACHIEVEMENT, &ach);
        }
        if delta.blocker_changed {
            let status = self.doc.lock().ok().map(|doc| self.build_blocker_status(&doc));
            if let Some(status) = status {
                emit_blocker(app, &status);
            }
        }
    }
}

fn emit_blocker(app: &AppHandle, status: &BlockerStatus) {
    let monitor = app.state::<crate::guard_watch_native::Monitor>();
    monitor.sync_history(&app.state::<GuardManager>());
    monitor.configure();
    let _ = app.emit(EVENT_GUARD_BLOCKER, status);
}

fn emit_state_delta(app: &AppHandle, state: &GuardState, delta: &SyncDelta) {
    let _ = app.emit(EVENT_GUARD_STATE, state);
    for ach in &delta.newly_unlocked {
        let _ = app.emit(EVENT_GUARD_ACHIEVEMENT, ach);
    }
}

pub fn spawn_guard_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let wake = app.state::<GuardManager>().wake_handle();
        loop {
            let wait = app.state::<GuardManager>().next_timer_wait();
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = wake.notified() => {}
            }
            app.state::<GuardManager>().tick_and_emit(&app);
        }
    });
}

#[tauri::command]
pub async fn guard_state(app: AppHandle) -> Result<GuardState, String> {
    let app_clone = app.clone();
    tokio::task::spawn_blocking(move || {
        let mgr = app_clone.state::<GuardManager>();
        let (state, delta) = mgr.get_state()?;
        if delta.state_changed {
            emit_state_delta(&app_clone, &state, &delta);
        }
        Ok(state)
    })
    .await
    .map_err(|e| format!("Gagal memuat guard_state: {e}"))?
}

#[tauri::command]
pub async fn guard_set_start(app: AppHandle, start_at: u64) -> Result<GuardState, String> {
    let app_clone = app.clone();
    tokio::task::spawn_blocking(move || {
        let mgr = app_clone.state::<GuardManager>();
        let (state, delta) = mgr.set_start(start_at)?;
        emit_state_delta(&app_clone, &state, &delta);
        Ok(state)
    })
    .await
    .map_err(|e| format!("Gagal mengatur startAt: {e}"))?
}

#[tauri::command]
pub async fn guard_reset(app: AppHandle) -> Result<GuardState, String> {
    let app_clone = app.clone();
    tokio::task::spawn_blocking(move || {
        let mgr = app_clone.state::<GuardManager>();
        let (state, delta) = mgr.reset()?;
        emit_state_delta(&app_clone, &state, &delta);
        Ok(state)
    })
    .await
    .map_err(|e| format!("Gagal mereset streak: {e}"))?
}

#[tauri::command]
pub async fn guard_resisted(app: AppHandle) -> Result<GuardState, String> {
    let app_clone = app.clone();
    tokio::task::spawn_blocking(move || {
        let mgr = app_clone.state::<GuardManager>();
        let (state, delta) = mgr.resisted()?;
        emit_state_delta(&app_clone, &state, &delta);
        Ok(state)
    })
    .await
    .map_err(|e| format!("Gagal mencatat resisted: {e}"))?
}

#[tauri::command]
pub async fn guard_blocker_status(app: AppHandle) -> Result<BlockerStatus, String> {
    let app_clone = app.clone();
    tokio::task::spawn_blocking(move || {
        let mgr = app_clone.state::<GuardManager>();
        let (status, delta) = mgr.blocker_status()?;
        if delta.blocker_changed {
            emit_blocker(&app_clone, &status);
        }
        Ok(status)
    })
    .await
    .map_err(|e| format!("Gagal memuat blocker status: {e}"))?
}

#[tauri::command]
pub async fn guard_blocker_install(app: AppHandle) -> Result<BlockerStatus, String> {
    let app_clone = app.clone();
    tokio::task::spawn_blocking(move || {
        let mgr = app_clone.state::<GuardManager>();
        let status = mgr.blocker_install()?;
        emit_blocker(&app_clone, &status);
        Ok(status)
    })
    .await
    .map_err(|e| format!("Gagal memasang pemblokir: {e}"))?
}

#[tauri::command]
pub async fn guard_blocker_uninstall(app: AppHandle) -> Result<BlockerStatus, String> {
    let app_clone = app.clone();
    tokio::task::spawn_blocking(move || {
        let mgr = app_clone.state::<GuardManager>();
        let status = mgr.blocker_uninstall()?;
        emit_blocker(&app_clone, &status);
        Ok(status)
    })
    .await
    .map_err(|e| format!("Gagal melepas pemblokir: {e}"))?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn guard_blocker_set(
    app: AppHandle,
    enabled: Option<bool>,
    default_list: Option<bool>,
    auto_close_tab: Option<bool>,
    strict_mode: Option<StrictMode>,
    add_domains: Option<Vec<String>>,
    remove_domains: Option<Vec<String>>,
    add_keywords: Option<Vec<String>>,
    remove_keywords: Option<Vec<String>>,
) -> Result<BlockerStatus, String> {
    let args = BlockerSetArgs {
        enabled,
        default_list,
        auto_close_tab,
        strict_mode,
        add_domains,
        remove_domains,
        add_keywords,
        remove_keywords,
    };
    let app_clone = app.clone();
    tokio::task::spawn_blocking(move || {
        let mgr = app_clone.state::<GuardManager>();
        let status = mgr.blocker_set(args)?;
        emit_blocker(&app_clone, &status);
        Ok(status)
    })
    .await
    .map_err(|e| format!("Gagal mengubah pemblokir: {e}"))?
}

#[tauri::command]
pub async fn guard_pending_cancel(app: AppHandle, id: String) -> Result<BlockerStatus, String> {
    let app_clone = app.clone();
    tokio::task::spawn_blocking(move || {
        let mgr = app_clone.state::<GuardManager>();
        let status = mgr.pending_cancel(&id)?;
        emit_blocker(&app_clone, &status);
        Ok(status)
    })
    .await
    .map_err(|e| format!("Gagal membatalkan pending: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streak_days_achievements_and_best_record_work_correctly() {
        let t0: u64 = 1_764_400_000_000;
        let mut doc = GuardDoc::new(t0, "2026-11-29");
        let st0 = doc.to_state(t0);
        assert_eq!(st0.streak.days, 0);
        assert_eq!(st0.achievements.len(), 15);
        assert_eq!(st0.achievements[0].id, "d1");
        assert_eq!(st0.achievements[14].id, "best");

        // Future startAt ditolak.
        assert!(doc.set_start(t0 + 1000, t0, "2026-11-29").is_err());

        // Set start 7 hari lalu -> d1, d3, d7 terbuka; best belum karena belum memecahkan rekor sebelumnya.
        let delta = doc
            .set_start(t0 - 7 * MS_PER_DAY - 1000, t0, "2026-11-29")
            .unwrap();
        let ids: Vec<&str> = delta.newly_unlocked.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["d1", "d3", "d7"]);
        let st = doc.to_state(t0);
        assert_eq!(st.streak.days, 7);
        assert_eq!(st.streak.best_days, 7);

        // Relapse/reset -> resets=1, days=0, bestDays tetap 7.
        doc.reset(t0 + 5000, "2026-11-29");
        let st_reset = doc.to_state(t0 + 5000);
        assert_eq!(st_reset.streak.days, 0);
        assert_eq!(st_reset.streak.best_days, 7);
        assert_eq!(st_reset.streak.resets, 1);
        assert_eq!(st_reset.streak.last_reset_at, Some(t0 + 5000));

        // 8 hari setelah reset -> melampaui rekor lama 7 hari -> pencapaian "best" terbuka SEKALI!
        let t8 = t0 + 5000 + 8 * MS_PER_DAY;
        let delta_best = doc.sync_time(t8, "2026-12-07");
        assert!(delta_best.newly_unlocked.iter().any(|a| a.id == "best"));
        assert_eq!(doc.to_state(t8).streak.best_days, 8);

        // Hari ke-9 di streak yang sama TIDAK membuka ulang "best".
        let t9 = t0 + 5000 + 9 * MS_PER_DAY;
        let delta_day9 = doc.sync_time(t9, "2026-12-08");
        assert!(!delta_day9.newly_unlocked.iter().any(|a| a.id == "best"));
    }

    #[test]
    fn resisted_resets_daily_on_local_day_change_and_unlocks_r_achievements() {
        let t0: u64 = 1_764_400_000_000;
        let mut doc = GuardDoc::new(t0, "2026-11-29");
        let d1 = doc.record_resisted(t0, "2026-11-29");
        assert!(d1.newly_unlocked.iter().any(|a| a.id == "r1"));
        assert_eq!(doc.to_state(t0).resisted_today, 1);
        assert_eq!(doc.to_state(t0).resisted_total, 1);

        // Ganti hari lokal -> resistedToday kembali 0, resistedTotal tetap 1.
        let d_next = doc.sync_time(t0 + MS_PER_DAY, "2026-11-30");
        assert!(d_next.state_changed);
        assert_eq!(doc.to_state(t0 + MS_PER_DAY).resisted_today, 0);
        assert_eq!(doc.to_state(t0 + MS_PER_DAY).resisted_total, 1);

        for i in 0..9 {
            doc.record_resisted(t0 + MS_PER_DAY + i * 1000, "2026-11-30");
        }
        let st = doc.to_state(t0 + MS_PER_DAY + 10_000);
        assert_eq!(st.resisted_today, 9);
        assert_eq!(st.resisted_total, 10);
        assert!(st
            .achievements
            .iter()
            .any(|a| a.id == "r10" && a.unlocked_at.is_some()));
    }

    #[test]
    fn blocker_strengthening_is_immediate_weakening_waits_10_min_and_can_be_canceled() {
        let t0: u64 = 1_764_400_000_000;
        let mut doc = GuardDoc::new(t0, "2026-11-29");

        // Menguatkan: nyalakan blokir + tambah domain & kata kunci -> langsung berlaku!
        let sync_hosts = doc
            .apply_blocker_set(
                BlockerSetArgs {
                    enabled: Some(true),
                    add_domains: Some(vec!["Example.com".to_string()]),
                    add_keywords: Some(vec!["Contoh".to_string()]),
                    ..Default::default()
                },
                t0,
                DEFAULT_DELAY_MS,
            )
            .unwrap();
        assert!(sync_hosts);
        assert!(doc.blocker.pending.is_empty());

        // Melemahkan: matikan blokir + hapus domain + matikan defaultList -> masuk pending 10 menit!
        let sync_hosts2 = doc
            .apply_blocker_set(
                BlockerSetArgs {
                    enabled: Some(false),
                    default_list: Some(false),
                    remove_domains: Some(vec!["example.com".to_string()]),
                    remove_keywords: Some(vec!["contoh".to_string()]),
                    ..Default::default()
                },
                t0 + 1000,
                DEFAULT_DELAY_MS,
            )
            .unwrap();
        assert!(!sync_hosts2);
        assert_eq!(doc.blocker.pending.len(), 4);
        for p in &doc.blocker.pending {
            assert_eq!(p.requested_at, t0 + 1000);
            assert_eq!(p.effective_at, t0 + 1000 + DEFAULT_DELAY_MS);
        }

        // Batalkan pending "disable" -> tetap tersisa 3.
        let disable_id = doc
            .blocker
            .pending
            .iter()
            .find(|p| p.op == PendingOp::Disable)
            .unwrap()
            .id
            .clone();
        assert!(doc.cancel_pending(&disable_id));
        assert_eq!(doc.blocker.pending.len(), 3);

        // Sebelum jatuh tempo (9 mnt 59 dtk) -> belum dieksekusi.
        let before = doc.sync_time(t0 + 1000 + DEFAULT_DELAY_MS - 1000, "2026-11-29");
        assert!(!before.blocker_changed);
        assert_eq!(doc.blocker.pending.len(), 3);

        // Jatuh tempo -> 3 pending dieksekusi sekaligus!
        let due = doc.sync_time(t0 + 1000 + DEFAULT_DELAY_MS, "2026-11-29");
        assert!(due.blocker_changed);
        assert!(doc.blocker.pending.is_empty());
        assert!(doc.blocker.enabled); // disable tadi dibatalkan!
        assert!(!doc.blocker.default_list);
        assert!(doc.blocker.domains.is_empty());
        assert!(doc.blocker.keywords.is_empty());
    }

    #[test]
    fn uninstall_enters_pending_when_active_and_executes_immediately_when_inactive() {
        let t0: u64 = 1_764_400_000_000;
        let mut doc = GuardDoc::new(t0, "2026-11-29");
        // Tidak aktif -> langsung eksekusi (returns true = execute now).
        assert!(doc.request_uninstall(false, t0, DEFAULT_DELAY_MS));
        assert!(doc.blocker.pending.is_empty());

        // Aktifkan -> uninstall masuk pending!
        doc.apply_blocker_set(
            BlockerSetArgs {
                enabled: Some(true),
                ..Default::default()
            },
            t0,
            DEFAULT_DELAY_MS,
        )
        .unwrap();
        assert!(!doc.request_uninstall(true, t0 + 100, DEFAULT_DELAY_MS));
        assert_eq!(doc.blocker.pending.len(), 1);
        assert_eq!(doc.blocker.pending[0].op, PendingOp::Uninstall);

        // Jatuh tempo -> uninstall_due = true.
        let delta = doc.sync_time(t0 + 100 + DEFAULT_DELAY_MS, "2026-11-29");
        assert!(delta.uninstall_due);
        assert!(doc.blocker.pending.is_empty());
    }

    #[test]
    fn manager_persists_guard_json_executes_overdue_pending_on_restart_and_uses_fake_hosts() {
        let dir = std::env::temp_dir().join(format!("glass-guard-mgr-{}", uuid::Uuid::new_v4()));
        let guard_dir = dir.join("guard");
        let fake_hosts = dir.join("hosts");
        fs::create_dir_all(&guard_dir).unwrap();
        fs::write(&fake_hosts, "127.0.0.1 localhost\r\n").unwrap();

        let mgr = GuardManager::with_paths(guard_dir.clone(), fake_hosts.clone(), true, false);
        // Install di mode custom_hosts -> tanpa UAC, menulis ke fake_hosts.
        let st_inst = mgr.blocker_install().unwrap();
        assert!(st_inst.helper_installed);
        assert!(st_inst.enabled);
        assert!(st_inst.applied);
        assert_eq!(st_inst.default_count, 500);

        // Tambah domain langsung berlaku ke fake_hosts.
        let st_add = mgr
            .blocker_set(BlockerSetArgs {
                add_domains: Some(vec!["contoh-uji.org".to_string()]),
                ..Default::default()
            })
            .unwrap();
        assert!(st_add.applied);
        assert!(fs::read_to_string(&fake_hosts)
            .unwrap()
            .contains("0.0.0.0 contoh-uji.org"));

        // Simulasikan pending disable yang sudah jatuh tempo sebelum restart.
        {
            let mut doc = mgr.doc.lock().unwrap();
            doc.blocker.pending.push(PendingChange {
                id: "overdue-1".to_string(),
                op: PendingOp::Disable,
                value: None,
                requested_at: 1000,
                effective_at: 2000,
            });
            save_doc(&guard_dir, &doc).unwrap();
        }
        drop(mgr);

        // Restart GuardManager -> pending overdue langsung dieksekusi dan hosts dibersihkan!
        let mgr2 = GuardManager::with_paths(guard_dir, fake_hosts.clone(), true, false);
        let (st_after, _) = mgr2.blocker_status().unwrap();
        assert!(!st_after.enabled);
        assert!(st_after.pending.is_empty());
        assert!(st_after.applied); // applied=true karena enabled=false dan bagian guard sudah bersih dari hosts!
        assert_eq!(
            fs::read_to_string(&fake_hosts).unwrap(),
            "127.0.0.1 localhost\r\n"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod day_change_regression {
    use super::*;
    // [Astra 2026-11-29]
    #[test]
    fn local_midnight_emits_state_even_when_counter_is_zero() {
        let mut doc = GuardDoc::new(1000, "2026-11-28");
        assert!(doc.sync_time(2000, "2026-11-29").state_changed);
        assert!(!doc.sync_time(3000, "2026-11-29").state_changed);
    }
}

#[cfg(test)]
mod manager_regressions {
    use super::*;
    // [Astra 2026-11-29]
    #[test]
    fn clean_inactive_blocker_uninstalls_immediately() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&dir).unwrap();
        let hosts = dir.join("hosts");
        fs::write(&hosts, "# fixture\n").unwrap();
        let manager = GuardManager::with_paths(dir.join("guard"), hosts, true, false);
        let status = manager.blocker_uninstall().unwrap();
        assert!(status.pending.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn resisted_at_deadline_applies_the_pending_change_to_hosts() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&dir).unwrap();
        let hosts = dir.join("hosts");
        fs::write(&hosts, "# fixture\n").unwrap();
        let manager = GuardManager::with_paths(dir.join("guard"), hosts.clone(), true, false);
        manager.blocker_install().unwrap();
        manager
            .doc
            .lock()
            .unwrap()
            .enqueue_pending(PendingOp::Disable, None, 0, 0);
        manager.resisted().unwrap();
        assert!(!fs::read_to_string(hosts)
            .unwrap()
            .contains(crate::guard_hosts::MARK_START));
        fs::remove_dir_all(dir).unwrap();
    }

    // [Astra 2026-11-29]
    #[test]
    fn invalid_change_preserves_due_operation_for_next_tick() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&dir).unwrap();
        let hosts = dir.join("hosts");
        fs::write(&hosts, "# fixture\n").unwrap();
        let manager = GuardManager::with_paths(dir.join("guard"), hosts.clone(), true, false);
        manager.blocker_install().unwrap();
        manager
            .doc
            .lock()
            .unwrap()
            .enqueue_pending(PendingOp::Disable, None, 0, 0);
        assert!(manager
            .blocker_set(BlockerSetArgs {
                add_domains: Some(vec!["invalid domain".into()]),
                ..Default::default()
            })
            .is_err());
        let (status, _) = manager.blocker_status().unwrap();
        assert!(!status.enabled && status.applied && status.pending.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn restart_retries_pending_disable_after_hosts_write_failed() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&dir).unwrap();
        let hosts = dir.join("hosts");
        fs::write(&hosts, "# fixture\n").unwrap();
        let manager = GuardManager::with_paths(dir.join("guard"), hosts.clone(), true, false);
        manager.blocker_install().unwrap();
        let enabled_hosts = fs::read(&hosts).unwrap();
        manager
            .doc
            .lock()
            .unwrap()
            .enqueue_pending(PendingOp::Disable, None, 0, 0);
        fs::write(&hosts, crate::guard_hosts::MARK_START).unwrap();
        assert!(manager.resisted().is_err());
        drop(manager);
        fs::write(&hosts, enabled_hosts).unwrap();
        let restarted = GuardManager::with_paths(dir.join("guard"), hosts, true, false);
        let (status, _) = restarted.blocker_status().unwrap();
        assert!(!status.enabled && status.applied);
        fs::remove_dir_all(dir).unwrap();
    }

    // [Diubah oleh Gemini - 2026-12-01] TDD aturan ketat 3 tingkat (warn | force_close | lock): naikkan langsung berlaku, turunkan masuk pending 10 menit.
    #[test]
    fn strict_mode_upgrade_is_immediate_and_downgrade_waits_10_minutes() {
        let mut doc = GuardDoc::new(1_000, "2026-12-01");
        assert_eq!(doc.blocker.strict_mode, StrictMode::ForceClose);
        assert!(doc.blocker.auto_close_tab);

        // Naikkan ke Kunci akses (Lock) -> langsung berlaku tanpa pending.
        let sync = doc
            .apply_blocker_set(
                BlockerSetArgs {
                    strict_mode: Some(StrictMode::Lock),
                    ..Default::default()
                },
                5_000,
                DEFAULT_DELAY_MS,
            )
            .unwrap();
        assert!(!sync);
        assert_eq!(doc.blocker.strict_mode, StrictMode::Lock);
        assert!(doc.blocker.pending.is_empty());

        // Turunkan Lock -> ForceClose masuk pending 10 menit.
        doc.apply_blocker_set(
            BlockerSetArgs {
                strict_mode: Some(StrictMode::ForceClose),
                ..Default::default()
            },
            10_000,
            DEFAULT_DELAY_MS,
        )
        .unwrap();
        assert_eq!(doc.blocker.strict_mode, StrictMode::Lock);
        assert_eq!(doc.blocker.pending.len(), 1);
        assert_eq!(doc.blocker.pending[0].op, PendingOp::LowerStrictness);
        assert_eq!(doc.blocker.pending[0].value.as_deref(), Some("force_close"));

        // Memilih Lock lagi langsung membatalkan pending penurunan.
        doc.apply_blocker_set(
            BlockerSetArgs {
                strict_mode: Some(StrictMode::Lock),
                ..Default::default()
            },
            20_000,
            DEFAULT_DELAY_MS,
        )
        .unwrap();
        assert_eq!(doc.blocker.strict_mode, StrictMode::Lock);
        assert!(doc.blocker.pending.is_empty());

        // Jadwalkan turun ke Peringatan (Warn) lalu lewati 10 menit -> turun otomatis saat sync_time.
        doc.apply_blocker_set(
            BlockerSetArgs {
                strict_mode: Some(StrictMode::Warn),
                ..Default::default()
            },
            30_000,
            DEFAULT_DELAY_MS,
        )
        .unwrap();
        let delta = doc.sync_time(30_000 + DEFAULT_DELAY_MS, "2026-12-01");
        assert!(delta.blocker_changed);
        assert_eq!(doc.blocker.strict_mode, StrictMode::Warn);
        assert!(!doc.blocker.auto_close_tab);
        assert!(doc.blocker.pending.is_empty());

        // Naikkan Warn -> ForceClose lewat kompatibilitas auto_close_tab=true -> langsung aktif.
        doc.apply_blocker_set(
            BlockerSetArgs {
                auto_close_tab: Some(true),
                ..Default::default()
            },
            40_000 + DEFAULT_DELAY_MS,
            DEFAULT_DELAY_MS,
        )
        .unwrap();
        assert_eq!(doc.blocker.strict_mode, StrictMode::ForceClose);
        assert!(doc.blocker.auto_close_tab);
    }
}
