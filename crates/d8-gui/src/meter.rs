use d8_engine::{MeterLevel, MeterSnapshot, MixerSlot, Output, RoutingLayout, SourceGroup};
use eframe::egui::{self, Color32, Response, Sense, Ui, Widget, vec2};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub const PREAMP_CLIP_START: usize = 40;
pub const CLIP_COUNT: usize = PREAMP_CLIP_START + 8;
pub const STALE_AFTER: Duration = Duration::from_millis(500);
/// One latest reading, shared with the USB thread. A slow renderer cannot queue
/// old meter frames. Freshness is measured when USB is read, not when drawn.
#[derive(Clone, Default)]
pub struct MeterFeed(Arc<Mutex<FeedState>>);
struct FeedState {
    reading: Option<(MeterSnapshot, Instant)>,
    clips: [u64; CLIP_COUNT],
    excluded_inputs: Option<[bool; 32]>,
    pending_inputs: [u64; 32],
}
impl Default for FeedState {
    fn default() -> Self {
        Self {
            reading: None,
            clips: [0; CLIP_COUNT],
            excluded_inputs: Some([false; 32]),
            pending_inputs: [0; 32],
        }
    }
}
impl MeterFeed {
    pub fn begin_routing_sync(&self) {
        let mut state = self.0.lock().expect("meter feed");
        state.excluded_inputs = None;
        state.pending_inputs.fill(0);
    }
    pub fn set_routing(&self, layout: RoutingLayout) {
        let excluded: [bool; 32] = std::array::from_fn(|i| {
            layout
                .get(MixerSlot::new(i as u8 + 1).expect("slot"))
                .is_ok_and(|s| s.group() == SourceGroup::Oscillator)
        });
        let mut state = self.0.lock().expect("meter feed");
        for (index, &excluded) in excluded.iter().enumerate() {
            if excluded {
                state.clips[index] = 0;
            } else {
                state.clips[index] = state.clips[index].saturating_add(state.pending_inputs[index]);
            }
            state.pending_inputs[index] = 0;
        }
        state.excluded_inputs = Some(excluded);
    }

    pub fn publish(&self, snapshot: MeterSnapshot, now: Instant) {
        let mut state = self.0.lock().expect("meter feed");
        for (index, level) in snapshot
            .inputs
            .into_iter()
            .chain(Output::ALL.into_iter().flat_map(|o| snapshot.output(o)))
            .chain(snapshot.preamps)
            .enumerate()
        {
            if index < 32 {
                match state.excluded_inputs {
                    Some(excluded) if excluded[index] => {
                        state.clips[index] = 0;
                        continue;
                    }
                    None => {
                        if level.dbfs() == Some(0) {
                            state.pending_inputs[index] =
                                state.pending_inputs[index].saturating_add(1);
                        }
                        continue;
                    }
                    _ => {}
                }
            }
            if level.dbfs() == Some(0) {
                state.clips[index] = state.clips[index].saturating_add(1);
            }
        }
        state.reading = Some((snapshot, now));
    }
    pub fn clear(&self) {
        self.0.lock().expect("meter feed").reading = None;
    }
    pub fn reading(&self, now: Instant) -> Option<(MeterSnapshot, Duration)> {
        let guard = self.0.lock().expect("meter feed");
        let (snapshot, received) = guard.reading.as_ref()?;
        let age = now.saturating_duration_since(*received);
        (age < STALE_AFTER).then(|| (*snapshot, STALE_AFTER - age))
    }
    pub fn clips(&self) -> [u64; CLIP_COUNT] {
        self.0.lock().expect("meter feed").clips
    }
    pub fn reset_clips(&self, target: Option<usize>) {
        let mut state = self.0.lock().expect("meter feed");
        if let Some(target) = target {
            state.clips[target] = 0;
            if target < 32 {
                state.pending_inputs[target] = 0;
            }
        } else {
            state.clips.fill(0);
            state.pending_inputs.fill(0);
        }
    }
    pub fn reset_stereo_clips(&self, target: usize) {
        let base = 32 + (target - 32) / 2 * 2;
        let mut state = self.0.lock().expect("meter feed");
        state.clips[base..base + 2].fill(0);
    }
    pub fn install(&self, context: &egui::Context) {
        context.data_mut(|data| data.insert_temp(egui::Id::new("meter-feed"), self.clone()));
    }
    #[cfg(test)]
    pub fn current(&self, now: Instant) -> Option<MeterSnapshot> {
        self.reading(now).map(|(snapshot, _)| snapshot)
    }
}

/// Both output views share the same mapping and unavailable/freshness semantics.
pub fn output_levels(output: Output, meters: Option<&MeterSnapshot>) -> [Option<MeterLevel>; 2] {
    meters.map_or([None; 2], |snapshot| snapshot.output(output).map(Some))
}

// Display thresholds. Full-scale observations are latched; hardware clip flags remain unknown.
const THRESHOLDS: [i16; 14] = [
    0, -3, -6, -9, -12, -18, -24, -30, -36, -42, -48, -54, -60, -72,
];
// Approximate visual interpolation between the observed preamp bar anchors:
// -60 first segment, -32 quarter, -20 half, -10 three quarters, -1 full.
const PREAMP_THRESHOLDS: [i16; 16] = [
    -1, -3, -5, -7, -10, -12, -15, -18, -20, -23, -26, -29, -32, -41, -50, -60,
];
fn quiet_preamp_pixel(level: Option<MeterLevel>) -> bool {
    level.is_some_and(|level| (61..=95).contains(&level.raw()))
}
fn lit(level: Option<MeterLevel>, threshold: i16) -> bool {
    level
        .and_then(MeterLevel::dbfs)
        .is_some_and(|db| db >= threshold)
}
pub struct LevelMeter<'a> {
    pub height: f32,
    pub width: f32,
    pub level: Option<MeterLevel>,
    pub clip_target: Option<usize>,
    pub label: &'a str,
}
impl Widget for LevelMeter<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let physical = self
            .clip_target
            .is_some_and(|target| target >= PREAMP_CLIP_START);
        let cutoff = ui
            .ctx()
            .data(|data| data.get_temp::<u8>(egui::Id::new("preamp-meter-threshold")))
            .unwrap_or(crate::preferences::DEFAULT_PREAMP_THRESHOLD);
        let visible_level = if physical {
            self.level.filter(|level| level.raw() <= cutoff)
        } else {
            self.level
        };
        let thresholds: &[i16] = if physical {
            &PREAMP_THRESHOLDS
        } else {
            &THRESHOLDS
        };
        let (rect, response) =
            ui.allocate_exact_size(vec2(self.width, self.height), Sense::click());
        let feed = ui
            .ctx()
            .data(|data| data.get_temp::<MeterFeed>(egui::Id::new("meter-feed")));
        let clipped = self
            .clip_target
            .zip(feed.as_ref())
            .is_some_and(|(index, feed)| feed.clips()[index] > 0);
        if response.clicked()
            && let Some((index, feed)) = self.clip_target.zip(feed.as_ref())
        {
            if (32..PREAMP_CLIP_START).contains(&index) {
                feed.reset_stereo_clips(index);
            } else {
                feed.reset_clips(Some(index));
            }
            ui.ctx().request_repaint();
        }
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let clip = egui::Rect::from_min_size(rect.min, vec2(self.width, 5.0));
            painter.rect_filled(
                clip,
                1,
                if clipped {
                    Color32::from_rgb(255, 35, 45)
                } else {
                    Color32::from_rgb(58, 22, 27)
                },
            );
            let step = (rect.height() - 11.0) / thresholds.len() as f32;
            for (index, &threshold) in thresholds.iter().enumerate() {
                let active = lit(visible_level, threshold);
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
        if physical && quiet_preamp_pixel(visible_level) && ui.is_rect_visible(rect) {
            ui.painter().rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(rect.left(), rect.bottom() - 1.0),
                    vec2(self.width, 1.0),
                ),
                0,
                Color32::from_rgb(47, 191, 104),
            );
        }
        let reading = match self.level {
            Some(level) if level.at_floor() => "Floor / silence (raw 96)".into(),
            Some(level) => match level.dbfs() {
                Some(db) => format!("≈ {db} dBFS (raw {})", level.raw()),
                None => format!("Unknown meter code {}", level.raw()),
            },
            None => "Unavailable / no fresh meter data".into(),
        };
        let scale = if physical {
            format!(
                "Display threshold −{cutoff} dBFS · approximate scale · red latch: received raw 0 · click to reset"
            )
        } else {
            "Scale −72…0 dBFS · red latch: received 0 dBFS reading (hardware clip flag unknown) · click to reset".into()
        };
        response.on_hover_text(format!("{}\n{reading}\n{scale}", self.label))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_output_pairs_share_levels_and_reset_only_their_own_stereo_counts() {
        let mut unique = MeterSnapshot::SILENT;
        unique.monitor1 = [MeterLevel::from_raw(1), MeterLevel::from_raw(2)];
        unique.monitor2 = [MeterLevel::from_raw(3), MeterLevel::from_raw(4)];
        unique.headphones1 = [MeterLevel::from_raw(5), MeterLevel::from_raw(6)];
        unique.headphones2 = [MeterLevel::from_raw(7), MeterLevel::from_raw(8)];
        for output in Output::ALL {
            assert_eq!(
                output_levels(output, Some(&unique)).map(|x| x.unwrap().raw()),
                [
                    (output.index() * 2 + 1) as u8,
                    (output.index() * 2 + 2) as u8
                ]
            );
            assert_eq!(output_levels(output, None), [None; 2]);
            for side in 0..2 {
                let feed = MeterFeed::default();
                let mut signal = MeterSnapshot::SILENT;
                signal.monitor1 = [MeterLevel::from_raw(0); 2];
                signal.monitor2 = signal.monitor1;
                signal.headphones1 = signal.monitor1;
                signal.headphones2 = signal.monitor1;
                signal.inputs[3] = MeterLevel::from_raw(0);
                signal.preamps[0] = MeterLevel::from_raw(0);
                feed.publish(signal, Instant::now());
                feed.reset_stereo_clips(32 + 2 * output.index() + side);
                for index in 32..40 {
                    assert_eq!(
                        feed.clips()[index],
                        if (index - 32) / 2 == output.index() {
                            0
                        } else {
                            1
                        }
                    );
                }
                assert_eq!(feed.clips()[3], 1);
                assert_eq!(feed.clips()[PREAMP_CLIP_START], 1);
            }
        }
    }
    #[test]
    fn clicking_either_stereo_meter_resets_both_counts_and_preserves_other_channels() {
        let ctx = egui::Context::default();
        let feed = MeterFeed::default();
        feed.install(&ctx);
        for target in [32, 33] {
            let mut signal = MeterSnapshot::SILENT;
            signal.monitor1 = [MeterLevel::from_raw(0); 2];
            signal.inputs[31] = MeterLevel::from_raw(0);
            signal.preamps[0] = MeterLevel::from_raw(0);
            feed.publish(signal, Instant::now());
            feed.publish(MeterSnapshot::SILENT, Instant::now());
            let other = feed.clips()[31];
            let preamp = feed.clips()[PREAMP_CLIP_START];
            let mut rect = egui::Rect::NOTHING;
            for frame in 0..3 {
                let pos = rect.center_top() + vec2(0.0, 2.0);
                let events = if frame == 0 {
                    vec![]
                } else {
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: frame == 1,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ]
                };
                let _ = ctx.run(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            rect = ui
                                .add(LevelMeter {
                                    height: 100.0,
                                    width: 8.0,
                                    level: Some(MeterLevel::FLOOR),
                                    clip_target: Some(target),
                                    label: "stereo",
                                })
                                .rect;
                        });
                    },
                );
            }
            assert_eq!(&feed.clips()[32..34], &[0, 0]);
            assert_eq!(feed.clips()[31], other);
            assert_eq!(feed.clips()[PREAMP_CLIP_START], preamp);
        }
    }
    #[test]
    fn oscillator_routes_clear_history_and_suppress_receive_time_counts_until_rerouted() {
        let feed = MeterFeed::default();
        let mut layout = d8_engine::SimulatedTransport::default().snapshot().routing;
        feed.set_routing(layout);
        let mut snapshot = MeterSnapshot::SILENT;
        snapshot.inputs[0] = MeterLevel::from_raw(0);
        snapshot.inputs[1] = MeterLevel::from_raw(0);
        snapshot.monitor1[0] = MeterLevel::from_raw(0);
        snapshot.preamps[0] = MeterLevel::from_raw(0);
        feed.publish(snapshot, Instant::now());
        assert_eq!(&feed.clips()[..2], &[1, 1]);
        for (slot, source) in [(1, "oscillator:1"), (2, "oscillator:2")] {
            layout
                .set(MixerSlot::new(slot).unwrap(), source.parse().unwrap())
                .unwrap();
        }
        feed.set_routing(layout);
        assert_eq!(&feed.clips()[..2], &[0, 0]);
        for _ in 0..125 {
            feed.publish(snapshot, Instant::now());
        }
        assert_eq!(&feed.clips()[..2], &[0, 0]);
        assert_eq!(feed.clips()[32], 126);
        assert_eq!(feed.clips()[PREAMP_CLIP_START], 126);
        assert_eq!(feed.current(Instant::now()).unwrap().inputs[0].raw(), 0);
        layout
            .set(MixerSlot::new(1).unwrap(), "preamp:3".parse().unwrap())
            .unwrap();
        feed.set_routing(layout);
        feed.publish(snapshot, Instant::now());
        assert_eq!(&feed.clips()[..2], &[1, 0]);
    }
    #[test]
    fn synchronization_buffers_input_peaks_until_sources_are_known_and_reset_discards_pending_counts()
     {
        let feed = MeterFeed::default();
        let mut layout = d8_engine::SimulatedTransport::default().snapshot().routing;
        layout
            .set(MixerSlot::new(1).unwrap(), "oscillator:2".parse().unwrap())
            .unwrap();
        let mut snapshot = MeterSnapshot::SILENT;
        snapshot.inputs[0] = MeterLevel::from_raw(0);
        snapshot.inputs[1] = MeterLevel::from_raw(0);
        feed.begin_routing_sync();
        for _ in 0..125 {
            feed.publish(snapshot, Instant::now());
        }
        assert_eq!(&feed.clips()[..2], &[0, 0]);
        feed.set_routing(layout);
        assert_eq!(&feed.clips()[..2], &[0, 125]);
        feed.begin_routing_sync();
        feed.publish(snapshot, Instant::now());
        feed.reset_clips(None);
        feed.set_routing(layout);
        assert_eq!(feed.clips(), [0; CLIP_COUNT]);
    }
    #[test]
    fn selectable_cutoff_gates_the_entire_preamp_bar_but_not_other_meters() {
        let ctx = egui::Context::default();
        for cutoff in crate::preferences::PREAMP_THRESHOLDS {
            ctx.data_mut(|d| d.insert_temp(egui::Id::new("preamp-meter-threshold"), cutoff));
            for raw in [cutoff - 1, cutoff, cutoff + 1, 96, 255] {
                let output = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.add(LevelMeter {
                            height: 86.0,
                            width: 6.0,
                            level: Some(MeterLevel::from_raw(raw)),
                            clip_target: Some(PREAMP_CLIP_START),
                            label: "preamp",
                        });
                    });
                });
                let active=output.shapes.iter().any(|shape|matches!(&shape.shape,egui::epaint::Shape::Rect(r) if [Color32::from_rgb(47,191,104),Color32::from_rgb(235,65,64),Color32::from_rgb(230,188,48)].contains(&r.fill)));
                assert_eq!(active, raw <= cutoff, "cutoff {cutoff}, raw {raw}");
            }
        }
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("preamp-meter-threshold"), 50_u8));
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.add(LevelMeter {
                    height: 86.0,
                    width: 6.0,
                    level: Some(MeterLevel::from_raw(60)),
                    clip_target: Some(0),
                    label: "input",
                });
            });
        });
        assert!(output.shapes.iter().any(|shape|matches!(&shape.shape,egui::epaint::Shape::Rect(r) if r.fill==Color32::from_rgb(47,191,104))));
    }
    #[test]
    fn quiet_preamp_readings_render_one_pixel_while_silence_stays_dark() {
        let ctx = egui::Context::default();
        ctx.data_mut(|data| data.insert_temp(egui::Id::new("preamp-meter-threshold"), 95_u8));
        for raw in [Some(61), Some(80), Some(95), Some(96), Some(255), None] {
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.add(LevelMeter {
                        height: 86.0,
                        width: 6.0,
                        level: raw.map(MeterLevel::from_raw),
                        clip_target: Some(PREAMP_CLIP_START),
                        label: "test",
                    });
                });
            });
            let pixels: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::epaint::Shape::Rect(r) if r.fill == Color32::from_rgb(47, 191, 104) => {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .collect();
            if raw.is_some_and(|r| r < 96) {
                assert_eq!(pixels.len(), 1);
                assert_eq!(pixels[0].height(), 1.0);
            } else {
                assert!(pixels.is_empty());
            }
        }
    }
    #[test]
    fn quiet_preamp_pixel_uses_all_subfloor_data_but_hides_floor_and_unknowns() {
        for raw in 0..=255 {
            assert_eq!(
                quiet_preamp_pixel(Some(MeterLevel::from_raw(raw))),
                (61..=95).contains(&raw)
            );
        }
        assert!(!quiet_preamp_pixel(None));
    }
    #[test]
    fn preamp_bar_matches_measured_anchors_and_hides_unavailable_levels() {
        for (raw, segments) in [
            (61, 0),
            (60, 1),
            (32, 4),
            (20, 8),
            (10, 12),
            (1, 16),
            (0, 16),
            (96, 0),
            (255, 0),
        ] {
            assert_eq!(
                PREAMP_THRESHOLDS
                    .iter()
                    .filter(|&&t| lit(Some(MeterLevel::from_raw(raw)), t))
                    .count(),
                segments
            );
        }
        assert!(PREAMP_THRESHOLDS.iter().all(|&t| !lit(None, t)));
    }
    #[test]
    fn physical_preamp_zero_counts_all_incoming_frames_and_resets_independently() {
        let feed = MeterFeed::default();
        let mut snapshot = MeterSnapshot::SILENT;
        snapshot.preamps[0] = MeterLevel::from_raw(0);
        snapshot.preamps[7] = MeterLevel::from_raw(0);
        snapshot.preamps[3] = MeterLevel::from_raw(255);
        for _ in 0..125 {
            feed.publish(snapshot, Instant::now());
        }
        assert_eq!(feed.clips()[PREAMP_CLIP_START], 125);
        assert_eq!(feed.clips()[PREAMP_CLIP_START + 7], 125);
        assert_eq!(feed.clips().into_iter().sum::<u64>(), 250);
        feed.publish(MeterSnapshot::SILENT, Instant::now());
        feed.reset_clips(Some(PREAMP_CLIP_START));
        assert_eq!(feed.clips().into_iter().sum::<u64>(), 125);
        feed.reset_clips(None);
        assert_eq!(feed.clips(), [0; CLIP_COUNT]);
    }
    #[test]
    fn clip_latch_stays_red_after_silence_and_click_resets_only_that_meter() {
        let ctx = egui::Context::default();
        let feed = MeterFeed::default();
        let mut snapshot = MeterSnapshot::SILENT;
        snapshot.inputs[0] = MeterLevel::from_raw(0);
        snapshot.monitor1[0] = MeterLevel::from_raw(0);
        feed.publish(snapshot, Instant::now());
        feed.publish(MeterSnapshot::SILENT, Instant::now());
        feed.install(&ctx);
        let mut rect = egui::Rect::NOTHING;
        for frame in 0..3 {
            let pos = rect.left_top() + vec2(4.0, 2.0);
            let events = if frame == 0 {
                vec![]
            } else {
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: frame == 1,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            };
            let output = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        rect = ui
                            .add(LevelMeter {
                                height: 90.0,
                                width: 8.0,
                                level: Some(MeterLevel::FLOOR),
                                clip_target: Some(0),
                                label: "Test input",
                            })
                            .rect;
                    });
                },
            );
            if frame == 0 {
                assert!(output.shapes.iter().any(|shape| matches!(&shape.shape, egui::epaint::Shape::Rect(r) if r.fill == Color32::from_rgb(255,35,45))));
            }
        }
        assert_eq!(feed.clips()[0], 0);
        assert_eq!(feed.clips()[32], 1);
    }
    #[test]
    fn clips_count_all_received_samples_between_draws_and_reset_independently() {
        let feed = MeterFeed::default();
        let now = Instant::now();
        let mut signal = MeterSnapshot::SILENT;
        signal.inputs[0] = MeterLevel::from_raw(0);
        signal.inputs[31] = MeterLevel::from_raw(0);
        signal.monitor1[1] = MeterLevel::from_raw(0);
        for index in 0..125 {
            feed.publish(signal, now + Duration::from_millis(index * 8));
        }
        feed.publish(MeterSnapshot::SILENT, now + Duration::from_secs(1));
        assert_eq!(feed.clips()[0], 125);
        assert_eq!(feed.clips()[31], 125);
        assert_eq!(feed.clips()[33], 125);
        feed.clear();
        assert_eq!(feed.clips().into_iter().sum::<u64>(), 375);
        feed.reset_clips(Some(31));
        assert_eq!(feed.clips().into_iter().sum::<u64>(), 250);
        feed.reset_clips(None);
        assert_eq!(feed.clips(), [0; CLIP_COUNT]);
    }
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
