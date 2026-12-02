// [Diubah oleh Gemini - 2026-11-28] Statistik sistem real-time: CPU/RAM (sysinfo), GPU % (PDH 3D engine), nama GPU (DXGI), baterai (GetSystemPowerStatus).
// [Diubah oleh Gemini - 2026-11-29] Optimasi v4.1: reuse buffer PDH GPU dan dukung interval sampling GPU terpisah saat idle.
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

#[cfg(windows)]
use windows::core::w;
#[cfg(windows)]
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
};
#[cfg(windows)]
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
    PDH_MORE_DATA,
};
#[cfg(windows)]
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemStats {
    pub cpu_pct: f64,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub ram_pct: f64,
    pub gpu_pct: Option<f64>,
    pub gpu_name: Option<String>,
    pub battery_pct: Option<u8>,
    pub charging: Option<bool>,
    pub battery_minutes_left: Option<u32>,
    pub now: u64,
}

#[cfg(windows)]
struct PdhGpuMonitor {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
    buf: Vec<u8>,
}

#[cfg(windows)]
impl PdhGpuMonitor {
    fn new() -> Option<Self> {
        unsafe {
            let mut query = PDH_HQUERY::default();
            if PdhOpenQueryW(None, 0, &mut query) != 0 {
                return None;
            }
            let mut counter = PDH_HCOUNTER::default();
            let status = PdhAddEnglishCounterW(
                query,
                w!(r"\GPU Engine(*engtype_3D)\Utilization Percentage"),
                0,
                &mut counter,
            );
            if status != 0 {
                let _ = PdhCloseQuery(query);
                return None;
            }
            let _ = PdhCollectQueryData(query);
            Some(Self {
                query,
                counter,
                buf: Vec::new(),
            })
        }
    }

    fn sample_pct(&mut self) -> Option<f64> {
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return None;
            }
            let mut buf_size: u32 = 0;
            let mut item_count: u32 = 0;
            let status = PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut buf_size,
                &mut item_count,
                None,
            );
            if status != PDH_MORE_DATA || buf_size == 0 {
                return if status == 0 && item_count == 0 {
                    Some(0.0)
                } else {
                    None
                };
            }

            if self.buf.len() < buf_size as usize {
                self.buf.resize(buf_size as usize, 0);
            }
            let ptr = self.buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            let status2 = PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut buf_size,
                &mut item_count,
                Some(ptr),
            );
            if status2 != 0 {
                return None;
            }

            let items = std::slice::from_raw_parts(ptr, item_count as usize);
            let mut sum = 0.0_f64;
            for item in items {
                if item.FmtValue.CStatus == 0 {
                    let v = item.FmtValue.Anonymous.doubleValue;
                    if v.is_finite() && v > 0.0 {
                        sum += v;
                    }
                }
            }
            Some(round1(sum.clamp(0.0, 100.0)))
        }
    }
}

#[cfg(windows)]
impl Drop for PdhGpuMonitor {
    fn drop(&mut self) {
        unsafe {
            let _ = PdhCloseQuery(self.query);
        }
    }
}

#[cfg(windows)]
fn detect_gpu_name_dxgi() -> Option<String> {
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut best: Option<(usize, String)> = None;
        let mut idx = 0u32;
        while let Ok(adapter) = factory.EnumAdapters1(idx) {
            idx += 1;
            let Ok(desc) = adapter.GetDesc1() else {
                continue;
            };
            if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
                continue;
            }
            let len = desc
                .Description
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(desc.Description.len());
            let name = String::from_utf16_lossy(&desc.Description[..len])
                .trim()
                .to_string();
            if name.is_empty() {
                continue;
            }
            let vram = desc.DedicatedVideoMemory;
            match &best {
                Some((best_vram, _)) if *best_vram >= vram => {}
                _ => best = Some((vram, name)),
            }
        }
        best.map(|(_, name)| name)
    }
}

#[cfg(windows)]
fn read_battery() -> (Option<u8>, Option<bool>, Option<u32>) {
    unsafe {
        let mut status = SYSTEM_POWER_STATUS::default();
        if GetSystemPowerStatus(&mut status).is_err() {
            return (None, None, None);
        }
        // BatteryFlag 128 = tidak ada baterai, BatteryLifePercent 255 = tidak diketahui.
        if (status.BatteryFlag & 128) != 0 || status.BatteryLifePercent == 255 {
            return (None, None, None);
        }
        let pct = Some(status.BatteryLifePercent.min(100));
        let charging = Some(status.ACLineStatus == 1 || (status.BatteryFlag & 8) != 0);
        let minutes = if status.BatteryLifeTime != u32::MAX && status.BatteryLifeTime > 0 {
            Some(status.BatteryLifeTime / 60)
        } else {
            None
        };
        (pct, charging, minutes)
    }
}

pub struct SystemMonitor {
    sys: System,
    #[cfg(windows)]
    gpu_pdh: Option<PdhGpuMonitor>,
    #[cfg(windows)]
    last_gpu_pct: Option<f64>,
    #[cfg(windows)]
    last_gpu_at: Option<Instant>,
    gpu_name: Option<String>,
}

impl SystemMonitor {
    pub fn new() -> Self {
        let refresh = RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::nothing().with_cpu_usage())
            .with_memory(MemoryRefreshKind::nothing().with_ram());
        let sys = System::new_with_specifics(refresh);
        #[cfg(windows)]
        let gpu_name = detect_gpu_name_dxgi();
        #[cfg(not(windows))]
        let gpu_name = None;
        Self {
            sys,
            #[cfg(windows)]
            gpu_pdh: None,
            #[cfg(windows)]
            last_gpu_pct: None,
            #[cfg(windows)]
            last_gpu_at: None,
            gpu_name,
        }
    }

    /// Baca cepat status baterai saja (tanpa refresh CPU/RAM/PDH) untuk deteksi instan transisi charging saat idle.
    pub fn battery_charging_now() -> Option<bool> {
        #[cfg(windows)]
        {
            read_battery().1
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    pub fn sample_with_gpu(&mut self, sample_gpu: bool, gpu_interval: Duration) -> SystemStats {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();

        let cpu_pct = round1((self.sys.global_cpu_usage() as f64).clamp(0.0, 100.0));
        const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
        let total_bytes = self.sys.total_memory() as f64;
        let used_bytes = self.sys.used_memory() as f64;
        let ram_total_gb = round1(total_bytes / GIB);
        let ram_used_gb = round1(used_bytes / GIB);
        let ram_pct = if total_bytes > 0.0 {
            round1(((used_bytes / total_bytes) * 100.0).clamp(0.0, 100.0))
        } else {
            0.0
        };

        #[cfg(windows)]
        let gpu_pct = if sample_gpu {
            let should_sample = gpu_interval.is_zero()
                || self
                    .last_gpu_at
                    .is_none_or(|last| last.elapsed() >= gpu_interval);
            if should_sample {
                if self.gpu_pdh.is_none() {
                    self.gpu_pdh = PdhGpuMonitor::new();
                }
                self.last_gpu_pct = self.gpu_pdh.as_mut().and_then(|m| m.sample_pct());
                self.last_gpu_at = Some(Instant::now());
            }
            self.last_gpu_pct
        } else {
            self.last_gpu_pct
        };
        #[cfg(not(windows))]
        let gpu_pct = {
            let _ = (sample_gpu, gpu_interval);
            None
        };

        #[cfg(windows)]
        let (battery_pct, charging, battery_minutes_left) = read_battery();
        #[cfg(not(windows))]
        let (battery_pct, charging, battery_minutes_left) = (None, None, None);

        SystemStats {
            cpu_pct,
            ram_used_gb,
            ram_total_gb,
            ram_pct,
            gpu_pct,
            gpu_name: self.gpu_name.clone(),
            battery_pct,
            charging,
            battery_minutes_left,
            now: Utc::now().timestamp_millis().max(0) as u64,
        }
    }
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}
