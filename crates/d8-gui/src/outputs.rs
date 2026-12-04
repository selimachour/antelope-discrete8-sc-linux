use crate::{
    gain_dial::LevelDial,
    meter::{LevelMeter, output_levels},
    pending::PendingCommands,
};
use d8_engine::{
    Command, CommandKey, DeviceSetting, MixerSource, Monitor2Mode, Output, OutputLevel,
    OutputState, RoutingTable,
};
use eframe::egui::{self, Color32, RichText};
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
struct Control {
    level: i16,
    known: bool,
    mute: bool,
    dim: bool,
    observed: Option<OutputState>,
    waits: [Option<Instant>; 3],
}
impl Control {
    fn observe(&mut self, state: OutputState, protected: [bool; 3], now: Instant) {
        self.observed = Some(state);
        let matches = [
            state
                .level
                .is_some_and(|level| i16::from(level.db()) == self.level),
            state.muted == self.mute,
            state.dimmed == self.dim,
        ];
        for index in 0..3 {
            if !protected[index]
                && (matches[index] || self.waits[index].is_none_or(|deadline| now >= deadline))
            {
                match index {
                    0 => {
                        self.known = state.level.is_some();
                        if let Some(level) = state.level {
                            self.level = i16::from(level.db());
                        }
                    }
                    1 => self.mute = state.muted,
                    _ => self.dim = state.dimmed,
                }
                self.waits[index] = None;
            }
        }
    }
}

#[derive(Default)]
pub struct OutputPanel {
    controls: [Control; 4],
    mode: Option<Monitor2Mode>,
    mode_wait: Option<Instant>,
    feeds: Option<RoutingTable>,
}
impl OutputPanel {
    pub fn synchronize_reamp(&mut self, mode: Monitor2Mode, table: RoutingTable) {
        self.mode = Some(mode);
        self.mode_wait = None;
        self.feeds = Some(table);
    }
    pub fn observe_mode(
        &mut self,
        mode: Monitor2Mode,
        pending: &PendingCommands,
        flight: Option<CommandKey>,
    ) {
        let key = CommandKey::Device(4);
        if !pending.contains(key)
            && flight != Some(key)
            && (self.mode == Some(mode) || self.mode_wait.is_none_or(|d| Instant::now() >= d))
        {
            self.mode = Some(mode);
            self.mode_wait = None;
        }
    }
    fn select_mode(&mut self, mode: Monitor2Mode, enabled: bool) -> Option<Command> {
        if !enabled || self.mode.is_none() || self.mode == Some(mode) {
            return None;
        }
        self.mode = Some(mode);
        self.mode_wait = Some(Instant::now() + Duration::from_secs(1));
        Some(Command::device(DeviceSetting::Monitor2Mode(mode)).expect("mode"))
    }
    fn select_feed(&mut self, channel: u8, source: MixerSource, enabled: bool) -> Option<Command> {
        if !enabled || self.mode != Some(Monitor2Mode::Reamp) {
            return None;
        }
        let table = self.feeds.as_mut()?;
        if table.reamp_source(channel).ok() == Some(source) {
            return None;
        }
        table.set_reamp_source(channel, source).ok()?;
        Some(Command::routing(*table))
    }

    pub fn synchronize(&mut self, states: [OutputState; 4]) {
        for (control, state) in self.controls.iter_mut().zip(states) {
            control.waits = [None; 3];
            control.observe(state, [false; 3], Instant::now());
        }
    }
    pub fn observe(
        &mut self,
        states: [OutputState; 4],
        pending: &PendingCommands,
        in_flight: Option<CommandKey>,
    ) {
        for output in Output::ALL {
            let protected = [
                CommandKey::OutputLevel(output),
                CommandKey::OutputMute(output),
                CommandKey::OutputDim(output),
            ]
            .map(|key| pending.contains(key) || in_flight == Some(key));
            self.controls[output.index()].observe(
                states[output.index()],
                protected,
                Instant::now(),
            );
        }
    }
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        connected: bool,
        preamp_inputs: &[Option<d8_engine::InputType>; 8],
        accent: Color32,
        meters: Option<&d8_engine::MeterSnapshot>,
    ) -> Vec<Command> {
        let mut commands = Vec::new();
        ui.label(RichText::new("MAIN OUTPUTS").small().strong().color(accent));
        for row in [0, 2] {
            ui.columns(2, |columns| {
                for (offset, column) in columns.iter_mut().enumerate() {
                    let output = Output::ALL[row + offset];
                    column.push_id(output.index(), |ui| {
                        ui.vertical_centered(|ui| {
                            if output == Output::Monitor2 {
                                let before = self.mode;
                                let mut mode = before.unwrap_or(Monitor2Mode::Monitor2);
                                ui.add_enabled_ui(connected && before.is_some(), |ui| {
                                    egui::ComboBox::from_id_salt("monitor2-mode")
                                        .width(100.0)
                                        .selected_text(before.map_or("Unknown", Monitor2Mode::name))
                                        .show_ui(ui, |ui| {
                                            for choice in Monitor2Mode::ALL {
                                                ui.selectable_value(
                                                    &mut mode,
                                                    choice,
                                                    choice.name(),
                                                );
                                            }
                                        });
                                });
                                if before != Some(mode)
                                    && let Some(command) = self.select_mode(mode, connected)
                                {
                                    commands.push(command);
                                }
                                if self.mode == Some(Monitor2Mode::Reamp) {
                                    ui.add_space(8.0);
                                    for channel in 1..=2 {
                                        ui.push_id(channel, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(if channel == 1 { "L" } else { "R" });
                                                let selected = self
                                                    .feeds
                                                    .as_ref()
                                                    .and_then(|t| t.reamp_source(channel).ok());
                                                if let Some(source) =
                                                    crate::routing::source_selector(
                                                        ui,
                                                        selected,
                                                        connected && self.feeds.is_some(),
                                                        preamp_inputs,
                                                        false,
                                                    )
                                                    && let Some(command) =
                                                        self.select_feed(channel, source, connected)
                                                {
                                                    commands.push(command);
                                                }
                                            });
                                        });
                                    }
                                    return;
                                }
                            } else {
                                ui.label(RichText::new(output.name()).strong());
                            }
                            let control = &mut self.controls[output.index()];
                            ui.horizontal(|ui| {
                                let response = ui.add_enabled(
                                    connected && control.known,
                                    LevelDial {
                                        value: &mut control.level,
                                        known: control.known,
                                        accent,
                                        range: OutputLevel::MIN..=OutputLevel::MAX,
                                        label: "Main output level",
                                    },
                                );
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    for side in 0..2 {
                                        let level = output_levels(output, meters)[side];
                                        let label = if side == 0 {
                                            "Mix bus · L · physical post-master level unconfirmed"
                                        } else {
                                            "Mix bus · R · physical post-master level unconfirmed"
                                        };
                                        ui.add(LevelMeter {
                                            height: 86.0,
                                            width: 5.0,
                                            clip_target: Some(32 + 2 * output.index() + side),
                                            level,
                                            label,
                                        });
                                    }
                                });
                                if response.changed() {
                                    control.waits[0] =
                                        Some(Instant::now() + Duration::from_secs(1));
                                    commands.push(Command::output_level(
                                        output,
                                        OutputLevel::new(control.level)
                                            .expect("bounded output dial"),
                                    ));
                                }
                            });
                            ui.weak(RichText::new("Bus L/R").size(10.0));
                            ui.add_enabled_ui(connected && control.observed.is_some(), |ui| {
                                ui.horizontal(|ui| {
                                    if ui
                                        .add_sized(
                                            [43.0, 24.0],
                                            egui::Button::new(RichText::new("Dim").strong().color(
                                                if control.dim {
                                                    Color32::from_rgb(39, 24, 10)
                                                } else {
                                                    ui.visuals().weak_text_color()
                                                },
                                            ))
                                            .selected(control.dim)
                                            .fill(if control.dim {
                                                Color32::from_rgb(239, 141, 49)
                                            } else {
                                                ui.visuals().faint_bg_color.lerp_to_gamma(
                                                    Color32::from_rgb(216, 121, 39),
                                                    0.04,
                                                )
                                            })
                                            .stroke(
                                                egui::Stroke::new(
                                                    if control.dim { 1.5_f32 } else { 1.0_f32 },
                                                    if control.dim {
                                                        Color32::from_rgb(224, 135, 49)
                                                    } else {
                                                        ui.visuals()
                                                            .weak_text_color()
                                                            .gamma_multiply(0.45)
                                                    },
                                                ),
                                            ),
                                        )
                                        .clicked()
                                    {
                                        control.dim = !control.dim;
                                        control.waits[2] =
                                            Some(Instant::now() + Duration::from_secs(1));
                                        commands.push(Command::output_dim(output, control.dim));
                                    }
                                    if ui
                                        .add_sized(
                                            [43.0, 24.0],
                                            egui::Button::new(RichText::new("Mute").color(
                                                if control.mute {
                                                    Color32::WHITE
                                                } else {
                                                    ui.visuals().text_color()
                                                },
                                            ))
                                            .selected(control.mute)
                                            .fill(
                                                if control.mute {
                                                    Color32::from_rgb(210, 57, 64)
                                                } else {
                                                    ui.visuals().faint_bg_color.lerp_to_gamma(
                                                        Color32::from_rgb(136, 110, 113),
                                                        0.25,
                                                    )
                                                },
                                            ),
                                        )
                                        .clicked()
                                    {
                                        control.mute = !control.mute;
                                        control.waits[1] =
                                            Some(Instant::now() + Duration::from_secs(1));
                                        commands.push(Command::output_mute(output, control.mute));
                                    }
                                });
                            });
                            ui.add_space(8.0);
                        });
                    });
                }
            });
            ui.add_space(8.0);
        }
        commands
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_drafts_reject_old_status_and_feed_edits_preserve_other_entries() {
        let mut panel = OutputPanel::default();
        let mut pending = PendingCommands::default();
        assert!(panel.select_mode(Monitor2Mode::Reamp, true).is_none());
        let mut entries = [[0xfe, 0xa5]; 32];
        entries[0] = [0, 0];
        entries[1] = [0, 1];
        panel.synchronize_reamp(
            Monitor2Mode::Monitor2,
            RoutingTable::new(4, entries).unwrap(),
        );
        assert!(panel.select_mode(Monitor2Mode::Reamp, false).is_none());
        let mode = panel.select_mode(Monitor2Mode::Reamp, true).unwrap();
        pending.push(mode);
        panel.observe_mode(Monitor2Mode::Monitor2, &pending, None);
        assert_eq!(panel.mode, Some(Monitor2Mode::Reamp));
        pending.pop();
        panel.observe_mode(Monitor2Mode::Monitor2, &pending, None);
        assert_eq!(panel.mode, Some(Monitor2Mode::Reamp));
        let first = panel
            .select_feed(1, "preamp:4".parse().unwrap(), true)
            .unwrap();
        let second = panel
            .select_feed(2, "preamp:4".parse().unwrap(), true)
            .unwrap();
        pending.push(first);
        pending.push(second);
        assert_eq!(pending.pop(), Some(second));
        let table = panel.feeds.unwrap();
        assert_eq!(table.entries()[..2], [[0, 3], [0, 3]]);
        assert_eq!(table.entries()[2..], entries[2..]);
        panel.observe_mode(Monitor2Mode::Reamp, &pending, None);
        assert!(panel.mode_wait.is_none());
        panel.select_mode(Monitor2Mode::Monitor2, true).unwrap();
        assert!(
            panel
                .select_feed(1, "mute".parse().unwrap(), true)
                .is_none()
        );
        assert_eq!(panel.feeds, Some(table));
    }
    #[test]
    fn output_drafts_survive_queued_and_older_reports_then_reconcile_independently() {
        let now = Instant::now();
        let original = OutputState::from_raw(Output::Monitor1, 60, 0);
        let mut control = Control::default();
        control.observe(original, [false; 3], now);
        control.level = -30;
        control.mute = true;
        control.dim = true;
        control.waits = [Some(now + Duration::from_secs(1)); 3];
        control.observe(original, [true; 3], now + Duration::from_secs(2));
        assert_eq!(
            (control.level, control.mute, control.dim),
            (-30, true, true)
        );
        control.observe(original, [false; 3], now);
        assert_eq!(
            (control.level, control.mute, control.dim),
            (-30, true, true)
        );
        let changed = OutputState::from_raw(Output::Monitor1, 30, Output::Monitor1.dim_mask());
        control.observe(changed, [false; 3], now);
        assert_eq!(
            control.waits,
            [None, Some(now + Duration::from_secs(1)), None]
        );
        control.observe(changed, [false; 3], now + Duration::from_secs(2));
        assert!(!control.mute);
        assert_eq!(control.level, -30);
        assert!(control.dim);
    }

    #[test]
    fn output_rendering_in_both_modes_never_queues_default_values() {
        let context = egui::Context::default();
        let mut panel = OutputPanel::default();
        panel.synchronize(Output::ALL.map(|output| OutputState::from_raw(output, 60, 0)));
        for mode in Monitor2Mode::ALL {
            panel.synchronize_reamp(mode, RoutingTable::new(4, [[0, 0]; 32]).unwrap());
            for connected in [false, true] {
                let _ = context.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(232.0, 500.0),
                        )),
                        ..Default::default()
                    },
                    |context| {
                        egui::CentralPanel::default().show(context, |ui| {
                            assert!(
                                panel
                                    .ui(ui, connected, &[None; 8], Color32::YELLOW, None)
                                    .is_empty()
                            );
                        });
                    },
                );
            }
        }
    }
}
