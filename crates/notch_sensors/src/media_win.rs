// [Diubah oleh Gemini - 2026-12-09] Sensor & Kontrol Media Windows via WinRT GSMTC + Dekode Sampul Album Nyata (BGRA8 Premultiplied)

use crate::{MediaCommand, MediaSnapshot};
use notch_core::dock::BgraBitmap;
use std::sync::Arc;
use windows::Graphics::Imaging::{
    BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode,
    ExifOrientationMode,
};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};

#[derive(Default)]
pub struct MediaMonitor {
    manager: Option<GlobalSystemMediaTransportControlsSessionManager>,
    last_art_key: String,
    cached_art: Option<Arc<BgraBitmap>>,
}

impl MediaMonitor {
    fn ensure_manager(&mut self) -> Option<&GlobalSystemMediaTransportControlsSessionManager> {
        if self.manager.is_none() {
            let op = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().ok()?;
            self.manager = op.join().ok();
        }
        self.manager.as_ref()
    }

    fn pick_session(&mut self) -> Option<GlobalSystemMediaTransportControlsSession> {
        let mgr = self.ensure_manager()?;
        if let Ok(sessions) = mgr.GetSessions() {
            let count = sessions.Size().unwrap_or(0);
            for i in 0..count {
                if let Ok(sess) = sessions.GetAt(i) {
                    if let Ok(info) = sess.GetPlaybackInfo() {
                        if info.PlaybackStatus().ok()
                            == Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
                        {
                            return Some(sess);
                        }
                    }
                }
            }
        }
        mgr.GetCurrentSession().ok()
    }

    pub fn sample(&mut self) -> MediaSnapshot {
        let Some(sess) = self.pick_session() else {
            return MediaSnapshot::default();
        };

        let playing = sess
            .GetPlaybackInfo()
            .ok()
            .and_then(|i| i.PlaybackStatus().ok())
            .map(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
            .unwrap_or(false);

        let props_opt = sess
            .TryGetMediaPropertiesAsync()
            .ok()
            .and_then(|op| op.join().ok());

        let (title, artist) = props_opt
            .as_ref()
            .map(|props| {
                let t = props.Title().map(|s| s.to_string_lossy()).unwrap_or_default();
                let a = props.Artist().map(|s| s.to_string_lossy()).unwrap_or_default();
                (t, a)
            })
            .unwrap_or_default();

        if title.trim().is_empty() && artist.trim().is_empty() {
            return MediaSnapshot::default();
        }

        // Dekode sampul album nyata hanya sekali per pergantian judul+artis (0 beban ulang saat idle)
        let art_key = format!("{title}|{artist}");
        if art_key != self.last_art_key {
            self.last_art_key = art_key;
            self.cached_art = props_opt
                .as_ref()
                .and_then(decode_gsmtc_thumbnail)
                .map(Arc::new);
        }

        let (position_ms, duration_ms) = sess
            .GetTimelineProperties()
            .ok()
            .map(|tl| {
                let pos = tl.Position().map(|d| (d.Duration.max(0) / 10_000) as u64).unwrap_or(0);
                let end = tl.EndTime().map(|d| (d.Duration.max(0) / 10_000) as u64).unwrap_or(0);
                (pos.min(end), end)
            })
            .unwrap_or((0, 0));

        let app_id = sess
            .SourceAppUserModelId()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();
        let source_name = prettify_media_source(&app_id);

        MediaSnapshot {
            active: true,
            playing,
            title,
            artist: if artist.trim().is_empty() {
                source_name.clone()
            } else {
                artist
            },
            source_name,
            position_ms,
            duration_ms,
            artwork: self.cached_art.clone(),
        }
    }

    pub fn control(&mut self, cmd: MediaCommand) -> bool {
        let Some(sess) = self.pick_session() else {
            return false;
        };
        let op = match cmd {
            MediaCommand::TogglePlayPause => sess.TryTogglePlayPauseAsync(),
            MediaCommand::Next => sess.TrySkipNextAsync(),
            MediaCommand::Previous => sess.TrySkipPreviousAsync(),
        };
        op.ok().and_then(|o| o.join().ok()).unwrap_or(false)
    }
}

fn decode_gsmtc_thumbnail(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Option<BgraBitmap> {
    let thumb_ref = props.Thumbnail().ok()?;
    let stream = thumb_ref.OpenReadAsync().ok()?.join().ok()?;
    let decoder = BitmapDecoder::CreateAsync(&stream).ok()?.join().ok()?;
    let target_sz = 128u32;
    let tf = BitmapTransform::new().ok()?;
    let _ = tf.SetScaledWidth(target_sz);
    let _ = tf.SetScaledHeight(target_sz);
    let data = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &tf,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::ColorManageToSRgb,
        )
        .ok()?
        .join()
        .ok()?;
    let bytes = data.DetachPixelData().ok()?;
    let pixels: Vec<u8> = bytes.to_vec();
    let bmp = BgraBitmap {
        width: target_sz,
        height: target_sz,
        pixels,
    };
    bmp.is_valid().then_some(bmp)
}

pub fn prettify_media_source(app_id: &str) -> String {
    let lower = app_id.to_ascii_lowercase();
    if lower.contains("spotify") {
        "Spotify".to_string()
    } else if lower.contains("chrome") {
        "Chrome".to_string()
    } else if lower.contains("msedge") || lower.contains("edge") {
        "Edge".to_string()
    } else if lower.contains("firefox") {
        "Firefox".to_string()
    } else if lower.contains("opera") {
        "Opera".to_string()
    } else if lower.contains("vlc") {
        "VLC".to_string()
    } else {
        let tail = app_id.rsplit(['\\', '!']).next().unwrap_or(app_id);
        let clean = tail.strip_suffix(".exe").unwrap_or(tail);
        if clean.is_empty() {
            "Media".to_string()
        } else {
            clean.to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prettifies_common_media_aumids() {
        assert_eq!(prettify_media_source("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "Spotify");
        assert_eq!(prettify_media_source("Chrome"), "Chrome");
        assert_eq!(prettify_media_source("MSEdge"), "Edge");
    }
}
