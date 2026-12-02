use crate::state::AppState;
use glass_sensors::SourceKind;
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf, time::Duration};
use tauri::State;
use tokio::sync::Mutex;

const CAPACITY: usize = 200;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    at_ms: u64,
    text: String,
}

fn timestamp(value: &str) -> Option<i64> {
    let (minutes, rest) = value.split_once(':')?;
    let minutes: i64 = minutes.parse().ok()?;
    let (seconds, fraction) = rest.split_once('.').unwrap_or((rest, ""));
    let seconds: i64 = seconds.parse().ok()?;
    if !(0..=1440).contains(&minutes)
        || !(0..60).contains(&seconds)
        || !fraction.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let ms = fraction
        .bytes()
        .take(3)
        .zip([100, 10, 1])
        .map(|(byte, factor)| i64::from(byte - b'0') * factor)
        .sum::<i64>();
    Some(minutes * 60_000 + seconds * 1000 + ms)
}

fn parse(lrc: &str) -> Vec<Line> {
    let offset = lrc
        .lines()
        .find_map(|line| {
            line.trim()
                .trim_start_matches('\u{feff}')
                .strip_prefix("[offset:")?
                .strip_suffix(']')?
                .trim()
                .parse::<i64>()
                .ok()
        })
        .unwrap_or_default();
    let mut lines = Vec::new();
    for row in lrc.lines() {
        let mut rest = row.trim().trim_start_matches('\u{feff}');
        let mut times = Vec::new();
        while let Some((tag, text)) = rest.strip_prefix('[').and_then(|s| s.split_once(']')) {
            let Some(ms) = timestamp(tag) else { break };
            times.push(ms.saturating_add(offset).max(0) as u64);
            rest = text;
        }
        lines.extend(times.into_iter().map(|at_ms| Line {
            at_ms,
            text: rest.trim().to_owned(),
        }));
    }
    lines.sort_by_key(|line| line.at_ms);
    lines
}

#[derive(Clone, Deserialize, PartialEq, Eq, Serialize)]
struct Track {
    title: String,
    artist: String,
    album: String,
    duration: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Match {
    track_name: String,
    artist_name: String,
    duration: Option<f64>,
    synced_lyrics: Option<String>,
}

#[derive(Default, Deserialize, Serialize)]
struct Cache(Vec<(Track, Vec<Line>)>);

impl Cache {
    fn get(&mut self, key: &Track) -> Option<Vec<Line>> {
        let index = self.0.iter().position(|(track, _)| track == key)?;
        let entry = self.0.remove(index);
        let lines = entry.1.clone();
        self.0.push(entry);
        Some(lines)
    }

    fn insert(&mut self, key: Track, lines: Vec<Line>) {
        self.0.push((key, lines));
        if self.0.len() > CAPACITY {
            self.0.drain(..self.0.len() - CAPACITY);
        }
    }
}

pub struct Lyrics {
    file: PathBuf,
    cache: Mutex<Option<Cache>>,
    client: std::sync::OnceLock<Option<reqwest::Client>>,
}

impl Lyrics {
    pub fn new(data: &std::path::Path) -> Self {
        Self {
            file: data.join("lyrics-v10.json"),
            cache: Mutex::new(None),
            client: std::sync::OnceLock::new(),
        }
    }

    fn save(&self, cache: &Cache) {
        if let Some(parent) = self.file.parent() {
            let tmp = self.file.with_extension("tmp");
            if let Ok(bytes) = serde_json::to_vec(cache) {
                let _ = fs::create_dir_all(parent)
                    .and_then(|()| fs::write(&tmp, bytes))
                    .and_then(|()| fs::rename(tmp, &self.file));
            }
        }
    }
}

fn synced(result: Match) -> Vec<Line> {
    result
        .synced_lyrics
        .as_deref()
        .map(parse)
        .unwrap_or_default()
}

fn normal(text: &str) -> String {
    icu_normalizer::DecomposingNormalizerBorrowed::new_nfd()
        .normalize_iter(text.chars())
        .flat_map(char::to_lowercase)
        .filter(|ch| ch.is_alphanumeric())
        .collect()
}

fn year(text: &str) -> bool {
    text.len() == 4
        && text
            .parse::<u16>()
            .is_ok_and(|n| (1900..=2099).contains(&n))
}

fn annotation(text: &str) -> bool {
    let lower = text.trim().to_lowercase();
    year(&lower)
        || [
            "official", "lyric", "feat", "ft.", "mv", "video", "audio", "remaster", "remix",
            "version", "tiktok", "mashup", "overlap", "subtitl",
        ]
        .iter()
        .any(|tag| lower.starts_with(tag))
        || lower.contains("version")
}

fn clean_part(text: &str) -> String {
    let mut clean = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['(', '[', '（', '【']) {
        let (head, tail) = rest.split_at(at);
        clean.push_str(head);
        let mut chars = tail.chars();
        let close = match chars.next() {
            Some('(') => ')',
            Some('[') => ']',
            Some('（') => '）',
            _ => '】',
        };
        let Some((middle, after)) = chars.as_str().split_once(close) else {
            rest = tail;
            break;
        };
        if !annotation(middle) {
            clean.push_str(&tail[..tail.len() - after.len()]);
        }
        rest = after;
    }
    clean.push_str(rest);
    clean.retain(|c| {
        !matches!(c,
        '\u{200d}' | '\u{fe0e}'..='\u{fe0f}' | '\u{1f000}'..='\u{1faff}'
        | '\u{2600}'..='\u{27bf}' | '\u{e0100}'..='\u{e01ef}')
    });
    let lower = clean.to_ascii_lowercase();
    let cut = [" feat. ", " feat ", " ft. ", " ft ", " x ", " × "]
        .iter()
        .filter_map(|part| lower.find(part))
        .min()
        .unwrap_or(clean.len());
    let clean = &clean[..cut];
    let clean = clean
        .trim()
        .trim_end_matches(['-', '–', '—', '|'])
        .trim_end();
    let clean = clean
        .rsplit_once(' ')
        .filter(|(head, tail)| !head.is_empty() && year(tail))
        .map_or(clean, |(head, _)| {
            head.trim_end_matches([' ', '-', '–', '—'])
        });
    clean.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Candidate {
    title: String,
    artist: String,
}

fn candidates(key: &Track, browser: bool) -> Vec<Candidate> {
    if !browser {
        return vec![Candidate {
            title: key.title.clone(),
            artist: key.artist.clone(),
        }];
    }
    let raw = key.title.split(['|', '｜']).next().unwrap_or_default();
    let title = clean_part(raw);
    let artist = clean_part(&key.artist);
    for separator in [" - ", " – ", " — ", " − "] {
        let Some((left, right)) = raw.split_once(separator) else {
            continue;
        };
        let a = clean_part(left);
        let b = clean_part(right);
        if a.is_empty() || b.is_empty() || normal(&a) == normal(&b) || year(&b) {
            continue;
        }
        let lhs_artist = !artist.is_empty() && normal(&a) == normal(&artist);
        let rhs_artist = !artist.is_empty() && normal(&b) == normal(&artist);
        let lhs_title = !lhs_artist && (rhs_artist || a != left.trim() && b == right.trim());
        let artist_first = Candidate {
            title: b.clone(),
            artist: a.clone(),
        };
        let title_first = Candidate {
            title: a,
            artist: b,
        };
        return if lhs_title {
            vec![title_first, artist_first]
        } else {
            vec![artist_first, title_first]
        };
    }
    vec![Candidate { title, artist }]
}

fn match_distance(result: &Match, duration: u64) -> Option<f64> {
    if duration == 0 {
        return Some(0.0);
    }
    let distance = (result.duration? - duration as f64).abs();
    (distance <= 10.0).then_some(distance)
}

fn best_lines(
    results: Vec<Match>,
    candidates: &[Candidate],
    duration: u64,
    trust_artist: bool,
) -> Vec<Line> {
    let keys: Vec<_> = candidates
        .iter()
        .map(|c| (normal(&c.title), normal(&c.artist)))
        .collect();
    let mut matches = results
        .into_iter()
        .filter_map(|result| {
            let title = normal(&result.track_name);
            let artist = normal(&result.artist_name);
            let distance = match_distance(&result, duration)?;
            let (index, exact_artist) =
                keys.iter().enumerate().find_map(|(i, (name, performer))| {
                    let exact = !artist.is_empty() && &artist == performer;
                    let fallback = !trust_artist && duration != 0;
                    (!name.is_empty() && &title == name && (exact || fallback))
                        .then_some((i, exact))
                })?;
            let lines = synced(result);
            lines.iter().any(|line| !line.text.is_empty()).then_some((
                !exact_artist,
                index,
                distance,
                artist,
                lines,
            ))
        })
        .collect::<Vec<_>>();
    matches.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(a.2.total_cmp(&b.2)));
    let Some((inferred, _, distance, artist, _)) = matches.first() else {
        return Vec::new();
    };
    // A channel name is not reliable as an artist. If title and length alone leave
    // multiple artists at the best distance, there is no unambiguous result.
    if *inferred
        && matches
            .iter()
            .skip(1)
            .any(|m| m.2 <= *distance + 1.0 && m.3 != *artist)
    {
        return Vec::new();
    }
    matches.remove(0).4
}

async fn fetch(
    client: &reqwest::Client,
    key: &Track,
    browser: bool,
    can_request: impl Fn() -> bool,
) -> Option<Vec<Line>> {
    let candidates = candidates(key, browser);
    let first = candidates.first().filter(|c| !c.title.is_empty())?;
    for candidate in candidates.iter().take(2).filter(|c| !c.artist.is_empty()) {
        if !can_request() {
            return None;
        }
        let mut request = client.get("https://lrclib.net/api/get").query(&[
            ("track_name", &candidate.title),
            ("artist_name", &candidate.artist),
        ]);
        if !browser && !key.album.is_empty() {
            request = request.query(&[("album_name", &key.album)]);
        }
        if key.duration != 0 {
            request = request.query(&[("duration", key.duration)]);
        }
        if let Ok(response) = request.send().await {
            if response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
                return None;
            }
            if let Ok(response) = response.error_for_status() {
                if let Ok(result) = response.json::<Match>().await {
                    let lines = best_lines(
                        vec![result],
                        std::slice::from_ref(candidate),
                        key.duration,
                        true,
                    );
                    if !lines.is_empty() {
                        return Some(lines);
                    }
                }
            }
        }
    }
    if !can_request() {
        return None;
    }
    let query = if !browser || candidates.len() > 1 {
        format!("{} {}", first.title, first.artist)
    } else {
        first.title.clone()
    };
    let results = client
        .get("https://lrclib.net/api/search")
        .query(&[("q", query.trim())])
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .json::<Vec<Match>>()
        .await
        .ok()?;
    Some(best_lines(
        results,
        &candidates,
        key.duration,
        !browser || candidates.len() > 1,
    ))
}

#[tauri::command]
pub async fn lyrics_get(
    state: State<'_, AppState>,
    service: State<'_, Lyrics>,
    title: String,
    artist: String,
    album: String,
    duration_ms: Option<u64>,
) -> Result<Vec<Line>, String> {
    let enabled = || state.settings.read().is_ok_and(|s| s.media.lyrics);
    if !enabled() {
        return Ok(Vec::new());
    }
    let allowed = || {
        state.media.read().is_ok_and(|media| {
            media.as_ref().is_some_and(|m| {
                m.title == title
                    && m.artist == artist
                    && m.album == album
                    && m.duration_ms == duration_ms
            })
        })
    };
    if !allowed() {
        return Ok(Vec::new());
    }
    let key = Track {
        title: title.trim().to_owned(),
        artist: artist.trim().to_owned(),
        album: album.trim().to_owned(),
        duration: duration_ms.unwrap_or_default().saturating_add(500) / 1000,
    };
    if key.title.is_empty() {
        return Ok(Vec::new());
    }
    let mut lock = service.cache.lock().await;
    if !enabled() || !allowed() {
        return Ok(Vec::new());
    }
    let cache = lock.get_or_insert_with(|| {
        fs::read(&service.file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Cache>(&bytes).ok())
            .map(|mut cache| {
                if cache.0.len() > CAPACITY {
                    cache.0.drain(..cache.0.len() - CAPACITY);
                }
                cache
            })
            .unwrap_or_default()
    });
    if let Some(lines) = cache.get(&key) {
        service.save(cache);
        return Ok(lines);
    }
    let source = || {
        state.media.read().ok().and_then(|media| {
            media
                .as_ref()
                .filter(|m| m.status == "playing")
                .map(|m| m.source_kind)
        })
    };
    let Some(kind) = source() else {
        return Ok(Vec::new());
    };
    let browser = matches!(
        kind,
        SourceKind::Browser | SourceKind::Youtube | SourceKind::YoutubeMusic
    );
    if key.artist.is_empty() && !browser {
        return Ok(Vec::new());
    }
    let Some(client) = service.client.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(concat!("DropPanels/", env!("CARGO_PKG_VERSION")))
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build()
            .ok()
    }) else {
        return Ok(Vec::new());
    };
    let can_request = || enabled() && allowed() && source() == Some(kind);
    if let Some(lines) = fetch(client, &key, browser, can_request).await {
        if can_request() {
            cache.insert(key, lines.clone());
            service.save(cache);
            return Ok(lines);
        }
    }
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_multiple_times_offset_and_instrumental_break() {
        assert_eq!(parse("[ar:Artist]\n[ offset ]\n[offset:-250]\n[00:01.5][00:03.025] Lagu\n[00:02.00]\n\n[00:00.15] Mulai"),
            [(0, "Mulai"), (1250, "Lagu"), (1750, ""), (2775, "Lagu")]
                .map(|(at_ms, text)| Line { at_ms, text: text.into() }));
    }

    #[test]
    fn cache_retains_recent_hits_and_evicts_oldest() {
        let key = |index: usize| Track {
            title: index.to_string(),
            artist: "uji".into(),
            album: String::new(),
            duration: 90,
        };
        let mut cache = Cache::default();
        for i in 0..CAPACITY {
            cache.insert(key(i), Vec::new());
        }
        assert_eq!(cache.get(&key(0)), Some(Vec::new()));
        cache.insert(key(CAPACITY), Vec::new());
        assert_eq!(cache.0.len(), CAPACITY);
        assert!(cache.get(&key(0)).is_some() && cache.get(&key(1)).is_none());
    }

    #[test]
    fn cleans_ten_browser_titles() {
        let cases = [
            ("Treat You Better x Treat You Better (overlapped and Tiktok version) - Shawn Mendes", "Diana", "Treat You Better", "Shawn Mendes"),
            ("Adele - Hello (Official Video)", "AdeleVEVO", "Hello", "Adele"),
            ("Bad Habits [Lyrics] — Ed Sheeran", "Lyrics Channel", "Bad Habits", "Ed Sheeran"),
            ("Coldplay – Yellow | HD 2020", "ColdplayOfficial", "Yellow", "Coldplay"),
            ("Beyoncé - Halo (feat. Example)", "VEVO", "Halo", "Beyoncé"),
            ("Lose Yourself ft. Guest - Eminem", "Eminem", "Lose Yourself", "Eminem"),
            ("🎵 Sia - Chandelier\u{fe0e} (2014)", "Uploader", "Chandelier", "Sia"),
            ("Daft Punk - Get Lucky 2013", "Various", "Get Lucky", "Daft Punk"),
            ("Taylor Swift - Love Story × Enchanted [Official Audio]", "Mashups", "Love Story", "Taylor Swift"),
            ("Earth, Wind & Fire - September 【MV】", "Channel", "September", "Earth, Wind & Fire"),
        ];
        for (raw, channel, title, artist) in cases {
            let key = Track {
                title: raw.into(),
                artist: channel.into(),
                album: String::new(),
                duration: 0,
            };
            let options = candidates(&key, true);
            assert_eq!(options.len(), 2, "{raw}");
            assert_eq!(
                options[0],
                Candidate {
                    title: title.into(),
                    artist: artist.into()
                },
                "{raw}"
            );
        }
        assert_eq!(clean_part("1999"), "1999");
        assert_eq!(clean_part("Song (Part II)"), "Song (Part II)");
    }

    #[test]
    fn matches_accents_and_duration_without_ambiguity() {
        let hit = |artist: &str, duration| Match {
            track_name: "Deja-vu".into(),
            artist_name: artist.into(),
            duration,
            synced_lyrics: Some("[00:01.00] Baris".into()),
        };
        let key = [Candidate {
            title: "Déjà Vu".into(),
            artist: "Beyoncé".into(),
        }];
        assert_eq!(
            best_lines(vec![hit("BEYONCE", Some(110.0))], &key, 100, true).len(),
            1
        );
        assert!(best_lines(vec![hit("BEYONCE", Some(110.1))], &key, 100, true).is_empty());
        assert!(best_lines(vec![hit("BEYONCE", None)], &key, 100, true).is_empty());
        assert!(best_lines(
            vec![hit("Cover", Some(99.0)), hit("Other", Some(100.0))],
            &key,
            100,
            false
        )
        .is_empty());
        assert_eq!(
            best_lines(vec![hit("BEYONCE", Some(100.0))], &key, 0, true).len(),
            1
        );
    }
}
