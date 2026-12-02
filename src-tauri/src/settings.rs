// [Diubah oleh Gemini - 2026-11-28] Pengaturan Glass Island: skema sesuai CONTRACT.md, validasi, load/save JSON.
// [Diubah oleh Gemini - 2026-11-29] Tambah Settings v3 (appearance.surface, appearance.surfaceOpacity clamp 0.1..=1.0, behavior.openMode, fallback enum tak dikenal -> bawaan, kompatibilitas settings.json lama).
// [Diubah oleh Gemini - 2026-11-29] Tambah Settings v5 (notes + notifications.bloom/bloomColor/bloomIntensity/appColors) beserta validasi dan kompatibilitas settings lama.
// [Diubah oleh Gemini - 2026-11-29] Tambah Settings v7 (media.musicMode & guard) beserta normalisasi dan validasi.
use glass_sensors::{Price, TokenConfig};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const MIN_SURFACE_OPACITY: f64 = 0.1;
pub const MAX_SURFACE_OPACITY: f64 = 1.0;
pub const DEFAULT_SURFACE_OPACITY: f64 = 0.85;
pub const DEFAULT_BLOOM_INTENSITY: f64 = 0.7;
pub const DEFAULT_NOTES_SNOOZE_MIN: i64 = 10;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenSettings {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub claude_dir: Option<String>,
    #[serde(default)]
    pub codex_dirs: Vec<String>,
    #[serde(default = "default_pricing")]
    pub pricing: HashMap<String, Price>,
}

impl Default for TokenSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            claude_dir: None,
            codex_dirs: Vec::new(),
            pricing: default_pricing(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum WeatherMode {
    #[default]
    Auto,
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum WeatherUnits {
    #[default]
    Metric,
    Imperial,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherSettings {
    #[serde(default)]
    pub mode: WeatherMode,
    #[serde(default)]
    pub lat: Option<f64>,
    #[serde(default)]
    pub lon: Option<f64>,
    #[serde(default)]
    pub city: Option<String>,
    #[serde(default)]
    pub units: WeatherUnits,
}

impl Default for WeatherSettings {
    fn default() -> Self {
        Self {
            mode: WeatherMode::Auto,
            lat: None,
            lon: None,
            city: None,
            units: WeatherUnits::Metric,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    Auto,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum IdleStyle {
    #[default]
    #[serde(alias = "pill")]
    Glowline,
    Droplet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SurfaceStyle {
    #[default]
    Glass,
    Clear,
}

impl<'de> Deserialize<'de> for SurfaceStyle {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = Option::<serde_json::Value>::deserialize(deserializer)?;
        match raw.as_ref().and_then(|v| v.as_str()) {
            Some(s) if s.eq_ignore_ascii_case("clear") => Ok(Self::Clear),
            Some(s) if s.eq_ignore_ascii_case("glass") => Ok(Self::Glass),
            _ => Ok(Self::Glass),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OpenMode {
    Hover,
    Drag,
    #[default]
    Both,
}

impl<'de> Deserialize<'de> for OpenMode {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = Option::<serde_json::Value>::deserialize(deserializer)?;
        match raw.as_ref().and_then(|v| v.as_str()) {
            Some(s) if s.eq_ignore_ascii_case("hover") => Ok(Self::Hover),
            Some(s) if s.eq_ignore_ascii_case("drag") => Ok(Self::Drag),
            Some(s) if s.eq_ignore_ascii_case("both") => Ok(Self::Both),
            _ => Ok(Self::Both),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Id,
}

impl<'de> Deserialize<'de> for Language {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Option::<String>::deserialize(deserializer)?;
        Ok(if value.as_deref() == Some("id") { Self::Id } else { Self::En })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppearanceSettings {
    #[serde(default)]
    pub language: Language,
    #[serde(default)]
    pub acrylic: bool,
    #[serde(default)]
    pub theme: ThemeMode,
    #[serde(default)]
    pub palette: Palette,
    // [Diubah oleh Gemini - 2026-12-01] Gaya material mangkok v18 (Notch Liquid Glass bawaan, Apple Notch, Notch Titanium) & kepadatan isi mangkok (Bersih/Padat).
    #[serde(default)]
    pub bowl_style: BowlStyle,
    #[serde(default)]
    pub bowl_density: BowlDensity,
    #[serde(default)]
    pub layout_mode: LayoutMode,
    #[serde(default = "default_notch_style", deserialize_with = "deserialize_notch_style")]
    pub notch_style: BowlStyle,
    // [Diubah oleh Gemini - 2026-12-02] Indikator tengah notch idle yang dapat diatur pengguna (pengganti lensa kamera palsu).
    #[serde(default)]
    pub notch_idle_indicator: NotchIdleIndicator,
    #[serde(default)]
    pub idle_style: IdleStyle,
    #[serde(default)]
    pub glow_color: Option<String>,
    #[serde(default = "default_scale")]
    pub scale: f64,
    #[serde(default)]
    pub show_seconds: bool,
    #[serde(default)]
    pub surface: SurfaceStyle,
    #[serde(
        default = "default_surface_opacity",
        deserialize_with = "deserialize_surface_opacity"
    )]
    pub surface_opacity: f64,
    // [Claude 2026-11-30] Posisi pulau di monitor.
    #[serde(default)]
    pub position: IslandPosition,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum IslandPosition {
    TopLeft,
    TopRight,
    LeftCenter,
    RightCenter,
    CornerTopLeft,
    CornerTopRight,
    CornerBottomLeft,
    CornerBottomRight,
    #[default]
    #[serde(other)]
    TopCenter,
}

impl IslandPosition {
    pub fn for_layout(self, layout: LayoutMode) -> Self {
        if layout != LayoutMode::MacbookNotch { return self; }
        match self {
            Self::LeftCenter | Self::CornerTopLeft | Self::CornerBottomLeft => Self::TopLeft,
            Self::RightCenter | Self::CornerTopRight | Self::CornerBottomRight => Self::TopRight,
            _ => self,
        }
    }

    pub fn code(self) -> u8 {
        match self {
            Self::TopCenter => 0,
            Self::TopLeft => 1,
            Self::TopRight => 2,
            Self::LeftCenter => 3,
            Self::RightCenter => 4,
            Self::CornerTopLeft => 5,
            Self::CornerTopRight => 6,
            Self::CornerBottomLeft => 7,
            Self::CornerBottomRight => 8,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LayoutMode {
    Bowl,
    MacbookNotch,
}

impl Default for LayoutMode {
    fn default() -> Self {
        if env!("GI_DEFAULT_LAYOUT") == "macbook-notch" { Self::MacbookNotch } else { Self::Bowl }
    }
}

impl<'de> Deserialize<'de> for LayoutMode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        Ok(match value.as_str() {
            Some("macbook-notch") => Self::MacbookNotch,
            _ => Self::Bowl,
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Palette {
    Classic,
    Glass, // v7.1: kaca berwarna (gaya v4/v5), opasitas ikut surfaceOpacity
    Mono,
    #[default]
    #[serde(other)]
    Solid,
}

// [Diubah oleh Gemini - 2026-12-01] Gaya material setengah mangkok v18: Notch Liquid Glass (bawaan), Apple Notch, Notch Titanium.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum BowlStyle {
    AppleNotch,
    Titanium,
    #[default]
    #[serde(other)]
    LiquidGlass,
}

fn default_notch_style() -> BowlStyle {
    BowlStyle::AppleNotch
}

fn deserialize_notch_style<'de, D: Deserializer<'de>>(deserializer: D) -> Result<BowlStyle, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value.as_str() {
        Some("liquid-glass") => BowlStyle::LiquidGlass,
        Some("titanium") => BowlStyle::Titanium,
        _ => default_notch_style(),
    })
}

// [Diubah oleh Gemini - 2026-12-02] Pilihan indikator tengah Apple MacBook Notch (jam/cuaca/CPU-RAM/notifikasi/polos).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum NotchIdleIndicator {
    #[default]
    Clock,
    ClockWeather,
    Weather,
    System,
    Notifications,
    None,
}

impl<'de> Deserialize<'de> for NotchIdleIndicator {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        Ok(match value.as_str() {
            Some("clock-weather") => Self::ClockWeather,
            Some("weather") => Self::Weather,
            Some("system") => Self::System,
            Some("notifications") => Self::Notifications,
            Some("none") => Self::None,
            _ => Self::Clock,
        })
    }
}

// [Diubah oleh Gemini - 2026-12-01] Kepadatan isi mangkok hover v18: Clean (2 baris) atau Dense (3 baris dengan sela 12 px).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BowlDensity {
    Dense,
    #[default]
    #[serde(other)]
    Clean,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LauncherSettings {
    pub enabled: bool,
    pub apps: Vec<String>,
    pub max_apps: i64,
    pub show_tasks: bool,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            apps: Vec::new(),
            max_apps: 8,
            show_tasks: true,
        }
    }
}

fn valid_app_id(id: &str) -> bool {
    id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            language: Language::En,
            acrylic: false,
            theme: ThemeMode::Auto,
            palette: Palette::Solid,
            bowl_style: BowlStyle::LiquidGlass,
            bowl_density: BowlDensity::Clean,
            layout_mode: LayoutMode::default(),
            notch_style: default_notch_style(),
            notch_idle_indicator: NotchIdleIndicator::Clock,
            idle_style: IdleStyle::Glowline,
            glow_color: None,
            scale: 1.0,
            show_seconds: false,
            surface: SurfaceStyle::Glass,
            surface_opacity: DEFAULT_SURFACE_OPACITY,
            position: IslandPosition::TopCenter,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorSettings {
    #[serde(default)]
    pub autostart: bool,
    #[serde(default = "default_true")]
    pub hide_on_fullscreen: bool,
    #[serde(default = "default_true")]
    pub expand_on_hover: bool,
    #[serde(default)]
    pub open_mode: OpenMode,
}

impl Default for BehaviorSettings {
    fn default() -> Self {
        Self {
            autostart: false,
            hide_on_fullscreen: true,
            expand_on_hover: true,
            open_mode: OpenMode::Both,
        }
    }
}

// [Diubah oleh Gemini - 2026-11-29] Mode tampilan musik v7 ("auto" bawaan, "off" = tidak mengambil alih pulau).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MusicMode {
    #[default]
    Auto,
    Off,
}

impl<'de> Deserialize<'de> for MusicMode {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = Option::<serde_json::Value>::deserialize(deserializer)?;
        match raw.as_ref().and_then(|v| v.as_str()) {
            Some(s) if s.trim().eq_ignore_ascii_case("off") => Ok(Self::Off),
            Some(s) if s.trim().eq_ignore_ascii_case("auto") => Ok(Self::Auto),
            _ => Ok(Self::Auto),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSettings {
    #[serde(default = "default_true")]
    pub special_skins: bool,
    #[serde(default = "default_true")]
    pub show_generic_audio: bool,
    #[serde(default = "default_true")]
    pub beat_glow: bool,
    #[serde(default = "default_true")]
    pub lyrics: bool,
    #[serde(default)]
    pub music_mode: MusicMode,
}

impl Default for MediaSettings {
    fn default() -> Self {
        Self {
            special_skins: true,
            show_generic_audio: true,
            beat_glow: true,
            lyrics: true,
            music_mode: MusicMode::Auto,
        }
    }
}

// [Diubah oleh Gemini - 2026-11-29] Settings v4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrayerMethod {
    #[serde(other)]
    Kemenag,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NetworkSettings {
    pub enabled: bool,
    pub show_ssid: bool,
}

impl Default for NetworkSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            show_ssid: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NotificationsSettings {
    pub enabled: bool,
    pub show_body: bool,
    #[serde(default = "default_true")]
    pub hide_windows_banners: bool,
    pub muted_apps: Vec<String>,
    pub duration_sec: i64,
    // v5
    pub bloom: bool,
    pub bloom_color: String,
    #[serde(deserialize_with = "deserialize_bloom_intensity")]
    pub bloom_intensity: f64,
    pub app_colors: HashMap<String, String>,
}

impl Default for NotificationsSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            show_body: true,
            hide_windows_banners: true,
            muted_apps: Vec::new(),
            duration_sec: 6,
            bloom: true,
            bloom_color: "app".to_string(),
            bloom_intensity: DEFAULT_BLOOM_INTENSITY,
            app_colors: HashMap::new(),
        }
    }
}

// [Diubah oleh Gemini - 2026-11-29] Settings v5 untuk Catatan mini & pengingat waktu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NotesSettings {
    pub enabled: bool,
    pub reminder_sound: bool,
    pub snooze_min: i64,
}

impl Default for NotesSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            reminder_sound: true,
            snooze_min: DEFAULT_NOTES_SNOOZE_MIN,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TimerSettings {
    pub work_min: i64,
    pub short_break_min: i64,
    pub long_break_min: i64,
    pub cycles_before_long: i64,
    pub auto_start_next: bool,
    pub sound: bool,
}

impl Default for TimerSettings {
    fn default() -> Self {
        Self {
            work_min: 25,
            short_break_min: 5,
            long_break_min: 15,
            cycles_before_long: 4,
            auto_start_next: false,
            sound: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RemindersSettings {
    pub eye_enabled: bool,
    pub eye_every_min: i64,
    pub water_enabled: bool,
    pub water_every_min: i64,
    pub prayer_enabled: bool,
    pub prayer_method: PrayerMethod,
    pub prayer_alert_min: i64,
}

impl Default for RemindersSettings {
    fn default() -> Self {
        Self {
            eye_enabled: true,
            eye_every_min: 20,
            water_enabled: false,
            water_every_min: 60,
            prayer_enabled: true,
            prayer_method: PrayerMethod::Kemenag,
            prayer_alert_min: 5,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ShelfSettings {
    pub max_items: i64,
}

impl Default for ShelfSettings {
    fn default() -> Self {
        Self { max_items: 20 }
    }
}

// [Diubah oleh Gemini - 2026-11-29] Settings v7 untuk modul Guard (Anti-PMO).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QuoteKind {
    Ayat,
    Tokoh,
}

fn default_quote_kinds() -> Vec<QuoteKind> {
    vec![QuoteKind::Ayat, QuoteKind::Tokoh]
}

fn deserialize_quote_kinds<'de, D>(deserializer: D) -> Result<Vec<QuoteKind>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Option::<serde_json::Value>::deserialize(deserializer)?;
    let Some(items) = raw.and_then(|v| v.as_array().cloned()) else {
        return Ok(default_quote_kinds());
    };
    let mut out = Vec::new();
    for item in items {
        if let Some(s) = item.as_str() {
            let parsed = if s.trim().eq_ignore_ascii_case("ayat") {
                Some(QuoteKind::Ayat)
            } else if s.trim().eq_ignore_ascii_case("tokoh") {
                Some(QuoteKind::Tokoh)
            } else {
                None
            };
            if let Some(kind) = parsed {
                if !out.contains(&kind) {
                    out.push(kind);
                }
            }
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GuardSettings {
    pub enabled: bool,
    pub screen_time: bool,
    pub alerts: bool,
    #[serde(deserialize_with = "deserialize_quote_kinds")]
    pub quote_kinds: Vec<QuoteKind>,
    pub nudge_while_pending: bool,
}

impl Default for GuardSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            screen_time: true,
            alerts: true,
            quote_kinds: default_quote_kinds(),
            nudge_while_pending: true,
        }
    }
}

/// v7.1: isi menu pulau yang dipilih user. Kunci berupa string bebas (UI yang memvalidasi,
/// kunci tak dikenal diabaikan UI); urutan `tabs` = urutan tab detail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MenuSettings {
    pub version: u8,
    pub tabs: Vec<String>,
    pub hover: Vec<String>,
}

impl Default for MenuSettings {
    fn default() -> Self {
        let list = |items: &[&str]| items.iter().map(|item| (*item).to_string()).collect();
        Self {
            version: 2,
            tabs: list(&["music", "device", "control", "weather", "tokens", "focus", "file", "convert", "compress", "notes", "streak", "clipboard"]),
            hover: list(&["weather", "device", "network", "focus", "battery", "launcher", "tasks", "note", "streak"]),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default)]
    pub voice: crate::voice::Preferences,
    #[serde(default)]
    pub clipboard: ClipboardSettings,
    #[serde(default)]
    pub tokens: TokenSettings,
    #[serde(default)]
    pub launcher: LauncherSettings,
    #[serde(default)]
    pub weather: WeatherSettings,
    #[serde(default)]
    pub appearance: AppearanceSettings,
    #[serde(default)]
    pub behavior: BehaviorSettings,
    #[serde(default)]
    pub media: MediaSettings,
    #[serde(default)]
    pub network: NetworkSettings,
    #[serde(default)]
    pub notifications: NotificationsSettings,
    #[serde(default)]
    pub timer: TimerSettings,
    #[serde(default)]
    pub reminders: RemindersSettings,
    #[serde(default)]
    pub shelf: ShelfSettings,
    #[serde(default)]
    pub notes: NotesSettings,
    #[serde(default)]
    pub guard: GuardSettings,
    #[serde(default)]
    pub menu: MenuSettings,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ClipboardSettings {
    pub enabled: bool,
    pub max_items: usize,
}

impl Default for ClipboardSettings {
    fn default() -> Self {
        Self { enabled: true, max_items: 50 }
    }
}

fn default_true() -> bool {
    true
}

fn default_scale() -> f64 {
    1.0
}

fn default_surface_opacity() -> f64 {
    DEFAULT_SURFACE_OPACITY
}

pub fn is_valid_hex_color(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed.len() == 7
        && trimmed.starts_with('#')
        && trimmed[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn clamp_surface_opacity(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(MIN_SURFACE_OPACITY, MAX_SURFACE_OPACITY)
    } else {
        DEFAULT_SURFACE_OPACITY
    }
}

pub fn clamp_bloom_intensity(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        DEFAULT_BLOOM_INTENSITY
    }
}

fn deserialize_surface_opacity<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Option::<f64>::deserialize(deserializer)?;
    Ok(raw
        .map(clamp_surface_opacity)
        .unwrap_or(DEFAULT_SURFACE_OPACITY))
}

fn deserialize_bloom_intensity<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Option::<f64>::deserialize(deserializer)?;
    Ok(raw
        .map(clamp_bloom_intensity)
        .unwrap_or(DEFAULT_BLOOM_INTENSITY))
}

pub fn default_pricing() -> HashMap<String, Price> {
    // [Claude 2026-11-29] Harga resmi API Anthropic (USD / 1 juta token, cache 2026-11-03).
    // cacheWrite = tarif TTL 1 jam (2x input) karena Claude Code memakai cache 1 jam.
    let rows: [(&str, f64, f64, f64, f64); 6] = [
        ("claude-opus-5-5", 4.0, 20.0, 0.20, 8.0),
        ("claude-sonnet-5-5", 2.0, 10.0, 0.10, 4.0),
        ("claude-haiku-5-5", 0.10, 0.50, 0.01, 0.20),
        ("claude-fable-5-2", 8.0, 40.0, 0.20, 16.0),
        ("default-claude", 4.0, 20.0, 0.20, 8.0),
        ("default-codex", 1.25, 10.0, 0.125, 0.0),
    ];
    rows.iter()
        .map(|(k, i, o, r, w)| {
            (
                k.to_string(),
                Price {
                    input: *i,
                    output: *o,
                    cache_read: *r,
                    cache_write: *w,
                },
            )
        })
        .collect()
}

impl Settings {
    pub fn normalize(&mut self) {
        if !self.voice.valid() {
            self.voice = crate::voice::Preferences::default();
        }
        // [Claude 2026-11-29] Acrylic DWM mengabaikan SetWindowRgn dan melukis seluruh jendela 760x460
        // (kotak abu-abu, laporan user). Dinonaktifkan sampai ada implementasi jendela-blur seukuran pulau.
        self.appearance.acrylic = false;
        for list in [&mut self.menu.tabs, &mut self.menu.hover] {
            let mut seen = std::collections::HashSet::new();
            list.retain(|key| {
                !key.is_empty() && key.len() <= 32 && key.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
                    && seen.insert(key.clone())
            });
            list.truncate(32);
        }
        self.launcher.max_apps = self.launcher.max_apps.clamp(1, 8);
        let mut seen = std::collections::HashSet::new();
        self.launcher.apps.retain_mut(|id| {
            id.make_ascii_lowercase();
            valid_app_id(id) && seen.insert(id.clone())
        });
        self.notifications.duration_sec = self.notifications.duration_sec.clamp(1, 60);
        self.notifications.bloom_intensity =
            clamp_bloom_intensity(self.notifications.bloom_intensity);
        let trimmed_bloom = self.notifications.bloom_color.trim();
        if trimmed_bloom.is_empty() || trimmed_bloom.eq_ignore_ascii_case("app") {
            self.notifications.bloom_color = "app".to_string();
        } else {
            self.notifications.bloom_color = trimmed_bloom.to_string();
        }
        for color in self.notifications.app_colors.values_mut() {
            *color = color.trim().to_string();
        }
        self.notes.snooze_min = self.notes.snooze_min.clamp(1, 120);
        self.timer.work_min = self.timer.work_min.clamp(1, 1440);
        self.timer.short_break_min = self.timer.short_break_min.clamp(1, 1440);
        self.timer.long_break_min = self.timer.long_break_min.clamp(1, 1440);
        self.timer.cycles_before_long = self.timer.cycles_before_long.clamp(1, 99);
        self.reminders.eye_every_min = self.reminders.eye_every_min.clamp(1, 1440);
        self.reminders.water_every_min = self.reminders.water_every_min.clamp(1, 1440);
        self.reminders.prayer_alert_min = self.reminders.prayer_alert_min.clamp(0, 120);
        self.clipboard.max_items = self.clipboard.max_items.clamp(1, 50);
        self.shelf.max_items = self.shelf.max_items.clamp(1, 1000);
        self.appearance.surface_opacity = clamp_surface_opacity(self.appearance.surface_opacity);
        // [Diubah oleh Gemini - 2026-11-29] Normalisasi Settings v7 guard.quoteKinds (dedupe, fallback bawaan bila kosong).
        let mut deduped_quotes = Vec::new();
        for kind in &self.guard.quote_kinds {
            if !deduped_quotes.contains(kind) {
                deduped_quotes.push(*kind);
            }
        }
        if deduped_quotes.is_empty() {
            deduped_quotes = default_quote_kinds();
        }
        self.guard.quote_kinds = deduped_quotes;
    }

    pub fn validate(&self) -> Result<(), String> {
        if !(1..=8).contains(&self.launcher.max_apps)
            || self.launcher.apps.iter().any(|id| !valid_app_id(id))
        {
            return Err("Pengaturan launcher tidak valid".into());
        }
        if !self.appearance.scale.is_finite() || !(0.5..=2.0).contains(&self.appearance.scale) {
            return Err("appearance.scale harus di antara 0.5 dan 2.0".to_string());
        }

        if !self.appearance.surface_opacity.is_finite()
            || !(MIN_SURFACE_OPACITY..=MAX_SURFACE_OPACITY)
                .contains(&self.appearance.surface_opacity)
        {
            return Err("appearance.surfaceOpacity harus di antara 0.1 dan 1.0".to_string());
        }

        if let Some(ref color) = self.appearance.glow_color {
            if !is_valid_hex_color(color) {
                return Err("appearance.glowColor harus berformat #RRGGBB atau null".to_string());
            }
        }

        // Validasi Settings v5 (notifications bloom & notes snoozeMin).
        if self.notifications.bloom_color != "app"
            && !is_valid_hex_color(&self.notifications.bloom_color)
        {
            return Err(
                "notifications.bloomColor harus \"app\" atau berformat #RRGGBB".to_string(),
            );
        }
        if !self.notifications.bloom_intensity.is_finite()
            || !(0.0..=1.0).contains(&self.notifications.bloom_intensity)
        {
            return Err("notifications.bloomIntensity harus di antara 0.0 dan 1.0".to_string());
        }
        for (app, color) in &self.notifications.app_colors {
            if app.trim().is_empty() {
                return Err(
                    "nama aplikasi pada notifications.appColors tidak boleh kosong".to_string(),
                );
            }
            if !is_valid_hex_color(color) {
                return Err(format!(
                    "warna untuk aplikasi '{app}' pada notifications.appColors harus berformat #RRGGBB"
                ));
            }
        }
        if !(1..=120).contains(&self.notes.snooze_min) {
            return Err("notes.snoozeMin harus di antara 1 dan 120".to_string());
        }
        // [Diubah oleh Gemini - 2026-11-29] Validasi Settings v7 guard.quoteKinds minimal satu jenis.
        if self.guard.quote_kinds.is_empty() {
            return Err("guard.quoteKinds minimal berisi satu jenis (\"ayat\" atau \"tokoh\")".to_string());
        }

        if let Some(lat) = self.weather.lat {
            if !lat.is_finite() || !(-90.0..=90.0).contains(&lat) {
                return Err("weather.lat harus di antara -90 dan 90".to_string());
            }
        }
        if let Some(lon) = self.weather.lon {
            if !lon.is_finite() || !(-180.0..=180.0).contains(&lon) {
                return Err("weather.lon harus di antara -180 dan 180".to_string());
            }
        }
        if self.weather.lat.is_some() != self.weather.lon.is_some() {
            return Err("weather.lat dan weather.lon harus diisi berpasangan".to_string());
        }

        for (model, price) in &self.tokens.pricing {
            if model.trim().is_empty() {
                return Err("nama model pada tokens.pricing tidak boleh kosong".to_string());
            }
            let vals = [
                price.input,
                price.output,
                price.cache_read,
                price.cache_write,
            ];
            if vals.iter().any(|v| !v.is_finite() || *v < 0.0) {
                return Err(format!(
                    "harga token untuk model '{model}' harus angka non-negatif"
                ));
            }
        }

        Ok(())
    }

    pub fn to_token_config(&self) -> TokenConfig {
        let claude_dir = self
            .tokens
            .claude_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let codex_dirs = self
            .tokens
            .codex_dirs
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .collect();
        TokenConfig {
            claude_dir,
            codex_dirs,
            pricing: self.tokens.pricing.clone(),
        }
    }
}

pub fn settings_path(config_dir: &Path) -> PathBuf {
    config_dir.join("settings.json")
}

const PRE_V13B_TABS: &[&str] = &["music", "device", "control", "weather", "tokens", "focus", "file", "notes", "streak", "clipboard"];

fn parse_saved_settings(raw: &str) -> Result<Settings, serde_json::Error> {
    let json: serde_json::Value = serde_json::from_str(raw)?;
    let legacy_clipboard = json.get("clipboard").is_none();
    let legacy_file_tools = json.pointer("/menu/version").is_none();
    let legacy_layout = json.pointer("/appearance/layoutMode").is_none();
    let mut settings: Settings = serde_json::from_value(json)?;
    if legacy_layout {
        settings.appearance.layout_mode = LayoutMode::Bowl;
    }
    let matches = |saved: &[String], expected: &[&str]| saved.iter().map(String::as_str).eq(expected.iter().copied());
    if legacy_clipboard && matches(&settings.menu.tabs, &PRE_V13B_TABS[..PRE_V13B_TABS.len() - 1]) {
        settings.menu.tabs.push("clipboard".into());
    }
    if legacy_file_tools && matches(&settings.menu.tabs, PRE_V13B_TABS) {
        settings.menu.tabs = MenuSettings::default().tabs;
    }
    Ok(settings)
}

#[cfg(test)]
#[test]
fn layout_preset_and_saved_layout_are_independent() {
    let preset = Settings::default();
    assert_eq!(serde_json::to_value(&preset).unwrap()["appearance"]["layoutMode"], env!("GI_DEFAULT_LAYOUT"));
    let legacy = parse_saved_settings(r#"{"appearance":{"bowlStyle":"titanium"}}"#).unwrap();
    assert_eq!(legacy.appearance.layout_mode, LayoutMode::Bowl);
    assert_eq!(legacy.appearance.bowl_style, BowlStyle::Titanium);
    assert_eq!(legacy.appearance.notch_style, BowlStyle::AppleNotch);
    let stored = parse_saved_settings(r#"{"appearance":{"layoutMode":"macbook-notch","notchStyle":"liquid-glass","notchIdleIndicator":"system","position":"left-center"}}"#).unwrap();
    assert_eq!(stored.appearance.position, IslandPosition::LeftCenter);
    assert_eq!(stored.appearance.notch_idle_indicator, NotchIdleIndicator::System);
    assert_eq!(stored.appearance.position.for_layout(stored.appearance.layout_mode), IslandPosition::TopLeft);
    let json = serde_json::to_string(&stored).unwrap();
    assert_eq!(parse_saved_settings(&json).unwrap().appearance, stored.appearance);
    let invalid = parse_saved_settings(r#"{"appearance":{"layoutMode":42,"notchStyle":"unknown","notchIdleIndicator":"camera"}}"#).unwrap();
    assert_eq!(invalid.appearance.layout_mode, LayoutMode::Bowl);
    assert_eq!(invalid.appearance.notch_style, BowlStyle::AppleNotch);
    assert_eq!(invalid.appearance.notch_idle_indicator, NotchIdleIndicator::Clock);
}

pub fn load_settings(config_dir: &Path) -> Settings {
    let path = settings_path(config_dir);
    match fs::read_to_string(&path) {
        Ok(raw) => match parse_saved_settings(&raw) {
            Ok(mut s) => {
                s.normalize();
                if s.validate().is_ok() {
                    s
                } else {
                    eprintln!("[settings] nilai di {:?} tidak valid, memakai bawaan", path);
                    Settings::default()
                }
            }
            Err(err) => {
                eprintln!("[settings] gagal parse {:?}: {err}, memakai bawaan", path);
                Settings::default()
            }
        },
        Err(_) => Settings::default(),
    }
}

pub fn save_settings(config_dir: &Path, settings: &Settings) -> Result<(), String> {
    settings.validate()?;
    fs::create_dir_all(config_dir)
        .map_err(|e| format!("gagal membuat direktori konfigurasi: {e}"))?;
    let path = settings_path(config_dir);
    let tmp = config_dir.join("settings.json.tmp");
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("gagal serialisasi settings: {e}"))?;
    fs::write(&tmp, json).map_err(|e| format!("gagal menulis settings sementara: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("gagal menyimpan settings.json: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_match_contract_json() {
        let s = Settings::default();
        let val = serde_json::to_value(&s).expect("serialize default settings");
        assert_eq!(val["tokens"]["enabled"], true);
        assert!(val["tokens"]["claudeDir"].is_null());
        assert_eq!(val["tokens"]["codexDirs"], serde_json::json!([]));
        assert_eq!(val["tokens"]["pricing"]["claude-opus-5-5"]["input"], 4.0);
        assert_eq!(val["tokens"]["pricing"]["default-claude"]["output"], 20.0);
        assert_eq!(
            val["tokens"]["pricing"]["default-codex"]["cacheRead"],
            0.125
        );
        assert_eq!(val["weather"]["mode"], "auto");
        assert_eq!(val["weather"]["units"], "metric");
        assert_eq!(val["appearance"]["acrylic"], false);
        assert_eq!(val["appearance"]["theme"], "auto");
        assert_eq!(val["appearance"]["idleStyle"], "glowline");
        assert!(val["appearance"]["glowColor"].is_null());
        assert_eq!(val["appearance"]["scale"], 1.0);
        assert_eq!(val["appearance"]["showSeconds"], false);
        assert_eq!(val["appearance"]["surface"], "glass");
        assert_eq!(val["appearance"]["surfaceOpacity"], 0.85);
        assert_eq!(val["behavior"]["autostart"], false);
        assert_eq!(val["behavior"]["hideOnFullscreen"], true);
        assert_eq!(val["behavior"]["expandOnHover"], true);
        assert_eq!(val["behavior"]["openMode"], "both");
        assert_eq!(val["media"]["specialSkins"], true);
        assert_eq!(val["media"]["showGenericAudio"], true);
        assert!(s.validate().is_ok());

        // Nilai lama "pill" dibaca sebagai "glowline" (CONTRACT v2).
        let legacy: Settings =
            serde_json::from_str(r##"{"appearance":{"idleStyle":"pill","glowColor":"#4CC9F0"}}"##)
                .expect("parse legacy pill");
        assert_eq!(legacy.appearance.idle_style, IdleStyle::Glowline);
        assert_eq!(legacy.appearance.glow_color.as_deref(), Some("#4CC9F0"));
        assert_eq!(legacy.appearance.surface, SurfaceStyle::Glass);
        assert_eq!(legacy.appearance.surface_opacity, 0.85);
        assert_eq!(legacy.behavior.open_mode, OpenMode::Both);
        assert!(legacy.validate().is_ok());
    }

    #[test]
    fn settings_v3_clamps_opacity_and_falls_back_unknown_enums() {
        let low: Settings = serde_json::from_str(
            r#"{"appearance":{"surface":"clear","surfaceOpacity":0.0},"behavior":{"openMode":"drag"}}"#,
        )
        .expect("parse low opacity");
        assert_eq!(low.appearance.surface, SurfaceStyle::Clear);
        assert_eq!(low.appearance.surface_opacity, 0.1);
        assert_eq!(low.behavior.open_mode, OpenMode::Drag);
        assert!(low.validate().is_ok());

        let high: Settings = serde_json::from_str(
            r#"{"appearance":{"surface":"frosted","surfaceOpacity":2.5},"behavior":{"openMode":"swipe"}}"#,
        )
        .expect("parse high opacity & unknown enums");
        assert_eq!(high.appearance.surface, SurfaceStyle::Glass);
        assert_eq!(high.appearance.surface_opacity, 1.0);
        assert_eq!(high.behavior.open_mode, OpenMode::Both);
        assert!(high.validate().is_ok());

        let null_fields: Settings = serde_json::from_str(
            r#"{"appearance":{"surface":null,"surfaceOpacity":null},"behavior":{"openMode":null}}"#,
        )
        .expect("parse null v3 fields");
        assert_eq!(null_fields.appearance.surface, SurfaceStyle::Glass);
        assert_eq!(null_fields.appearance.surface_opacity, 0.85);
        assert_eq!(null_fields.behavior.open_mode, OpenMode::Both);

        let hover_mode: Settings = serde_json::from_str(
            r#"{"appearance":{"surfaceOpacity":0.42},"behavior":{"openMode":"hover"}}"#,
        )
        .expect("parse hover mode");
        assert_eq!(hover_mode.appearance.surface_opacity, 0.42);
        assert_eq!(hover_mode.behavior.open_mode, OpenMode::Hover);
    }

    #[test]
    fn legacy_settings_file_loads_with_v3_defaults_and_roundtrips() {
        let dir = std::env::temp_dir().join(format!("glass-island-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        let legacy_json = r#"{
            "appearance": { "acrylic": false, "theme": "light", "idleStyle": "droplet", "scale": 1.0, "showSeconds": true },
            "behavior": { "autostart": false, "hideOnFullscreen": true, "expandOnHover": false }
        }"#;
        fs::write(settings_path(&dir), legacy_json).expect("write legacy settings");

        let mut loaded = load_settings(&dir);
        assert_eq!(loaded.appearance.theme, ThemeMode::Light);
        assert_eq!(loaded.appearance.idle_style, IdleStyle::Droplet);
        assert!(loaded.appearance.show_seconds);
        assert_eq!(loaded.appearance.surface, SurfaceStyle::Glass);
        assert_eq!(loaded.appearance.surface_opacity, 0.85);
        assert!(!loaded.behavior.expand_on_hover);
        assert_eq!(loaded.behavior.open_mode, OpenMode::Both);

        loaded.appearance.surface = SurfaceStyle::Clear;
        loaded.appearance.surface_opacity = 0.35;
        loaded.behavior.open_mode = OpenMode::Drag;
        save_settings(&dir, &loaded).expect("save v3 settings");

        let reloaded = load_settings(&dir);
        assert_eq!(reloaded.appearance.surface, SurfaceStyle::Clear);
        assert_eq!(reloaded.appearance.surface_opacity, 0.35);
        assert_eq!(reloaded.behavior.open_mode, OpenMode::Drag);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn v10_migrates_default_menu_without_reordering_custom_menus() {
        let defaults = MenuSettings::default().tabs;
        let v14 = PRE_V13B_TABS.iter().map(|key| (*key).to_owned()).collect::<Vec<_>>();
        let previous = &v14[..v14.len() - 1];
        let migrate = |tabs: &[String]| {
            let raw = serde_json::json!({ "menu": { "tabs": tabs } }).to_string();
            parse_saved_settings(&raw).unwrap()
        };
        let migrated = migrate(previous);
        assert_eq!(migrated.menu.tabs, defaults);
        assert!(migrated.clipboard.enabled && migrated.media.lyrics);
        assert_eq!(migrated.clipboard.max_items, 50);
        assert_eq!(migrate(&["notes".into(), "device".into()]).menu.tabs, ["notes", "device"]);
        assert_eq!(migrate(&v14).menu.tabs, defaults);
        let explicit = serde_json::json!({ "clipboard": { "enabled": false }, "menu": { "version": 2, "tabs": previous } });
        assert_eq!(parse_saved_settings(&explicit.to_string()).unwrap().menu.tabs, previous);
    }

    #[test]
    fn v9_defaults_and_false_values_roundtrip() {
        let old: Settings = serde_json::from_str(r#"{"media":{"specialSkins":false},"notifications":{"showBody":false}}"#).unwrap();
        assert!(old.media.beat_glow && old.notifications.hide_windows_banners);
        let disabled: Settings = serde_json::from_str(r#"{"media":{"beatGlow":false},"notifications":{"hideWindowsBanners":false}}"#).unwrap();
        let json = serde_json::to_value(disabled).unwrap();
        assert_eq!(json["media"]["beatGlow"], false);
        assert_eq!(json["notifications"]["hideWindowsBanners"], false);
    }

    #[test]
    fn v4_defaults_match_legacy_and_partial_settings() {
        let old: Settings = serde_json::from_str(r#"{"behavior":{"openMode":"drag"}}"#).unwrap();
        let json = serde_json::to_value(old).unwrap();
        assert_eq!(
            json["network"],
            serde_json::json!({"enabled":true,"showSsid":true})
        );
        assert_eq!(
            json["notifications"],
            serde_json::json!({
                "enabled": true,
                "showBody": true,
                "hideWindowsBanners": true,
                "mutedApps": [],
                "durationSec": 6,
                "bloom": true,
                "bloomColor": "app",
                "bloomIntensity": 0.7,
                "appColors": {}
            })
        );
        assert_eq!(
            json["notes"],
            serde_json::json!({"enabled": true, "reminderSound": true, "snoozeMin": 10})
        );
        assert_eq!(
            json["timer"],
            serde_json::json!({"workMin":25,"shortBreakMin":5,"longBreakMin":15,"cyclesBeforeLong":4,"autoStartNext":false,"sound":true})
        );
        assert_eq!(
            json["reminders"],
            serde_json::json!({"eyeEnabled":true,"eyeEveryMin":20,"waterEnabled":false,"waterEveryMin":60,"prayerEnabled":true,"prayerMethod":"kemenag","prayerAlertMin":5})
        );
        assert_eq!(json["shelf"], serde_json::json!({"maxItems":20}));
        let mut s: Settings = serde_json::from_value(serde_json::json!({
            "timer": {"workMin": -1, "cyclesBeforeLong": 200},
            "reminders": {"prayerMethod": "unknown", "prayerAlertMin": -20},
            "notifications": {"durationSec": 100}, "shelf": {"maxItems": 0}
        }))
        .unwrap();
        s.normalize();
        assert_eq!(
            (
                s.timer.work_min,
                s.timer.cycles_before_long,
                s.timer.short_break_min
            ),
            (1, 99, 5)
        );
        assert_eq!(s.reminders.prayer_method, PrayerMethod::Kemenag);
        assert_eq!(
            (
                s.reminders.prayer_alert_min,
                s.notifications.duration_sec,
                s.shelf.max_items
            ),
            (0, 60, 1)
        );
    }

    #[test]
    fn launcher_and_palette_migrate_and_roundtrip() {
        let old: Settings = serde_json::from_str(r#"{"appearance":{"theme":"light"}}"#).unwrap();
        assert_eq!(old.launcher, LauncherSettings::default());
        assert_eq!(old.appearance.palette, Palette::Solid);
        assert_eq!(old.appearance.theme, ThemeMode::Light);
        let id = "a".repeat(40);
        let another = "b".repeat(40);
        let mut s: Settings = serde_json::from_value(serde_json::json!({
            "launcher":{"maxApps":10, "apps":[id.to_uppercase(), "invalid", another, id]},
            "appearance":{"acrylic":true, "palette":"classic"}
        }))
        .unwrap();
        s.normalize();
        assert_eq!(s.launcher.apps, vec![id, another]);
        assert_eq!(s.launcher.max_apps, 8);
        assert!(!s.appearance.acrylic);
        assert_eq!(s.appearance.palette, Palette::Classic);
        assert!(s.validate().is_ok());
        assert_eq!(
            serde_json::from_value::<Settings>(serde_json::to_value(&s).unwrap()).unwrap(),
            s
        );
    }

    #[test]
    fn glass_palette_and_menu_roundtrip() {
        let mut s: Settings = serde_json::from_value(serde_json::json!({
            "appearance":{"palette":"glass"},
            "menu":{"tabs":["streak","music","streak","BAD key",""], "hover":[]}
        }))
        .unwrap();
        s.normalize();
        assert_eq!(s.appearance.palette, Palette::Glass);
        assert_eq!(s.menu.tabs, vec!["streak".to_string(), "music".to_string()]);
        assert!(s.menu.hover.is_empty());
        let back: Settings = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
        assert_eq!(back, s);
        let unknown: Settings = serde_json::from_str(r#"{"appearance":{"palette":"neon"}}"#).unwrap();
        assert_eq!(unknown.appearance.palette, Palette::Solid);
    }

    #[test]
    fn validate_rejects_bad_ranges() {
        let mut s = Settings::default();
        s.appearance.scale = 5.0;
        assert!(s.validate().is_err());

        let mut s_op = Settings::default();
        s_op.appearance.surface_opacity = 0.05;
        assert!(s_op.validate().is_err());
        s_op.normalize();
        assert_eq!(s_op.appearance.surface_opacity, 0.1);
        assert!(s_op.validate().is_ok());

        let mut s_op_nan = Settings::default();
        s_op_nan.appearance.surface_opacity = f64::NAN;
        assert!(s_op_nan.validate().is_err());
        s_op_nan.normalize();
        assert_eq!(s_op_nan.appearance.surface_opacity, 0.85);
        assert!(s_op_nan.validate().is_ok());

        let mut s_color = Settings::default();
        s_color.appearance.glow_color = Some("biru".to_string());
        assert!(s_color.validate().is_err());

        let mut s2 = Settings::default();
        s2.weather.lat = Some(95.0);
        s2.weather.lon = Some(106.8);
        assert!(s2.validate().is_err());

        let mut s3 = Settings::default();
        s3.weather.lat = Some(-6.2);
        s3.weather.lon = None;
        assert!(s3.validate().is_err());
    }

    // [Diubah oleh Gemini - 2026-11-29] Unit test Settings v5: default, clamp, validasi warna bloom & appColors, kompatibilitas settings lama.
    #[test]
    fn settings_v5_defaults_validation_and_clamping() {
        // Settings v4 lama tanpa field notes & bloom tetap terbaca dengan bawaan kontrak v5.
        let legacy_v4: Settings = serde_json::from_str(
            r#"{"notifications":{"enabled":true,"showBody":false,"mutedApps":["Slack"],"durationSec":8}}"#,
        )
        .expect("parse legacy v4 settings");
        assert!(!legacy_v4.notifications.show_body);
        assert_eq!(legacy_v4.notifications.duration_sec, 8);
        assert!(legacy_v4.notifications.bloom);
        assert_eq!(legacy_v4.notifications.bloom_color, "app");
        assert_eq!(legacy_v4.notifications.bloom_intensity, 0.7);
        assert!(legacy_v4.notifications.app_colors.is_empty());
        assert!(legacy_v4.notes.enabled);
        assert!(legacy_v4.notes.reminder_sound);
        assert_eq!(legacy_v4.notes.snooze_min, 10);
        assert!(legacy_v4.validate().is_ok());

        // Clamp intensitas (0..1) dan snoozeMin (1..120), serta normalisasi "APP" -> "app".
        let mut clamped: Settings = serde_json::from_value(serde_json::json!({
            "notifications": {
                "bloom": true,
                "bloomColor": " APP ",
                "bloomIntensity": 2.4,
                "appColors": { "WhatsApp": " #25D366 " }
            },
            "notes": { "enabled": true, "reminderSound": false, "snoozeMin": 999 }
        }))
        .expect("parse v5 clamp");
        clamped.normalize();
        assert_eq!(clamped.notifications.bloom_color, "app");
        assert_eq!(clamped.notifications.bloom_intensity, 1.0);
        assert_eq!(
            clamped
                .notifications
                .app_colors
                .get("WhatsApp")
                .map(String::as_str),
            Some("#25D366")
        );
        assert_eq!(clamped.notes.snooze_min, 120);
        assert!(clamped.validate().is_ok());

        let mut low_snooze: Settings = serde_json::from_value(serde_json::json!({
            "notifications": { "bloomColor": "#5865F2", "bloomIntensity": -0.5 },
            "notes": { "snoozeMin": 0 }
        }))
        .expect("parse v5 low");
        low_snooze.normalize();
        assert_eq!(low_snooze.notifications.bloom_intensity, 0.0);
        assert_eq!(low_snooze.notes.snooze_min, 1);
        assert!(low_snooze.validate().is_ok());

        // Validasi menolak warna bloomColor bukan "app"/#RRGGBB dan warna appColors tidak valid.
        let mut bad_bloom = Settings::default();
        bad_bloom.notifications.bloom_color = "hijau".to_string();
        assert!(bad_bloom.validate().is_err());

        let mut bad_app_color = Settings::default();
        bad_app_color
            .notifications
            .app_colors
            .insert("WhatsApp".to_string(), "#12345".to_string());
        assert!(bad_app_color.validate().is_err());

        let mut empty_app_key = Settings::default();
        empty_app_key
            .notifications
            .app_colors
            .insert("   ".to_string(), "#25D366".to_string());
        assert!(empty_app_key.validate().is_err());

        let mut bad_snooze = Settings::default();
        bad_snooze.notes.snooze_min = 0;
        assert!(bad_snooze.validate().is_err());
    }

    // [Diubah oleh Gemini - 2026-11-29] TDD RED -> GREEN untuk Settings v7 (media.musicMode & guard).
    #[test]
    fn settings_v7_defaults_and_legacy_migration_match_contract() {
        let s = Settings::default();
        let val = serde_json::to_value(&s).expect("serialize v7 default settings");
        assert_eq!(val["media"]["musicMode"], "auto");
        assert_eq!(
            val["guard"],
            serde_json::json!({
                "enabled": true,
                "screenTime": true,
                "alerts": true,
                "quoteKinds": ["ayat", "tokoh"],
                "nudgeWhilePending": true
            })
        );
        assert!(s.validate().is_ok());

        // Settings v6 lama tanpa musicMode dan guard tetap terbaca dengan bawaan v7.
        let legacy: Settings = serde_json::from_str(
            r#"{"media":{"specialSkins":false,"showGenericAudio":true}}"#,
        )
        .expect("parse legacy v6 settings");
        assert!(!legacy.media.special_skins);
        assert_eq!(legacy.media.music_mode, MusicMode::Auto);
        assert_eq!(legacy.guard, GuardSettings::default());
        assert_eq!(legacy.menu, MenuSettings::default());
        assert!(legacy.validate().is_ok());
    }

    #[test]
    fn settings_v7_normalizes_unknown_music_mode_and_quote_kinds() {
        let mut s: Settings = serde_json::from_value(serde_json::json!({
            "media": { "musicMode": "OFF" },
            "guard": {
                "enabled": false,
                "screenTime": false,
                "alerts": true,
                "quoteKinds": ["tokoh", "ngawur", "TOKOH", 123],
                "nudgeWhilePending": false
            }
        }))
        .expect("parse v7 settings with unknown quote kinds");
        s.normalize();
        assert_eq!(s.media.music_mode, MusicMode::Off);
        assert!(!s.guard.enabled);
        assert!(!s.guard.screen_time);
        assert!(s.guard.alerts);
        assert!(!s.guard.nudge_while_pending);
        assert_eq!(s.guard.quote_kinds, vec![QuoteKind::Tokoh]);
        assert!(s.validate().is_ok());

        let mut bad_enum: Settings = serde_json::from_value(serde_json::json!({
            "media": { "musicMode": "selalu" },
            "guard": { "quoteKinds": ["bukan"] }
        }))
        .expect("parse unknown v7 enum");
        bad_enum.normalize();
        assert_eq!(bad_enum.media.music_mode, MusicMode::Auto);
        assert_eq!(
            bad_enum.guard.quote_kinds,
            vec![QuoteKind::Ayat, QuoteKind::Tokoh]
        );
        assert!(bad_enum.validate().is_ok());

        let mut empty_quotes = Settings::default();
        empty_quotes.guard.quote_kinds.clear();
        assert!(empty_quotes.validate().is_err());
        empty_quotes.normalize();
        assert_eq!(
            empty_quotes.guard.quote_kinds,
            vec![QuoteKind::Ayat, QuoteKind::Tokoh]
        );
        assert!(empty_quotes.validate().is_ok());
    }
}

#[cfg(test)]
mod language_migration {
    use super::*;

    #[test]
    fn defaults_and_legacy_values_use_english() {
        for json in ["{}", r#"{"appearance":{}}"#, r#"{"appearance":{"language":null}}"#, r#"{"appearance":{"language":""}}"#, r#"{"appearance":{"language":"unknown"}}"#] {
            let settings: Settings = serde_json::from_str(json).unwrap();
            assert_eq!(settings.appearance.language, Language::En);
        }
    }

    #[test]
    fn indonesian_round_trips() {
        let settings: Settings = serde_json::from_str(r#"{"appearance":{"language":"id"}}"#).unwrap();
        assert_eq!(settings.appearance.language, Language::Id);
        let serialized = serde_json::to_value(settings).unwrap();
        assert_eq!(serialized["appearance"]["language"], "id");
    }

    #[test]
    fn v18_bowl_style_and_density_roundtrip_and_fallback() {
        let legacy: Settings = serde_json::from_str(r#"{"appearance":{}}"#).unwrap();
        assert_eq!(legacy.appearance.bowl_style, BowlStyle::LiquidGlass);
        assert_eq!(legacy.appearance.bowl_density, BowlDensity::Clean);

        let unknown: Settings = serde_json::from_str(
            r#"{"appearance":{"bowlStyle":"unknown-style","bowlDensity":"weird"}}"#,
        )
        .unwrap();
        assert_eq!(unknown.appearance.bowl_style, BowlStyle::LiquidGlass);
        assert_eq!(unknown.appearance.bowl_density, BowlDensity::Clean);

        for (raw_style, expected_style) in [
            ("liquid-glass", BowlStyle::LiquidGlass),
            ("apple-notch", BowlStyle::AppleNotch),
            ("titanium", BowlStyle::Titanium),
        ] {
            let s: Settings = serde_json::from_value(serde_json::json!({
                "appearance": { "bowlStyle": raw_style, "bowlDensity": "dense" }
            }))
            .unwrap();
            assert_eq!(s.appearance.bowl_style, expected_style);
            assert_eq!(s.appearance.bowl_density, BowlDensity::Dense);
            let out = serde_json::to_value(&s).unwrap();
            assert_eq!(out["appearance"]["bowlStyle"], raw_style);
            assert_eq!(out["appearance"]["bowlDensity"], "dense");
        }
    }
}
