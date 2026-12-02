use crate::routing::SharedRouting;
use d8_engine::{Command, Mix, MixerSlot, MixerState};
use eframe::egui::{self, Color32, RichText};

#[derive(Clone, Copy, PartialEq)]
struct Strip {
    volume_db: i16,
    pan: i16,
    mute: bool,
    solo: bool,
}

impl Default for Strip {
    fn default() -> Self {
        Self {
            volume_db: -90,
            pan: 0,
            mute: false,
            solo: false,
        }
    }
}

impl Strip {
    fn command(&self, slot: MixerSlot) -> Command {
        Command::mixer(
            Mix::Monitor1,
            slot,
            MixerState::new(self.volume_db, self.pan)
                .expect("bounded mixer controls")
                .with_mute(self.mute)
                .with_solo(self.solo),
        )
    }
}

#[derive(Default)]
pub struct MixerPanel {
    strips: [Strip; 32],
    scroll_to: Option<usize>,
}

impl MixerPanel {
    pub fn synchronize(&mut self, states: [MixerState; 32]) {
        for (strip, state) in self.strips.iter_mut().zip(states) {
            *strip = Strip {
                volume_db: i16::from(state.volume_db()),
                pan: i16::from(state.pan()),
                mute: state.mute(),
                solo: state.solo(),
            };
        }
    }

    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        connected: bool,
        accent: Color32,
        routing: &mut SharedRouting,
    ) -> Vec<Command> {
        let mut commands = Vec::new();
        ui.horizontal(|ui| {
            for start in [0, 8, 16, 24] {
                if ui.button(format!("{}–{}", start + 1, start + 8)).clicked() {
                    self.scroll_to = Some(start);
                }
            }
        });
        ui.add_space(6.0);
        let scroll_to = self.scroll_to.take();
        let fader_height = (ui.available_height() - 208.0).clamp(100.0, 390.0);
        egui::ScrollArea::both()
            .id_salt("monitor1-strips")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (index, strip) in self.strips.iter_mut().enumerate() {
                        let slot = MixerSlot::new(index as u8 + 1).expect("32 strips");
                        let card = ui
                            .push_id(("monitor1", index), |ui| {
                                egui::Frame::group(ui.style())
                                    .fill(Color32::from_rgb(28, 32, 37))
                                    .inner_margin(6)
                                    .show(ui, |ui| {
                                        ui.set_width(72.0);
                                        ui.vertical_centered(|ui| {
                                            ui.label(
                                                RichText::new(format!("{:02}", slot.number()))
                                                    .size(22.0)
                                                    .color(accent),
                                            );
                                            ui.scope(|ui| {
                                                ui.set_min_height(38.0);
                                                commands
                                                    .extend(routing.selector(ui, slot, connected));
                                            });
                                            let before = *strip;
                                            ui.add_enabled_ui(connected, |ui| {
                                                ui.horizontal(|ui| {
                                                    let mute = ui
                                                        .add_sized(
                                                            [32.0, 24.0],
                                                            egui::Button::new("M")
                                                                .selected(strip.mute),
                                                        )
                                                        .on_hover_text("Mute");
                                                    if mute.clicked() {
                                                        strip.mute = !strip.mute;
                                                    }
                                                    let solo = ui
                                                        .add_sized(
                                                            [32.0, 24.0],
                                                            egui::Button::new("S")
                                                                .selected(strip.solo),
                                                        )
                                                        .on_hover_text("Solo");
                                                    if solo.clicked() {
                                                        strip.solo = !strip.solo;
                                                    }
                                                });
                                                ui.scope(|ui| {
                                                    ui.spacing_mut().slider_width = fader_height;
                                                    ui.add_sized(
                                                        [20.0, fader_height],
                                                        egui::Slider::new(
                                                            &mut strip.volume_db,
                                                            MixerState::VOLUME_MIN
                                                                ..=MixerState::VOLUME_MAX,
                                                        )
                                                        .integer()
                                                        .vertical()
                                                        .show_value(false),
                                                    )
                                                    .on_hover_text(format!(
                                                        "Monitor 1 · channel {} volume",
                                                        slot.number()
                                                    ));
                                                });
                                                ui.add(
                                                    egui::DragValue::new(&mut strip.volume_db)
                                                        .range(
                                                            MixerState::VOLUME_MIN
                                                                ..=MixerState::VOLUME_MAX,
                                                        )
                                                        .speed(1.0)
                                                        .suffix(" dB"),
                                                );
                                                ui.add_space(6.0);
                                                ui.scope(|ui| {
                                                    ui.spacing_mut().slider_width = 64.0;
                                                    ui.add(
                                                        egui::Slider::new(
                                                            &mut strip.pan,
                                                            MixerState::PAN_MIN
                                                                ..=MixerState::PAN_MAX,
                                                        )
                                                        .integer()
                                                        .show_value(false),
                                                    )
                                                    .on_hover_text(
                                                        "Pan: −30 left, 0 center, +30 right",
                                                    );
                                                });
                                                ui.add(
                                                    egui::DragValue::new(&mut strip.pan)
                                                        .range(
                                                            MixerState::PAN_MIN
                                                                ..=MixerState::PAN_MAX,
                                                        )
                                                        .speed(1.0),
                                                )
                                                .on_hover_text("Pan");
                                            });
                                            if connected && before != *strip {
                                                commands.push(strip.command(slot));
                                            }
                                        });
                                    })
                                    .response
                            })
                            .inner;
                        if scroll_to == Some(index) {
                            card.scroll_to_me(Some(egui::Align::Min));
                        }
                    }
                });
            });
        commands
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rendering_connected_or_disconnected_never_replays_values() {
        let context = egui::Context::default();
        let mut panel = MixerPanel::default();
        panel.strips[0] = Strip {
            volume_db: -20,
            pan: 15,
            mute: true,
            solo: true,
        };
        for connected in [false, true, true] {
            let mut commands = Vec::new();
            let _ = context.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1060.0, 820.0),
                    )),
                    ..Default::default()
                },
                |context| {
                    egui::CentralPanel::default().show(context, |ui| {
                        commands = panel.ui(
                            ui,
                            connected,
                            Color32::YELLOW,
                            &mut SharedRouting::new(None),
                        );
                    });
                },
            );
            assert!(
                commands.is_empty(),
                "connecting/rendering must not apply default or retained values"
            );
        }
    }

    #[test]
    fn editing_one_control_preserves_the_other_three() {
        let mut strip = Strip {
            volume_db: -20,
            pan: 15,
            mute: true,
            solo: true,
        };
        let slot = MixerSlot::new(32).unwrap();
        assert_eq!(strip.command(slot).report()[20..22], [20, 0xef]);
        strip.volume_db = -50;
        assert_eq!(strip.command(slot).report()[20..22], [50, 0xef]);
        strip.pan = -30;
        assert_eq!(strip.command(slot).report()[20..22], [50, 0xc2]);
        strip.mute = false;
        assert_eq!(strip.command(slot).report()[20..22], [50, 0x82]);
        strip.solo = false;
        assert_eq!(strip.command(slot).report()[20..22], [50, 2]);
    }
}
