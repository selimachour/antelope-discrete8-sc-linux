use crate::{
    layout::MixerLayout, pan_dial::PanDial, routing::SharedRouting, volume_fader::VolumeFader,
};
use d8_engine::{AuraSend, Command, InputType, MixerSlot, SourceGroup};
use eframe::egui::{self, Color32, RichText};

#[derive(Default)]
pub struct AuraPanel {
    sends: Option<[AuraSend; 32]>,
}

impl AuraPanel {
    pub fn synchronize(&mut self, sends: [AuraSend; 32]) {
        self.sends = Some(sends);
    }

    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        connected: bool,
        accent: Color32,
        routing: &mut SharedRouting,
        inputs: &[Option<InputType>; 8],
    ) -> Vec<Command> {
        let mut commands = Vec::new();
        let sizes = MixerLayout::current(ui.ctx()).metrics();
        let known = self.sends.is_some();
        let mut sends = self.sends.unwrap_or([AuraSend::new(-96, 0).unwrap(); 32]);
        let height = (ui.available_height() - 360.0).clamp(95.0, 210.0);
        egui::ScrollArea::vertical()
            .id_salt("aura-page")
            .show(ui, |ui| {
                egui::ScrollArea::horizontal()
                    .id_salt("aura-sends")
                    .show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = sizes.strip_gap;
                            for (index, state) in sends.iter_mut().enumerate() {
                                let slot = MixerSlot::new(index as u8 + 1).unwrap();
                                let before = *state;
                                let mut level = state.level_db();
                                let mut pan = state.pan();
                                let empty = routing
                                    .source(slot)
                                    .is_some_and(|s| s.group() == SourceGroup::Mute);
                                ui.push_id(index, |ui| {
                                    egui::Frame::new()
                                        .fill(ui.visuals().faint_bg_color)
                                        .inner_margin(sizes.padding)
                                        .show(ui, |ui| {
                                            ui.set_width(sizes.strip_width);
                                            if MixerLayout::current(ui.ctx())
                                                == MixerLayout::Condensed
                                            {
                                                ui.style_mut().override_font_id =
                                                    Some(egui::FontId::proportional(11.0));
                                            }
                                            ui.spacing_mut().item_spacing.y = 3.0;
                                            ui.vertical_centered(|ui| {
                                                ui.label(
                                                    RichText::new(format!("{:02}", slot.number()))
                                                        .size(sizes.heading)
                                                        .color(accent),
                                                );
                                                commands.extend(
                                                    routing.selector(ui, slot, connected, inputs),
                                                );
                                                ui.add_enabled_ui(connected && known, |ui| {
                                                    ui.label(
                                                        RichText::new("PAN").size(10.0).weak(),
                                                    );
                                                    ui.scope(|ui| {
                                                        if empty {
                                                            ui.multiply_opacity(0.5);
                                                        }
                                                        ui.add(PanDial {
                                                            value: &mut pan,
                                                            accent,
                                                        });
                                                    });
                                                    ui.scope(|ui| {
                                                        if empty {
                                                            ui.multiply_opacity(0.08);
                                                        }
                                                        ui.add(VolumeFader {
                                                            value: &mut level,
                                                            height,
                                                            minimum: AuraSend::MIN,
                                                        });
                                                        ui.spacing_mut().interact_size.x =
                                                            sizes.strip_width;
                                                        if known {
                                                            ui.add(
                                                                egui::DragValue::new(&mut level)
                                                                    .range(-96..=0)
                                                                    .speed(1.0)
                                                                    .custom_formatter(|v, _| {
                                                                        if v <= -96.0 {
                                                                            "−∞".into()
                                                                        } else {
                                                                            format!("{v:.0}")
                                                                        }
                                                                    }),
                                                            );
                                                        } else {
                                                            ui.label("—");
                                                        }
                                                    });
                                                });
                                            });
                                        });
                                });
                                if connected && known {
                                    *state =
                                        AuraSend::new(level, pan).expect("bounded send controls");
                                    if *state != before {
                                        commands.push(Command::aura_send(slot, *state));
                                    }
                                }
                            }
                        });
                    });
                ui.add_space(8.0);
                ui.separator();
                // No guessed whole-block parameter writes or return opcodes.
                ui.horizontal_wrapped(|ui| {
                    ui.weak("Parameters unavailable");
                    ui.add_enabled(false, egui::Button::new("Reverb FX —"));
                });
                egui::Grid::new("aura-parameters")
                    .num_columns(4)
                    .spacing([14.0, 4.0])
                    .show(ui, |ui| {
                        for pair in [
                            ["Color", "Predelay"],
                            ["Early Ref Gain", "Late Ref Delay"],
                            ["Richness", "Reverb Time"],
                            ["Room Size", "Reverb Level"],
                        ] {
                            for label in pair {
                                ui.weak(label);
                                ui.add_enabled(false, egui::Label::new("—"));
                            }
                            ui.end_row();
                        }
                    });
                ui.separator();
                ui.weak("Returns unavailable");
                ui.horizontal_wrapped(|ui| {
                    for label in ["Monitor 1", "Monitor 2", "Headphones 1", "Headphones 2"] {
                        ui.add_enabled(false, egui::Button::new(format!("{label}  —")));
                    }
                });
            });
        if known {
            self.sends = Some(sends);
        }
        commands
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rendering_unavailable_connected_and_refreshed_sends_never_writes() {
        let ctx = egui::Context::default();
        let mut panel = AuraPanel::default();
        let mut routing = SharedRouting::new(None);
        for known in [false, true] {
            if known {
                panel.synchronize([AuraSend::new(-23, 14).unwrap(); 32]);
            }
            let before = panel.sends;
            for connected in [false, true] {
                let _ = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        assert!(
                            panel
                                .ui(ui, connected, Color32::YELLOW, &mut routing, &[None; 8])
                                .is_empty()
                        );
                    });
                });
                assert_eq!(panel.sends, before);
            }
        }
    }
}
