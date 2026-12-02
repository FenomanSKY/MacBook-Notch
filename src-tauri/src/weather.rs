// [Diubah oleh Gemini - 2026-11-28] Modul cuaca Open-Meteo, lokasi manual/auto (Windows Geolocator + fallback IP HTTPS cache harian), WMO Bahasa Indonesia.
use crate::settings::{WeatherMode, WeatherSettings};
use chrono::Utc;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const GEO_CACHE_TTL_MS: u64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherHour {
    pub t: u64,
    pub temp_c: f64,
    pub code: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Weather {
    pub temp_c: f64,
    pub apparent_c: Option<f64>,
    pub humidity: Option<u32>,
    pub wind_kmh: Option<f64>,
    pub code: u32,
    pub description: String,
    pub is_day: bool,
    pub lat: f64,
    pub lon: f64,
    pub location_name: Option<String>,
    pub sunrise: Option<u64>,
    pub sunset: Option<u64>,
    pub hourly: Vec<WeatherHour>,
    pub fetched_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedLocation {
    lat: f64,
    lon: f64,
    location_name: Option<String>,
    cached_at: u64,
}

#[derive(Debug, Deserialize)]
struct IpApiResp {
    latitude: Option<f64>,
    longitude: Option<f64>,
    city: Option<String>,
}

#[derive(Debug, Deserialize)]
struct IpWhoIsResp {
    success: Option<bool>,
    latitude: Option<f64>,
    longitude: Option<f64>,
    city: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GeocodingResp {
    results: Option<Vec<GeocodingItem>>,
}

#[derive(Debug, Deserialize)]
struct GeocodingItem {
    name: String,
    latitude: f64,
    longitude: f64,
}

#[derive(Debug, Deserialize)]
struct OpenMeteoResp {
    current: OpenMeteoCurrent,
    daily: Option<OpenMeteoDaily>,
    hourly: Option<OpenMeteoHourly>,
}

#[derive(Debug, Deserialize)]
struct OpenMeteoCurrent {
    temperature_2m: f64,
    apparent_temperature: Option<f64>,
    relative_humidity_2m: Option<f64>,
    wind_speed_10m: Option<f64>,
    weather_code: u32,
    is_day: i32,
}

#[derive(Debug, Deserialize)]
struct OpenMeteoDaily {
    sunrise: Option<Vec<i64>>,
    sunset: Option<Vec<i64>>,
}

#[derive(Debug, Deserialize)]
struct OpenMeteoHourly {
    time: Vec<i64>,
    temperature_2m: Vec<f64>,
    weather_code: Vec<u32>,
}

pub struct WeatherService {
    client: Client,
    config_dir: PathBuf,
    auto_geo_cache: Option<CachedLocation>,
    city_geo_cache: Option<(String, CachedLocation)>,
}

impl WeatherService {
    pub fn new(config_dir: PathBuf) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(12))
            .user_agent("GlassIsland/0.1 (Windows; Tauri)")
            .build()
            .unwrap_or_else(|_| Client::new());
        let auto_geo_cache = load_geo_cache(&config_dir);
        Self {
            client,
            config_dir,
            auto_geo_cache,
            city_geo_cache: None,
        }
    }

    pub fn load_weather_cache(&self) -> Option<Weather> {
        let path = self.config_dir.join("weather_cache.json");
        let raw = fs::read_to_string(path).ok()?;
        serde_json::from_str::<Weather>(&raw).ok()
    }

    fn save_weather_cache(&self, weather: &Weather) {
        let _ = fs::create_dir_all(&self.config_dir);
        let path = self.config_dir.join("weather_cache.json");
        if let Ok(json) = serde_json::to_string_pretty(weather) {
            let _ = fs::write(path, json);
        }
    }

    pub async fn fetch(&mut self, cfg: &WeatherSettings) -> Result<Weather, String> {
        let loc = self.resolve_location(cfg).await?;
        let url = format!(
            "https://api.open-meteo.com/v1/forecast?latitude={:.5}&longitude={:.5}\
             &current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day\
             &daily=sunrise,sunset\
             &hourly=temperature_2m,weather_code\
             &forecast_days=2&timezone=auto&timeformat=unixtime",
            loc.lat, loc.lon
        );

        let resp = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("gagal mengambil cuaca Open-Meteo: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Open-Meteo HTTP {}", resp.status()));
        }
        let body: OpenMeteoResp = resp
            .json()
            .await
            .map_err(|e| format!("gagal parse respons Open-Meteo: {e}"))?;

        let now_ms = now_epoch_ms();
        let sunrise = body
            .daily
            .as_ref()
            .and_then(|d| d.sunrise.as_ref())
            .and_then(|v| v.first().copied())
            .filter(|&ts| ts > 0)
            .map(|ts| (ts as u64) * 1000);
        let sunset = body
            .daily
            .as_ref()
            .and_then(|d| d.sunset.as_ref())
            .and_then(|v| v.first().copied())
            .filter(|&ts| ts > 0)
            .map(|ts| (ts as u64) * 1000);

        let mut hourly = Vec::with_capacity(12);
        if let Some(h) = body.hourly {
            let cutoff = now_ms.saturating_sub(1_800_000);
            for ((t_sec, temp), code) in
                h.time.into_iter().zip(h.temperature_2m).zip(h.weather_code)
            {
                if t_sec <= 0 {
                    continue;
                }
                let t_ms = (t_sec as u64) * 1000;
                if t_ms >= cutoff {
                    hourly.push(WeatherHour {
                        t: t_ms,
                        temp_c: round1(temp),
                        code,
                    });
                    if hourly.len() == 12 {
                        break;
                    }
                }
            }
        }

        let weather = Weather {
            temp_c: round1(body.current.temperature_2m),
            apparent_c: body.current.apparent_temperature.map(round1),
            humidity: body
                .current
                .relative_humidity_2m
                .map(|v| v.round().clamp(0.0, 100.0) as u32),
            wind_kmh: body.current.wind_speed_10m.map(round1),
            code: body.current.weather_code,
            description: wmo_description_id(body.current.weather_code).to_string(),
            is_day: body.current.is_day != 0,
            lat: round4(loc.lat),
            lon: round4(loc.lon),
            location_name: loc.location_name,
            sunrise,
            sunset,
            hourly,
            fetched_at: now_ms,
        };

        self.save_weather_cache(&weather);
        Ok(weather)
    }

    async fn resolve_location(&mut self, cfg: &WeatherSettings) -> Result<CachedLocation, String> {
        if cfg.mode == WeatherMode::Manual {
            if let (Some(lat), Some(lon)) = (cfg.lat, cfg.lon) {
                let name = cfg
                    .city
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned);
                return Ok(CachedLocation {
                    lat,
                    lon,
                    location_name: name,
                    cached_at: now_epoch_ms(),
                });
            }
            if let Some(city) = cfg.city.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                let key = city.to_lowercase();
                if let Some((cached_key, loc)) = &self.city_geo_cache {
                    if *cached_key == key {
                        return Ok(loc.clone());
                    }
                }
                let loc = self.geocode_city(city).await?;
                self.city_geo_cache = Some((key, loc.clone()));
                return Ok(loc);
            }
        }

        // Mode auto (atau manual kosong): cek cache 24 jam dulu.
        let now_ms = now_epoch_ms();
        if let Some(cached) = &self.auto_geo_cache {
            if now_ms.saturating_sub(cached.cached_at) < GEO_CACHE_TTL_MS {
                return Ok(cached.clone());
            }
        }

        // 1) Coba Windows Geolocator (jika diizinkan & cepat).
        let win_geo = try_windows_geolocator().await;
        // 2) Fallback atau pelengkap nama kota via geolokasi IP HTTPS tanpa API key.
        let ip_geo = self.geolocate_by_ip().await.ok();

        let resolved = match (win_geo, ip_geo) {
            (Some((lat, lon)), Some(ip)) => Some(CachedLocation {
                lat,
                lon,
                location_name: ip.location_name,
                cached_at: now_ms,
            }),
            (Some((lat, lon)), None) => Some(CachedLocation {
                lat,
                lon,
                location_name: None,
                cached_at: now_ms,
            }),
            (None, Some(ip)) => Some(ip),
            (None, None) => self.auto_geo_cache.clone(),
        };

        let Some(loc) = resolved else {
            return Err("gagal menentukan lokasi (Windows Geolocator & IP geo gagal)".to_string());
        };

        self.auto_geo_cache = Some(loc.clone());
        save_geo_cache(&self.config_dir, &loc);
        Ok(loc)
    }

    async fn geocode_city(&self, city: &str) -> Result<CachedLocation, String> {
        let resp = self
            .client
            .get("https://geocoding-api.open-meteo.com/v1/search")
            .query(&[
                ("name", city),
                ("count", "1"),
                ("language", "id"),
                ("format", "json"),
            ])
            .send()
            .await
            .map_err(|e| format!("geocoding gagal: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("geocoding HTTP {}", resp.status()));
        }
        let data: GeocodingResp = resp
            .json()
            .await
            .map_err(|e| format!("parse geocoding gagal: {e}"))?;
        let item = data
            .results
            .and_then(|mut v| {
                if v.is_empty() {
                    None
                } else {
                    Some(v.remove(0))
                }
            })
            .ok_or_else(|| format!("kota '{city}' tidak ditemukan"))?;

        Ok(CachedLocation {
            lat: item.latitude,
            lon: item.longitude,
            location_name: Some(item.name),
            cached_at: now_epoch_ms(),
        })
    }

    async fn geolocate_by_ip(&self) -> Result<CachedLocation, String> {
        // Utama: ipapi.co (HTTPS, tanpa API key)
        if let Ok(resp) = self.client.get("https://ipapi.co/json/").send().await {
            if resp.status().is_success() {
                if let Ok(data) = resp.json::<IpApiResp>().await {
                    if let (Some(lat), Some(lon)) = (data.latitude, data.longitude) {
                        return Ok(CachedLocation {
                            lat,
                            lon,
                            location_name: data.city.filter(|s| !s.trim().is_empty()),
                            cached_at: now_epoch_ms(),
                        });
                    }
                }
            }
        }

        // Cadangan HTTPS jika ipapi.co terkena batas laju (429)
        let resp = self
            .client
            .get("https://ipwho.is/")
            .send()
            .await
            .map_err(|e| format!("ipwho.is gagal: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("ipwho.is HTTP {}", resp.status()));
        }
        let data: IpWhoIsResp = resp
            .json()
            .await
            .map_err(|e| format!("parse ipwho.is gagal: {e}"))?;
        if data.success == Some(false) {
            return Err("ipwho.is mengembalikan success=false".to_string());
        }
        match (data.latitude, data.longitude) {
            (Some(lat), Some(lon)) => Ok(CachedLocation {
                lat,
                lon,
                location_name: data.city.filter(|s| !s.trim().is_empty()),
                cached_at: now_epoch_ms(),
            }),
            _ => Err("koordinat geolokasi IP kosong".to_string()),
        }
    }
}

#[cfg(windows)]
async fn try_windows_geolocator() -> Option<(f64, f64)> {
    let handle = tokio::task::spawn_blocking(windows_geolocator_blocking);
    match tokio::time::timeout(Duration::from_secs(3), handle).await {
        Ok(Ok(pos)) => pos,
        _ => None,
    }
}

#[cfg(not(windows))]
async fn try_windows_geolocator() -> Option<(f64, f64)> {
    None
}

#[cfg(windows)]
fn windows_geolocator_blocking() -> Option<(f64, f64)> {
    use windows::Devices::Geolocation::{GeolocationAccessStatus, Geolocator};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    struct ComGuard(bool);
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _guard = ComGuard(hr.is_ok());

    let access = Geolocator::RequestAccessAsync().ok()?.join().ok()?;
    if access != GeolocationAccessStatus::Allowed {
        return None;
    }
    let locator = Geolocator::new().ok()?;
    let pos = locator.GetGeopositionAsync().ok()?.join().ok()?;
    let coord = pos.Coordinate().ok()?;
    let point = coord.Point().ok()?;
    let basic = point.Position().ok()?;
    if basic.Latitude.is_finite() && basic.Longitude.is_finite() {
        Some((basic.Latitude, basic.Longitude))
    } else {
        None
    }
}

fn load_geo_cache(config_dir: &Path) -> Option<CachedLocation> {
    let path = config_dir.join("geo_cache.json");
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str::<CachedLocation>(&raw).ok()
}

fn save_geo_cache(config_dir: &Path, loc: &CachedLocation) {
    let _ = fs::create_dir_all(config_dir);
    let path = config_dir.join("geo_cache.json");
    if let Ok(json) = serde_json::to_string_pretty(loc) {
        let _ = fs::write(path, json);
    }
}

fn now_epoch_ms() -> u64 {
    Utc::now().timestamp_millis().max(0) as u64
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

/// Deskripsi kode cuaca WMO (Open-Meteo) dalam Bahasa Indonesia.
pub fn wmo_description_id(code: u32) -> &'static str {
    match code {
        0 => "Cerah",
        1 => "Cerah berawan",
        2 => "Berawan sebagian",
        3 => "Berawan",
        45 => "Berkabut",
        48 => "Kabut beku",
        51 => "Gerimis ringan",
        53 => "Gerimis sedang",
        55 => "Gerimis lebat",
        56 => "Gerimis beku ringan",
        57 => "Gerimis beku lebat",
        61 => "Hujan ringan",
        63 => "Hujan sedang",
        65 => "Hujan lebat",
        66 => "Hujan beku ringan",
        67 => "Hujan beku lebat",
        71 => "Salju ringan",
        73 => "Salju sedang",
        75 => "Salju lebat",
        77 => "Butiran salju",
        80 => "Hujan deras ringan",
        81 => "Hujan deras sedang",
        82 => "Hujan sangat deras",
        85 => "Hujan salju ringan",
        86 => "Hujan salju lebat",
        95 => "Badai petir",
        96 => "Badai petir dengan hujan es ringan",
        99 => "Badai petir dengan hujan es lebat",
        _ => "Cuaca tidak diketahui",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wmo_descriptions_cover_common_codes() {
        assert_eq!(wmo_description_id(0), "Cerah");
        assert_eq!(wmo_description_id(3), "Berawan");
        assert_eq!(wmo_description_id(61), "Hujan ringan");
        assert_eq!(wmo_description_id(95), "Badai petir");
        assert_eq!(wmo_description_id(999), "Cuaca tidak diketahui");
    }
}
