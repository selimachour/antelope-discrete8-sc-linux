use crate::{pending::PendingCommands, theme::Appearance};
use d8_engine::{Command, CommandKey, DeviceSetting, DeviceSettings};
use eframe::egui::{self};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct SettingsPanel {
    preferences: crate::preferences::Preferences,
    state: Option<DeviceSettings>,
    waits: [Option<Instant>; 8],
    tb_held: bool,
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
        for (index, draft, actual) in [
            (0, &mut state.oscillators, observed.oscillators),
            (1, &mut state.monitor_trim, observed.monitor_trim),
            (2, &mut state.brightness, observed.brightness),
            (3, &mut state.line_out, observed.line_out),
            (5, &mut state.screen_meter, observed.screen_meter),
        ] {
            let key = CommandKey::Device(index);
            if !pending.contains(key)
                && flight != Some(key)
                && (*draft == actual || self.waits[index].is_none_or(|d| Instant::now() >= d))
            {
                *draft = actual;
                self.waits[index] = None;
            }
        }
        for (index, mask) in [(6, 0xf0), (7, 8)] {
            let key = CommandKey::Device(index);
            if !pending.contains(key)
                && flight != Some(key)
                && (state.talkback & mask == observed.talkback & mask
                    || self.waits[index].is_none_or(|d| Instant::now() >= d))
            {
                state.talkback = (state.talkback & !mask) | (observed.talkback & mask);
                self.waits[index] = None;
            }
        }
        state.talkback = (state.talkback & !7) | (observed.talkback & 7);
    }
    /// Inline momentary TB control; real source/active state comes from byte67.
    pub fn talkback_ui(&mut self, ui: &mut egui::Ui, enabled: bool) -> Vec<Command> {
        let mut commands = Vec::new();
        let size = crate::components::ComponentSize::current(ui.ctx());
        let known = self.state.is_some();
        let mut state = self.state.unwrap_or(DeviceSettings::PREVIEW);
        let button=ui.add_enabled(enabled && known,egui::Button::new(egui::RichText::new("TB").size(size.caption_font()).strong())
            .selected(state.talkback_active()||self.tb_held).min_size(size.talkback_button()).sense(egui::Sense::click_and_drag()))
            .on_hover_text("Talkback · hold mouse or Space; release to stop. Write opcode is sibling-derived; D8 hardware confirmation pending.");
        let held = enabled
            && known
            && ui.input(|i| i.focused)
            && (button.is_pointer_button_down_on()
                || (button.has_focus() && ui.input(|i| i.key_down(egui::Key::Space))));
        if held != self.tb_held {
            self.tb_held = held;
            state.talkback = (state.talkback & !8) | if held { 8 } else { 0 };
            self.waits[7] = Some(Instant::now() + Duration::from_secs(1));
            commands.push(Command::device(DeviceSetting::TalkbackButton(held)).unwrap());
        }
        ui.add_enabled_ui(enabled && known,|ui| {
            let before=state.talkback_source();let mut selected=before;
            egui::ComboBox::from_id_salt("talkback-source").width(size.talkback_source_width())
                .selected_text(before.map_or_else(||if known {format!("Unknown {}",state.talkback>>4)}else{"—".into()},tb_source_text))
                .show_ui(ui,|ui|{for source in 0..=8 {ui.selectable_value(&mut selected,Some(source),tb_source_text(source));}})
                .response.on_hover_text("Talkback mic source. Readback is D8-observed; write opcode is inferred from the sibling protocol. Byte68 is preserved.");
            if selected!=before && let Some(source)=selected {
                state.talkback=(state.talkback&0x0f)|(source<<4);
                self.waits[6]=Some(Instant::now()+Duration::from_secs(1));
                commands.push(Command::device(DeviceSetting::TalkbackSource(source)).unwrap());
            }
        });
        if known {
            self.state = Some(state);
        }
        commands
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
                    ui.label("Screen meters");
                    egui::ComboBox::from_id_salt("screen-meter-choice")
                        .selected_text(d8_engine::SCREEN_METERS.get(usize::from(state.screen_meter)).map_or_else(||format!("Unknown ({})",state.screen_meter),|s|(*s).into()))
                        .show_ui(ui,|ui|{for (code,name) in d8_engine::SCREEN_METERS.iter().enumerate() {ui.selectable_value(&mut state.screen_meter,code as u8,*name);}})
                        .response.on_hover_text("Interface display meter group. Readback mapped by owner; bank0 SET encoding is sibling-derived and awaits D8 hardware confirmation.");
                });
            });
        });
        if enabled {
            let edits = [
                (state.screen_meter != before.screen_meter)
                    .then_some(DeviceSetting::ScreenMeter(state.screen_meter)),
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
    crate::components::fieldset_outline(
        ui,
        title,
        frame.response.rect,
        crate::components::ComponentSize::Large,
    );
}

fn tb_source_text(source: u8) -> String {
    if source == 0 {
        "Internal mic".into()
    } else {
        format!("Preamp {source}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn talkback_external_state_never_generates_a_release_and_local_hold_releases_on_focus_loss() {
        let ctx = egui::Context::default();
        let mut panel = SettingsPanel::default();
        panel.synchronize(DeviceSettings {
            talkback: 0x38,
            ..DeviceSettings::PREVIEW
        });
        let mut frame = |events, focused| {
            let mut commands = Vec::new();
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(400.0, 100.0),
                    )),
                    events,
                    focused,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.horizontal(|ui| commands = panel.talkback_ui(ui, true));
                    });
                },
            );
            commands
        };
        assert!(frame(vec![], true).is_empty());
        let point = egui::pos2(20.0, 18.0);
        frame(vec![egui::Event::PointerMoved(point)], true);
        let pressed = frame(
            vec![egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            }],
            true,
        );
        assert_eq!(
            pressed,
            vec![Command::device(DeviceSetting::TalkbackButton(true)).unwrap()]
        );
        assert_eq!(
            frame(vec![], false),
            vec![Command::device(DeviceSetting::TalkbackButton(false)).unwrap()]
        );
        assert!(frame(vec![], false).is_empty());
        assert_eq!(panel.state.unwrap().talkback, 0x30);
    }
    #[test]
    fn packed_talkback_pending_fields_are_protected_independently() {
        let mut panel = SettingsPanel::default();
        panel.synchronize(DeviceSettings {
            talkback: 0x80,
            ..DeviceSettings::PREVIEW
        });
        panel.waits[6] = Some(Instant::now() + Duration::from_secs(1));
        panel.observe(
            DeviceSettings {
                talkback: 0x1d,
                ..DeviceSettings::PREVIEW
            },
            &PendingCommands::default(),
            None,
        );
        assert_eq!(panel.state.unwrap().talkback, 0x8d);
        panel.waits[6] = None;
        panel.observe(
            DeviceSettings {
                talkback: 0x15,
                ..DeviceSettings::PREVIEW
            },
            &PendingCommands::default(),
            None,
        );
        assert_eq!(panel.state.unwrap().talkback, 0x15);
    }
    #[test]
    fn settings_grid_fits_and_rendering_sends_no_writes() {
        let ctx = egui::Context::default();
        let mut panel = SettingsPanel::default();
        panel.synchronize(DeviceSettings {
            oscillators: 0xca,
            brightness: 255,
            line_out: 127,
            monitor_trim: 31,
            ..DeviceSettings::PREVIEW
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
