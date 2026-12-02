//! Sensor status jaringan & laju unduh/unggah via Windows IP Helper (`GetIfTable2`) dan WLAN API.
// [Diubah oleh Gemini - 2026-11-29] Implementasi modul v4 `network` sesuai CONTRACT.md v4.
// [Diubah oleh Gemini - 2026-11-29] Optimasi v4.1: interval worker 1 dtk (sebelumnya 500 ms) dan cache metadata adapter fisik agar sample rutin bebas alokasi UTF-16/String.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Konstanta tipe antarmuka IANA / Windows `IF_TYPE_*` untuk klasifikasi murni lintas-platform.
const IF_TYPE_ETHERNET_CSMACD: u32 = 6;
const IF_TYPE_ISO88023_CSMACD: u32 = 7;
const IF_TYPE_SOFTWARE_LOOPBACK: u32 = 24;
const IF_TYPE_FASTETHER: u32 = 62;
const IF_TYPE_FASTETHER_FX: u32 = 69;
const IF_TYPE_IEEE80211: u32 = 71;
const IF_TYPE_GIGABITETHERNET: u32 = 117;
const IF_TYPE_TUNNEL: u32 = 131;
const IF_TYPE_WWANPP: u32 = 243;
const IF_TYPE_WWANPP2: u32 = 244;

/// Nilai `NDIS_PHYSICAL_MEDIUM` standar.
const NDIS_PHYS_WIRELESS_LAN: i32 = 1;
const NDIS_PHYS_WWAN: i32 = 8;
const NDIS_PHYS_NATIVE_802_11: i32 = 9;
const NDIS_PHYS_802_3: i32 = 14;

/// Statistik jaringan real-time (CONTRACT.md v4 — `network://stats`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkStats {
    /// Laju unduh gabungan antarmuka fisik aktif (bytes/detik).
    pub down_bps: u64,
    /// Laju unggah gabungan antarmuka fisik aktif (bytes/detik).
    pub up_bps: u64,
    /// True bila ada minimal satu antarmuka fisik yang aktif & terhubung.
    pub online: bool,
    /// `"wifi" | "ethernet" | "cellular" | "other"` atau `None` saat offline.
    pub kind: Option<String>,
    /// Nama SSID Wi-Fi saat ini atau `None` (termasuk bila Windows menolak karena izin lokasi).
    pub ssid: Option<String>,
    /// Kekuatan sinyal Wi-Fi `0..=100` atau `None`.
    pub signal_pct: Option<u8>,
    /// Epoch milidetik UTC saat pengukuran.
    pub now: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CounterSample {
    in_octets: u64,
    out_octets: u64,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
struct IfSnapshot {
    luid: u64,
    if_index: u32,
    #[cfg(windows)]
    if_guid: windows::core::GUID,
    if_type: u32,
    physical_medium: i32,
    oper_up: bool,
    media_connected: bool,
    hardware_interface: bool,
    filter_interface: bool,
    connector_present: bool,
    alias: String,
    description: String,
    link_speed_bps: u64,
    in_octets: u64,
    out_octets: u64,
}

/// Pemantau jaringan stateful untuk menghitung delta laju unduh/unggah antarpanggilan.
pub struct NetworkMonitor {
    prev_counters: HashMap<u64, CounterSample>,
    prev_at: Option<Instant>,
    #[cfg(windows)]
    reader: win_impl::BackgroundReader,
    #[cfg(windows)]
    last_stats: Option<NetworkStats>,
}

impl Default for NetworkMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl NetworkMonitor {
    /// Buat instance pemantau jaringan baru.
    pub fn new() -> Self {
        Self {
            prev_counters: HashMap::new(),
            prev_at: None,
            #[cfg(windows)]
            reader: win_impl::BackgroundReader::new(),
            #[cfg(windows)]
            last_stats: None,
        }
    }

    /// Ambil sampel statistik jaringan terbaru.
    /// Panggilan pertama mencatat baseline counter (`down_bps = 0`, `up_bps = 0`);
    /// panggilan berikutnya menghitung laju bytes/detik dari selisih counter.
    pub fn sample(&mut self) -> crate::Result<NetworkStats> {
        #[cfg(windows)]
        {
            let reading = self.reader.latest()?;
            if self.prev_at == Some(reading.at) {
                if let Some(last) = &self.last_stats {
                    return Ok(last.clone());
                }
            }
            let sampled_at = reading.at;
            let dt_secs = self
                .prev_at
                .map(|prev| sampled_at.saturating_duration_since(prev).as_secs_f64())
                .unwrap_or(0.0);

            let (down_bps, up_bps, deltas) =
                compute_rates_fast(&self.prev_counters, &reading.rows, dt_secs);

            self.prev_counters.clear();
            for row in &reading.rows {
                self.prev_counters.insert(
                    row.luid,
                    CounterSample {
                        in_octets: row.in_octets,
                        out_octets: row.out_octets,
                    },
                );
            }
            self.prev_at = Some(sampled_at);

            let primary = pick_primary_fast(&reading.rows, reading.best_if_index, &deltas);
            let kind = primary.map(|row| row.kind.to_string());
            let (ssid, signal_pct) = primary
                .and_then(|row| {
                    reading
                        .wifi
                        .iter()
                        .find(|(g, _, _)| *g == row.if_guid)
                        .map(|(_, s, sig)| (s.clone(), *sig))
                })
                .unwrap_or((None, None));
            let stats = NetworkStats {
                down_bps,
                up_bps,
                online: primary.is_some(),
                kind,
                ssid,
                signal_pct,
                now: reading.now,
            };
            self.last_stats = Some(stats.clone());
            Ok(stats)
        }

        #[cfg(not(windows))]
        {
            self.prev_at = Some(Instant::now());
            Ok(NetworkStats {
                down_bps: 0,
                up_bps: 0,
                online: false,
                kind: None,
                ssid: None,
                signal_pct: None,
                now: crate::com::unix_now_ms(),
            })
        }
    }
}

/// Cek apakah nama/deskripsi adapter jelas merupakan antarmuka virtual, tunnel, loopback, atau VPN.
fn is_virtual_adapter_name(alias: &str, description: &str) -> bool {
    const VIRTUAL_MARKERS: &[&str] = &[
        "vethernet",
        "hyper-v",
        "wsl",
        "loopback",
        "virtualbox",
        "vboxnet",
        "vmware",
        "vmnet",
        "tailscale",
        "wireguard",
        "wintun",
        "tap-windows",
        "openvpn",
        "zerotier",
        "nordlynx",
        "radmin",
        "hamachi",
        "protonvpn",
        "mullvad",
        "cloudflare warp",
        "wan miniport",
        "teredo",
        "6to4",
        "isatap",
        "wi-fi direct",
        "wifi direct",
        "microsoft hosted network",
        "kernel debug",
        "npcap",
        "qos packet scheduler",
        "wfp ",
        "lightweight filter",
        "multiplexor",
        "pseudo-interface",
        "virtual",
        "vpn",
    ];

    let alias_l = alias.to_ascii_lowercase();
    let desc_l = description.to_ascii_lowercase();
    VIRTUAL_MARKERS
        .iter()
        .any(|m| alias_l.contains(m) || desc_l.contains(m))
}

/// Saring hanya antarmuka fisik yang benar-benar aktif (`OperStatus == Up`, `MediaConnected`,
/// `HardwareInterface`, `ConnectorPresent`, bukan filter/loopback/tunnel/virtual).
#[cfg(test)]
fn is_physical_active(row: &IfSnapshot) -> bool {
    if !row.oper_up || !row.media_connected {
        return false;
    }
    if row.filter_interface || !row.hardware_interface || !row.connector_present {
        return false;
    }
    if row.if_type == IF_TYPE_SOFTWARE_LOOPBACK || row.if_type == IF_TYPE_TUNNEL {
        return false;
    }
    if is_virtual_adapter_name(&row.alias, &row.description) {
        return false;
    }
    true
}

/// Klasifikasi jenis jaringan antarmuka fisik: `"wifi" | "ethernet" | "cellular" | "other"`.
fn classify_kind(
    if_type: u32,
    physical_medium: i32,
    alias: &str,
    description: &str,
) -> &'static str {
    if if_type == IF_TYPE_IEEE80211
        || physical_medium == NDIS_PHYS_NATIVE_802_11
        || physical_medium == NDIS_PHYS_WIRELESS_LAN
    {
        return "wifi";
    }
    if if_type == IF_TYPE_WWANPP || if_type == IF_TYPE_WWANPP2 || physical_medium == NDIS_PHYS_WWAN
    {
        return "cellular";
    }
    if matches!(
        if_type,
        IF_TYPE_ETHERNET_CSMACD
            | IF_TYPE_ISO88023_CSMACD
            | IF_TYPE_FASTETHER
            | IF_TYPE_FASTETHER_FX
            | IF_TYPE_GIGABITETHERNET
    ) || physical_medium == NDIS_PHYS_802_3
    {
        let combined = format!(
            "{} {}",
            alias.to_ascii_lowercase(),
            description.to_ascii_lowercase()
        );
        if combined.contains("wi-fi") || combined.contains("wireless") || combined.contains("wlan")
        {
            return "wifi";
        }
        return "ethernet";
    }
    "other"
}

fn kind_priority(kind: &str) -> u8 {
    match kind {
        "ethernet" => 4,
        "wifi" => 3,
        "cellular" => 2,
        _ => 1,
    }
}

/// Hitung laju unduh/unggah (bytes/detik) dari selisih counter per LUID serta delta per LUID.
#[cfg(test)]
fn compute_rates(
    prev: &HashMap<u64, CounterSample>,
    active: &[&IfSnapshot],
    dt_secs: f64,
) -> (u64, u64, HashMap<u64, u64>) {
    let mut deltas = HashMap::with_capacity(active.len());
    if prev.is_empty() || dt_secs < 0.001 || !dt_secs.is_finite() {
        return (0, 0, deltas);
    }

    let mut total_in: u64 = 0;
    let mut total_out: u64 = 0;
    for row in active {
        if let Some(old) = prev.get(&row.luid) {
            let d_in = row.in_octets.saturating_sub(old.in_octets);
            let d_out = row.out_octets.saturating_sub(old.out_octets);
            total_in = total_in.saturating_add(d_in);
            total_out = total_out.saturating_add(d_out);
            deltas.insert(row.luid, d_in.saturating_add(d_out));
        }
    }

    let down_bps = (total_in as f64 / dt_secs).round().max(0.0) as u64;
    let up_bps = (total_out as f64 / dt_secs).round().max(0.0) as u64;
    (down_bps, up_bps, deltas)
}

#[cfg(windows)]
fn compute_rates_fast(
    prev: &HashMap<u64, CounterSample>,
    active: &[win_impl::FastRow],
    dt_secs: f64,
) -> (u64, u64, Vec<(u64, u64)>) {
    let mut deltas = Vec::with_capacity(active.len());
    if prev.is_empty() || dt_secs < 0.001 || !dt_secs.is_finite() {
        return (0, 0, deltas);
    }

    let mut total_in: u64 = 0;
    let mut total_out: u64 = 0;
    for row in active {
        if let Some(old) = prev.get(&row.luid) {
            let d_in = row.in_octets.saturating_sub(old.in_octets);
            let d_out = row.out_octets.saturating_sub(old.out_octets);
            total_in = total_in.saturating_add(d_in);
            total_out = total_out.saturating_add(d_out);
            deltas.push((row.luid, d_in.saturating_add(d_out)));
        }
    }

    let down_bps = (total_in as f64 / dt_secs).round().max(0.0) as u64;
    let up_bps = (total_out as f64 / dt_secs).round().max(0.0) as u64;
    (down_bps, up_bps, deltas)
}

/// Pilih antarmuka fisik utama untuk menentukan `kind` (dan GUID Wi-Fi).
#[cfg(test)]
fn pick_primary_interface<'a>(
    active: &[&'a IfSnapshot],
    best_if_index: Option<u32>,
    deltas: &HashMap<u64, u64>,
) -> Option<&'a IfSnapshot> {
    if active.is_empty() {
        return None;
    }
    if active.len() == 1 {
        return Some(active[0]);
    }
    if let Some(best_idx) = best_if_index {
        if let Some(found) = active.iter().find(|r| r.if_index == best_idx) {
            return Some(*found);
        }
    }
    active.iter().copied().max_by_key(|row| {
        let delta = deltas.get(&row.luid).copied().unwrap_or(0);
        let kind = classify_kind(
            row.if_type,
            row.physical_medium,
            &row.alias,
            &row.description,
        );
        (delta, kind_priority(kind), row.link_speed_bps)
    })
}

#[cfg(windows)]
fn pick_primary_fast<'a>(
    active: &'a [win_impl::FastRow],
    best_if_index: Option<u32>,
    deltas: &[(u64, u64)],
) -> Option<&'a win_impl::FastRow> {
    if active.is_empty() {
        return None;
    }
    if active.len() == 1 {
        return Some(&active[0]);
    }
    if let Some(best_idx) = best_if_index {
        if let Some(found) = active.iter().find(|r| r.if_index == best_idx) {
            return Some(found);
        }
    }
    active.iter().max_by_key(|row| {
        let delta = deltas
            .iter()
            .find(|(luid, _)| *luid == row.luid)
            .map(|(_, d)| *d)
            .unwrap_or(0);
        (delta, kind_priority(row.kind), row.link_speed_bps)
    })
}

/// Parse SSID dari struktur `DOT11_SSID` (panjang maksimal 32 byte).
fn parse_dot11_ssid(raw: &[u8], len: u32) -> Option<String> {
    let n = (len as usize).min(raw.len());
    if n == 0 {
        return None;
    }
    Some(String::from_utf8_lossy(&raw[..n]).into_owned())
}

/// Konversi perkiraan RSSI (dBm, biasanya -100..-50) ke persentase kualitas sinyal `0..=100`.
fn rssi_to_signal_pct(rssi_dbm: i32) -> u8 {
    if rssi_dbm <= -100 {
        0
    } else if rssi_dbm >= -50 {
        100
    } else {
        ((rssi_dbm + 100) * 2) as u8
    }
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::ffi::c_void;
    use std::mem::size_of;
    use windows::core::GUID;
    use windows::Win32::Foundation::{
        ERROR_INVALID_HANDLE, ERROR_SERVICE_NOT_ACTIVE, HANDLE, NO_ERROR,
    };
    const RPC_S_SERVER_UNAVAILABLE_CODE: u32 = 1722;
    use windows::Win32::NetworkManagement::IpHelper::{
        FreeMibTable, GetBestInterface, GetIfEntry2, GetIfTable2Ex,
        MibIfTableNormalWithoutStatistics, MIB_IF_ROW2, MIB_IF_TABLE2,
    };
    use windows::Win32::NetworkManagement::Ndis::{IfOperStatusUp, MediaConnectStateConnected};
    use windows::Win32::NetworkManagement::WiFi::{
        wlan_intf_opcode_current_connection, wlan_intf_opcode_rssi, WlanCloseHandle,
        WlanFreeMemory, WlanOpenHandle, WlanQueryInterface, WLAN_CONNECTION_ATTRIBUTES,
    };

    const FLAG_HARDWARE_INTERFACE: u8 = 1 << 0;
    const FLAG_FILTER_INTERFACE: u8 = 1 << 1;
    const FLAG_CONNECTOR_PRESENT: u8 = 1 << 2;
    const WLAN_CACHE_TTL: Duration = Duration::from_secs(10);
    const LUID_DISCOVERY_TTL: Duration = Duration::from_secs(30);
    const LUID_OFFLINE_REDISCOVERY_TTL: Duration = Duration::from_secs(3);

    use std::sync::{mpsc, Arc, Mutex};
    use std::thread;

    #[derive(Clone, Copy)]
    struct DiscoveredAdapter {
        luid: u64,
        if_index: u32,
        if_guid: GUID,
        if_type: u32,
        physical_medium: i32,
        kind: &'static str,
    }

    pub(super) struct FastRow {
        pub luid: u64,
        pub if_index: u32,
        pub if_guid: GUID,
        pub kind: &'static str,
        pub link_speed_bps: u64,
        pub in_octets: u64,
        pub out_octets: u64,
    }

    pub(super) struct Reading {
        pub at: Instant,
        pub now: u64,
        pub rows: Vec<FastRow>,
        pub best_if_index: Option<u32>,
        pub wifi: Vec<(GUID, Option<String>, Option<u8>)>,
    }

    #[derive(Default)]
    struct Reader {
        adapters: Vec<DiscoveredAdapter>,
        discovered_at: Option<Instant>,
        wlan: Option<WlanClient>,
        wifi_cache: HashMap<GUID, WlanCacheEntry>,
    }

    impl Reader {
        fn capture(&mut self) -> crate::Result<Arc<Reading>> {
            let now_inst = Instant::now();
            let rows = read_physical_interfaces_fast(
                &mut self.adapters,
                &mut self.discovered_at,
                now_inst,
            )?;
            let at = Instant::now();
            let now = crate::com::unix_now_ms();
            let best_if_index = if rows.len() > 1 {
                best_ipv4_interface_index()
            } else {
                None
            };
            let mut wifi = Vec::with_capacity(1);
            for row in &rows {
                if row.kind == "wifi" {
                    let (ssid, signal_pct) = query_wlan_info_cached(
                        &mut self.wlan,
                        &mut self.wifi_cache,
                        row.if_guid,
                        at,
                    );
                    wifi.push((row.if_guid, ssid, signal_pct));
                }
            }
            self.wifi_cache
                .retain(|guid, _| wifi.iter().any(|(g, _, _)| g == guid));
            Ok(Arc::new(Reading {
                at,
                now,
                rows,
                best_if_index,
                wifi,
            }))
        }
    }

    pub(super) struct BackgroundReader {
        latest: Arc<Mutex<crate::Result<Arc<Reading>>>>,
        // Drop sender membangunkan dan menghentikan worker.
        _stop: mpsc::Sender<()>,
    }

    impl BackgroundReader {
        pub fn new() -> Self {
            let mut reader = Reader::default();
            let latest = Arc::new(Mutex::new(reader.capture()));
            let (stop, rx) = mpsc::channel();
            let shared = Arc::clone(&latest);
            let started = thread::Builder::new()
                .name("glass-network".into())
                .spawn(move || {
                    while let Err(mpsc::RecvTimeoutError::Timeout) =
                        rx.recv_timeout(Duration::from_secs(1))
                    {
                        let reading = reader.capture();
                        *shared.lock().unwrap_or_else(|e| e.into_inner()) = reading;
                    }
                });
            if let Err(error) = started {
                *latest.lock().unwrap_or_else(|e| e.into_inner()) = Err(error.to_string());
            }
            Self {
                latest,
                _stop: stop,
            }
        }

        pub fn latest(&self) -> crate::Result<Arc<Reading>> {
            self.latest
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
        }
    }

    pub(super) struct WlanCacheEntry {
        ssid: Option<String>,
        signal_pct: Option<u8>,
        fetched_at: Instant,
    }

    /// Pembungkus aman & `Send` untuk handle `WlanOpenHandle`.
    pub(super) struct WlanClient {
        handle: HANDLE,
    }

    // Handle WLAN API aman dipindah antar-thread bila diakses secara eksklusif (&mut self).
    unsafe impl Send for WlanClient {}

    impl WlanClient {
        fn open() -> Option<Self> {
            unsafe {
                let mut negotiated = 0u32;
                let mut handle = HANDLE::default();
                let rc = WlanOpenHandle(2, None, &mut negotiated, &mut handle);
                if rc == NO_ERROR.0 && !handle.is_invalid() {
                    Some(Self { handle })
                } else {
                    None
                }
            }
        }
    }

    impl Drop for WlanClient {
        fn drop(&mut self) {
            if !self.handle.is_invalid() {
                unsafe {
                    let _ = WlanCloseHandle(self.handle, None);
                }
            }
        }
    }

    struct MibTableGuard(*mut MIB_IF_TABLE2);

    impl Drop for MibTableGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    FreeMibTable(self.0 as *const c_void);
                }
            }
        }
    }

    struct WlanMemGuard(*mut c_void);

    impl Drop for WlanMemGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    WlanFreeMemory(self.0);
                }
            }
        }
    }

    fn utf16_nul_to_string(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len]).trim().to_string()
    }

    /// Pindai daftar adapter fisik beserta klasifikasi jenisnya tanpa memungut OID statistik seluruh adapter virtual/NDIS.
    fn discover_physical_adapters() -> crate::Result<Vec<DiscoveredAdapter>> {
        unsafe {
            let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
            let err = GetIfTable2Ex(MibIfTableNormalWithoutStatistics, &mut table_ptr);
            if err != NO_ERROR || table_ptr.is_null() {
                return Err(format!(
                    "GetIfTable2Ex(NormalWithoutStatistics) gagal: WIN32_ERROR({})",
                    err.0
                ));
            }
            let _guard = MibTableGuard(table_ptr);
            let count = (*table_ptr).NumEntries as usize;
            let rows = std::slice::from_raw_parts((*table_ptr).Table.as_ptr(), count);

            let mut adapters = Vec::with_capacity(4);
            for row in rows {
                let flags = row.InterfaceAndOperStatusFlags._bitfield;
                let hardware_interface = (flags & FLAG_HARDWARE_INTERFACE) != 0;
                let filter_interface = (flags & FLAG_FILTER_INTERFACE) != 0;
                let connector_present = (flags & FLAG_CONNECTOR_PRESENT) != 0;

                if !hardware_interface
                    || filter_interface
                    || !connector_present
                    || row.Type == IF_TYPE_SOFTWARE_LOOPBACK
                    || row.Type == IF_TYPE_TUNNEL
                {
                    continue;
                }

                let alias = utf16_nul_to_string(&row.Alias);
                let desc = utf16_nul_to_string(&row.Description);
                if is_virtual_adapter_name(&alias, &desc) {
                    continue;
                }

                let kind = classify_kind(row.Type, row.PhysicalMediumType.0, &alias, &desc);
                adapters.push(DiscoveredAdapter {
                    luid: row.InterfaceLuid.Value,
                    if_index: row.InterfaceIndex,
                    if_guid: row.InterfaceGuid,
                    if_type: row.Type,
                    physical_medium: row.PhysicalMediumType.0,
                    kind,
                });
            }
            Ok(adapters)
        }
    }

    /// Baca statistik hanya untuk antarmuka fisik yang ditemukan lewat `GetIfEntry2` (umumnya < 0,2 ms, nol alokasi string).
    fn read_physical_interfaces_fast(
        known_adapters: &mut Vec<DiscoveredAdapter>,
        discovered_at: &mut Option<Instant>,
        now: Instant,
    ) -> crate::Result<Vec<FastRow>> {
        let ttl = if known_adapters.is_empty() {
            LUID_OFFLINE_REDISCOVERY_TTL
        } else {
            LUID_DISCOVERY_TTL
        };
        let need_discover = discovered_at
            .map(|t| now.saturating_duration_since(t) >= ttl)
            .unwrap_or(true);

        if need_discover {
            *known_adapters = discover_physical_adapters()?;
            *discovered_at = Some(now);
        }

        let mut out = Vec::with_capacity(known_adapters.len());
        let mut stale = false;
        unsafe {
            for adapter in known_adapters.iter() {
                let mut row = MIB_IF_ROW2::default();
                row.InterfaceLuid.Value = adapter.luid;
                let err = GetIfEntry2(&mut row);
                if err == NO_ERROR {
                    let flags = row.InterfaceAndOperStatusFlags._bitfield;
                    let oper_up = row.OperStatus == IfOperStatusUp;
                    let media_connected = row.MediaConnectState == MediaConnectStateConnected;
                    let hw = (flags & FLAG_HARDWARE_INTERFACE) != 0;
                    let filt = (flags & FLAG_FILTER_INTERFACE) != 0;
                    let conn = (flags & FLAG_CONNECTOR_PRESENT) != 0;
                    if oper_up && media_connected && hw && !filt && conn {
                        let _ = (adapter.if_type, adapter.physical_medium);
                        out.push(FastRow {
                            luid: adapter.luid,
                            if_index: row.InterfaceIndex.max(adapter.if_index),
                            if_guid: adapter.if_guid,
                            kind: adapter.kind,
                            link_speed_bps: row.ReceiveLinkSpeed.max(row.TransmitLinkSpeed),
                            in_octets: row.InOctets,
                            out_octets: row.OutOctets,
                        });
                    }
                } else {
                    stale = true;
                }
            }
        }

        // Bila salah satu LUID hilang (mis. adaptor USB dicabut), paksa re-discover pada panggilan berikutnya.
        if stale {
            *discovered_at = None;
        }
        Ok(out)
    }

    /// Cari `ifIndex` rute default IPv4 ke `1.1.1.1` (lookup tabel lokal, tanpa paket jaringan).
    pub(super) fn best_ipv4_interface_index() -> Option<u32> {
        unsafe {
            let dest = u32::from_ne_bytes([1, 1, 1, 1]);
            let mut best_idx = 0u32;
            let rc = GetBestInterface(dest, &mut best_idx);
            if rc == NO_ERROR.0 && best_idx != 0 {
                Some(best_idx)
            } else {
                None
            }
        }
    }

    /// Baca SSID & sinyal Wi-Fi dengan cache TTL singkat per GUID agar `sample()` tetap < 10 ms.
    pub(super) fn query_wlan_info_cached(
        client_slot: &mut Option<WlanClient>,
        cache_slot: &mut HashMap<GUID, WlanCacheEntry>,
        guid: GUID,
        now: Instant,
    ) -> (Option<String>, Option<u8>) {
        if let Some(entry) = cache_slot.get(&guid) {
            if now.saturating_duration_since(entry.fetched_at) < WLAN_CACHE_TTL {
                return (entry.ssid.clone(), entry.signal_pct);
            }
        }
        let (ssid, signal_pct) = query_wlan_info(client_slot, guid);
        cache_slot.insert(
            guid,
            WlanCacheEntry {
                ssid: ssid.clone(),
                signal_pct,
                fetched_at: now,
            },
        );
        (ssid, signal_pct)
    }

    unsafe fn query_wlan_for_guid(
        handle: HANDLE,
        guid: &GUID,
    ) -> Result<(Option<String>, Option<u8>), u32> {
        let mut data_size = 0u32;
        let mut data_ptr: *mut c_void = std::ptr::null_mut();
        let qrc = WlanQueryInterface(
            handle,
            guid,
            wlan_intf_opcode_current_connection,
            None,
            &mut data_size,
            &mut data_ptr,
            None,
        );
        let _data_guard = WlanMemGuard(data_ptr);
        if qrc == NO_ERROR.0
            && !data_ptr.is_null()
            && (data_size as usize) >= size_of::<WLAN_CONNECTION_ATTRIBUTES>()
        {
            let attrs = &*(data_ptr as *const WLAN_CONNECTION_ATTRIBUTES);
            let assoc = &attrs.wlanAssociationAttributes;
            let ssid = parse_dot11_ssid(&assoc.dot11Ssid.ucSSID, assoc.dot11Ssid.uSSIDLength);
            let signal_pct = Some(assoc.wlanSignalQuality.min(100) as u8);
            return Ok((ssid, signal_pct));
        }

        // Fallback bila `current_connection` ditolak (mis. izin lokasi Windows 11 24H2+):
        // coba baca RSSI saja bila diizinkan, SSID tetap None.
        let mut rssi_size = 0u32;
        let mut rssi_ptr: *mut c_void = std::ptr::null_mut();
        let rrc = WlanQueryInterface(
            handle,
            guid,
            wlan_intf_opcode_rssi,
            None,
            &mut rssi_size,
            &mut rssi_ptr,
            None,
        );
        let _rssi_guard = WlanMemGuard(rssi_ptr);
        if rrc == NO_ERROR.0 && !rssi_ptr.is_null() && (rssi_size as usize) >= size_of::<i32>() {
            let rssi = *(rssi_ptr as *const i32);
            return Ok((None, Some(rssi_to_signal_pct(rssi))));
        }

        Err(qrc)
    }

    /// Baca SSID & kekuatan sinyal Wi-Fi. Mengembalikan `(None, None)` dengan aman bila layanan
    /// WLAN tidak tersedia atau Windows menolak akses (`ERROR_ACCESS_DENIED` / izin lokasi mati).
    pub(super) fn query_wlan_info(
        client_slot: &mut Option<WlanClient>,
        guid: GUID,
    ) -> (Option<String>, Option<u8>) {
        if client_slot.is_none() {
            *client_slot = WlanClient::open();
        }
        let Some(client) = client_slot.as_ref() else {
            return (None, None);
        };

        match unsafe { query_wlan_for_guid(client.handle, &guid) } {
            Ok(info) => info,
            Err(rc) => {
                if rc == ERROR_INVALID_HANDLE.0
                    || rc == RPC_S_SERVER_UNAVAILABLE_CODE
                    || rc == ERROR_SERVICE_NOT_ACTIVE.0
                {
                    *client_slot = None;
                }
                (None, None)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_if(
        luid: u64,
        if_index: u32,
        if_type: u32,
        physical_medium: i32,
        alias: &str,
        desc: &str,
        octets: (u64, u64),
    ) -> IfSnapshot {
        IfSnapshot {
            luid,
            if_index,
            #[cfg(windows)]
            if_guid: windows::core::GUID::zeroed(),
            if_type,
            physical_medium,
            oper_up: true,
            media_connected: true,
            hardware_interface: true,
            filter_interface: false,
            connector_present: true,
            alias: alias.to_string(),
            description: desc.to_string(),
            link_speed_bps: 1_000_000_000,
            in_octets: octets.0,
            out_octets: octets.1,
        }
    }

    #[test]
    fn filter_ignores_virtual_loopback_and_down_interfaces() {
        let wifi = mk_if(
            1,
            15,
            IF_TYPE_IEEE80211,
            NDIS_PHYS_NATIVE_802_11,
            "Wi-Fi",
            "MediaTek Wi-Fi 6E MT7902 Wireless LAN Card",
            (1000, 500),
        );
        assert!(is_physical_active(&wifi));

        let usb_tether = mk_if(
            2,
            16,
            IF_TYPE_ETHERNET_CSMACD,
            NDIS_PHYS_802_3,
            "Ethernet 2",
            "Remote NDIS based Internet Sharing Device",
            (200, 100),
        );
        assert!(is_physical_active(&usb_tether));

        let mut wsl = mk_if(
            3,
            43,
            IF_TYPE_ETHERNET_CSMACD,
            0,
            "vEthernet (WSL (Hyper-V firewall))",
            "Hyper-V Virtual Ethernet Adapter",
            (9999, 9999),
        );
        assert!(!is_physical_active(&wsl));
        wsl.hardware_interface = false;
        assert!(!is_physical_active(&wsl));

        let tailscale = mk_if(
            4,
            9,
            IF_TYPE_TUNNEL,
            0,
            "Tailscale",
            "Tailscale Tunnel",
            (9999, 9999),
        );
        assert!(!is_physical_active(&tailscale));

        let loopback = mk_if(
            5,
            1,
            IF_TYPE_SOFTWARE_LOOPBACK,
            0,
            "Loopback Pseudo-Interface 1",
            "Software Loopback Interface 1",
            (500, 500),
        );
        assert!(!is_physical_active(&loopback));

        let mut filter_nic = wifi.clone();
        filter_nic.filter_interface = true;
        assert!(!is_physical_active(&filter_nic));

        let mut disconnected = wifi.clone();
        disconnected.oper_up = false;
        assert!(!is_physical_active(&disconnected));
    }

    #[test]
    fn classify_kind_maps_standard_media_types() {
        assert_eq!(
            classify_kind(
                IF_TYPE_IEEE80211,
                NDIS_PHYS_NATIVE_802_11,
                "Wi-Fi",
                "Intel AX210"
            ),
            "wifi"
        );
        assert_eq!(
            classify_kind(
                IF_TYPE_ETHERNET_CSMACD,
                NDIS_PHYS_802_3,
                "Ethernet",
                "Realtek PCIe GbE Family Controller"
            ),
            "ethernet"
        );
        assert_eq!(
            classify_kind(IF_TYPE_WWANPP2, NDIS_PHYS_WWAN, "Cellular", "Qualcomm 5G"),
            "cellular"
        );
        assert_eq!(classify_kind(144, 0, "Custom", "FireWire Link"), "other");
    }

    #[test]
    fn compute_rates_handles_baseline_delta_and_counter_reset() {
        let mut prev = HashMap::new();
        let wifi_t0 = mk_if(
            10,
            15,
            IF_TYPE_IEEE80211,
            NDIS_PHYS_NATIVE_802_11,
            "Wi-Fi",
            "MediaTek",
            (1_000_000, 250_000),
        );
        let active0 = vec![&wifi_t0];

        // Panggilan pertama tanpa baseline -> (0, 0)
        let (down0, up0, _) = compute_rates(&prev, &active0, 0.0);
        assert_eq!((down0, up0), (0, 0));

        prev.insert(
            wifi_t0.luid,
            CounterSample {
                in_octets: wifi_t0.in_octets,
                out_octets: wifi_t0.out_octets,
            },
        );

        // 2 detik kemudian: +250_000 in, +16_000 out -> 125_000 B/s down, 8_000 B/s up
        let wifi_t1 = mk_if(
            10,
            15,
            IF_TYPE_IEEE80211,
            NDIS_PHYS_NATIVE_802_11,
            "Wi-Fi",
            "MediaTek",
            (1_250_000, 266_000),
        );
        // Adapter baru muncul di t1 tidak boleh menyebabkan lonjakan counter awal
        let eth_new = mk_if(
            20,
            16,
            IF_TYPE_ETHERNET_CSMACD,
            NDIS_PHYS_802_3,
            "Ethernet",
            "Realtek",
            (999_999_999, 888_888_888),
        );
        let active1 = vec![&wifi_t1, &eth_new];
        let (down1, up1, deltas1) = compute_rates(&prev, &active1, 2.0);
        assert_eq!(down1, 125_000);
        assert_eq!(up1, 8_000);
        assert_eq!(deltas1.get(&10), Some(&266_000));
        assert!(!deltas1.contains_key(&20));

        // Counter reset/wrap (nilai baru lebih kecil) -> saturasi ke 0, bukan underflow
        let wifi_reset = mk_if(
            10,
            15,
            IF_TYPE_IEEE80211,
            NDIS_PHYS_NATIVE_802_11,
            "Wi-Fi",
            "MediaTek",
            (100, 50),
        );
        let (down_r, up_r, _) = compute_rates(&prev, &[&wifi_reset], 1.0);
        assert_eq!((down_r, up_r), (0, 0));
    }

    #[test]
    fn pick_primary_prefers_best_route_then_traffic_then_priority() {
        let wifi = mk_if(
            10,
            15,
            IF_TYPE_IEEE80211,
            NDIS_PHYS_NATIVE_802_11,
            "Wi-Fi",
            "MediaTek",
            (0, 0),
        );
        let eth = mk_if(
            20,
            16,
            IF_TYPE_ETHERNET_CSMACD,
            NDIS_PHYS_802_3,
            "Ethernet",
            "Realtek",
            (0, 0),
        );
        let active = vec![&wifi, &eth];
        let mut deltas = HashMap::new();
        deltas.insert(10, 50_000);
        deltas.insert(20, 0);

        // Jika best route menunjuk Ethernet (16), pilih Ethernet
        assert_eq!(
            pick_primary_interface(&active, Some(16), &deltas).map(|r| r.luid),
            Some(20)
        );
        // Jika best route menunjuk VPN virtual (9, tidak ada di active), pilih yang traffic-nya aktif (Wi-Fi)
        assert_eq!(
            pick_primary_interface(&active, Some(9), &deltas).map(|r| r.luid),
            Some(10)
        );
        // Jika sama-sama diam, prioritaskan Ethernet di atas Wi-Fi
        let empty = HashMap::new();
        assert_eq!(
            pick_primary_interface(&active, None, &empty).map(|r| r.luid),
            Some(20)
        );
    }

    #[test]
    fn parse_ssid_and_rssi_helpers() {
        let mut buf = [0u8; 32];
        buf[..5].copy_from_slice(b"Rumah");
        assert_eq!(parse_dot11_ssid(&buf, 5), Some("Rumah".to_string()));
        assert_eq!(parse_dot11_ssid(&buf, 0), None);
        assert_eq!(parse_dot11_ssid(b" Cafe ", 6).as_deref(), Some(" Cafe "));

        assert_eq!(rssi_to_signal_pct(-100), 0);
        assert_eq!(rssi_to_signal_pct(-75), 50);
        assert_eq!(rssi_to_signal_pct(-50), 100);
        assert_eq!(rssi_to_signal_pct(-23), 100);
    }

    #[test]
    fn network_stats_serde_matches_contract_v4() {
        let stats = NetworkStats {
            down_bps: 125_000,
            up_bps: 8_000,
            online: true,
            kind: Some("wifi".to_string()),
            ssid: Some("Rumah".to_string()),
            signal_pct: Some(78),
            now: 1_795_726_018_000,
        };
        let v = serde_json::to_value(&stats).expect("serialize NetworkStats");
        assert_eq!(v["downBps"], 125_000);
        assert_eq!(v["upBps"], 8_000);
        assert_eq!(v["online"], true);
        assert_eq!(v["kind"], "wifi");
        assert_eq!(v["ssid"], "Rumah");
        assert_eq!(v["signalPct"], 78);
        assert_eq!(v["now"], 1_795_726_018_000_u64);
        assert_eq!(v.as_object().unwrap().len(), 7);
    }

    #[test]
    fn network_monitor_is_send() {
        fn assert_send<T: Send>() {}
        assert_send::<NetworkMonitor>();
    }
}
