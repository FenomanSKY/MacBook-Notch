//! [Claude 2026-11-30] Zona drop sementara untuk garis idle.
//!
//! Bug user: file yang diseret ke garis tidak terdeteksi. Windows mengirim DragEnter/DragOver (OLE) hanya ke jendela
//! yang region-nya ada di bawah kursor, sedangkan region garis idle sengaja tipis (8 px CSS) supaya tab browser di
//! bawahnya tetap bisa diklik. Solusi: selama tombol mouse ditahan dan tekanan DIMULAI di luar zona (artinya
//! menyeret sesuatu dari tempat lain), region diperluas menjadi zona drop; saat tombol dilepas, region kembali tipis.
//! Klik biasa di bawah garis tidak terpengaruh karena tekanannya dimulai di dalam zona.

use crate::state::{IslandAnchor, IslandShape, WINDOW_HEIGHT, WINDOW_WIDTH};

// Ukuran logis harus cocok dengan dropZone() di src/shape.ts.
const DROP_LENGTH: f64 = 224.0;
const DROP_DEPTH: f64 = 44.0;
const CORNER_DROP: f64 = 120.0;

pub fn drop_zone_for(shape: IslandShape) -> Option<IslandShape> {
    if shape.notch_shoulder.is_some() { return None; }
    if [shape.x, shape.y, shape.w, shape.h].iter().any(|v| !v.is_finite())
        || shape.w <= 0.0 || shape.h <= 0.0
    {
        return None;
    }
    use IslandAnchor::*;
    let anchor = shape.anchor.unwrap_or_default();
    let (x, y, w, h) = match anchor {
        Top if shape.h <= 50.0 => (
            (shape.x + (shape.w - DROP_LENGTH) / 2.0).clamp(0.0, WINDOW_WIDTH - DROP_LENGTH),
            0.0, DROP_LENGTH, DROP_DEPTH,
        ),
        Left | Right if shape.w <= 8.0 => (
            if anchor == Left { 0.0 } else { WINDOW_WIDTH - DROP_DEPTH },
            (shape.y + (shape.h - DROP_LENGTH) / 2.0).clamp(0.0, WINDOW_HEIGHT - DROP_LENGTH),
            DROP_DEPTH, DROP_LENGTH,
        ),
        TopLeft | TopRight | BottomLeft | BottomRight if shape.ring.is_some() => (
            if matches!(anchor, TopRight | BottomRight) { WINDOW_WIDTH - CORNER_DROP } else { 0.0 },
            if matches!(anchor, BottomLeft | BottomRight) { WINDOW_HEIGHT - CORNER_DROP } else { 0.0 },
            CORNER_DROP, CORNER_DROP,
        ),
        _ => return None,
    };
    Some(IslandShape { x, y, w, h, radius: 0.0, pad: Some(0.0), bowl: None, anchor: None, ring: None, status: None, notch_shoulder: None })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneAction {
    /// Pasang (atau pertahankan) region zona drop.
    Expand,
    /// Kembalikan region bentuk terakhir dari UI.
    Restore,
    /// Tidak ada yang perlu dilakukan.
    Idle,
}

/// Pelacak status tombol mouse untuk zona drop.
#[derive(Debug, Default)]
pub struct DragZoneTracker {
    pressed: bool,
    press_inside: bool,
    active: bool,
}

impl DragZoneTracker {
    /// `held`: tombol mouse (kiri/kanan) sedang ditahan. `cursor`: posisi layar fisik.
    /// `zone`: kotak layar fisik zona drop, `None` bila panel terbuka.
    pub fn tick(&mut self, held: bool, cursor: (i32, i32), zone: Option<Rect>) -> ZoneAction {
        if !held {
            let was_active = self.active;
            *self = Self::default();
            return if was_active {
                ZoneAction::Restore
            } else {
                ZoneAction::Idle
            };
        }
        if !self.pressed {
            self.pressed = true;
            self.press_inside = zone.is_some_and(|z| z.contains(cursor.0, cursor.1));
        }
        if self.press_inside || zone.is_none() {
            return ZoneAction::Idle;
        }
        self.active = true;
        ZoneAction::Expand
    }

    pub fn active(&self) -> bool {
        self.active
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(x: f64) -> IslandShape {
        IslandShape {
            x,
            y: 0.0,
            w: 220.0,
            h: 8.0,
            radius: 0.0,
            pad: Some(0.0),
            bowl: None,
            anchor: None,
            ring: None,
            status: None,
            notch_shoulder: None,
        }
    }
    const ZONE: Rect = Rect {
        left: 400,
        top: 0,
        right: 736,
        bottom: 66,
    };

    #[test]
    fn zone_is_centered_on_the_line_and_matches_ui_thresholds() {
        let zone = drop_zone_for(line(270.0)).unwrap();
        assert_eq!(
            (zone.x, zone.y, zone.w, zone.h, zone.pad),
            (268.0, 0.0, 224.0, 44.0, Some(0.0))
        );
        // Posisi kiri: tetap di dalam jendela.
        let left = drop_zone_for(line(12.0)).unwrap();
        assert_eq!(left.x, 10.0);
        let edge = drop_zone_for(line(0.0)).unwrap();
        assert_eq!(edge.x, 0.0);
    }

    #[test]
    fn all_drop_zones_match_browser_fixture() {
        use crate::settings::{IdleStyle, IslandPosition};
        let fixtures: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../../ui-v8/drop-zones.json")).unwrap();
        assert_eq!(fixtures.len(), 9);
        for fixture in fixtures {
            let position = serde_json::from_value::<IslandPosition>(fixture["position"].clone()).unwrap();
            let mut idle = IslandShape::initial(IdleStyle::Glowline, position);
            match position {
                IslandPosition::TopLeft => idle.x = 12.0,
                IslandPosition::TopRight => idle.x = WINDOW_WIDTH - idle.w - 12.0,
                _ => {}
            }
            let zone = drop_zone_for(idle).unwrap();
            assert_eq!(serde_json::json!([zone.x as i32, zone.y as i32]), fixture["origin"]);
            assert_eq!(serde_json::json!([zone.w as i32, zone.h as i32]), fixture["size"]);
            assert_eq!(zone.pad, Some(0.0));
            if idle.anchor.is_some() {
                let hover = IslandShape { w: 228.0, h: 300.0, ring: None, bowl: Some(true), ..idle };
                assert!(drop_zone_for(hover).is_none(), "{position:?}");
            }
        }
    }

    #[test]
    fn no_zone_while_a_panel_is_open() {
        let hover = IslandShape {
            x: 160.0,
            y: 0.0,
            w: 440.0,
            h: 136.0,
            radius: 0.0,
            pad: None,
            bowl: None,
            anchor: None,
            ring: None,
            status: None,
            notch_shoulder: None,
        };
        assert_eq!(drop_zone_for(hover), None);
    }

    #[test]
    fn drag_started_elsewhere_expands_then_restores_on_release() {
        let mut t = DragZoneTracker::default();
        assert_eq!(t.tick(false, (900, 600), Some(ZONE)), ZoneAction::Idle);
        assert_eq!(t.tick(true, (900, 600), Some(ZONE)), ZoneAction::Expand); // mulai di Explorer
        assert!(t.active());
        assert_eq!(t.tick(true, (560, 20), Some(ZONE)), ZoneAction::Expand); // tetap selama ditahan
        assert_eq!(t.tick(false, (560, 20), Some(ZONE)), ZoneAction::Restore); // dilepas
        assert!(!t.active());
        assert_eq!(t.tick(false, (560, 20), Some(ZONE)), ZoneAction::Idle);
    }

    #[test]
    fn click_under_the_line_never_expands() {
        // Klik tab browser tepat di bawah garis: tekanan dimulai di dalam zona.
        let mut t = DragZoneTracker::default();
        assert_eq!(t.tick(true, (560, 30), Some(ZONE)), ZoneAction::Idle);
        assert_eq!(t.tick(true, (900, 300), Some(ZONE)), ZoneAction::Idle); // menyeret tab keluar zona
        assert_eq!(t.tick(true, (560, 30), Some(ZONE)), ZoneAction::Idle);
        assert_eq!(t.tick(false, (560, 30), Some(ZONE)), ZoneAction::Idle);
        assert!(!t.active());
    }

    #[test]
    fn panel_open_during_drag_waits_and_restores_on_release() {
        let mut t = DragZoneTracker::default();
        assert_eq!(t.tick(true, (900, 600), Some(ZONE)), ZoneAction::Expand);
        // UI mengubah pulau menjadi tampilan "drop" (panel): region UI yang berlaku.
        assert_eq!(t.tick(true, (560, 30), None), ZoneAction::Idle);
        assert!(t.active());
        assert_eq!(t.tick(false, (560, 30), None), ZoneAction::Restore);
    }

    #[test]
    fn press_while_panel_open_then_closes_still_counts_as_outside() {
        let mut t = DragZoneTracker::default();
        assert_eq!(t.tick(true, (560, 100), None), ZoneAction::Idle);
        assert_eq!(t.tick(true, (900, 600), Some(ZONE)), ZoneAction::Expand);
        assert_eq!(t.tick(false, (900, 600), Some(ZONE)), ZoneAction::Restore);
    }
}
