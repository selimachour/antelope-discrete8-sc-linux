use d8_engine::{MeterLevel, MeterSnapshot, Output};
use eframe::egui::{self, Color32, Response, Sense, Ui, Widget, vec2};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub const STALE_AFTER: Duration = Duration::from_millis(500);
/// One latest reading, shared with the USB thread. A slow renderer cannot queue
/// old meter frames. Freshness is measured when USB is read, not when drawn.
#[derive(Clone, Default)]
pub struct MeterFeed(Arc<Mutex<Option<(MeterSnapshot, Instant)>>>);
impl MeterFeed {
    pub fn publish(&self, snapshot: MeterSnapshot, now: Instant) {
        *self.0.lock().expect("meter feed") = Some((snapshot, now));
    }
    pub fn clear(&self) {
        *self.0.lock().expect("meter feed") = None;
    }
    pub fn reading(&self, now: Instant) -> Option<(MeterSnapshot, Duration)> {
        let guard = self.0.lock().expect("meter feed");
        let (snapshot, received) = guard.as_ref()?;
        let age = now.saturating_duration_since(*received);
        (age < STALE_AFTER).then(|| (*snapshot, STALE_AFTER - age))
    }
    #[cfg(test)]
    pub fn current(&self, now: Instant) -> Option<MeterSnapshot> {
        self.reading(now).map(|(snapshot, _)| snapshot)
    }
}

/// Both output views share the same mapping and unavailable/freshness semantics.
pub fn output_levels(output: Output, meters: Option<&MeterSnapshot>) -> [Option<MeterLevel>; 2] {
    if output == Output::Monitor1 {
        meters.map_or([None; 2], |snapshot| snapshot.monitor1.map(Some))
    } else {
        [None; 2]
    }
}

// Display thresholds only: no invented device ballistics, peak hold or clipping.
const THRESHOLDS: [i16; 14] = [
    0, -3, -6, -9, -12, -18, -24, -30, -36, -42, -48, -54, -60, -72,
];
fn lit(level: Option<MeterLevel>, threshold: i16) -> bool {
    level
        .and_then(MeterLevel::dbfs)
        .is_some_and(|db| db >= threshold)
}
pub struct LevelMeter<'a> {
    pub height: f32,
    pub width: f32,
    pub level: Option<MeterLevel>,
    pub label: &'a str,
}
impl Widget for LevelMeter<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) =
            ui.allocate_exact_size(vec2(self.width, self.height), Sense::hover());
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let clip = egui::Rect::from_min_size(rect.min, vec2(self.width, 5.0));
            painter.rect_filled(clip, 1, Color32::from_rgb(58, 22, 27));
            let step = (rect.height() - 11.0) / THRESHOLDS.len() as f32;
            for (index, threshold) in THRESHOLDS.into_iter().enumerate() {
                let active = lit(self.level, threshold);
                let color = match (index, active) {
                    (0..=1, true) => Color32::from_rgb(235, 65, 64),
                    (2..=4, true) => Color32::from_rgb(230, 188, 48),
                    (_, true) => Color32::from_rgb(47, 191, 104),
                    (0..=1, false) => Color32::from_rgb(52, 21, 24),
                    (2..=4, false) => Color32::from_rgb(49, 43, 19),
                    (_, false) => Color32::from_rgb(17, 41, 29),
                };
                let led = egui::Rect::from_min_size(
                    rect.min + vec2(0.0, 11.0 + index as f32 * step),
                    vec2(self.width, (step - 2.0).max(1.0)),
                );
                painter.rect_filled(led, 1, color);
            }
        }
        let reading = match self.level {
            Some(level) if level.at_floor() => "Floor / silence (raw 96)".into(),
            Some(level) => match level.dbfs() {
                Some(db) => format!("≈ {db} dBFS (raw {})", level.raw()),
                None => format!("Unknown meter code {}", level.raw()),
            },
            None => "Unavailable / no fresh meter data".into(),
        };
        response.on_hover_text(format!(
            "{}\n{reading}\nScale −72…0 dBFS · clip flag not decoded",
            self.label
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn latest_reading_replaces_old_frames_expires_and_clears_on_disconnect() {
        let feed = MeterFeed::default();
        let now = Instant::now();
        assert!(feed.current(now).is_none());
        feed.publish(MeterSnapshot::SILENT, now);
        let mut signal = MeterSnapshot::SILENT;
        signal.inputs[31] = MeterLevel::from_raw(6);
        feed.publish(signal, now + Duration::from_millis(8));
        assert_eq!(feed.current(now + Duration::from_millis(9)), Some(signal));
        assert_eq!(
            feed.reading(now + Duration::from_millis(507)).unwrap().1,
            Duration::from_millis(1)
        );
        assert!(feed.current(now + Duration::from_millis(508)).is_none());
        feed.publish(signal, now);
        feed.clear();
        assert!(feed.current(now).is_none());
    }
    #[test]
    fn floor_unknown_and_missing_are_dark_full_scale_is_not_a_clip_flag() {
        for level in [
            None,
            Some(MeterLevel::FLOOR),
            Some(MeterLevel::from_raw(255)),
        ] {
            assert!(
                THRESHOLDS
                    .into_iter()
                    .all(|threshold| !lit(level, threshold))
            );
        }
        assert!(
            THRESHOLDS
                .into_iter()
                .all(|threshold| lit(Some(MeterLevel::from_raw(0)), threshold))
        );
        assert!(!lit(Some(MeterLevel::from_raw(6)), -3));
        assert!(lit(Some(MeterLevel::from_raw(6)), -6));
    }
}
