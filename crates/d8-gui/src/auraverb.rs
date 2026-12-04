use crate::{gain_dial::dial_input, layout::MixerLayout, routing::SharedRouting};
use d8_engine::{
    AuraConfig, AuraReturn, AuraSend, Command, InputType, Mix, MixerSlot, SourceGroup,
};
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke, Widget, vec2};

#[derive(Default)]
pub struct AuraPanel {
    sends: Option<[AuraSend; 32]>,
    config: Option<AuraConfig>,
    returns: Option<[AuraReturn; 4]>,
}
impl AuraPanel {
    pub fn synchronize_effect(&mut self, config: AuraConfig, returns: [AuraReturn; 4]) {
        self.config = Some(config);
        self.returns = Some(returns);
    }
    pub fn synchronize(&mut self, sends: [AuraSend; 32]) {
        self.sends = Some(sends);
    }
    pub fn send(&self, slot: MixerSlot) -> Option<AuraSend> {
        self.sends
            .map(|states| states[usize::from(slot.number() - 1)])
    }
    pub fn edit_send(&mut self, slot: MixerSlot, level: i16) -> Option<Command> {
        let state = &mut self.sends.as_mut()?[usize::from(slot.number() - 1)];
        let next = state.with_level(level).ok()?;
        if *state == next {
            return None;
        }
        *state = next;
        Some(Command::aura_send(slot, next))
    }
    pub fn send_knob(
        &mut self,
        ui: &mut egui::Ui,
        slot: MixerSlot,
        connected: bool,
        accent: Color32,
        size: f32,
    ) -> Option<Command> {
        let state = self.send(slot);
        let mut value = state.map_or(-96, |s| s.level_db());
        let changed = ui
            .add_enabled(
                connected && state.is_some(),
                AuraDial {
                    value: &mut value,
                    range: -96..=0,
                    size,
                    accent,
                    db: true,
                    known: state.is_some(),
                },
            )
            .on_hover_text("AuraVerb send · shared by every mix · drag or scroll")
            .changed();
        if changed {
            self.edit_send(slot, value)
        } else {
            None
        }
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
        egui::ScrollArea::vertical()
            .id_salt("aura-page")
            .show(ui, |ui| {
                egui::ScrollArea::horizontal()
                    .id_salt("aura-sends")
                    .show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = sizes.strip_gap;
                            for index in 0..32 {
                                let slot = MixerSlot::new(index + 1).unwrap();
                                let empty = routing
                                    .source(slot)
                                    .is_some_and(|s| s.group() == SourceGroup::Mute);
                                ui.push_id(index, |ui| {
                                    egui::Frame::new()
                                        .fill(ui.visuals().faint_bg_color)
                                        .inner_margin(sizes.padding)
                                        .show(ui, |ui| {
                                            ui.set_width(sizes.strip_width);
                                            ui.vertical_centered(|ui| {
                                                ui.label(
                                                    RichText::new(format!("{:02}", slot.number()))
                                                        .size(sizes.heading)
                                                        .color(accent),
                                                );
                                                commands.extend(
                                                    routing.selector(ui, slot, connected, inputs),
                                                );
                                                ui.label(RichText::new("SEND").size(10.0).weak());
                                                ui.scope(|ui| {
                                                    if empty {
                                                        ui.multiply_opacity(0.5);
                                                    }
                                                    if let Some(command) = self.send_knob(
                                                        ui, slot, connected, accent, sizes.pan,
                                                    ) {
                                                        commands.push(command);
                                                    }
                                                });
                                            });
                                        });
                                });
                            }
                        });
                    });
                ui.add_space(6.0);
                ui.separator();
                ui.add_enabled_ui(connected && self.config.is_some(), |ui| {
                    if let Some(mut config) = self.config {
                        let before = config;
                        let mut on = config.enabled();
                        if ui.checkbox(&mut on, "Reverb FX").changed() {
                            config = config.with_enabled(on);
                        }
                        egui::ScrollArea::horizontal()
                            .id_salt("aura-parameters")
                            .show(ui, |ui| {
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    for (name, index, lo, hi) in AuraConfig::FIELDS {
                                        ui.push_id(index, |ui| {
                                            ui.set_width(86.0);
                                            ui.vertical_centered(|ui| {
                                                ui.add_sized(
                                                    [86.0, 18.0],
                                                    egui::Label::new(
                                                        RichText::new(name).size(12.0),
                                                    )
                                                    .truncate(),
                                                )
                                                .on_hover_text(name);
                                                let mut value = i16::from(config.bytes()[index]);
                                                ui.add(AuraDial {
                                                    value: &mut value,
                                                    range: i16::from(lo)..=i16::from(hi),
                                                    size: 86.0,
                                                    accent,
                                                    db: index == 9,
                                                    known: true,
                                                });
                                                let mut editor = egui::DragValue::new(&mut value)
                                                    .range(i16::from(lo)..=i16::from(hi))
                                                    .speed(1.0);
                                                if index == 9 {
                                                    editor = editor
                                                        .custom_formatter(|v, _| {
                                                            format!("{:+.0} dB", level_db(v))
                                                        })
                                                        .custom_parser(parse_level_db);
                                                }
                                                ui.add(editor);
                                                if value as u8 != config.bytes()[index] {
                                                    config = config
                                                        .with_field(index, value as u8)
                                                        .expect("bounded parameter");
                                                }
                                            });
                                        });
                                    }
                                });
                            });
                        if config != before {
                            self.config = Some(config);
                            commands.push(Command::aura_config(config));
                        }
                    } else {
                        ui.weak("Parameters unavailable");
                    }
                });
                ui.separator();
                ui.add_enabled_ui(connected && self.returns.is_some(), |ui| {
                    ui.visuals_mut().widgets.inactive.bg_fill =
                        ui.visuals().weak_text_color().gamma_multiply(0.25);
                    if let Some(mut returns) = self.returns {
                        let return_width = (ui.available_width() - 230.0).clamp(100.0, 470.0);
                        egui::Grid::new("aura-returns")
                            .num_columns(4)
                            .spacing(vec2(10.0, 6.0))
                            .show(ui, |ui| {
                                for mix in Mix::ALL {
                                    let index = mix.index();
                                    let state = &mut returns[index];
                                    let before = *state;
                                    ui.label(mix.name());
                                    let mut db = state.level_db().max(-90);
                                    ui.spacing_mut().slider_width = return_width;
                                    if ui
                                        .add(
                                            egui::Slider::new(&mut db, -90..=0)
                                                .show_value(false)
                                                .step_by(1.0),
                                        )
                                        .changed()
                                    {
                                        *state = state.with_level(db).unwrap();
                                    }
                                    ui.add_sized(
                                        [48.0, 20.0],
                                        egui::Label::new(if state.level_db() < -90 {
                                            "−∞".into()
                                        } else {
                                            format!("{} dB", state.level_db())
                                        }),
                                    );
                                    let red = Color32::from_rgb(220, 65, 65);
                                    let button =
                                        egui::Button::new(RichText::new("M").color(
                                            if state.muted() { Color32::WHITE } else { red },
                                        ))
                                        .fill(if state.muted() {
                                            red
                                        } else {
                                            Color32::TRANSPARENT
                                        })
                                        .stroke(Stroke::new(1.0_f32, red));
                                    if ui
                                        .add_sized([30.0, 22.0], button)
                                        .on_hover_text("Mute AuraVerb return")
                                        .clicked()
                                    {
                                        *state = state.with_mute(!state.muted());
                                    }
                                    ui.end_row();
                                    if *state != before {
                                        commands
                                            .push(Command::aura_return(mix.id(), *state).unwrap());
                                    }
                                }
                            });
                        self.returns = Some(returns);
                    } else {
                        ui.weak("Returns unavailable");
                    }
                });
            });
        commands
    }
}
fn level_db(raw: f64) -> f64 {
    20.0 * (raw / 25.0).log10()
}
fn parse_level_db(text: &str) -> Option<f64> {
    let db = text
        .trim()
        .trim_end_matches("dB")
        .trim()
        .replace('−', "-")
        .parse::<f64>()
        .ok()?;
    if !db.is_finite() {
        return None;
    }
    Some((25.0 * 10_f64.powf(db / 20.0)).round().clamp(1.0, 100.0))
}
struct AuraDial<'a> {
    value: &'a mut i16,
    range: std::ops::RangeInclusive<i16>,
    size: f32,
    accent: Color32,
    db: bool,
    known: bool,
}
impl Widget for AuraDial<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let (rect, mut response) =
            ui.allocate_exact_size(vec2(self.size, self.size), Sense::click_and_drag());
        let minimum = *self.range.start();
        let maximum = *self.range.end();
        dial_input(ui, &mut response, self.value, minimum, maximum, None);
        response.widget_info(|| {
            egui::WidgetInfo::slider(
                ui.is_enabled(),
                f64::from(*self.value),
                if minimum < 0 {
                    "AuraVerb send"
                } else {
                    "AuraVerb parameter"
                },
            )
        });
        if ui.is_rect_visible(rect) {
            let center = rect.center();
            let radius = self.size * 0.43;
            let start = std::f32::consts::PI * 0.75;
            let sweep = std::f32::consts::PI * 1.5;
            let fraction = f32::from(*self.value - minimum) / f32::from(maximum - minimum);
            let arc = |amount: f32| {
                (0..=48)
                    .map(|i| {
                        let a = start + sweep * amount * i as f32 / 48.0;
                        center + vec2(a.cos(), a.sin()) * radius
                    })
                    .collect::<Vec<_>>()
            };
            ui.painter().add(egui::Shape::line(
                arc(1.0),
                Stroke::new(3.0_f32, ui.visuals().widgets.noninteractive.bg_stroke.color),
            ));
            if self.known {
                ui.painter().add(egui::Shape::line(
                    arc(fraction),
                    Stroke::new(3.0_f32, self.accent),
                ));
            }
            ui.painter().circle(
                center,
                self.size * 0.35,
                ui.style().interact(&response).bg_fill,
                ui.style().interact(&response).fg_stroke,
            );
            let a = start + sweep * fraction;
            let dir = vec2(a.cos(), a.sin());
            if self.known {
                ui.painter().line_segment(
                    [
                        center + dir * self.size * 0.27,
                        center + dir * self.size * 0.33,
                    ],
                    Stroke::new(2.0_f32, self.accent),
                );
            }
            let text = if !self.known {
                "—".into()
            } else if minimum < 0 && *self.value <= -96 {
                "−∞".into()
            } else if self.db && minimum >= 0 {
                format!("{:+.0}", level_db(f64::from(*self.value)))
            } else {
                self.value.to_string()
            };
            ui.painter().text(
                center,
                Align2::CENTER_CENTER,
                text,
                FontId::proportional((self.size * 0.24).clamp(10.0, 21.0)),
                ui.visuals().text_color(),
            );
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn displayed_db_roundtrips_to_raw_level() {
        for raw in 1..=100 {
            assert_eq!(
                parse_level_db(&format!("{:+.2} dB", level_db(f64::from(raw)))),
                Some(f64::from(raw))
            );
        }
        assert_eq!(parse_level_db("0 dB"), Some(25.0));
        assert_eq!(parse_level_db("+12 dB"), Some(100.0));
        assert_eq!(parse_level_db("−28 dB"), Some(1.0));
        assert_eq!(parse_level_db("NaN"), None);
        assert_eq!(parse_level_db("hello"), None);
    }
    #[test]
    fn shared_send_edit_preserves_opaque_byte_and_other_slots() {
        let mut panel = AuraPanel::default();
        let slot = MixerSlot::new(32).unwrap();
        assert!(panel.edit_send(slot, -20).is_none());
        panel.synchronize([AuraSend::new(-96, 241).unwrap(); 32]);
        assert!(panel.edit_send(slot, -96).is_none());
        let command = panel.edit_send(slot, -20).unwrap();
        assert_eq!(&command.report()[19..22], &[32, 20, 241]);
        assert_eq!(panel.send(slot).unwrap().level_db(), -20);
        assert_eq!(
            panel.send(MixerSlot::new(1).unwrap()).unwrap().level_db(),
            -96
        );
    }
    #[test]
    fn optional_send_controls_render_above_pan_in_every_mix_without_writes() {
        let ctx = egui::Context::default();
        ctx.data_mut(|data| data.insert_temp(egui::Id::new("show-auraverb-send"), true));
        let mut aura = AuraPanel::default();
        aura.synchronize([AuraSend::new(-17, 211).unwrap(); 32]);
        let mut routing = SharedRouting::new(None);
        for mix in Mix::ALL {
            let mut panel = crate::mixer::MixerPanel::new(mix);
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    assert!(
                        panel
                            .ui_with_aura(
                                ui,
                                true,
                                Color32::YELLOW,
                                &mut routing,
                                &[None; 8],
                                None,
                                Some(&mut aura)
                            )
                            .is_empty()
                    );
                });
            });
            let label = |name: &str| {
                output
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::epaint::Shape::Text(text) if text.galley.job.text == name => {
                            Some(text.pos.y)
                        }
                        _ => None,
                    })
                    .unwrap()
            };
            assert!(label("REVERB") < label("PAN"));
            assert_eq!(
                aura.send(MixerSlot::new(1).unwrap()).unwrap(),
                AuraSend::new(-17, 211).unwrap()
            );
        }
    }

    #[test]
    fn rendering_loaded_or_unavailable_values_never_writes() {
        let ctx = egui::Context::default();
        let mut panel = AuraPanel::default();
        let mut routing = SharedRouting::new(None);
        for known in [false, true] {
            if known {
                panel.synchronize([AuraSend::new(-23, 241).unwrap(); 32]);
                panel.synchronize_effect(
                    AuraConfig::from_bytes([0, 50, 50, 20, 100, 40, 50, 50, 20, 25, 1]).unwrap(),
                    [AuraReturn::from_raw(96).unwrap(); 4],
                );
            }
            let before = (panel.sends, panel.config, panel.returns);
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
                assert_eq!((panel.sends, panel.config, panel.returns), before);
            }
        }
    }
}
