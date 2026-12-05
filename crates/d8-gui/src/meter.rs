use d8_engine::{MeterLevel, MeterSnapshot, MixerSlot, Output, RoutingLayout, SourceGroup};
use eframe::egui::{self, Color32, Response, Sense, Ui, Widget, vec2};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub const PREAMP_CLIP_START: usize = 40;
pub const AURA_CLIP_START: usize = PREAMP_CLIP_START + 8;
pub const CLIP_COUNT: usize = AURA_CLIP_START + 3;
pub const STALE_AFTER: Duration = Duration::from_millis(500);
/// One latest reading, shared with the USB thread. A slow renderer cannot queue
/// old meter frames. Freshness is measured when USB is read, not when drawn.
#[derive(Clone, Default)]
pub struct MeterFeed(Arc<Mutex<FeedState>>);
#[derive(Clone, Copy, Default)]
pub struct VariableStats {
    pub last: Option<u8>,
    pub minimum: u8,
    pub maximum: u8,
    pub changes: u64,
    pub changed_at: Option<Instant>,
}
#[derive(Clone, Copy)]
pub struct VariableReading {
    pub frame: Option<d8_engine::RawMeterFrame>,
    pub stats: [VariableStats; 304],
    pub expires_in: Option<Duration>,
}
fn observe_variables(state: &mut FeedState, raw: &d8_engine::RawMeterFrame, now: Instant) {
    for field in d8_engine::unknown_fields(raw.family) {
        let value = field.value(raw).unwrap();
        let stat = &mut state.variables[usize::from(raw.family == 0x83)][field.offset - 16];
        if let Some(old) = stat.last {
            stat.minimum = stat.minimum.min(value);
            stat.maximum = stat.maximum.max(value);
            if old != value {
                stat.changes = stat.changes.saturating_add(1);
                stat.changed_at = Some(now);
            }
        } else {
            stat.minimum = value;
            stat.maximum = value;
        }
        stat.last = Some(value);
    }
}
// Track every incoming transition, including offscreen candidates and brief
// excursions between UI frames. First observations merely seed the baseline.
fn observe_unknown_meters(state: &mut FeedState, raw: &d8_engine::RawMeterFrame, now: Instant) {
    let previous = if raw.family == 0x73 {
        state.raw_status
    } else {
        state.raw_afx
    };
    let Some((previous, _)) = previous else {
        return;
    };
    let numbers = if raw.family == 0x73 { 1..149 } else { 149..453 };
    for number in numbers.filter(|&n| d8_engine::is_unknown_meter(n)) {
        let (_, offset) = d8_engine::unmapped_meter_address(number).unwrap();
        if previous.byte(offset) != raw.byte(offset) {
            state.meter_changes[number - 1] = Some(now);
        }
    }
}
struct FeedState {
    reading: Option<(MeterSnapshot, Instant)>,
    variables: [[VariableStats; 304]; 2],
    meter_changes: [Option<Instant>; d8_engine::UNMAPPED_METER_COUNT],
    raw_status: Option<(d8_engine::RawMeterFrame, Instant)>,
    raw_afx: Option<(d8_engine::RawMeterFrame, Instant)>,
    clips: [u64; CLIP_COUNT],
    excluded_inputs: Option<[bool; 32]>,
    pending_inputs: [u64; 32],
}
impl Default for FeedState {
    fn default() -> Self {
        Self {
            reading: None,
            variables: [[VariableStats::default(); 304]; 2],
            meter_changes: [None; d8_engine::UNMAPPED_METER_COUNT],
            raw_status: None,
            raw_afx: None,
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
        Self::publish_known(&mut state, snapshot, now);
    }
    fn publish_known(state: &mut FeedState, snapshot: MeterSnapshot, now: Instant) {
        for (index, level) in snapshot
            .inputs
            .into_iter()
            .chain(Output::ALL.into_iter().flat_map(|o| snapshot.output(o)))
            .chain(snapshot.preamps)
            .chain([snapshot.aura_input])
            .chain(snapshot.aura_output)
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
    pub fn publish_report(&self, report: &d8_engine::Report, now: Instant) {
        let Some(raw) = d8_engine::RawMeterFrame::from_report(report) else {
            return;
        };
        let mut state = self.0.lock().expect("meter feed");
        if raw.family == 0x73 {
            if let Ok(d8_engine::Incoming::Status { meters, .. }) = d8_engine::decode_report(report)
            {
                Self::publish_known(&mut state, meters, now);
                observe_variables(&mut state, &raw, now);
                observe_unknown_meters(&mut state, &raw, now);
                state.raw_status = Some((raw, now));
            }
        } else {
            observe_variables(&mut state, &raw, now);
            observe_unknown_meters(&mut state, &raw, now);
            state.raw_afx = Some((raw, now));
        }
    }
    pub fn unknown_meter_changes(&self) -> [Option<Instant>; d8_engine::UNMAPPED_METER_COUNT] {
        self.0.lock().expect("meter feed").meter_changes
    }
    pub fn raw_reading(
        &self,
        family: u8,
        now: Instant,
    ) -> Option<(d8_engine::RawMeterFrame, Duration)> {
        let state = self.0.lock().expect("meter feed");
        let (frame, received) = match family {
            0x73 => state.raw_status.as_ref()?,
            0x83 => state.raw_afx.as_ref()?,
            _ => return None,
        };
        let age = now.saturating_duration_since(*received);
        (age < STALE_AFTER).then(|| (*frame, STALE_AFTER - age))
    }
    #[cfg(test)]
    pub fn variable_reading(&self, now: Instant) -> VariableReading {
        self.variable_readings(now)[0]
    }
    pub fn variable_readings(&self, now: Instant) -> [VariableReading; 2] {
        let state = self.0.lock().expect("meter feed");
        std::array::from_fn(|index| {
            let fresh = [state.raw_status, state.raw_afx][index]
                .filter(|(_, time)| now.saturating_duration_since(*time) < STALE_AFTER);
            VariableReading {
                frame: fresh.map(|(frame, _)| frame),
                stats: state.variables[index],
                expires_in: fresh
                    .map(|(_, time)| STALE_AFTER - now.saturating_duration_since(time)),
            }
        })
    }
    pub fn reset_variables(&self) {
        let mut state = self.0.lock().expect("meter feed");
        state.variables = [[VariableStats::default(); 304]; 2];
        for (frame, time) in [state.raw_status, state.raw_afx].into_iter().flatten() {
            observe_variables(&mut state, &frame, time);
        }
    }
    pub fn clear(&self) {
        let mut state = self.0.lock().expect("meter feed");
        state.reading = None;
        state.meter_changes.fill(None);
        state.raw_status = None;
        state.variables = [[VariableStats::default(); 304]; 2];
        state.raw_afx = None;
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
        let base = if target > AURA_CLIP_START {
            AURA_CLIP_START + 1
        } else {
            32 + (target - 32) / 2 * 2
        };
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
fn segment_color(index: usize, active: bool) -> Color32 {
    match (index, active) {
        (0..=1, true) => Color32::from_rgb(235, 65, 64),
        (2..=4, true) => Color32::from_rgb(230, 188, 48),
        (_, true) => Color32::from_rgb(47, 191, 104),
        (0..=1, false) => Color32::from_rgb(39, 16, 18),
        (2..=4, false) => Color32::from_rgb(36, 32, 14),
        (_, false) => Color32::from_rgb(12, 30, 21),
    }
}
/// Shared dark track for vertical, horizontal, stereo and raw meter bars.
pub fn paint_meter_background(ui: &Ui, rect: egui::Rect) {
    ui.painter()
        .rect_filled(rect, 1, Color32::from_rgb(14, 17, 20));
}
fn clip_color(clipped: bool) -> Color32 {
    if clipped {
        Color32::from_rgb(255, 35, 45)
    } else {
        Color32::from_rgb(44, 17, 20)
    }
}
/// A short input meter with the same scale, colours and shared clip latch as the strips.
pub struct MiniLevelMeter {
    pub width: f32,
    pub level: Option<MeterLevel>,
    pub input: usize,
}
impl Widget for MiniLevelMeter {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(vec2(self.width, 7.0), Sense::click());
        let feed = ui
            .ctx()
            .data(|data| data.get_temp::<MeterFeed>(egui::Id::new("meter-feed")));
        let clipped = feed
            .as_ref()
            .is_some_and(|feed| feed.clips()[self.input] > 0);
        if response.clicked()
            && let Some(feed) = &feed
        {
            feed.reset_clips(Some(self.input));
            ui.ctx().request_repaint();
        }
        if ui.is_rect_visible(rect) {
            paint_meter_background(ui, rect);
            let step = (rect.width() - 4.0) / THRESHOLDS.len() as f32;
            for (segment, &threshold) in THRESHOLDS.iter().rev().enumerate() {
                let index = THRESHOLDS.len() - 1 - segment;
                let led = egui::Rect::from_min_size(
                    rect.min + vec2(segment as f32 * step, 0.0),
                    vec2((step - 0.6).max(0.5), rect.height()),
                );
                ui.painter()
                    .rect_filled(led, 0, segment_color(index, lit(self.level, threshold)));
            }
            ui.painter().rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(rect.right() - 3.0, rect.top()),
                    vec2(3.0, rect.height()),
                ),
                0,
                clip_color(clipped),
            );
        }
        let reading = match self.level {
            Some(level) if level.at_floor() => "Floor / silence".into(),
            Some(level) => level.dbfs().map_or_else(
                || format!("Unknown raw code {}", level.raw()),
                |db| format!("≈ {db} dBFS"),
            ),
            None => "Unavailable / no fresh meter data".into(),
        };
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Other,
                ui.is_enabled(),
                format!("Shared input {} meter: {reading}", self.input + 1),
            )
        });
        response.on_hover_text(format!("Input {} · before mix fader / AuraVerb send\n{reading}\nClick to reset the shared input clip latch",self.input+1))
    }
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
            .is_some_and(|target| (PREAMP_CLIP_START..AURA_CLIP_START).contains(&target));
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
            if (32..PREAMP_CLIP_START).contains(&index)
                || (AURA_CLIP_START + 1..CLIP_COUNT).contains(&index)
            {
                feed.reset_stereo_clips(index);
            } else {
                feed.reset_clips(Some(index));
            }
            ui.ctx().request_repaint();
        }
        if ui.is_rect_visible(rect) {
            paint_meter_background(ui, rect);
            let painter = ui.painter();
            let clip = egui::Rect::from_min_size(rect.min, vec2(self.width, 5.0));
            painter.rect_filled(clip, 1, clip_color(clipped));
            let step = (rect.height() - 11.0) / thresholds.len() as f32;
            for (index, &threshold) in thresholds.iter().enumerate() {
                let active = lit(visible_level, threshold);
                let color = segment_color(index, active);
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
    fn raw_streams_expire_independently_reject_bad_headers_and_clear_without_false_clips() {
        let feed = MeterFeed::default();
        let now = Instant::now();
        let mut report = [96; 320];
        report[..16].fill(0);
        report[0] = 0x73;
        report[4..8].copy_from_slice(&[0x40, 1, 0, 0]);
        report[126] = 0;
        report[208] = 6;
        feed.publish_report(&report, now);
        report[0] = 0x83;
        report[16] = 0;
        report[319] = 255;
        feed.publish_report(&report, now + Duration::from_millis(200));
        assert_eq!(feed.raw_reading(0x73, now).unwrap().0.byte(126), Some(0));
        assert_eq!(
            feed.raw_reading(0x83, now + Duration::from_millis(201))
                .unwrap()
                .0
                .byte(319),
            Some(255)
        );
        assert_eq!(feed.clips(), [0; CLIP_COUNT]);
        assert_eq!(feed.current(now).unwrap().inputs[0].raw(), 6);
        let later = now + STALE_AFTER;
        assert!(feed.raw_reading(0x73, later).is_none());
        assert!(feed.raw_reading(0x83, later).is_some());
        report[4] = 0;
        feed.publish_report(&report, later);
        assert!(
            feed.raw_reading(0x83, now + Duration::from_millis(700))
                .is_none()
        );
        feed.publish_report(
            &{
                report[4] = 0x40;
                report
            },
            later,
        );
        feed.clear();
        assert!(feed.raw_reading(0x73, later).is_none());
        assert!(feed.raw_reading(0x83, later).is_none());
        assert!(feed.current(later).is_none());
    }

    #[test]
    fn mini_meter_shares_input_clip_latch_and_reset_without_changing_other_counts() {
        let ctx = egui::Context::default();
        let feed = MeterFeed::default();
        feed.install(&ctx);
        let mut snapshot = MeterSnapshot::SILENT;
        snapshot.inputs[0] = MeterLevel::from_raw(0);
        snapshot.inputs[1] = MeterLevel::from_raw(0);
        feed.publish(snapshot, Instant::now());
        let draw = |events| {
            let mut response = None;
            let output = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        response = Some(ui.add(MiniLevelMeter {
                            width: 32.0,
                            level: None,
                            input: 0,
                        }));
                    });
                },
            );
            (response.unwrap(), output)
        };
        let (response, output) = draw(vec![]);
        assert_eq!(response.rect.size(), vec2(32.0, 7.0));
        assert_eq!(feed.clips()[0], 1);
        assert!(output.shapes.iter().any(|shape|matches!(&shape.shape,egui::epaint::Shape::Rect(rect) if rect.fill==Color32::from_rgb(255,35,45))));
        let point = response.rect.center();
        draw(vec![egui::Event::PointerMoved(point)]);
        for pressed in [true, false] {
            draw(vec![egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
        assert_eq!(&feed.clips()[..2], &[0, 1]);
    }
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

/// Fresh global AuraVerb taps; no per-return gain or synthetic post-fader scaling.
pub fn aura_levels(ctx: &egui::Context) -> [Option<MeterLevel>; 3] {
    ctx.data(|d| d.get_temp::<MeterFeed>(egui::Id::new("meter-feed")))
        .and_then(|feed| feed.reading(Instant::now()))
        .map_or([None; 3], |(m, _)| {
            [
                Some(m.aura_input),
                Some(m.aura_output[0]),
                Some(m.aura_output[1]),
            ]
        })
}
pub struct StereoLevelMeter<'a> {
    pub height: f32,
    pub width: f32,
    pub levels: [Option<MeterLevel>; 2],
    pub clip_start: usize,
    pub label: &'a str,
}
impl Widget for StereoLevelMeter<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) =
            ui.allocate_exact_size(vec2(self.width, self.height), Sense::hover());
        let width = ((self.width - 1.0) * 0.5).max(1.0);
        for side in 0..2 {
            let bar = egui::Rect::from_min_size(
                rect.min + vec2(side as f32 * (width + 1.0), 0.0),
                vec2(width, self.height),
            );
            ui.push_id(side, |ui| {
                ui.put(
                    bar,
                    LevelMeter {
                        height: self.height,
                        width,
                        level: self.levels[side],
                        clip_target: Some(self.clip_start + side),
                        label: self.label,
                    },
                )
            });
        }
        response
    }
}

#[cfg(test)]
mod aura_tests {
    use super::*;
    #[test]
    fn aura_levels_expire_and_either_stereo_clip_resets_both() {
        let ctx = egui::Context::default();
        let feed = MeterFeed::default();
        feed.install(&ctx);
        let mut snapshot = MeterSnapshot::SILENT;
        snapshot.aura_input = MeterLevel::from_raw(0);
        snapshot.aura_output = [MeterLevel::from_raw(0); 2];
        feed.publish(snapshot, Instant::now());
        assert_eq!(aura_levels(&ctx).map(|l| l.unwrap().raw()), [0, 0, 0]);
        assert_eq!(&feed.clips()[48..], [1, 1, 1]);
        feed.reset_stereo_clips(50);
        assert_eq!(&feed.clips()[48..], [1, 0, 0]);
        feed.publish(
            snapshot,
            Instant::now() - STALE_AFTER - Duration::from_millis(1),
        );
        assert_eq!(aura_levels(&ctx), [None; 3]);
    }
}
