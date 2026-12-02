//! Token AI harian dari log lokal Claude Code & Codex. Kerangka [Claude]; implementasi Gemini B.
//! Format log & aturan dedupe: lihat SPEC.md fitur 3 dan CONTRACT.md TokenReport (v1 + Token v2).
// [Diubah oleh Gemini - 2026-11-28] Implementasi penuh TokenTracker inkremental, dedupe Claude/Codex, limit terbaru, burn rate, proyeksi.
// [Diubah oleh Gemini - 2026-11-29] Token v2: claude.total tanpa cacheRead, codex.total = (input - cachedInput) + output, burnPerHour rata-rata jam aktif.

use chrono::{DateTime, Duration, Local, NaiveDate, Timelike};
use memchr::memmem;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// USD per 1 juta token.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Price {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
}

#[derive(Debug, Clone, Default)]
pub struct TokenConfig {
    /// None = %USERPROFILE%\.claude\projects
    pub claude_dir: Option<PathBuf>,
    /// kosong = %USERPROFILE%\.codex\sessions + %APPDATA%\orca\codex-accounts\*\home\sessions
    pub codex_dirs: Vec<PathBuf>,
    /// kunci: nama model persis, atau "default-claude" / "default-codex"
    pub pricing: HashMap<String, Price>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelUsage {
    pub model: String,
    pub total: u64,
    pub est_cost_usd: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeUsage {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub total: u64,
    pub est_cost_usd: f64,
    pub requests: u64,
    pub by_model: Vec<ModelUsage>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexLimits {
    pub primary_pct: Option<f64>,
    pub primary_window_min: Option<u64>,
    pub primary_resets_at: Option<u64>,
    pub secondary_pct: Option<f64>,
    pub secondary_window_min: Option<u64>,
    pub secondary_resets_at: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexUsage {
    pub input: u64,
    pub cached_input: u64,
    pub output: u64,
    pub reasoning: u64,
    pub total: u64,
    pub est_cost_usd: f64,
    pub sessions: u64,
    pub limits: Option<CodexLimits>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenReport {
    /// "YYYY-MM-DD" zona waktu lokal
    pub date: String,
    pub claude: ClaudeUsage,
    pub codex: CodexUsage,
    pub burn_per_hour: u64,
    pub projected_end_of_day: u64,
    pub updated_at: u64,
}

#[derive(Debug, Clone)]
struct ClaudeEntry {
    model: String,
    input: u64,
    output: u64,
    cache_read: u64,
    cache_write: u64,
    local_hour: u8,
}

#[derive(Debug, Clone)]
struct CodexEvent {
    model: Option<String>,
    input: u64,
    cached_input: u64,
    cache_write: u64,
    output: u64,
    reasoning: u64,
    local_hour: u8,
}

#[derive(Debug, Default)]
struct CodexFileState {
    offset: u64,
    model: Option<String>,
    last_total_sig: Option<(u64, u64, u64, u64, u64)>,
    last_fallback_sig: Option<(String, u64, u64, u64, u64, u64)>,
    counted_today: bool,
}

/// Pembaca inkremental: simpan offset per file & akumulasi hari ini; reset saat tanggal lokal berganti.
#[derive(Default)]
pub struct TokenTracker {
    current_date: Option<NaiveDate>,
    config_sig: Option<(Option<PathBuf>, Vec<PathBuf>)>,
    claude_offsets: HashMap<PathBuf, u64>,
    claude_entries: HashMap<String, ClaudeEntry>,
    codex_files: HashMap<PathBuf, CodexFileState>,
    codex_events: Vec<CodexEvent>,
    latest_limit_ts_ms: i64,
    latest_limits: Option<CodexLimits>,
}

impl TokenTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Baca bagian baru log sejak panggilan sebelumnya, kembalikan laporan hari ini.
    /// Panggilan pertama memindai file yang dimodifikasi hari ini saja (mtime) — harus < 3 dtk.
    pub fn refresh(&mut self, cfg: &TokenConfig) -> crate::Result<TokenReport> {
        self.refresh_at(cfg, Local::now(), true)
    }

    fn reset_state(&mut self, date: NaiveDate, sig: (Option<PathBuf>, Vec<PathBuf>)) {
        self.current_date = Some(date);
        self.config_sig = Some(sig);
        self.claude_offsets.clear();
        self.claude_entries.clear();
        self.codex_files.clear();
        self.codex_events.clear();
        self.latest_limit_ts_ms = i64::MIN;
        self.latest_limits = None;
    }

    fn refresh_at(
        &mut self,
        cfg: &TokenConfig,
        now_local: DateTime<Local>,
        filter_claude_mtime: bool,
    ) -> crate::Result<TokenReport> {
        let today = now_local.date_naive();
        let sig = (cfg.claude_dir.clone(), cfg.codex_dirs.clone());
        if self.current_date != Some(today) || self.config_sig.as_ref() != Some(&sig) {
            self.reset_state(today, sig);
        }

        // 1. Pindai log Claude Code (inkremental)
        if let Some(claude_root) = resolve_claude_dir(cfg) {
            if claude_root.is_dir() {
                let mut files = Vec::new();
                collect_claude_jsonl(&claude_root, today, filter_claude_mtime, &mut files);
                for path in files {
                    self.scan_claude_file(&path, today);
                }
            }
        }

        // 2. Pindai log Codex (hari ini & kemarin saja; jangan pernah membaca auth.json).
        //    Canonicalize path untuk menghindari dobel hitung junction Orca -> .codex\sessions.
        //    File di folder kemarin tidak disaring mtime karena handle terbuka NTFS dapat menunda update mtime melewati tengah malam.
        let (codex_roots, is_custom) = resolve_codex_dirs(cfg);
        let yesterday = today - Duration::days(1);
        let mut codex_paths = Vec::new();
        for root in codex_roots {
            collect_codex_jsonl(&root, today, yesterday, is_custom, &mut codex_paths);
        }
        let codex_paths = dedupe_canonical_paths(codex_paths);
        for path in codex_paths {
            self.scan_codex_file(&path, today);
        }

        // 3. Bangun TokenReport dari akumulasi hari ini
        Ok(self.build_report(cfg, now_local))
    }

    fn scan_claude_file(&mut self, path: &Path, today: NaiveDate) {
        if !is_jsonl_file(path) {
            return;
        }
        let Ok(meta) = fs::metadata(path) else {
            return;
        };
        let file_len = meta.len();
        let entry_offset = self.claude_offsets.entry(path.to_path_buf()).or_insert(0);
        if file_len < *entry_offset {
            *entry_offset = 0;
        }
        if file_len == *entry_offset {
            return;
        }

        let Ok(mut file) = File::open(path) else {
            return;
        };
        if file.seek(SeekFrom::Start(*entry_offset)).is_err() {
            return;
        }

        let mut reader = BufReader::with_capacity(256 * 1024, file);
        let mut cur_offset = *entry_offset;
        let path_key = path.to_string_lossy().into_owned();
        let mut raw_line = Vec::with_capacity(8192);
        let find_assistant = memmem::Finder::new(b"\"assistant\"");
        let find_usage = memmem::Finder::new(b"\"usage\"");

        loop {
            raw_line.clear();
            let line_start = cur_offset;
            match reader.read_until(b'\n', &mut raw_line) {
                Ok(0) => break,
                Ok(n) => {
                    let has_newline = raw_line.last() == Some(&b'\n');
                    let trimmed = trim_ascii_bytes(&raw_line);
                    if trimmed.is_empty() {
                        cur_offset += n as u64;
                        continue;
                    }

                    // Pra-saring cepat berbasis SIMD pada byte mentah (hindari validasi UTF-8 pada baris non-assistant ratusan MB).
                    if find_assistant.find(trimmed).is_none() || find_usage.find(trimmed).is_none()
                    {
                        if has_newline {
                            cur_offset += n as u64;
                        } else {
                            // Baris mungkin belum selesai ditulis; coba lagi pada refresh berikutnya.
                            break;
                        }
                        continue;
                    }

                    match serde_json::from_slice::<ClaudeLine>(trimmed) {
                        Ok(parsed) => {
                            cur_offset += n as u64;
                            if parsed.kind.as_deref() != Some("assistant") {
                                continue;
                            }
                            let Some(ts_str) = parsed.timestamp.as_deref() else {
                                continue;
                            };
                            let Ok(dt) = DateTime::parse_from_rfc3339(ts_str) else {
                                continue;
                            };
                            let local_dt = dt.with_timezone(&Local);
                            if local_dt.date_naive() != today {
                                continue;
                            }
                            let Some(msg) = parsed.message else {
                                continue;
                            };
                            let Some(usage) = msg.usage else {
                                continue;
                            };
                            let input = usage.input_tokens.unwrap_or(0);
                            let output = usage.output_tokens.unwrap_or(0);
                            let cache_read = usage.cache_read_input_tokens.unwrap_or(0);
                            let cache_write = usage.cache_creation_input_tokens.unwrap_or(0);
                            if input == 0 && output == 0 && cache_read == 0 && cache_write == 0 {
                                continue;
                            }

                            let dedupe_key = match (msg.id.as_deref(), parsed.request_id.as_deref())
                            {
                                (Some(mid), Some(rid)) if !mid.is_empty() && !rid.is_empty() => {
                                    format!("{mid}|{rid}")
                                }
                                (Some(mid), _) if !mid.is_empty() => format!("m|{mid}"),
                                (_, Some(rid)) if !rid.is_empty() => format!("r|{rid}"),
                                _ => format!("f|{path_key}|{line_start}"),
                            };

                            let model = msg
                                .model
                                .filter(|m| !m.is_empty())
                                .unwrap_or_else(|| "default-claude".to_string());
                            let new_entry = ClaudeEntry {
                                model,
                                input,
                                output,
                                cache_read,
                                cache_write,
                                local_hour: local_dt.hour() as u8,
                            };

                            self.claude_entries
                                .entry(dedupe_key)
                                .and_modify(|existing| {
                                    // Baris streaming berulang: simpan versi paling lengkap (output >= sebelumnya).
                                    if new_entry.output >= existing.output {
                                        *existing = new_entry.clone();
                                    }
                                })
                                .or_insert(new_entry);
                        }
                        Err(_) => {
                            if has_newline {
                                // Baris rusak tapi lengkap, lewati agar tidak macet.
                                cur_offset += n as u64;
                            } else {
                                // Baris belum selesai ditulis oleh proses lain.
                                break;
                            }
                        }
                    }
                }
                Err(_) => break,
            }
        }

        self.claude_offsets.insert(path.to_path_buf(), cur_offset);
    }

    fn scan_codex_file(&mut self, path: &Path, today: NaiveDate) {
        if !is_jsonl_file(path) {
            return;
        }
        let Ok(meta) = fs::metadata(path) else {
            return;
        };
        let file_len = meta.len();
        let state = self.codex_files.entry(path.to_path_buf()).or_default();
        if file_len < state.offset {
            state.offset = 0;
            state.last_total_sig = None;
            state.last_fallback_sig = None;
        }
        if file_len == state.offset {
            return;
        }

        let Ok(mut file) = File::open(path) else {
            return;
        };
        if file.seek(SeekFrom::Start(state.offset)).is_err() {
            return;
        }

        let mut reader = BufReader::with_capacity(256 * 1024, file);
        let mut cur_offset = state.offset;
        let mut model = state.model.clone();
        let mut last_total_sig = state.last_total_sig;
        let mut last_fallback_sig = state.last_fallback_sig.clone();
        let mut counted_today = state.counted_today;
        let mut raw_line = Vec::with_capacity(4096);
        let find_token_count = memmem::Finder::new(b"\"token_count\"");
        let find_turn_ctx = memmem::Finder::new(b"\"turn_context\"");
        let find_sess_meta = memmem::Finder::new(b"\"session_meta\"");

        loop {
            raw_line.clear();
            match reader.read_until(b'\n', &mut raw_line) {
                Ok(0) => break,
                Ok(n) => {
                    let has_newline = raw_line.last() == Some(&b'\n');
                    let trimmed = trim_ascii_bytes(&raw_line);
                    if trimmed.is_empty() {
                        cur_offset += n as u64;
                        continue;
                    }

                    // Pra-saring cepat berbasis SIMD: hanya token_count / turn_context / session_meta
                    let is_token_line = find_token_count.find(trimmed).is_some();
                    let is_meta_line = !is_token_line
                        && (find_turn_ctx.find(trimmed).is_some()
                            || find_sess_meta.find(trimmed).is_some());

                    if !is_token_line && !is_meta_line {
                        if has_newline {
                            cur_offset += n as u64;
                        } else {
                            break;
                        }
                        continue;
                    }

                    if is_meta_line {
                        if let Ok(meta_line) = serde_json::from_slice::<CodexMetaLine>(trimmed) {
                            cur_offset += n as u64;
                            if let Some(m) = meta_line
                                .payload
                                .and_then(|p| p.model)
                                .filter(|s| !s.is_empty())
                            {
                                model = Some(m);
                            }
                        } else if has_newline {
                            cur_offset += n as u64;
                        } else {
                            break;
                        }
                        continue;
                    }

                    match serde_json::from_slice::<CodexLine>(trimmed) {
                        Ok(parsed) => {
                            cur_offset += n as u64;
                            if parsed.kind.as_deref() != Some("event_msg") {
                                continue;
                            }
                            let Some(payload) = parsed.payload else {
                                continue;
                            };
                            if payload.kind.as_deref() != Some("token_count") {
                                continue;
                            }
                            let Some(ts_str) = parsed.timestamp.as_deref() else {
                                continue;
                            };
                            let Ok(dt) = DateTime::parse_from_rfc3339(ts_str) else {
                                continue;
                            };
                            let ts_ms = dt.timestamp_millis();
                            let local_dt = dt.with_timezone(&Local);
                            let is_today = local_dt.date_naive() == today;

                            // Limit terbaru dengan primary != null di semua akun & file
                            if let Some(rl) = payload.rate_limits {
                                if let Some(primary) = rl.primary {
                                    if ts_ms >= self.latest_limit_ts_ms {
                                        self.latest_limit_ts_ms = ts_ms;
                                        self.latest_limits = Some(CodexLimits {
                                            primary_pct: primary.used_percent,
                                            primary_window_min: primary.window_minutes,
                                            primary_resets_at: primary
                                                .resets_at
                                                .map(normalize_epoch_ms),
                                            secondary_pct: rl
                                                .secondary
                                                .as_ref()
                                                .and_then(|s| s.used_percent),
                                            secondary_window_min: rl
                                                .secondary
                                                .as_ref()
                                                .and_then(|s| s.window_minutes),
                                            secondary_resets_at: rl
                                                .secondary
                                                .as_ref()
                                                .and_then(|s| s.resets_at)
                                                .map(normalize_epoch_ms),
                                        });
                                    }
                                }
                            }

                            let Some(info) = payload.info else {
                                continue;
                            };

                            // Hindari dobel hitung event identik berurutan
                            if let Some(tot) = info.total_token_usage {
                                let sig = (
                                    tot.input_tokens.unwrap_or(0),
                                    tot.cached_input_tokens.unwrap_or(0),
                                    tot.output_tokens.unwrap_or(0),
                                    tot.reasoning_output_tokens.unwrap_or(0),
                                    tot.total_tokens.unwrap_or(0),
                                );
                                if last_total_sig == Some(sig) {
                                    continue;
                                }
                                last_total_sig = Some(sig);
                            }

                            let Some(last) = info.last_token_usage else {
                                continue;
                            };
                            let in_tok = last.input_tokens.unwrap_or(0);
                            let cached_tok = last.cached_input_tokens.unwrap_or(0);
                            let cache_write_tok = last.cache_write_input_tokens.unwrap_or(0);
                            let out_tok = last.output_tokens.unwrap_or(0);
                            let reason_tok = last.reasoning_output_tokens.unwrap_or(0);
                            let tot_tok = last
                                .total_tokens
                                .filter(|&v| v > 0)
                                .unwrap_or_else(|| in_tok.saturating_add(out_tok));

                            if last_total_sig.is_none() {
                                let fsig = (
                                    ts_str.to_string(),
                                    in_tok,
                                    cached_tok,
                                    out_tok,
                                    reason_tok,
                                    tot_tok,
                                );
                                if last_fallback_sig.as_ref() == Some(&fsig) {
                                    continue;
                                }
                                last_fallback_sig = Some(fsig);
                            }

                            if !is_today
                                || (in_tok == 0 && out_tok == 0 && cached_tok == 0 && tot_tok == 0)
                            {
                                continue;
                            }

                            counted_today = true;
                            self.codex_events.push(CodexEvent {
                                model: model.clone(),
                                input: in_tok,
                                cached_input: cached_tok,
                                cache_write: cache_write_tok,
                                output: out_tok,
                                reasoning: reason_tok,
                                local_hour: local_dt.hour() as u8,
                            });
                        }
                        Err(_) => {
                            if has_newline {
                                cur_offset += n as u64;
                            } else {
                                break;
                            }
                        }
                    }
                }
                Err(_) => break,
            }
        }

        if let Some(st) = self.codex_files.get_mut(path) {
            st.offset = cur_offset;
            st.model = model;
            st.last_total_sig = last_total_sig;
            st.last_fallback_sig = last_fallback_sig;
            st.counted_today = counted_today;
        }
    }

    // [Diubah oleh Gemini - 2026-11-29] Token v2: total tanpa cacheRead/cachedInput, burnPerHour rata-rata jam aktif.
    fn build_report(&self, cfg: &TokenConfig, now_local: DateTime<Local>) -> TokenReport {
        let now_ms = now_local.timestamp_millis();
        let mut active_hours_mask: u32 = 0;

        // 1. Agregasi Claude (total = input + output + cacheWrite; cacheRead tetap dilaporkan & dihitung biayanya)
        let mut claude = ClaudeUsage {
            requests: self.claude_entries.len() as u64,
            ..Default::default()
        };
        let mut by_model_map: HashMap<String, (u64, f64)> = HashMap::new();

        for entry in self.claude_entries.values() {
            let entry_total = claude_effective_total(entry.input, entry.output, entry.cache_write);
            let price = lookup_claude_price(&cfg.pricing, &entry.model);
            let cost = (entry.input as f64 * price.input
                + entry.output as f64 * price.output
                + entry.cache_read as f64 * price.cache_read
                + entry.cache_write as f64 * price.cache_write)
                / 1_000_000.0;

            claude.input = claude.input.saturating_add(entry.input);
            claude.output = claude.output.saturating_add(entry.output);
            claude.cache_read = claude.cache_read.saturating_add(entry.cache_read);
            claude.cache_write = claude.cache_write.saturating_add(entry.cache_write);
            claude.total = claude.total.saturating_add(entry_total);
            claude.est_cost_usd += cost;

            let m = by_model_map.entry(entry.model.clone()).or_insert((0, 0.0));
            m.0 = m.0.saturating_add(entry_total);
            m.1 += cost;

            if entry_total > 0 && entry.local_hour < 24 {
                active_hours_mask |= 1u32 << entry.local_hour;
            }
        }

        let mut by_model: Vec<ModelUsage> = by_model_map
            .into_iter()
            .map(|(model, (total, est_cost_usd))| ModelUsage {
                model,
                total,
                est_cost_usd: round_usd(est_cost_usd),
            })
            .collect();
        by_model.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.model.cmp(&b.model)));
        claude.by_model = by_model;
        claude.est_cost_usd = round_usd(claude.est_cost_usd);

        // 2. Agregasi Codex (total = (input - cachedInput) + output; cachedInput tetap dilaporkan & dihitung biayanya)
        let mut codex = CodexUsage {
            sessions: self
                .codex_files
                .values()
                .filter(|f| f.counted_today)
                .count() as u64,
            limits: self.latest_limits.clone(),
            ..Default::default()
        };

        for ev in &self.codex_events {
            let price = lookup_codex_price(&cfg.pricing, ev.model.as_deref());
            let non_cached_input = ev.input.saturating_sub(ev.cached_input);
            let ev_total = codex_effective_total(ev.input, ev.cached_input, ev.output);
            let cost = (non_cached_input as f64 * price.input
                + ev.cached_input as f64 * price.cache_read
                + ev.cache_write as f64 * price.cache_write
                + ev.output as f64 * price.output)
                / 1_000_000.0;

            codex.input = codex.input.saturating_add(ev.input);
            codex.cached_input = codex.cached_input.saturating_add(ev.cached_input);
            codex.output = codex.output.saturating_add(ev.output);
            codex.reasoning = codex.reasoning.saturating_add(ev.reasoning);
            codex.total = codex.total.saturating_add(ev_total);
            codex.est_cost_usd += cost;

            if ev_total > 0 && ev.local_hour < 24 {
                active_hours_mask |= 1u32 << ev.local_hour;
            }
        }
        codex.est_cost_usd = round_usd(codex.est_cost_usd);

        // 3. Burn rate rata-rata jam aktif hari ini & proyeksi akhir hari lokal (Token v2)
        let total_today = claude.total.saturating_add(codex.total);
        let active_hours = active_hours_mask.count_ones() as u64;
        let burn_per_hour = if active_hours > 0 && total_today > 0 {
            ((total_today as f64) / (active_hours as f64)).round() as u64
        } else {
            0
        };
        let secs_elapsed = now_local.num_seconds_from_midnight() as f64;
        let hours_left = ((86_400.0 - secs_elapsed) / 3_600.0).max(0.0);
        let projected_end_of_day =
            total_today.saturating_add(((burn_per_hour as f64) * hours_left).round() as u64);

        TokenReport {
            date: now_local.format("%Y-%m-%d").to_string(),
            claude,
            codex,
            burn_per_hour,
            projected_end_of_day,
            updated_at: now_ms.max(0) as u64,
        }
    }
}

/// Token v2 Claude: input + output + cacheWrite (tanpa cacheRead).
fn claude_effective_total(input: u64, output: u64, cache_write: u64) -> u64 {
    input.saturating_add(output).saturating_add(cache_write)
}

/// Token v2 Codex: (input - cachedInput) + output.
fn codex_effective_total(input: u64, cached_input: u64, output: u64) -> u64 {
    input.saturating_sub(cached_input).saturating_add(output)
}

fn round_usd(v: f64) -> f64 {
    (v * 1_000_000.0).round() / 1_000_000.0
}

fn normalize_epoch_ms(v: u64) -> u64 {
    if v < 10_000_000_000 {
        v.saturating_mul(1_000)
    } else {
        v
    }
}

fn default_claude_price(model: &str) -> Price {
    // [Claude 2026-11-29] Harga resmi API Anthropic (USD/1 jt token); cache write = TTL 1 jam (2x input).
    let (input, output, cache_read, cache_write) =
        if model.contains("fable") || model.contains("mythos") {
            (8.0, 40.0, 0.20, 16.0)
        } else if model.contains("sonnet") {
            (2.0, 10.0, 0.10, 4.0)
        } else if model.contains("haiku") {
            (0.10, 0.50, 0.01, 0.20)
        } else {
            (4.0, 20.0, 0.20, 8.0) // opus 5.5 / tak dikenal
        };
    Price {
        input,
        output,
        cache_read,
        cache_write,
    }
}

fn default_codex_price() -> Price {
    Price {
        input: 1.25,
        output: 10.0,
        cache_read: 0.125,
        cache_write: 0.0,
    }
}

fn lookup_claude_price(pricing: &HashMap<String, Price>, model: &str) -> Price {
    if let Some(p) = pricing.get(model) {
        return p.clone();
    }
    if let Some(p) = pricing.get("default-claude") {
        return p.clone();
    }
    default_claude_price(model)
}

fn lookup_codex_price(pricing: &HashMap<String, Price>, model: Option<&str>) -> Price {
    if let Some(m) = model {
        if let Some(p) = pricing.get(m) {
            return p.clone();
        }
    }
    if let Some(p) = pricing.get("default-codex") {
        return p.clone();
    }
    default_codex_price()
}

fn is_jsonl_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("jsonl"))
        .unwrap_or(false)
}

fn resolve_claude_dir(cfg: &TokenConfig) -> Option<PathBuf> {
    if let Some(ref custom) = cfg.claude_dir {
        return Some(custom.clone());
    }
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|home| PathBuf::from(home).join(".claude").join("projects"))
}

fn dedupe_canonical_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in paths {
        let canon = fs::canonicalize(&p).unwrap_or(p);
        let key = canon.to_string_lossy().to_ascii_lowercase();
        if seen.insert(key) {
            out.push(canon);
        }
    }
    out.sort();
    out
}

fn resolve_codex_dirs(cfg: &TokenConfig) -> (Vec<PathBuf>, bool) {
    if !cfg.codex_dirs.is_empty() {
        return (dedupe_canonical_paths(cfg.codex_dirs.clone()), true);
    }
    let mut dirs = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let p = PathBuf::from(home).join(".codex").join("sessions");
        if p.is_dir() {
            dirs.push(p);
        }
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let orca_accounts = PathBuf::from(appdata).join("orca").join("codex-accounts");
        if let Ok(entries) = fs::read_dir(orca_accounts) {
            for entry in entries.flatten() {
                let sessions = entry.path().join("home").join("sessions");
                if sessions.is_dir() {
                    dirs.push(sessions);
                }
            }
        }
    }
    (dedupe_canonical_paths(dirs), false)
}

fn collect_claude_jsonl(dir: &Path, today: NaiveDate, filter_mtime: bool, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_dir() {
            collect_claude_jsonl(&path, today, filter_mtime, out);
        } else if ft.is_file() && is_jsonl_file(&path) {
            if filter_mtime {
                let modified_today = entry
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .map(|st| DateTime::<Local>::from(st).date_naive() >= today)
                    .unwrap_or(false);
                if !modified_today {
                    continue;
                }
            }
            out.push(path);
        }
    }
}

fn trim_ascii_bytes(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    let end = bytes[start..]
        .iter()
        .rposition(|b| !b.is_ascii_whitespace())
        .map(|i| start + i + 1)
        .unwrap_or(start);
    &bytes[start..end]
}

fn collect_codex_jsonl(
    root: &Path,
    today: NaiveDate,
    yesterday: NaiveDate,
    include_direct_files: bool,
    out: &mut Vec<PathBuf>,
) {
    if !root.is_dir() {
        return;
    }

    for date in [yesterday, today] {
        let day_dir = root
            .join(date.format("%Y").to_string())
            .join(date.format("%m").to_string())
            .join(date.format("%d").to_string());
        if let Ok(entries) = fs::read_dir(day_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() && is_jsonl_file(&path) {
                    out.push(path);
                }
            }
        }
    }

    if include_direct_files {
        if let Ok(entries) = fs::read_dir(root) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() && is_jsonl_file(&path) {
                    out.push(path);
                }
            }
        }
    }
}

#[derive(Deserialize)]
struct ClaudeLine {
    #[serde(rename = "type")]
    kind: Option<String>,
    timestamp: Option<String>,
    #[serde(rename = "requestId")]
    request_id: Option<String>,
    message: Option<ClaudeMessage>,
}

#[derive(Deserialize)]
struct ClaudeMessage {
    id: Option<String>,
    model: Option<String>,
    usage: Option<ClaudeRawUsage>,
}

#[derive(Deserialize)]
struct ClaudeRawUsage {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
}

#[derive(Deserialize)]
struct CodexMetaLine {
    payload: Option<CodexMetaPayload>,
}

#[derive(Deserialize)]
struct CodexMetaPayload {
    model: Option<String>,
}

#[derive(Deserialize)]
struct CodexLine {
    timestamp: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    payload: Option<CodexPayload>,
}

#[derive(Deserialize)]
struct CodexPayload {
    #[serde(rename = "type")]
    kind: Option<String>,
    info: Option<CodexInfo>,
    rate_limits: Option<CodexRawRateLimits>,
}

#[derive(Deserialize)]
struct CodexInfo {
    total_token_usage: Option<CodexRawUsage>,
    last_token_usage: Option<CodexRawUsage>,
}

#[derive(Deserialize)]
struct CodexRawUsage {
    input_tokens: Option<u64>,
    cached_input_tokens: Option<u64>,
    cache_write_input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    reasoning_output_tokens: Option<u64>,
    total_tokens: Option<u64>,
}

#[derive(Deserialize)]
struct CodexRawRateLimits {
    primary: Option<CodexRawLimitBucket>,
    secondary: Option<CodexRawLimitBucket>,
}

#[derive(Deserialize)]
struct CodexRawLimitBucket {
    used_percent: Option<f64>,
    window_minutes: Option<u64>,
    resets_at: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use std::io::Write;

    fn fixture_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
    }

    fn test_pricing() -> HashMap<String, Price> {
        let mut m = HashMap::new();
        m.insert(
            "claude-opus-5-5".to_string(),
            Price {
                input: 15.0,
                output: 75.0,
                cache_read: 1.5,
                cache_write: 18.75,
            },
        );
        m.insert(
            "default-claude".to_string(),
            Price {
                input: 3.0,
                output: 15.0,
                cache_read: 0.3,
                cache_write: 3.75,
            },
        );
        m.insert(
            "default-codex".to_string(),
            Price {
                input: 1.25,
                output: 10.0,
                cache_read: 0.125,
                cache_write: 0.0,
            },
        );
        m
    }

    #[test]
    fn parses_fixtures_dedupes_calculates_cost_limits_and_burn() {
        let base = fixture_dir();
        let cfg = TokenConfig {
            claude_dir: Some(base.join("claude")),
            codex_dirs: vec![base.join("codex_acc1"), base.join("codex_acc2")],
            pricing: test_pricing(),
        };

        // 2026-11-28T11:00:00Z (= 18:00:00 WIB/+07:00)
        let now_local = DateTime::parse_from_rfc3339("2026-11-28T11:00:00Z")
            .unwrap()
            .with_timezone(&Local);

        let mut tracker = TokenTracker::new();
        let report = tracker.refresh_at(&cfg, now_local, false).unwrap();

        assert_eq!(report.date, now_local.format("%Y-%m-%d").to_string());

        // Claude (Token v2: total = input + output + cacheWrite, tanpa cacheRead):
        // - req1 (opus, didupe 2 baris streaming, pakai output akhir 500): in=100, out=500, cr=1000, cw=200 => total=800
        // - req2 (sonnet di subagents/): in=50, out=150, cr=500, cw=0 => total=200
        // - baris kemarin diabaikan
        assert_eq!(report.claude.requests, 2);
        assert_eq!(report.claude.input, 150);
        assert_eq!(report.claude.output, 650);
        assert_eq!(report.claude.cache_read, 1500);
        assert_eq!(report.claude.cache_write, 200);
        assert_eq!(report.claude.total, 1000);
        assert_eq!(report.claude.by_model.len(), 2);
        assert_eq!(report.claude.by_model[0].model, "claude-opus-5-5");
        assert_eq!(report.claude.by_model[0].total, 800);
        assert_eq!(report.claude.by_model[1].model, "claude-sonnet-5-5");
        assert_eq!(report.claude.by_model[1].total, 200);

        let expected_claude_cost = (100.0 * 15.0 + 500.0 * 75.0 + 1000.0 * 1.5 + 200.0 * 18.75)
            / 1_000_000.0
            + (50.0 * 3.0 + 150.0 * 15.0 + 500.0 * 0.3) / 1_000_000.0;
        assert!((report.claude.est_cost_usd - expected_claude_cost).abs() < 1e-6);

        // Codex (Token v2: total = (input - cachedInput) + output):
        // - acc1 hari ini: event1 (in=10000, cached=6000, out=200, reason=50 => total=4200),
        //   event1_dup (total_token_usage sama -> diabaikan),
        //   event2 (in=5000, cached=4000, out=100, reason=20 => total=1100).
        // - acc1 info=null + primary=null -> diabaikan.
        // - acc2 sesi kemarin yang melewati tengah malam ke hari ini:
        //   event kemarin diabaikan dari total, event hari ini (in=2000, cached=1000, out=50, reason=10 => total=1050) dihitung,
        //   dan punya rate_limits primary paling baru (used_percent=64.5, resets_at=1795905000 -> ms).
        assert_eq!(report.codex.sessions, 2);
        assert_eq!(report.codex.input, 17_000);
        assert_eq!(report.codex.cached_input, 11_000);
        assert_eq!(report.codex.output, 350);
        assert_eq!(report.codex.reasoning, 80);
        assert_eq!(report.codex.total, 6_350);

        // Biaya Codex: non-cached input = 17000 - 11000 = 6000
        let expected_codex_cost = (6_000.0 * 1.25 + 11_000.0 * 0.125 + 350.0 * 10.0) / 1_000_000.0;
        assert!((report.codex.est_cost_usd - expected_codex_cost).abs() < 1e-6);

        let limits = report.codex.limits.as_ref().expect("codex limits");
        assert_eq!(limits.primary_pct, Some(64.5));
        assert_eq!(limits.primary_window_min, Some(300));
        assert_eq!(limits.primary_resets_at, Some(1_795_905_000_000));
        assert_eq!(limits.secondary_pct, Some(22.0));
        assert_eq!(limits.secondary_window_min, Some(10_080));
        assert_eq!(limits.secondary_resets_at, Some(1_796_400_000_000));

        // Token v2 burn rate = rata-rata token efektif per jam aktif hari ini:
        // Event aktif di 2026-11-28T08:00:04Z, 08:30:00Z, 10:20:00Z, 10:35:00Z, 10:50:00Z.
        let fixture_ts = [
            "2026-11-28T08:00:04Z",
            "2026-11-28T08:30:00Z",
            "2026-11-28T10:20:00Z",
            "2026-11-28T10:35:00Z",
            "2026-11-28T10:50:00Z",
        ];
        let active_hours: HashSet<u32> = fixture_ts
            .iter()
            .map(|s| {
                DateTime::parse_from_rfc3339(s)
                    .unwrap()
                    .with_timezone(&Local)
                    .hour()
            })
            .collect();
        let total_today = 1_000 + 6_350;
        let expected_burn = ((total_today as f64) / (active_hours.len() as f64)).round() as u64;
        assert_eq!(report.burn_per_hour, expected_burn);
        let secs = now_local.num_seconds_from_midnight() as f64;
        let expected_hours_left = ((86_400.0 - secs) / 3_600.0).max(0.0);
        let expected_proj =
            total_today + ((expected_burn as f64) * expected_hours_left).round() as u64;
        assert_eq!(report.projected_end_of_day, expected_proj);

        // Pastikan file non-jsonl seperti auth.json tidak pernah dianggap file log
        assert!(!is_jsonl_file(Path::new("C:\\Users\\demo\\auth.json")));

        // Pastikan duplikasi folder Codex (misal junction akun Orca -> .codex\sessions) tidak dobel hitung
        let dup_cfg = TokenConfig {
            claude_dir: Some(base.join("claude")),
            codex_dirs: vec![
                base.join("codex_acc1"),
                base.join("codex_acc1"),
                base.join("codex_acc2"),
            ],
            pricing: test_pricing(),
        };
        let mut tracker_dup = TokenTracker::new();
        let report_dup = tracker_dup.refresh_at(&dup_cfg, now_local, false).unwrap();
        assert_eq!(report_dup.codex.total, report.codex.total);
        assert_eq!(report_dup.codex.sessions, report.codex.sessions);

        // Refresh kedua tanpa perubahan file harus idempoten
        let report2 = tracker.refresh_at(&cfg, now_local, false).unwrap();
        assert_eq!(report2.claude, report.claude);
        assert_eq!(report2.codex, report.codex);
        assert_eq!(report2.burn_per_hour, report.burn_per_hour);
    }

    #[test]
    fn incremental_append_and_midnight_rollover() {
        let tmp = std::env::temp_dir().join(format!(
            "glass_sensors_tok_test_{}",
            crate::com::unix_now_ms()
        ));
        let claude_dir = tmp.join("claude").join("projA");
        fs::create_dir_all(&claude_dir).unwrap();
        let log_file = claude_dir.join("session.jsonl");

        let day1 = Local
            .with_ymd_and_hms(2026, 11, 28, 23, 30, 0)
            .single()
            .unwrap();
        let ts1 = day1.to_rfc3339();
        let line1 = format!(
            r#"{{"type":"assistant","timestamp":"{ts1}","requestId":"r1","message":{{"id":"m1","model":"claude-sonnet-5-5","usage":{{"input_tokens":100,"output_tokens":50,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}}}}"#
        );
        fs::write(&log_file, format!("{line1}\n")).unwrap();

        let cfg = TokenConfig {
            claude_dir: Some(tmp.join("claude")),
            codex_dirs: vec![tmp.join("empty_codex")],
            pricing: test_pricing(),
        };

        let mut tracker = TokenTracker::new();
        let r1 = tracker.refresh_at(&cfg, day1, false).unwrap();
        assert_eq!(r1.claude.total, 150);
        assert_eq!(r1.claude.requests, 1);

        // Append baris baru di hari yang sama -> hanya baris baru dibaca
        let mut f = fs::OpenOptions::new().append(true).open(&log_file).unwrap();
        let line2 = format!(
            r#"{{"type":"assistant","timestamp":"{ts1}","requestId":"r2","message":{{"id":"m2","model":"claude-sonnet-5-5","usage":{{"input_tokens":200,"output_tokens":100,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}}}}"#
        );
        writeln!(f, "{line2}").unwrap();
        drop(f);

        let r2 = tracker.refresh_at(&cfg, day1, false).unwrap();
        assert_eq!(r2.claude.total, 450);
        assert_eq!(r2.claude.requests, 2);

        // Pindah ke tanggal lokal besok -> akumulasi di-reset
        let day2 = Local
            .with_ymd_and_hms(2026, 11, 29, 0, 5, 0)
            .single()
            .unwrap();
        let r3 = tracker.refresh_at(&cfg, day2, false).unwrap();
        assert_eq!(r3.date, "2026-11-29");
        assert_eq!(r3.claude.total, 0);
        assert_eq!(r3.claude.requests, 0);

        let _ = fs::remove_dir_all(&tmp);
    }

    // [Diubah oleh Gemini - 2026-11-29] Unit test khusus Token v2: total tanpa cacheRead/cachedInput dan burn rate rata-rata jam aktif.
    #[test]
    fn token_v2_totals_exclude_cache_and_burn_uses_active_hours() {
        // Uji helper murni
        assert_eq!(claude_effective_total(100, 500, 200), 800);
        assert_eq!(codex_effective_total(10_000, 6_000, 200), 4_200);
        // Guard saturating_sub bila cached_input > input
        assert_eq!(codex_effective_total(100, 500, 40), 40);

        let tmp = std::env::temp_dir().join(format!(
            "glass_sensors_tok_v2_{}",
            crate::com::unix_now_ms()
        ));
        let claude_dir = tmp.join("claude").join("projV2");
        let codex_day = tmp.join("codex").join("2026").join("11").join("29");
        fs::create_dir_all(&claude_dir).unwrap();
        fs::create_dir_all(&codex_day).unwrap();

        let h09a = Local
            .with_ymd_and_hms(2026, 11, 29, 9, 10, 0)
            .single()
            .unwrap()
            .to_rfc3339();
        let h09b = Local
            .with_ymd_and_hms(2026, 11, 29, 9, 45, 0)
            .single()
            .unwrap()
            .to_rfc3339();
        let h13 = Local
            .with_ymd_and_hms(2026, 11, 29, 13, 20, 0)
            .single()
            .unwrap()
            .to_rfc3339();
        let h16 = Local
            .with_ymd_and_hms(2026, 11, 29, 16, 5, 0)
            .single()
            .unwrap()
            .to_rfc3339();

        // Jam aktif: 09 (2 event), 13 (1 event), 16 (1 event) => 3 jam aktif.
        let claude_lines = format!(
            concat!(
                r#"{{"type":"assistant","timestamp":"{h09a}","requestId":"r1","message":{{"id":"m1","model":"claude-opus-5-5","usage":{{"input_tokens":800,"output_tokens":400,"cache_read_input_tokens":50000,"cache_creation_input_tokens":300}}}}}}"#,
                "\n",
                r#"{{"type":"assistant","timestamp":"{h09b}","requestId":"r2","message":{{"id":"m2","model":"claude-opus-5-5","usage":{{"input_tokens":200,"output_tokens":100,"cache_read_input_tokens":4000,"cache_creation_input_tokens":200}}}}}}"#,
                "\n",
                r#"{{"type":"assistant","timestamp":"{h16}","requestId":"r3","message":{{"id":"m3","model":"claude-sonnet-5-5","usage":{{"input_tokens":600,"output_tokens":400,"cache_read_input_tokens":9000,"cache_creation_input_tokens":0}}}}}}"#,
                "\n"
            ),
            h09a = h09a,
            h09b = h09b,
            h16 = h16
        );
        fs::write(claude_dir.join("session.jsonl"), claude_lines).unwrap();

        let codex_line = format!(
            r#"{{"timestamp":"{h13}","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":10000,"cached_input_tokens":8000,"output_tokens":1000,"reasoning_output_tokens":250,"total_tokens":11000}},"last_token_usage":{{"input_tokens":10000,"cached_input_tokens":8000,"output_tokens":1000,"reasoning_output_tokens":250,"total_tokens":11000}}}}}}}}"#
        );
        fs::write(codex_day.join("rollout.jsonl"), format!("{codex_line}\n")).unwrap();

        let cfg = TokenConfig {
            claude_dir: Some(tmp.join("claude")),
            codex_dirs: vec![tmp.join("codex")],
            pricing: test_pricing(),
        };

        // Pukul 17:00:00 lokal => tersisa tepat 7.0 jam
        let now_local = Local
            .with_ymd_and_hms(2026, 11, 29, 17, 0, 0)
            .single()
            .unwrap();
        let mut tracker = TokenTracker::new();
        let report = tracker.refresh_at(&cfg, now_local, false).unwrap();

        // Claude total = (800+400+300) + (200+100+200) + (600+400+0) = 1500 + 500 + 1000 = 3000
        assert_eq!(report.claude.total, 3_000);
        assert_eq!(report.claude.cache_read, 63_000);
        assert_eq!(report.claude.cache_write, 500);
        assert_eq!(report.claude.by_model[0].model, "claude-opus-5-5");
        assert_eq!(report.claude.by_model[0].total, 2_000);
        assert_eq!(report.claude.by_model[1].model, "claude-sonnet-5-5");
        assert_eq!(report.claude.by_model[1].total, 1_000);

        // Codex total = (10000 - 8000) + 1000 = 3000
        assert_eq!(report.codex.total, 3_000);
        assert_eq!(report.codex.cached_input, 8_000);
        assert_eq!(report.codex.input, 10_000);
        assert_eq!(report.codex.output, 1_000);

        // Total hari ini = 6000 di 3 jam aktif (09, 13, 16) -> burnPerHour = 2000
        assert_eq!(report.burn_per_hour, 2_000);
        // Proyeksi akhir hari = 6000 + 2000 * 7 = 20000
        assert_eq!(report.projected_end_of_day, 20_000);

        let _ = fs::remove_dir_all(&tmp);
    }
}
