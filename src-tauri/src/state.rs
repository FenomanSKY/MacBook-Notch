// [Diubah oleh Gemini - 2026-11-28] State aplikasi bersama & tipe payload event/snapshot sesuai CONTRACT.md.
// [Diubah oleh Gemini - 2026-11-29] Tambah status panel_open & loop_wake (Condvar) untuk hemat CPU saat idle v4.1.
use crate::settings::{IdleStyle, IslandPosition, Settings};
use crate::system::SystemStats;
use crate::weather::Weather;
use glass_sensors::{AudioSession, MediaState, TokenReport};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::Duration;
use tokio::sync::Notify;

pub const WINDOW_WIDTH: f64 = 760.0;
pub const WINDOW_HEIGHT: f64 = 460.0;

pub const EVENT_MEDIA: &str = "media://update";
pub const EVENT_AUDIO: &str = "audio://sessions";
pub const EVENT_SYSTEM: &str = "system://stats";
pub const EVENT_WEATHER: &str = "weather://update";
pub const EVENT_TOKENS: &str = "tokens://update";
pub const EVENT_SETTINGS: &str = "settings://changed";
pub const EVENT_VISIBILITY: &str = "island://visibility";
/// Diusulkan di briefs/REQUESTS.md untuk membuka panel Pengaturan dari tray icon.
pub const EVENT_OPEN_SETTINGS: &str = "island://open-settings";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IslandAnchor {
    #[default]
    Top,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StatusRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StatusRegions {
    pub live: Option<StatusRect>,
    pub hud: Option<StatusRect>,
    pub device: Option<StatusRect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IslandShape {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub radius: f64,
    /// [Claude 2026-11-30] Padding region (px CSS) di sekeliling bentuk. `None` = 16 px (bayangan/antialias panel).
    /// Garis idle memakai 0 agar area klik tidak menutupi tab browser di bawahnya.
    #[serde(default)]
    pub pad: Option<f64>,
    /// [Claude 2026-11-30] `Some(true)` = mangkuk hover yang diam: region berbentuk setengah elips dari tepi atas.
    #[serde(default)]
    pub bowl: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<IslandAnchor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ring: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<StatusRegions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notch_shoulder: Option<f64>,
}

impl IslandShape {
    pub fn for_appearance(appearance: &crate::settings::AppearanceSettings) -> Self {
        use crate::settings::LayoutMode;
        if appearance.layout_mode == LayoutMode::Bowl {
            return Self::initial(appearance.idle_style, appearance.position);
        }
        let w = 184.0;
        let x = match appearance.position.for_layout(appearance.layout_mode) {
            IslandPosition::TopLeft => 12.0,
            IslandPosition::TopRight => WINDOW_WIDTH - w - 12.0,
            _ => (WINDOW_WIDTH - w) / 2.0,
        };
        Self { x, y: 0.0, w, h: 30.0, radius: 14.0, pad: Some(0.0), bowl: None,
            anchor: None, ring: None, status: None, notch_shoulder: Some(7.0) }
    }

    pub fn initial(style: IdleStyle, position: IslandPosition) -> Self {
        use IslandPosition::*;
        let (anchor, w, h, ring) = match position {
            LeftCenter => (IslandAnchor::Left, 8.0, 220.0, None),
            RightCenter => (IslandAnchor::Right, 8.0, 220.0, None),
            CornerTopLeft => (IslandAnchor::TopLeft, 84.0, 84.0, Some(8.0)),
            CornerTopRight => (IslandAnchor::TopRight, 84.0, 84.0, Some(8.0)),
            CornerBottomLeft => (IslandAnchor::BottomLeft, 84.0, 84.0, Some(8.0)),
            CornerBottomRight => (IslandAnchor::BottomRight, 84.0, 84.0, Some(8.0)),
            TopLeft | TopCenter | TopRight => return Self::default_for_style(style),
        };
        let x = match anchor {
            IslandAnchor::Right | IslandAnchor::TopRight | IslandAnchor::BottomRight => WINDOW_WIDTH - w,
            _ => 0.0,
        };
        let y = match anchor {
            IslandAnchor::Left | IslandAnchor::Right => (WINDOW_HEIGHT - h) / 2.0,
            IslandAnchor::BottomLeft | IslandAnchor::BottomRight => WINDOW_HEIGHT - h,
            _ => 0.0,
        };
        Self { x, y, w, h, radius: 0.0, pad: Some(0.0), bowl: ring.map(|_| true), anchor: Some(anchor), ring, status: None, notch_shoulder: None }
    }

    /// Bentuk default saat startup sesuai gaya idle (glowline 220x8 tanpa padding sejak 2026-11-30, droplet 64x34).
    pub fn default_for_style(style: IdleStyle) -> Self {
        match style {
            IdleStyle::Glowline => {
                let w = 220.0;
                let h = 8.0;
                Self {
                    x: (WINDOW_WIDTH - w) / 2.0,
                    y: 0.0,
                    w,
                    h,
                    radius: 0.0,
                    pad: Some(0.0),
                    bowl: None,
                    anchor: None,
                    ring: None,
                    status: None,
                    notch_shoulder: None,
                }
            }
            IdleStyle::Droplet => {
                let w = 64.0;
                let h = 34.0;
                Self {
                    x: (WINDOW_WIDTH - w) / 2.0,
                    y: 0.0,
                    w,
                    h,
                    radius: 17.0,
                    pad: None,
                    bowl: None,
                    anchor: None,
                    ring: None,
                    status: None,
                    notch_shoulder: None,
                }
            }
        }
    }

    /// Bentuk default tetesan air 64x34 di tengah atas (y = 0).
    pub fn default_idle() -> Self {
        Self::default_for_style(IdleStyle::Droplet)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VisibilityReason {
    Fullscreen,
    User,
    Normal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IslandVisibility {
    pub visible: bool,
    pub reason: VisibilityReason,
}

impl Default for IslandVisibility {
    fn default() -> Self {
        Self {
            visible: true,
            reason: VisibilityReason::Normal,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub media: Option<MediaState>,
    pub audio: Vec<AudioSession>,
    pub system: Option<SystemStats>,
    pub weather: Option<Weather>,
    pub tokens: Option<TokenReport>,
    pub settings: Settings,
    pub privacy: crate::edge_state::PrivacyStatus,
    pub downloads: crate::edge_state::DownloadState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppliedRegionKey {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub ellipse: i32,
    pub rounded: bool,
    /// Region elips penuh (left, top, right, bottom) — setengah atasnya berada di luar jendela.
    pub bowl: bool,
    pub inner: Option<[i32; 4]>,
    pub clip: Option<[i32; 4]>,
    pub notch: Option<[i32; 2]>,
    pub status: [Option<[i32; 5]>; 3],
}

pub struct AppState {
    pub config_dir: PathBuf,
    pub settings: RwLock<Settings>,
    pub media: RwLock<Option<MediaState>>,
    pub audio: RwLock<Vec<AudioSession>>,
    pub system: RwLock<Option<SystemStats>>,
    pub weather: RwLock<Option<Weather>>,
    pub tokens: RwLock<Option<TokenReport>>,
    pub privacy: RwLock<crate::edge_state::PrivacyStatus>,
    pub downloads: RwLock<crate::edge_state::DownloadState>,
    pub status_stopping: AtomicBool,
    pub last_shape: RwLock<IslandShape>,
    pub beat_visual: RwLock<Option<crate::beat_visual::Visual>>,
    pub last_region: RwLock<Option<AppliedRegionKey>>,
    pub last_visibility: RwLock<IslandVisibility>,
    pub user_hidden: AtomicBool,
    pub fullscreen_hidden: AtomicBool,
    pub panel_open: AtomicBool,
    pub position_drag: AtomicBool,
    pub loop_wake: Arc<(Mutex<u64>, Condvar)>,
    pub visibility_gen: AtomicU64,
    pub weather_notify: Arc<Notify>,
    pub tokens_notify: Arc<Notify>,
    pub tray_items: RwLock<Option<crate::tray::TrayItems>>,
}

impl AppState {
    pub fn new(config_dir: PathBuf, settings: Settings) -> Self {
        let initial_shape = IslandShape::for_appearance(&settings.appearance);
        Self {
            config_dir,
            settings: RwLock::new(settings),
            media: RwLock::new(None),
            audio: RwLock::new(Vec::new()),
            system: RwLock::new(None),
            weather: RwLock::new(None),
            tokens: RwLock::new(None),
            privacy: RwLock::default(),
            downloads: RwLock::default(),
            status_stopping: AtomicBool::new(false),
            last_shape: RwLock::new(initial_shape),
            beat_visual: RwLock::new(None),
            last_region: RwLock::new(None),
            last_visibility: RwLock::new(IslandVisibility::default()),
            user_hidden: AtomicBool::new(false),
            fullscreen_hidden: AtomicBool::new(false),
            panel_open: AtomicBool::new(initial_shape.h > 50.0),
            position_drag: AtomicBool::new(false),
            loop_wake: Arc::new((Mutex::new(0), Condvar::new())),
            visibility_gen: AtomicU64::new(0),
            weather_notify: Arc::new(Notify::new()),
            tokens_notify: Arc::new(Notify::new()),
            tray_items: RwLock::new(None),
        }
    }

    pub fn is_panel_open(&self) -> bool {
        self.panel_open.load(Ordering::Acquire)
    }

    pub fn set_panel_open(&self, open: bool) {
        if self.panel_open.swap(open, Ordering::AcqRel) != open {
            self.notify_loops();
        }
    }

    pub fn notify_loops(&self) {
        let (lock, cvar) = &*self.loop_wake;
        let mut seq = lock.lock().unwrap_or_else(|e| e.into_inner());
        *seq = seq.wrapping_add(1);
        cvar.notify_all();
    }

    pub fn wait_loop(&self, last_seq: &mut u64, timeout: Duration) {
        let (lock, cvar) = &*self.loop_wake;
        let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        if *guard != *last_seq {
            *last_seq = *guard;
            return;
        }
        let (guard, _) = cvar
            .wait_timeout(guard, timeout)
            .unwrap_or_else(|e| e.into_inner());
        *last_seq = *guard;
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            media: self.media.read().ok().and_then(|g| g.clone()),
            audio: self.audio.read().map(|g| g.clone()).unwrap_or_default(),
            system: self.system.read().ok().and_then(|g| g.clone()),
            weather: self.weather.read().ok().and_then(|g| g.clone()),
            tokens: self.tokens.read().ok().and_then(|g| g.clone()),
            settings: self.settings.read().map(|g| g.clone()).unwrap_or_default(),
            privacy: self.privacy.read().map(|g| g.clone()).unwrap_or_default(),
            downloads: self.downloads.read().map(|g| g.clone()).unwrap_or_default(),
        }
    }

    pub fn effective_visibility(&self) -> IslandVisibility {
        if self.user_hidden.load(Ordering::Relaxed) {
            return IslandVisibility {
                visible: false,
                reason: VisibilityReason::User,
            };
        }
        let hide_fs = self
            .settings
            .read()
            .map(|s| s.behavior.hide_on_fullscreen)
            .unwrap_or(true);
        if hide_fs && self.fullscreen_hidden.load(Ordering::Relaxed) {
            return IslandVisibility {
                visible: false,
                reason: VisibilityReason::Fullscreen,
            };
        }
        IslandVisibility {
            visible: true,
            reason: VisibilityReason::Normal,
        }
    }
}
