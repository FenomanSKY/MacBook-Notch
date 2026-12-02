use super::*;

fn audio(id: &str, volume: f32, muted: bool) -> MasterAudio {
    MasterAudio {
        device_id: id.into(),
        device_name: "Speaker".into(),
        volume,
        muted,
    }
}

#[test]
fn hud_ignores_bootstrap_device_switch_and_sub_percent_noise() {
    let initial = audio("a", 0.400, false);
    assert!(audio_hud(None, &initial).is_none());
    assert!(audio_hud(Some(&initial), &audio("b", 0.20, true)).is_none());
    assert!(audio_hud(Some(&initial), &audio("a", 0.401, false)).is_none());
    assert_eq!(
        audio_hud(Some(&initial), &audio("a", 0.66, false)),
        Some(HudEvent {
            kind: HudKind::Volume,
            value: Some(66),
            active: None
        })
    );
    assert_eq!(
        serde_json::to_value(audio_hud(Some(&initial), &audio("a", 0.66, true))).unwrap(),
        serde_json::json!({"kind":"mute", "active":true, "value":66})
    );
}

#[test]
fn capslock_only_emits_on_new_presses_with_a_stale_background_queue() {
    let mut caps = CapsLock::new(false);
    assert_eq!(caps.input(true, false), Some(true));
    assert_eq!(caps.input(true, false), None);
    assert_eq!(caps.input(false, false), None);
    assert_eq!(caps.input(true, false), Some(false));
    assert_eq!(caps.input(false, false), None);
    assert_eq!(caps.input(true, true), Some(true));
}

fn bt(battery_pct: Option<u8>) -> DeviceEvent {
    DeviceEvent {
        name: "Headset".into(),
        kind: DeviceKind::Bluetooth,
        battery_pct,
        connected: true,
    }
}

#[test]
fn connected_bootstrap_and_battery_refresh_do_not_toast() {
    let mut changes = DeviceChanges::default();
    assert!(changes
        .update(BTreeMap::from([("old".into(), bt(None))]))
        .is_empty());
    assert!(changes
        .update(BTreeMap::from([("old".into(), bt(Some(81)))]))
        .is_empty());
    let result = changes.update(BTreeMap::from([("new".into(), bt(None))]));
    assert_eq!(result.len(), 2);
    assert_eq!(
        result[0],
        DeviceEvent {
            connected: false,
            ..bt(Some(81))
        }
    );
    assert_eq!(
        serde_json::to_value(&result[1]).unwrap(),
        serde_json::json!({
            "kind":"bluetooth", "name":"Headset", "connected":true
        })
    );
    assert!(changes
        .update(BTreeMap::from([("new".into(), bt(None))]))
        .is_empty());
}

#[test]
fn privacy_picks_the_latest_active_packaged_or_desktop_app() {
    let entries = [
        PrivacyUse {
            key: "Microsoft.WindowsCamera_8wekyb3d8bbwe",
            start: 4,
            stop: Some(0),
        },
        PrivacyUse {
            key: "C:#Program Files#Meeting#meeting.exe",
            start: 5,
            stop: Some(0),
        },
        PrivacyUse {
            key: "C:#recent.exe",
            start: 8,
            stop: Some(9),
        },
        PrivacyUse {
            key: "C:#never.exe",
            start: 0,
            stop: Some(0),
        },
        PrivacyUse {
            key: "C:#missing.exe",
            start: 10,
            stop: None,
        },
    ];
    assert_eq!(active_app(entries).as_deref(), Some("meeting.exe"));
}

fn file(bytes: u64, id: u64) -> FileSample {
    FileSample {
        bytes,
        identity: Some((1, id)),
        ..Default::default()
    }
}
fn scan(entries: &[(&str, FileSample)]) -> BTreeMap<PathBuf, FileSample> {
    entries
        .iter()
        .map(|&(path, sample)| (PathBuf::from(path), sample))
        .collect()
}

#[test]
fn download_growth_reports_rate_then_keeps_renamed_file_ready() {
    let mut tracker = DownloadTracker::default();
    let active = tracker.update(
        &scan(&[("Unconfirmed 21.CRDOWNLOAD", file(500, 1))]),
        Duration::ZERO,
    );
    assert_eq!(active.active[0].name, "Unconfirmed 21");
    let active = tracker.update(
        &scan(&[("Unconfirmed 21.CRDOWNLOAD", file(1750, 1))]),
        Duration::from_millis(500),
    );
    assert_eq!(active.active[0].rate_bps, 2500);
    let done = tracker.update(
        &scan(&[("report.pdf", file(2300, 1))]),
        Duration::from_secs(1),
    );
    assert_eq!(
        done.active,
        vec![DownloadItem {
            name: "report.pdf".into(),
            path: PathBuf::from("report.pdf"),
            bytes: 2300,
            rate_bps: 0,
            finished: true,
        }]
    );
}

#[test]
fn observed_rename_keeps_fast_downloads_ready_even_between_samples() {
    let mut tracker = DownloadTracker::default();
    let first = tracker.update(&scan(&[]), Duration::ZERO);
    assert!(first.active.is_empty());
    tracker.record_rename(PathBuf::from("brief.pdf"));
    let done = tracker.update(
        &scan(&[("brief.pdf", file(102, 17))]),
        Duration::from_millis(450),
    );
    assert_eq!(done.active.len(), 1);
    assert!(done.active[0].finished);
}

#[test]
fn downloads_distinguish_pause_cancel_and_placeholder_replacement() {
    let mut tracker = DownloadTracker::default();
    let report = ("report.pdf", file(0, 1));
    let part = ("report.pdf.part", file(850, 2));
    let initial = scan(&[
        report,
        part,
        ("old.zip", file(4000, 3)),
        ("old.zip.opdownload", file(128, 4)),
        ("other.tmp", file(50, 5)),
    ]);
    assert_eq!(tracker.update(&initial, Duration::ZERO).active.len(), 3);
    let done = tracker.update(
        &scan(&[
            ("report.pdf", file(1000, 1)),
            ("old.zip", file(4000, 3)),
            ("other.tmp", file(50, 5)),
        ]),
        Duration::from_secs(1),
    );
    assert_eq!(done.active.len(), 2);
    assert!(done
        .active
        .iter()
        .any(|item| item.name == "report.pdf" && item.finished));
    assert!(done
        .active
        .iter()
        .any(|item| item.name == "other" && !item.finished && item.rate_bps == 0));
    assert_eq!(
        serde_json::to_value(&done).unwrap()["active"][0]["rateBps"],
        0
    );
}
