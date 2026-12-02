//! `cargo run --example dump` — cetak JSON media, audio, token, jaringan, dan notifikasi baru (alat verifikasi). [Claude] kerangka.
// [Diubah oleh Gemini - 2026-11-28] Tambah pengukuran durasi panggilan pertama & kedua ke stderr sambil menjaga output JSON bersih di stdout.
// [Diubah oleh Gemini - 2026-11-29] Tambah ringkasan v2 ke stderr serta opsi opsional --no-base64, --action, --seek, --set-volume.
// [Diubah oleh Gemini - 2026-11-29] Tambah v4: network (NetworkMonitor), notify::access(), dan pantau NotificationWatcher selama 10 detik (opsi --watch-secs).
// [Diubah oleh Gemini - 2026-11-29] Tambah mode --bench untuk mengukur biaya CPU nyata (GetProcessTimes) dan breakdown per sensor v4.1.

use glass_sensors::{
    audio::{self, AudioMonitor},
    media, notify, MediaAction, NetworkMonitor, NotificationItem, NotificationWatcher,
    TokenConfig, TokenTracker,
};
use std::time::{Duration, Instant};

#[cfg(windows)]
fn process_cpu_secs() -> f64 {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let mut create = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe {
        if GetProcessTimes(
            GetCurrentProcess(),
            &mut create,
            &mut exit,
            &mut kernel,
            &mut user,
        )
        .is_ok()
        {
            let k = (u64::from(kernel.dwHighDateTime) << 32) | u64::from(kernel.dwLowDateTime);
            let u = (u64::from(user.dwHighDateTime) << 32) | u64::from(user.dwLowDateTime);
            return (k + u) as f64 / 10_000_000.0;
        }
    }
    0.0
}

#[cfg(not(windows))]
fn process_cpu_secs() -> f64 {
    0.0
}

fn run_bench() {
    // 1. Probe detail WinRT UserNotificationListener (NotificationChanged + breakdown GetNotificationsAsync)
    #[cfg(windows)]
    {
        use windows::Foundation::TypedEventHandler;
        use windows::UI::Notifications::Management::UserNotificationListener;
        use windows::UI::Notifications::NotificationKinds;
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        match UserNotificationListener::Current() {
            Ok(listener) => {
                let status = listener.GetAccessStatus();
                eprintln!("[bench:notify] GetAccessStatus={status:?}");
                let sub_res = listener.NotificationChanged(&TypedEventHandler::new(|_, _| Ok(())));
                match &sub_res {
                    Ok(tok) => {
                        eprintln!("[bench:notify] NotificationChanged=Ok(token={tok})");
                        let _ = listener.RemoveNotificationChanged(*tok);
                    }
                    Err(e) => {
                        eprintln!(
                            "[bench:notify] NotificationChanged=Err(code=0x{:08X} msg={e})",
                            e.code().0 as u32
                        );
                    }
                }
                let t0 = Instant::now();
                let cpu0 = process_cpu_secs();
                match listener.GetNotificationsAsync(NotificationKinds::Toast).and_then(|op| op.join()) {
                    Ok(list) => {
                        let t_get = t0.elapsed();
                        let count = list.Size().unwrap_or(0);
                        let t1 = Instant::now();
                        let mut ids = 0usize;
                        for i in 0..count {
                            if let Ok(n) = list.GetAt(i) {
                                if n.Id().is_ok() {
                                    ids += 1;
                                }
                            }
                        }
                        let t_ids = t1.elapsed();
                        let cpu_d = process_cpu_secs() - cpu0;
                        eprintln!(
                            "[bench:notify] single call: GetNotificationsAsync={:.2}ms count={} iterate_ids({ids})={:.2}ms proc_cpu={:.2}ms",
                            t_get.as_secs_f64() * 1000.0,
                            count,
                            t_ids.as_secs_f64() * 1000.0,
                            cpu_d * 1000.0
                        );
                    }
                    Err(e) => eprintln!("[bench:notify] GetNotificationsAsync Err={e}"),
                }
            }
            Err(e) => eprintln!("[bench:notify] Current Err={e}"),
        }
    }

    // 2. Benchmark NotificationWatcher (6 polls over 6s, 1s interval vs 2s interval)
    {
        let mut w = NotificationWatcher::new();
        let _ = w.poll(); // seed
        let t0 = Instant::now();
        let cpu0 = process_cpu_secs();
        let mut wall_sum = 0.0;
        let polls = 5;
        for _ in 0..polls {
            let tp = Instant::now();
            let _ = w.poll();
            wall_sum += tp.elapsed().as_secs_f64() * 1000.0;
            std::thread::sleep(Duration::from_secs(1));
        }
        let wall = t0.elapsed().as_secs_f64();
        let cpu = process_cpu_secs() - cpu0;
        eprintln!(
            "[bench] notify (5 polls @ 1s): avg_wall={:.2}ms cpu={:.4}s ({:.3}% of 1 core)",
            wall_sum / f64::from(polls),
            cpu,
            (cpu / wall) * 100.0
        );
    }

    // 3. Benchmark NetworkMonitor (5s @ 1s)
    {
        let mut net = NetworkMonitor::new();
        let _ = net.sample();
        let t0 = Instant::now();
        let cpu0 = process_cpu_secs();
        let mut wall_sum = 0.0;
        for _ in 0..5 {
            let tp = Instant::now();
            let _ = net.sample();
            wall_sum += tp.elapsed().as_secs_f64() * 1000.0;
            std::thread::sleep(Duration::from_secs(1));
        }
        let wall = t0.elapsed().as_secs_f64();
        let cpu = process_cpu_secs() - cpu0;
        eprintln!(
            "[bench] network (5 samples @ 1s + bg thread): avg_sample={:.3}ms cpu={:.4}s ({:.3}% of 1 core)",
            wall_sum / 5.0,
            cpu,
            (cpu / wall) * 100.0
        );
    }

    // 4. Benchmark AudioMonitor (5s @ 250ms = 20 samples)
    {
        let mut aud = AudioMonitor::default();
        let _ = aud.sample(); // warm
        let t0 = Instant::now();
        let cpu0 = process_cpu_secs();
        let mut wall_sum = 0.0;
        for _ in 0..20 {
            let tp = Instant::now();
            let _ = aud.sample();
            wall_sum += tp.elapsed().as_secs_f64() * 1000.0;
            std::thread::sleep(Duration::from_millis(250));
        }
        let wall = t0.elapsed().as_secs_f64();
        let cpu = process_cpu_secs() - cpu0;
        eprintln!(
            "[bench] audio AudioMonitor (20 samples @ 250ms): avg_wall={:.3}ms cpu={:.4}s ({:.3}% of 1 core)",
            wall_sum / 20.0,
            cpu,
            (cpu / wall) * 100.0
        );
    }

    // 5. Benchmark MediaMonitor::sample() (5s @ 1s)
    {
        let mut mm = media::MediaMonitor::default();
        let _ = mm.sample(); // warm
        let t0 = Instant::now();
        let cpu0 = process_cpu_secs();
        let mut wall_sum = 0.0;
        for _ in 0..5 {
            let tp = Instant::now();
            let _ = mm.sample();
            wall_sum += tp.elapsed().as_secs_f64() * 1000.0;
            std::thread::sleep(Duration::from_secs(1));
        }
        let wall = t0.elapsed().as_secs_f64();
        let cpu = process_cpu_secs() - cpu0;
        eprintln!(
            "[bench] media MediaMonitor (5 samples @ 1s): avg_wall={:.3}ms cpu={:.4}s ({:.3}% of 1 core)",
            wall_sum / 5.0,
            cpu,
            (cpu / wall) * 100.0
        );
    }
}

fn redact_data_url(opt: &mut Option<String>) {
    if let Some(val) = opt {
        let len = val.len();
        *val = format!("<base64 redacted: {len} chars>");
    }
}

fn parse_action(s: &str) -> Result<MediaAction, String> {
    match s {
        "play_pause" => Ok(MediaAction::PlayPause),
        "next" => Ok(MediaAction::Next),
        "prev" => Ok(MediaAction::Prev),
        "shuffle_toggle" => Ok(MediaAction::ShuffleToggle),
        "repeat_cycle" => Ok(MediaAction::RepeatCycle),
        other => Err(format!(
            "action tidak dikenal '{other}' (gunakan play_pause|next|prev|shuffle_toggle|repeat_cycle)"
        )),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut no_base64 = false;
    let mut watch_secs: u64 = 10;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "--bench" => {
                run_bench();
                return;
            }
            "--no-base64" => {
                no_base64 = true;
                i += 1;
            }
            "--watch-secs" if i + 1 < args.len() => {
                match args[i + 1].parse::<u64>() {
                    Ok(secs) => watch_secs = secs,
                    Err(e) => eprintln!("[warn] --watch-secs tidak valid: {e}"),
                }
                i += 2;
            }
            "--action" if i + 1 < args.len() => {
                match parse_action(&args[i + 1]).and_then(media::control) {
                    Ok(()) => eprintln!("[action] {} -> Ok", args[i + 1]),
                    Err(e) => eprintln!("[action] {} -> Err({e})", args[i + 1]),
                }
                i += 2;
            }
            "--seek" if i + 1 < args.len() => {
                match args[i + 1]
                    .parse::<u64>()
                    .map_err(|e| format!("position_ms tidak valid: {e}"))
                    .and_then(media::seek)
                {
                    Ok(()) => eprintln!("[seek] {}ms -> Ok", args[i + 1]),
                    Err(e) => eprintln!("[seek] {}ms -> Err({e})", args[i + 1]),
                }
                i += 2;
            }
            "--set-volume" if i + 3 < args.len() => {
                let res = (|| -> Result<(), String> {
                    let pid: u32 = args[i + 1]
                        .parse()
                        .map_err(|e| format!("pid tidak valid: {e}"))?;
                    let vol: f32 = args[i + 2]
                        .parse()
                        .map_err(|e| format!("volume tidak valid: {e}"))?;
                    let muted: bool = args[i + 3]
                        .parse()
                        .map_err(|e| format!("muted tidak valid (true|false): {e}"))?;
                    audio::set_volume(pid, vol, muted)
                })();
                match res {
                    Ok(()) => eprintln!(
                        "[set-volume] pid={} vol={} muted={} -> Ok",
                        args[i + 1],
                        args[i + 2],
                        args[i + 3]
                    ),
                    Err(e) => eprintln!("[set-volume] -> Err({e})"),
                }
                i += 4;
            }
            other => {
                eprintln!(
                    "[warn] argumen tidak dikenal: {other} (opsi: --no-base64 | --watch-secs <N> | --action <act> | --seek <ms> | --set-volume <pid> <vol> <muted>)"
                );
                i += 1;
            }
        }
    }

    let t0 = Instant::now();
    let mut media = media::current();
    let media_1_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let t1 = Instant::now();
    let _media2 = media::current();
    let media_2_ms = t1.elapsed().as_secs_f64() * 1000.0;

    let t2 = Instant::now();
    let mut audio = audio::sessions();
    let audio_1_ms = t2.elapsed().as_secs_f64() * 1000.0;

    let t3 = Instant::now();
    let _audio2 = audio::sessions();
    let audio_2_ms = t3.elapsed().as_secs_f64() * 1000.0;

    let mut tracker = TokenTracker::new();
    let cfg = TokenConfig::default();

    let t4 = Instant::now();
    let tokens = tracker.refresh(&cfg);
    let tokens_1_ms = t4.elapsed().as_secs_f64() * 1000.0;

    let t5 = Instant::now();
    let _tokens2 = tracker.refresh(&cfg);
    let tokens_2_ms = t5.elapsed().as_secs_f64() * 1000.0;

    // v4: NetworkMonitor baseline + notify::access() + NotificationWatcher 10 detik
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{APPMODEL_ERROR_NO_PACKAGE, ERROR_INSUFFICIENT_BUFFER};
        use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
        let mut len = 0;
        let rc = unsafe { GetCurrentPackageFullName(&mut len, None) };
        let identity = match rc {
            APPMODEL_ERROR_NO_PACKAGE => "unpackaged",
            ERROR_INSUFFICIENT_BUFFER => "packaged",
            _ => "unknown",
        };
        eprintln!("[v4:notify] package_identity={identity} win32={}", rc.0);
    }
    let mut net_mon = NetworkMonitor::new();
    let t6 = Instant::now();
    let mut network = net_mon.sample();
    let net_1_ms = t6.elapsed().as_secs_f64() * 1000.0;

    let t7 = Instant::now();
    let notify_access = notify::access();
    let access_ms = t7.elapsed().as_secs_f64() * 1000.0;

    let mut watcher = NotificationWatcher::new();
    let t8 = Instant::now();
    let seed_poll = watcher.poll();
    let poll_1_ms = t8.elapsed().as_secs_f64() * 1000.0;

    let mut notifications: glass_sensors::Result<Vec<NotificationItem>> = seed_poll;
    let mut net_2_ms = 0.0_f64;
    let mut net_warm_sum_ms = 0.0_f64;
    let mut net_warm_count: u32 = 0;
    let mut poll_2_ms = 0.0_f64;

    if watch_secs > 0 {
        eprintln!(
            "[v4:notify] memantau notifikasi baru selama {watch_secs} detik (kirim toast uji bila ingin verifikasi)..."
        );
        let start_watch = Instant::now();
        let watch_dur = Duration::from_secs(watch_secs);
        let mut last_net_sample = Instant::now();
        let mut got_poll_2 = false;

        while start_watch.elapsed() < watch_dur {
            let remaining = watch_dur.saturating_sub(start_watch.elapsed());
            std::thread::sleep(remaining.min(Duration::from_millis(500)));

            if last_net_sample.elapsed() >= Duration::from_secs(1) {
                let tn = Instant::now();
                network = net_mon.sample();
                let dt = tn.elapsed().as_secs_f64() * 1000.0;
                if net_warm_count == 0 {
                    net_2_ms = dt;
                }
                net_warm_sum_ms += dt;
                net_warm_count += 1;
                last_net_sample = Instant::now();
            }

            let tp = Instant::now();
            let polled = watcher.poll();
            let pdt = tp.elapsed().as_secs_f64() * 1000.0;
            if !got_poll_2 {
                poll_2_ms = pdt;
                got_poll_2 = true;
            }
            match polled {
                Ok(items) if !items.is_empty() => {
                    for it in &items {
                        eprintln!(
                            "[v4:notify] baru id={} app={:?} title={:?}",
                            it.id, it.app_name, it.title
                        );
                    }
                    if let Ok(ref mut acc) = notifications {
                        acc.extend(items);
                    }
                }
                Ok(_) => {}
                Err(e) => {
                    notifications = Err(e);
                    break;
                }
            }
        }
        if net_warm_count == 0 {
            let tn = Instant::now();
            network = net_mon.sample();
            net_2_ms = tn.elapsed().as_secs_f64() * 1000.0;
            net_warm_sum_ms = net_2_ms;
            net_warm_count = 1;
        }
    } else {
        std::thread::sleep(Duration::from_millis(250));
        let tn = Instant::now();
        network = net_mon.sample();
        net_2_ms = tn.elapsed().as_secs_f64() * 1000.0;
        net_warm_sum_ms = net_2_ms;
        net_warm_count = 1;
    }

    let net_warm_avg_ms = if net_warm_count > 0 {
        net_warm_sum_ms / f64::from(net_warm_count)
    } else {
        0.0
    };

    eprintln!(
        "[timing] media: 1st={media_1_ms:.2}ms 2nd={media_2_ms:.2}ms | audio: 1st={audio_1_ms:.2}ms 2nd={audio_2_ms:.2}ms | tokens: 1st={tokens_1_ms:.2}ms 2nd={tokens_2_ms:.2}ms"
    );
    eprintln!(
        "[timing:v4] network: 1st={net_1_ms:.2}ms 2nd={net_2_ms:.2}ms avg_warm={net_warm_avg_ms:.2}ms ({net_warm_count}x) | notify.access={access_ms:.2}ms | notify.poll: seed={poll_1_ms:.2}ms 2nd={poll_2_ms:.2}ms"
    );

    if let Ok(Some(ref m)) = media {
        eprintln!(
            "[v2:media] source={} status={} shuffle={:?} repeat={:?} canSeek={} canShuffle={} canRepeat={}",
            m.source_name, m.status, m.shuffle, m.repeat, m.can_seek, m.can_shuffle, m.can_repeat
        );
    }
    if let Ok(ref list) = audio {
        eprintln!("[v2:audio] sessions={}", list.len());
    }
    if let Ok(ref rep) = tokens {
        eprintln!(
            "[v2:tokens] date={} claude.total={} (cacheRead={}) codex.total={} (cachedInput={}) burnPerHour={} projectedEndOfDay={}",
            rep.date,
            rep.claude.total,
            rep.claude.cache_read,
            rep.codex.total,
            rep.codex.cached_input,
            rep.burn_per_hour,
            rep.projected_end_of_day
        );
    }
    if let Ok(ref net) = network {
        eprintln!(
            "[v4:network] online={} kind={:?} ssid={:?} signalPct={:?} downBps={} upBps={}",
            net.online, net.kind, net.ssid, net.signal_pct, net.down_bps, net.up_bps
        );
    }
    eprintln!(
        "[v4:notify] access={:?} new_count={}",
        notify_access,
        notifications.as_ref().map(|v| v.len()).unwrap_or(0)
    );

    if no_base64 {
        if let Ok(Some(ref mut m)) = media {
            redact_data_url(&mut m.thumbnail);
        }
        if let Ok(ref mut list) = audio {
            for s in list.iter_mut() {
                redact_data_url(&mut s.icon);
            }
        }
        if let Ok(ref mut list) = notifications {
            for n in list.iter_mut() {
                redact_data_url(&mut n.app_icon);
            }
        }
    }

    println!("media  = {}", serde_json::to_string_pretty(&media).unwrap());
    println!("audio  = {}", serde_json::to_string_pretty(&audio).unwrap());
    println!(
        "tokens = {}",
        serde_json::to_string_pretty(&tokens).unwrap()
    );
    println!(
        "network = {}",
        serde_json::to_string_pretty(&network).unwrap()
    );
    println!(
        "notify_access = {}",
        serde_json::to_string_pretty(&notify_access).unwrap()
    );
    println!(
        "notifications = {}",
        serde_json::to_string_pretty(&notifications).unwrap()
    );
}
