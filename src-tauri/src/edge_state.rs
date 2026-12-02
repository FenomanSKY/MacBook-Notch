use crate::endpoint::MasterAudio;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HudKind {
    Volume,
    Brightness,
    Mute,
    Capslock,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HudEvent {
    pub kind: HudKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
}

pub const EVENT_HUD: &str = "system://hud";
pub const EVENT_DEVICE: &str = "device://connected";
pub const EVENT_PRIVACY: &str = "privacy://status";
pub const EVENT_DOWNLOADS: &str = "downloads://state";

pub fn audio_hud(previous: Option<&MasterAudio>, next: &MasterAudio) -> Option<HudEvent> {
    let previous = previous.filter(|previous| previous.device_id == next.device_id)?;
    let percent = |value: f32| (value.clamp(0.0, 1.0) * 100.0).round() as u8;
    let value = Some(percent(next.volume));
    if previous.muted != next.muted {
        Some(HudEvent {
            kind: HudKind::Mute,
            value,
            active: Some(next.muted),
        })
    } else if percent(previous.volume) != percent(next.volume) {
        Some(HudEvent {
            kind: HudKind::Volume,
            value,
            active: None,
        })
    } else {
        None
    }
}

pub struct CapsLock {
    observed: bool,
    active: bool,
    pressed: bool,
}

impl CapsLock {
    pub fn new(active: bool) -> Self {
        Self {
            observed: active,
            active,
            pressed: false,
        }
    }

    pub fn input(&mut self, pressed: bool, observed: bool) -> Option<bool> {
        let was_pressed = std::mem::replace(&mut self.pressed, pressed);
        let previous = self.active;
        // RIDEV_INPUTSINK sees physical presses even when GetKeyState's queue is in the background.
        if observed != self.observed {
            self.active = observed;
            self.observed = observed;
        } else if pressed && !was_pressed {
            self.active = !previous;
        }
        (self.active != previous).then_some(self.active)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceKind {
    Bluetooth,
    Audio,
    Usb,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceEvent {
    pub name: String,
    pub kind: DeviceKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battery_pct: Option<u8>,
    pub connected: bool,
}

#[derive(Default)]
pub struct DeviceChanges {
    previous: Option<BTreeMap<String, DeviceEvent>>,
}

impl DeviceChanges {
    pub fn update(&mut self, next: BTreeMap<String, DeviceEvent>) -> Vec<DeviceEvent> {
        let Some(previous) = self.previous.replace(next) else {
            return Vec::new();
        };
        let next = self.previous.as_ref().unwrap();
        let removed = previous
            .iter()
            .filter(|(id, _)| !next.contains_key(*id))
            .map(|(_, device)| DeviceEvent {
                connected: false,
                ..device.clone()
            });
        let added = next
            .iter()
            .filter(|(id, _)| !previous.contains_key(*id))
            .map(|(_, device)| device.clone());
        removed.chain(added).collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyStatus {
    pub camera_active: bool,
    pub mic_active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera_app: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mic_app: Option<String>,
}
pub struct PrivacyUse<'a> {
    pub key: &'a str,
    pub start: u64,
    pub stop: Option<u64>,
}
pub fn active_app<'a>(entries: impl IntoIterator<Item = PrivacyUse<'a>>) -> Option<String> {
    entries
        .into_iter()
        .filter(|item| item.start > 0 && item.stop == Some(0))
        .max_by_key(|item| (item.start, item.key))
        .map(|item| {
            if let Some((_, file)) = item.key.rsplit_once('#') {
                file.to_owned()
            } else {
                item.key.split('_').next().unwrap_or(item.key).to_owned()
            }
        })
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadState {
    pub active: Vec<DownloadItem>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadItem {
    pub name: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub rate_bps: u64,
    pub finished: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileSample {
    pub bytes: u64,
    pub modified: Option<SystemTime>,
    pub identity: Option<(u32, u64)>,
}

#[derive(Default)]
pub struct DownloadTracker {
    previous: BTreeMap<PathBuf, FileSample>,
    missing: BTreeMap<PathBuf, (FileSample, Option<FileSample>, Duration)>,
    finished: Vec<PathBuf>,
    sampled_at: Duration,
}

pub fn temporary_download(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            ["crdownload", "part", "tmp", "opdownload"]
                .iter()
                .any(|suffix| extension.eq_ignore_ascii_case(suffix))
        })
}

fn same_file(before: FileSample, after: FileSample) -> bool {
    before.identity.is_some() && before.identity == after.identity
}

fn changed(before: FileSample, after: FileSample) -> bool {
    before.bytes != after.bytes
        || before.modified != after.modified
        || before
            .identity
            .zip(after.identity)
            .is_some_and(|(a, b)| a != b)
}

impl DownloadTracker {
    pub fn record_rename(&mut self, path: PathBuf) {
        remember_finished(&mut self.finished, &path);
    }

    pub fn update(
        &mut self,
        samples: &BTreeMap<PathBuf, FileSample>,
        time: Duration,
    ) -> DownloadState {
        self.finished.retain(|path| samples.contains_key(path));
        for (path, sample) in &self.previous {
            if temporary_download(path) && !samples.contains_key(path) {
                self.missing.insert(
                    path.clone(),
                    (
                        *sample,
                        self.previous.get(&path.with_extension("")).copied(),
                        time,
                    ),
                );
            }
        }
        self.missing.retain(|path, (_, _, removed_at)| {
            !samples.contains_key(path) && time.saturating_sub(*removed_at) < Duration::from_secs(3)
        });
        self.missing.retain(|path, (partial, old_target, _)| {
            let target = path.with_extension("");
            let finished = samples.iter().find(|(file, sample)| {
                !temporary_download(file)
                    && (**file == target || same_file(*partial, **sample))
                    && (same_file(*partial, **sample)
                        || (sample.bytes >= partial.bytes
                            && old_target.is_none_or(|old| changed(old, **sample))))
            });
            if let Some((file, _)) = finished {
                remember_finished(&mut self.finished, file);
            }
            finished.is_none()
        });
        let elapsed = time.saturating_sub(self.sampled_at).as_secs_f64();
        let active = samples
            .iter()
            .filter(|(file, _)| temporary_download(file))
            .map(|(file, sample)| {
                let rate = self
                    .previous
                    .get(file)
                    .filter(|before| {
                        elapsed > 0.0
                            && before
                                .identity
                                .zip(sample.identity)
                                .is_none_or(|(a, b)| a == b)
                    })
                    .map_or(0, |before| {
                        (sample.bytes.saturating_sub(before.bytes) as f64 / elapsed) as u64
                    });
                download_item(file, *sample, rate, false)
            });
        let finished = self
            .finished
            .iter()
            .map(|path| download_item(path, samples[path], 0, true));
        let state = DownloadState {
            active: active.chain(finished).collect(),
        };
        self.sampled_at = time;
        self.previous.clone_from(samples);
        state
    }
}

fn remember_finished(finished: &mut Vec<PathBuf>, path: &Path) {
    finished.retain(|entry| entry != path);
    finished.insert(0, path.to_owned());
    finished.truncate(8);
}

fn download_item(path: &Path, sample: FileSample, rate_bps: u64, finished: bool) -> DownloadItem {
    let name = if finished {
        path.file_name()
    } else {
        path.file_stem()
    }
    .unwrap_or(path.as_os_str())
    .to_string_lossy()
    .into_owned();
    DownloadItem {
        name,
        path: path.to_owned(),
        bytes: sample.bytes,
        rate_bps,
        finished,
    }
}

#[cfg(test)]
mod tests;
