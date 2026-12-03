use crate::{
    meter::InactiveMeter, pan_dial::PanDial, routing::SharedRouting, volume_fader::VolumeFader,
};
use d8_engine::{Command, InputType, Mix, MixerSlot, MixerState, SourceGroup};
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
    fn command(&self, mix: Mix, slot: MixerSlot) -> Command {
        Command::mixer(
            mix,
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
    mix: Mix,
    strips: [Strip; 32],
    scroll_to: Option<usize>,
}

impl MixerPanel {
    pub fn new(mix: Mix) -> Self {
        Self {
            mix,
            ..Self::default()
        }
    }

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
        preamp_inputs: &[Option<InputType>; 8],
    ) -> Vec<Command> {
        let mut commands = Vec::new();
        let before = self.strips;
        let any_solo = self.strips.iter().any(|strip| strip.solo);
        let mut clear_mutes = false;
        let mut clear_solos = false;
        ui.horizontal(|ui| {
            for start in [0, 8, 16, 24] {
                if ui.button(format!("{}–{}", start + 1, start + 8)).clicked() {
                    self.scroll_to = Some(start);
                }
            }
        });
        ui.add_space(6.0);
        let scroll_to = self.scroll_to.take();
        let fader_height = (ui.available_height() - 240.0).clamp(100.0, 190.0);
        egui::ScrollArea::both()
            .id_salt(("mix-strips", self.mix.id()))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (index, strip) in self.strips.iter_mut().enumerate() {
                        let slot = MixerSlot::new(index as u8 + 1).expect("32 strips");
                        let indirectly_muted = any_solo && !strip.solo;
                        let stripe = ui.visuals().faint_bg_color.lerp_to_gamma(
                            if ui.visuals().dark_mode { Color32::WHITE } else { Color32::BLACK },
                            if index % 2 == 0 { 0.015 } else { 0.04 },
                        );
                        let card = ui
                            .push_id((self.mix.id(), index), |ui| {
                                egui::Frame::new()
                                    .fill(stripe)
                                    .inner_margin(4)
                                    .show(ui, |ui| {
                                        ui.set_width(60.0);
                                        ui.spacing_mut().item_spacing = egui::vec2(4.0,4.0);
                                        ui.vertical_centered(|ui| {
                                            ui.label(
                                                RichText::new(format!("{:02}", slot.number()))
                                                    .size(20.0)
                                                    .color(accent),
                                            );
                                            ui.scope(|ui| {
                                                ui.set_min_height(30.0);
                                                commands.extend(routing.selector(
                                                    ui,
                                                    slot,
                                                    connected,
                                                    preamp_inputs,
                                                ));
                                            });
                                            ui.add_enabled_ui(connected, |ui| {
                                                ui.horizontal(|ui| {
                                                    let mute = switch_button(ui, "M", strip.mute, true, indirectly_muted)
                                                        .on_hover_text(if indirectly_muted {"Silenced by solo on another channel. The red border does not change this Mute flag. Ctrl-click: clear every mute in this mix"} else {"Mute · Ctrl-click: clear every mute in this mix"});
                                                    if mute.clicked() {
                                                        if ui.input(|i| i.modifiers.ctrl) { clear_mutes = true; }
                                                        else { strip.mute = !strip.mute; }
                                                    }
                                                    let solo = switch_button(ui, "S", strip.solo, false, false)
                                                        .on_hover_text("Solo · Ctrl-click: clear every solo in this mix");
                                                    if solo.clicked() {
                                                        if ui.input(|i| i.modifiers.ctrl) { clear_solos = true; }
                                                        else { strip.solo = !strip.solo; }
                                                    }
                                                });
                                                ui.label(RichText::new("PAN").size(10.0).weak());
                                                ui.add(PanDial { value: &mut strip.pan, accent });
                                                ui.add_space(4.0);
                                                ui.scope(|ui| {
                                                    if strip.mute || indirectly_muted
                                                        || routing.source(slot).is_some_and(
                                                            |source| {
                                                                source.group() == SourceGroup::Mute
                                                            },
                                                        )
                                                    {
                                                        ui.multiply_opacity(0.35);
                                                    }
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x=3.0;
                                                        ui.add(VolumeFader { value: &mut strip.volume_db, height: fader_height })
                                                            .on_hover_text(format!("{} · channel {} volume", self.mix.name(), slot.number()));
                                                        ui.add(InactiveMeter {height:fader_height});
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
                                                });
                                            });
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
        if connected {
            self.clear_switches(clear_mutes, clear_solos);
            commands.extend(self.changed_commands(&before));
        }
        commands
    }

    fn clear_switches(&mut self, mutes: bool, solos: bool) {
        for strip in &mut self.strips {
            if mutes {
                strip.mute = false;
            }
            if solos {
                strip.solo = false;
            }
        }
    }

    fn changed_commands(&self, before: &[Strip; 32]) -> Vec<Command> {
        self.strips
            .iter()
            .zip(before)
            .enumerate()
            .filter(|(_, (current, old))| current != old)
            .map(|(index, (strip, _))| {
                strip.command(
                    self.mix,
                    MixerSlot::new(index as u8 + 1).expect("32 strips"),
                )
            })
            .collect()
    }
}

fn switch_button(
    ui: &mut egui::Ui,
    label: &str,
    on: bool,
    mute: bool,
    indirectly_muted: bool,
) -> egui::Response {
    let active = if mute {
        Color32::from_rgb(210, 57, 64)
    } else {
        Color32::from_rgb(235, 192, 53)
    };
    let tint = if mute {
        Color32::from_rgb(136, 110, 113)
    } else {
        Color32::from_rgb(136, 130, 109)
    };
    let fill = if on {
        active
    } else {
        ui.visuals().faint_bg_color.lerp_to_gamma(tint, 0.35)
    };
    let foreground = if on {
        if mute {
            Color32::WHITE
        } else {
            Color32::from_rgb(41, 35, 17)
        }
    } else {
        ui.visuals().text_color()
    };
    ui.add_sized(
        [28.0, 22.0],
        egui::Button::new(RichText::new(label).strong().color(foreground))
            .selected(on)
            .fill(fill)
            .stroke(if indirectly_muted {
                egui::Stroke::new(2.0_f32, Color32::from_rgb(210, 57, 64))
            } else {
                egui::Stroke::new(1.0_f32, fill.lerp_to_gamma(active, 0.3))
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offscreen_solo_adds_red_borders_without_setting_any_mute_flags() {
        fn red_borders(shape: &egui::Shape) -> usize {
            match shape {
                egui::Shape::Rect(shape)
                    if shape.stroke.width == 2.0
                        && shape.stroke.color == Color32::from_rgb(210, 57, 64) =>
                {
                    1
                }
                egui::Shape::Vec(shapes) => shapes.iter().map(red_borders).sum(),
                _ => 0,
            }
        }
        let context = egui::Context::default();
        let mut panel = MixerPanel::default();
        let mut routing = SharedRouting::new(None);
        for solo in [true, false] {
            panel.strips[31].solo = solo;
            let before = panel.strips;
            let output = context.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000.0, 760.0),
                    )),
                    ..Default::default()
                },
                |context| {
                    egui::CentralPanel::default().show(context, |ui| {
                        assert!(
                            panel
                                .ui(
                                    ui,
                                    true,
                                    Color32::YELLOW,
                                    &mut routing,
                                    &[Some(InputType::Mic); 8]
                                )
                                .is_empty()
                        );
                    });
                },
            );
            let count: usize = output
                .shapes
                .iter()
                .map(|shape| red_borders(&shape.shape))
                .sum();
            assert_eq!(count > 0, solo);
            assert!(panel.strips == before);
            assert!(panel.strips.iter().all(|strip| !strip.mute));
        }
    }

    #[test]
    fn clearing_one_mix_does_not_change_other_mix_flags_or_companion_values() {
        let mut panels = Mix::ALL.map(MixerPanel::new);
        for panel in &mut panels {
            panel.synchronize(
                [MixerState::new(-24, 13)
                    .unwrap()
                    .with_mute(true)
                    .with_solo(true); 32],
            );
        }
        let before = panels.each_ref().map(|panel| panel.strips);
        panels[1].clear_switches(true, true); // Monitor 2 in display order.
        let commands = panels[1].changed_commands(&before[1]);
        assert_eq!(commands.len(), 32);
        assert!(
            commands
                .iter()
                .all(|command| command.report()[18] == 3 && command.report()[20..22] == [24, 45])
        );
        for index in [0, 2, 3] {
            assert!(panels[index].strips == before[index]);
        }
    }

    #[test]
    fn ctrl_click_on_an_off_button_clears_flags_including_offscreen_channels() {
        fn text_center(shape: &egui::Shape, text: &str, centers: &mut Vec<egui::Pos2>) {
            match shape {
                egui::Shape::Text(shape) if shape.galley.text() == text => {
                    centers.push(shape.pos + shape.galley.size() / 2.0)
                }
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        text_center(shape, text, centers);
                    }
                }
                _ => {}
            }
        }
        let context = egui::Context::default();
        let mut panel = MixerPanel::default();
        for index in [0, 31] {
            panel.strips[index] = Strip {
                volume_db: -20,
                pan: 13,
                mute: true,
                solo: true,
            };
        }
        let mut routing = SharedRouting::new(None);
        let mut draw = |panel: &mut MixerPanel, events, modifiers| {
            let mut commands = Vec::new();
            let output = context.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000.0, 760.0),
                    )),
                    events,
                    modifiers,
                    ..Default::default()
                },
                |context| {
                    egui::CentralPanel::default().show(context, |ui| {
                        commands = panel.ui(
                            ui,
                            true,
                            Color32::YELLOW,
                            &mut routing,
                            &[Some(InputType::Mic); 8],
                        );
                    });
                },
            );
            (commands, output)
        };
        let modifiers = egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        };
        for (label, mute) in [("M", true), ("S", false)] {
            let (_, output) = draw(&mut panel, Vec::new(), egui::Modifiers::NONE);
            let mut centers = Vec::new();
            for shape in &output.shapes {
                text_center(&shape.shape, label, &mut centers);
            }
            let pos = centers[2];
            draw(&mut panel, vec![egui::Event::PointerMoved(pos)], modifiers);
            draw(
                &mut panel,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers,
                }],
                modifiers,
            );
            let (commands, _) = draw(
                &mut panel,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers,
                }],
                modifiers,
            );
            assert_eq!(
                commands.len(),
                2,
                "only the two flagged channels need writes"
            );
            assert!(
                panel
                    .strips
                    .iter()
                    .all(|strip| if mute { !strip.mute } else { !strip.solo })
            );
            for index in [0, 31] {
                assert_eq!(
                    (panel.strips[index].volume_db, panel.strips[index].pan),
                    (-20, 13)
                );
                if mute {
                    assert!(panel.strips[index].solo);
                }
            }
        }
    }

    #[test]
    fn clearing_flags_includes_hidden_channels_and_preserves_companion_values() {
        let mut panel = MixerPanel::default();
        for (index, strip) in panel.strips.iter_mut().enumerate() {
            *strip = Strip {
                volume_db: -20 - index as i16,
                pan: index as i16 - 15,
                mute: index % 2 == 1,
                solo: index % 3 == 1,
            };
        }
        let before = panel.strips;
        panel.clear_switches(true, false);
        let commands = panel.changed_commands(&before);
        assert_eq!(commands.len(), 16);
        for (index, (old, new)) in before.iter().zip(&panel.strips).enumerate() {
            assert!(!new.mute);
            assert_eq!(
                (new.volume_db, new.pan, new.solo),
                (old.volume_db, old.pan, old.solo)
            );
            let command = commands.iter().find(|command| {
                command.key()
                    == old
                        .command(panel.mix, MixerSlot::new(index as u8 + 1).unwrap())
                        .key()
            });
            assert_eq!(command.is_some(), old.mute);
            if let Some(command) = command {
                assert_eq!(
                    command.report(),
                    new.command(panel.mix, MixerSlot::new(index as u8 + 1).unwrap())
                        .report()
                );
            }
        }
        assert_eq!(
            commands.last().unwrap().key(),
            panel.strips[31]
                .command(panel.mix, MixerSlot::new(32).unwrap())
                .key()
        );
        let before = panel.strips;
        panel.clear_switches(false, true);
        assert_eq!(panel.changed_commands(&before).len(), 11);
        for (old, new) in before.iter().zip(&panel.strips) {
            assert!(!new.solo);
            assert_eq!(
                (new.volume_db, new.pan, new.mute),
                (old.volume_db, old.pan, old.mute)
            );
        }
        let before = panel.strips;
        panel.clear_switches(true, true);
        assert!(
            panel.changed_commands(&before).is_empty(),
            "clearing already-off flags sends nothing"
        );
    }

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
                            &[Some(InputType::Mic); 8],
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
        assert_eq!(
            strip.command(Mix::Monitor1, slot).report()[20..22],
            [20, 0xef]
        );
        strip.volume_db = -50;
        assert_eq!(
            strip.command(Mix::Monitor1, slot).report()[20..22],
            [50, 0xef]
        );
        strip.pan = -30;
        assert_eq!(
            strip.command(Mix::Monitor1, slot).report()[20..22],
            [50, 0xc2]
        );
        strip.mute = false;
        assert_eq!(
            strip.command(Mix::Monitor1, slot).report()[20..22],
            [50, 0x82]
        );
        strip.solo = false;
        assert_eq!(strip.command(Mix::Monitor1, slot).report()[20..22], [50, 2]);
    }
}
