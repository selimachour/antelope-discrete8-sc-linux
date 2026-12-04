use crate::{pending::PendingCommands, theme::Appearance};
use d8_engine::{Command, CommandKey, DeviceSetting, DeviceSettings};
use eframe::egui::{self};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct SettingsPanel {
    preferences: crate::preferences::Preferences,
    state: Option<DeviceSettings>,
    waits: [Option<Instant>; 4],
}
impl SettingsPanel {
    pub fn install_display_preferences(&self, context: &egui::Context) {
        self.preferences.install(context);
    }
    pub fn oscillator_raw(&self) -> Option<u8> {
        self.state.map(|s| s.oscillators)
    }
    pub fn synchronize(&mut self, state: DeviceSettings) {
        self.state = Some(state);
        self.waits.fill(None);
    }
    pub fn observe(
        &mut self,
        observed: DeviceSettings,
        pending: &PendingCommands,
        flight: Option<CommandKey>,
    ) {
        let Some(state) = self.state.as_mut() else {
            self.synchronize(observed);
            return;
        };
        for (index, (draft, actual)) in [
            (&mut state.oscillators, observed.oscillators),
            (&mut state.monitor_trim, observed.monitor_trim),
            (&mut state.brightness, observed.brightness),
            (&mut state.line_out, observed.line_out),
        ]
        .into_iter()
        .enumerate()
        {
            let key = CommandKey::Device(index);
            if !pending.contains(key)
                && flight != Some(key)
                && (*draft == actual || self.waits[index].is_none_or(|d| Instant::now() >= d))
            {
                *draft = actual;
                self.waits[index] = None;
            }
        }
    }
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        connected: bool,
        appearance: &mut Appearance,
        hardware: impl FnOnce(&mut egui::Ui),
    ) -> Vec<Command> {
        let mut commands = Vec::new();
        let mut state = self.state.unwrap_or(DeviceSettings::PREVIEW);
        let before = state;
        let enabled = connected && self.state.is_some();
        ui.columns(2, |columns| {
            fieldset(&mut columns[0], "App", 150.0, |ui| {
                appearance.ui(ui);
                self.preferences.ui(ui);
            });
            fieldset(&mut columns[1], "Oscillators", 150.0, |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    for (index, freq_mask, mute_mask) in [(1, 1, 0x40), (2, 4, 0x80)] {
                        ui.horizontal(|ui| {
                            ui.label(format!("OSC{index}"));
                            let mut frequency = state.oscillators & freq_mask != 0;
                            egui::ComboBox::from_id_salt(("osc-frequency", index))
                                .width(70.0)
                                .selected_text(if frequency { "440 Hz" } else { "1 kHz" })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut frequency, false, "1 kHz");
                                    ui.selectable_value(&mut frequency, true, "440 Hz");
                                });
                            state.oscillators = (state.oscillators & !freq_mask)
                                | if frequency { freq_mask } else { 0 };
                            let mut muted = state.oscillators & mute_mask != 0;
                            ui.checkbox(&mut muted, "Mute");
                            state.oscillators = (state.oscillators & !mute_mask)
                                | if muted { mute_mask } else { 0 };
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.label("Global level");
                        let mut level = (state.oscillators >> 4) & 3;
                        egui::ComboBox::from_id_salt("osc-level")
                            .width(70.0)
                            .selected_text(level_text(level))
                            .show_ui(ui, |ui| {
                                for n in 0..4 {
                                    ui.selectable_value(&mut level, n, level_text(n));
                                }
                            });
                        state.oscillators = (state.oscillators & !0x30) | (level << 4);
                    });
                });
            });
        });
        ui.add_space(8.0);
        ui.columns(2, |columns| {
            fieldset(&mut columns[0], "Outputs", 150.0, |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    ui.label("Line level trim · DB25")
                        .on_hover_text("Global digital level trim for the DB25 line outputs");
                    let mut level = -i16::from(state.line_out & 0x7f);
                    if ui
                        .add(
                            egui::Slider::new(&mut level, -96..=0)
                                .clamping(egui::SliderClamping::Edits)
                                .suffix(" dB"),
                        )
                        .changed()
                    {
                        state.line_out = (state.line_out & 0x80) | (-level as u8);
                    }
                    ui.horizontal(|ui| {
                        ui.label("Monitor trim");
                        let code = (state.monitor_trim >> 2) & 7;
                        let mut trim = 20 - code;
                        egui::ComboBox::from_id_salt("monitor-trim")
                            .width(70.0)
                            .selected_text(if code <= 6 {
                                format!("{trim} dBu")
                            } else {
                                "Unknown".into()
                            })
                            .show_ui(ui, |ui| {
                                for value in 14..=20 {
                                    if ui
                                        .selectable_value(&mut trim, value, format!("{value} dBu"))
                                        .changed()
                                    {
                                        state.monitor_trim =
                                            (state.monitor_trim & !0x1c) | ((20 - trim) << 2);
                                    }
                                }
                            });
                    });
                });
            });
            fieldset(&mut columns[1], "Hardware", 150.0, |ui| {
                hardware(ui);
                ui.add_enabled_ui(enabled, |ui| {
                    ui.label("Brightness");
                    ui.add(
                        egui::Slider::new(&mut state.brightness, 0..=100)
                            .clamping(egui::SliderClamping::Edits)
                            .suffix(" %"),
                    );
                });
            });
        });
        if enabled {
            let edits = [
                (state.oscillators != before.oscillators)
                    .then_some(DeviceSetting::Oscillators(state.oscillators)),
                (state.monitor_trim != before.monitor_trim).then_some(DeviceSetting::MonitorTrim(
                    20 - ((state.monitor_trim >> 2) & 7),
                )),
                (state.brightness != before.brightness)
                    .then_some(DeviceSetting::Brightness(state.brightness)),
                (state.line_out != before.line_out)
                    .then_some(DeviceSetting::LineLevel(state.line_out & 0x7f)),
            ];
            for setting in edits.into_iter().flatten() {
                self.waits[setting.index()] = Some(Instant::now() + Duration::from_secs(1));
                commands.push(Command::device(setting).expect("validated UI range"));
            }
            self.state = Some(state);
        }
        commands
    }
}

fn level_text(level: u8) -> String {
    if level == 0 {
        "0 dBFS".into()
    } else {
        format!("−{} dBFS", level * 6)
    }
}

fn fieldset(ui: &mut egui::Ui, title: &str, height: f32, content: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(7.0);
    let frame = egui::Frame::new().inner_margin(12).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.spacing_mut().slider_width = (ui.available_width() - 80.0).clamp(80.0, 180.0);
        let rail = ui
            .visuals()
            .faint_bg_color
            .lerp_to_gamma(ui.visuals().text_color(), 0.18);
        ui.visuals_mut().widgets.inactive.bg_fill = rail;
        ui.set_min_height(height - 24.0);
        ui.spacing_mut().item_spacing.y = 6.0;
        content(ui);
    });
    let rect = frame.response.rect;
    let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
    let legend = ui.painter().layout_no_wrap(
        title.into(),
        egui::FontId::proportional(14.0),
        ui.visuals().text_color(),
    );
    let left = rect.left() + 12.0;
    let right = left + legend.size().x + 8.0;
    ui.painter().line_segment(
        [
            egui::pos2(rect.left(), rect.top()),
            egui::pos2(left - 4.0, rect.top()),
        ],
        stroke,
    );
    ui.painter()
        .line_segment([egui::pos2(right, rect.top()), rect.right_top()], stroke);
    ui.painter()
        .line_segment([rect.left_top(), rect.left_bottom()], stroke);
    ui.painter()
        .line_segment([rect.left_bottom(), rect.right_bottom()], stroke);
    ui.painter()
        .line_segment([rect.right_top(), rect.right_bottom()], stroke);
    ui.painter().galley(
        egui::pos2(left, rect.top() - legend.size().y / 2.0),
        legend,
        ui.visuals().text_color(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_grid_fits_and_rendering_sends_no_writes() {
        let ctx = egui::Context::default();
        let mut panel = SettingsPanel::default();
        panel.synchronize(DeviceSettings {
            oscillators: 0xca,
            brightness: 255,
            line_out: 127,
            monitor_trim: 31,
        });
        let mut theme = Appearance::default();
        let mut size = egui::Vec2::ZERO;
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(720.0, 370.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    assert!(
                        panel
                            .ui(ui, true, &mut theme, |ui| {
                                ui.label("Sample rate: 48000 Hz");
                            })
                            .is_empty()
                    );
                    size = ui.min_rect().size();
                });
            },
        );
        assert!(size.x <= 704.0 && size.y <= 354.0, "{size:?}");
        assert_eq!(panel.state.unwrap().oscillators, 0xca);
    }
    #[test]
    fn pending_packed_oscillator_draft_survives_old_status_then_tracks_external_changes() {
        let mut panel = SettingsPanel::default();
        panel.synchronize(DeviceSettings::PREVIEW);
        panel.state.as_mut().unwrap().oscillators = 0xdb;
        panel.waits[0] = Some(Instant::now() + Duration::from_secs(1));
        panel.observe(DeviceSettings::PREVIEW, &PendingCommands::default(), None);
        assert_eq!(panel.state.unwrap().oscillators, 0xdb);
        panel.observe(
            DeviceSettings {
                oscillators: 0xdb,
                ..DeviceSettings::PREVIEW
            },
            &PendingCommands::default(),
            None,
        );
        panel.observe(
            DeviceSettings {
                oscillators: 0x8a,
                ..DeviceSettings::PREVIEW
            },
            &PendingCommands::default(),
            None,
        );
        assert_eq!(panel.state.unwrap().oscillators, 0x8a);
    }
}
