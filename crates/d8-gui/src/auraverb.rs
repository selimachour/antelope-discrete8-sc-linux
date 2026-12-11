use crate::{
    channel_controls::{ChannelButton, ChannelSwitch},
    components::{ComponentSize, ControlAppearance, REVERB_COLOR},
    layout::MixerLayout,
    rotary::{Rotary, RotaryMode},
    routing::SharedRouting,
};
use d8_engine::{
    AuraConfig, AuraReturn, AuraSend, Command, InputType, MeterLevel, Mix, MixerSlot, SourceGroup,
};
use eframe::egui::{self, Color32, FontId, RichText, Sense, Stroke, Widget, vec2};

const SEND_ROW_GAP: f32 = 4.0;
#[derive(Clone, Copy)]
struct SendGeometry {
    layout: MixerLayout,
    width: f32,
    pixels_per_point: f32,
    row_height: f32,
    controls_height: f32,
}
fn send_rows(
    width: f32,
    height: f32,
    sizes: crate::layout::AuraMetrics,
    row_height: f32,
    controls_height: f32,
    scrollbar_height: f32,
) -> usize {
    let scrollbar = if sizes.row_width(16) > width {
        scrollbar_height
    } else {
        0.0
    };
    if sizes.row_width(32) > width
        && 2.0 * row_height + SEND_ROW_GAP + controls_height + scrollbar + 8.0 <= height
    {
        2
    } else {
        1
    }
}
#[derive(Default)]
pub struct AuraPanel {
    send_geometry: Option<SendGeometry>,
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
    pub fn edit_pan(&mut self, slot: MixerSlot, pan: i16) -> Option<Command> {
        let state = &mut self.sends.as_mut()?[usize::from(slot.number() - 1)];
        let next = state.with_pan(pan).ok()?;
        if *state == next {
            return None;
        }
        *state = next;
        Some(Command::aura_send(slot, next))
    }
    pub fn pan_knob(
        &mut self,
        ui: &mut egui::Ui,
        slot: MixerSlot,
        connected: bool,
        size: ComponentSize,
        appearance: ControlAppearance,
    ) -> Option<Command> {
        let pan = self.send(slot).and_then(|s| s.pan());
        let mut value = pan.unwrap_or(0);
        let changed = ui
            .add(
                Rotary::new(&mut value, -30..=30, RotaryMode::Pan)
                    .size(size)
                    .color(REVERB_COLOR)
                    .known(pan.is_some())
                    .appearance(ControlAppearance {
                        enabled: connected && pan.is_some(),
                        ..appearance
                    })
                    .name("AuraVerb send pan"),
            )
            .changed();
        if changed {
            self.edit_pan(slot, value)
        } else {
            None
        }
    }
    pub fn return_state(&self, mix: Mix) -> Option<AuraReturn> {
        self.returns.map(|states| states[mix.index()])
    }
    pub fn edit_return(&mut self, mix: Mix, next: AuraReturn) -> Option<Command> {
        let state = &mut self.returns.as_mut()?[mix.index()];
        if *state == next {
            return None;
        }
        *state = next;
        Some(Command::aura_return(mix.id(), next).expect("valid mix index"))
    }
    pub fn send_knob(
        &mut self,
        ui: &mut egui::Ui,
        slot: MixerSlot,
        connected: bool,
        size: ComponentSize,
        appearance: ControlAppearance,
    ) -> Option<Command> {
        let state = self.send(slot);
        let mut value = state.map_or(-96, |s| s.level_db());
        let changed = ui
            .add(
                Rotary::new(&mut value, -96..=0, RotaryMode::Send)
                    .size(size)
                    .color(REVERB_COLOR)
                    .known(state.is_some())
                    .appearance(ControlAppearance {
                        enabled: connected && state.is_some(),
                        ..appearance
                    })
                    .name("AuraVerb send"),
            )
            .changed();
        if changed {
            self.edit_send(slot, value)
        } else {
            None
        }
    }
    /// A mix return shares its fader and Mute components with ordinary strips.
    pub fn return_strip(
        &mut self,
        ui: &mut egui::Ui,
        mix: Mix,
        connected: bool,
        fader_height: f32,
        fader_top: f32,
    ) -> Option<Command> {
        let known = self.return_state(mix);
        let mut state = known.unwrap_or(AuraReturn::from_raw(96).unwrap());
        let sizes = MixerLayout::current(ui.ctx()).metrics();
        let size = ComponentSize::current(ui.ctx());
        egui::Frame::new()
            .fill(crate::layout::strip_fill(ui.visuals(), 32))
            .inner_margin(sizes.padding)
            .show(ui, |ui| {
                ui.set_width(sizes.strip_width);
                ui.spacing_mut().item_spacing = vec2(sizes.control_gap, sizes.control_gap);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("REV").size(sizes.heading).color(REVERB_COLOR));
                    // Keep the mute row aligned with input strips, without a source menu.
                    ui.add_space(30.0 + sizes.control_gap);
                    ui.add_enabled_ui(connected && known.is_some(), |ui| {
                        if ui
                            .add(ChannelButton {
                                size,
                                kind: ChannelSwitch::Mute,
                                on: state.muted(),
                                solo_excluded: false,
                                empty: false,
                            })
                            .on_hover_text("Mute AuraVerb return")
                            .clicked()
                        {
                            state = state.with_mute(!state.muted());
                        }
                        ui.add_space((fader_top - ui.cursor().top()).max(0.0));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x=sizes.fader_gap;
                            ui.scope(|ui| {
                                if state.muted(){ui.multiply_opacity(0.35);}
                                let mut value=state.level_db().max(-90);
                                if ui.add(crate::volume_fader::VolumeFader {value:&mut value,height:fader_height,minimum:-90}).on_hover_text("AuraVerb return level").changed(){state=state.with_level(value).unwrap();}
                            });
                            let levels=if connected {crate::meter::aura_levels(ui.ctx())} else {[None;3]};
                            ui.add(crate::meter::StereoLevelMeter {height:fader_height,width:sizes.meter_width,levels:[levels[1],levels[2]],clip_start:crate::meter::AURA_CLIP_START+1,label:"Shared AuraVerb stereo output · before this mix's return level"});
                        });
                        ui.scope(|ui| {
                            if state.muted(){ui.multiply_opacity(0.35);}
                            ui.label(if known.is_none(){"—".into()}else if state.level_db() < -90 {"−∞".into()}else{format!("{} dB",state.level_db())});
                        });
                    });
                });
            });
        self.edit_return(mix, state)
    }

    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        connected: bool,
        accent: Color32,
        routing: &mut SharedRouting,
        inputs: &[Option<InputType>; 8],
        meters: Option<&[MeterLevel; 32]>,
    ) -> Vec<Command> {
        let mut commands = Vec::new();
        let layout = MixerLayout::current(ui.ctx());
        let sizes = layout.aura_metrics();
        let viewport = ui.available_size();
        let pixels_per_point = ui.ctx().pixels_per_point();
        let scrollbar = ui.spacing().scroll.bar_width
            + ui.spacing().scroll.bar_inner_margin
            + ui.spacing().scroll.bar_outer_margin;
        let fallback_row = ui.fonts_mut(|fonts| {
            fonts.row_height(&FontId::proportional(sizes.heading))
                + fonts.row_height(&FontId::proportional(10.0))
        }) + 30.0
            + 2.0 * sizes.knob
            + 24.0
            + 7.0
            + 12.0
            + 2.0 * f32::from(sizes.padding);
        let fallback_controls =
            layout.component_size().room().y + 4.0 * layout.metrics().fader_width + 6.0 + 30.0;
        let geometry = self.send_geometry.filter(|g| {
            g.layout == layout
                && (g.width - viewport.x).abs() < 0.5
                && g.pixels_per_point == pixels_per_point
        });
        let rows = send_rows(
            viewport.x,
            viewport.y,
            sizes,
            geometry.map_or(fallback_row, |g| g.row_height),
            geometry.map_or(fallback_controls, |g| g.controls_height),
            scrollbar,
        );
        let mut measured_row = 0.0_f32;
        let mut controls_height = 0.0;
        let strip_root = ui.id().with("auraverb-send-strip");
        egui::ScrollArea::vertical()
            .scroll_source(crate::window_drag::scroll_source())
            .id_salt("aura-page")
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                crate::layout::centered_row(ui, "aura-sends", sizes.row_width(32 / rows), |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = SEND_ROW_GAP;
                        for row in 0..rows {
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = sizes.gap;
                                for index in row * (32 / rows)..(row + 1) * (32 / rows) {
                                    let card = ui
                                        .scope_builder(
                                            egui::UiBuilder::new().id(strip_root.with(index)),
                                            |ui| {
                                                ui.add(SendStrip {
                                                    panel: self,
                                                    routing: &mut *routing,
                                                    inputs,
                                                    meters,
                                                    commands: &mut commands,
                                                    slot: MixerSlot::new(index as u8 + 1).unwrap(),
                                                    connected,
                                                    accent,
                                                })
                                            },
                                        )
                                        .inner;
                                    measured_row = measured_row.max(card.rect.height());
                                }
                            });
                        }
                    });
                });
                let controls_top = ui.cursor().top();
                ui.add_space(6.0);
                ui.separator();
                ui.add_enabled_ui(connected && self.config.is_some(), |ui| {
                    if let Some(mut config) = self.config {
                        let before = config;
                        let available = ui.available_width();
                        let room_size = layout.component_size();
                        let knob_preset = ComponentSize::parameter_for_width(available, room_size);
                        let knob_size = knob_preset.rotary();
                        let row_width =
                            48.0 + 8.0 + 8.0 + 24.0 + room_size.room().x + 8.0 * knob_size;
                        crate::layout::centered_row(ui, "aura-parameters", row_width, |ui| {
                            ui.push_id("aura-enable", |ui| {
                                ui.set_width(48.0);
                                ui.vertical_centered(|ui| {
                                    ui.add_sized(
                                        [48.0, knob_preset.parameter_label_height()],
                                        egui::Label::new(
                                            RichText::new("REVERB").size(10.0).color(REVERB_COLOR),
                                        ),
                                    );
                                    let mut on = config.enabled();
                                    ui.add_space((knob_size - 28.0) * 0.5);
                                    if ui
                                        .add(EnableToggle {
                                            on: &mut on,
                                            accent: REVERB_COLOR,
                                        })
                                        .changed()
                                    {
                                        config = config.with_enabled(on);
                                    }
                                    ui.add_space((knob_size - 28.0) * 0.5);
                                    ui.label(if on { "ON" } else { "OFF" });
                                    crate::components::control_label(
                                        ui,
                                        "IN",
                                        Some(REVERB_COLOR),
                                        ComponentSize::Small,
                                    );
                                    ui.add(crate::meter::LevelMeter {
                                        height: 36.0,
                                        width: 7.0,
                                        level: crate::meter::aura_levels(ui.ctx())[0],
                                        clip_target: Some(crate::meter::AURA_CLIP_START),
                                        label: "AuraVerb mono input",
                                    });
                                });
                            });
                            ui.add_space(8.0);
                            for (name, index, lo, hi) in AuraConfig::FIELDS {
                                ui.push_id(index, |ui| {
                                    ui.set_width(knob_size);
                                    ui.vertical_centered(|ui| {
                                        if !config.enabled() {
                                            ui.multiply_opacity(0.4);
                                        }
                                        crate::components::parameter_label(ui, name, knob_preset);
                                        let mut value = i16::from(config.bytes()[index]);
                                        ui.add(
                                            Rotary::new(
                                                &mut value,
                                                i16::from(lo)..=i16::from(hi),
                                                if index == 9 {
                                                    RotaryMode::ReverbLevel
                                                } else {
                                                    RotaryMode::Parameter
                                                },
                                            )
                                            .size(knob_preset)
                                            .color(REVERB_COLOR)
                                            .name(name),
                                        );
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
                            ui.add_space(8.0);
                            ui.push_id("aura-output-meter", |ui| {
                                ui.set_width(24.0);
                                ui.vertical_centered(|ui| {
                                    ui.add_sized(
                                        [24.0, knob_preset.parameter_label_height()],
                                        egui::Label::new(
                                            egui::RichText::new("OUT")
                                                .size(9.0)
                                                .color(REVERB_COLOR),
                                        ),
                                    );
                                    let levels = crate::meter::aura_levels(ui.ctx());
                                    ui.add(crate::meter::StereoLevelMeter {
                                        height: knob_size,
                                        width: 16.0,
                                        levels: [levels[1], levels[2]],
                                        clip_start: crate::meter::AURA_CLIP_START + 1,
                                        label: "AuraVerb stereo output / return",
                                    });
                                });
                            });
                            ui.push_id("room-wireframe", |ui| {
                                ui.set_width(room_size.room().x);
                                if !config.enabled() {
                                    ui.multiply_opacity(0.4);
                                }
                                ui.add(crate::room::RoomDiagram {
                                    raw: config.bytes()[1],
                                    accent: REVERB_COLOR,
                                    size: room_size,
                                });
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
                    if let Some(mut returns) = self.returns {
                        let fixed_width =
                            96.0 + 48.0 + MixerLayout::current(ui.ctx()).metrics().button.x + 30.0;
                        let return_width = (ui.available_width() - fixed_width).clamp(100.0, 470.0);
                        crate::layout::centered_row(
                            ui,
                            "aura-returns-centered",
                            fixed_width + return_width,
                            |ui| {
                                egui::Grid::new("aura-returns")
                                    .min_col_width(0.0)
                                    .num_columns(4)
                                    .spacing(vec2(10.0, 2.0))
                                    .show(ui, |ui| {
                                        for mix in Mix::ALL {
                                            let index = mix.index();
                                            let state = &mut returns[index];
                                            let before = *state;
                                            ui.allocate_ui_with_layout(
                                                vec2(96.0, 20.0),
                                                egui::Layout::left_to_right(egui::Align::Center),
                                                |ui| {
                                                    ui.set_min_width(96.0);
                                                    ui.label(mix.name());
                                                },
                                            );
                                            let mut db = state.level_db().max(-90);
                                            if ui
                                                .add(crate::volume_fader::HorizontalVolumeFader {
                                                    value: &mut db,
                                                    width: return_width,
                                                    minimum: -90,
                                                })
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
                                            if ui
                                                .add(ChannelButton {
                                                    size: ComponentSize::current(ui.ctx()),
                                                    kind: ChannelSwitch::Mute,
                                                    on: state.muted(),
                                                    solo_excluded: false,
                                                    empty: false,
                                                })
                                                .on_hover_text("Mute AuraVerb return")
                                                .clicked()
                                            {
                                                *state = state.with_mute(!state.muted());
                                            }
                                            ui.end_row();
                                            if *state != before {
                                                commands.push(
                                                    Command::aura_return(mix.id(), *state).unwrap(),
                                                );
                                            }
                                        }
                                    });
                            },
                        );
                        self.returns = Some(returns);
                    } else {
                        ui.weak("Returns unavailable");
                    }
                });
                controls_height = (ui.min_rect().bottom() - controls_top).max(0.0);
            });
        self.send_geometry = Some(SendGeometry {
            layout,
            width: viewport.x,
            pixels_per_point,
            row_height: measured_row,
            controls_height,
        });
        if send_rows(
            viewport.x,
            viewport.y,
            sizes,
            measured_row,
            controls_height,
            scrollbar,
        ) != rows
        {
            ui.ctx().request_repaint();
        }
        commands
    }
}
/// The same strip component is used for every slot in either row arrangement.
struct SendStrip<'a> {
    panel: &'a mut AuraPanel,
    routing: &'a mut SharedRouting,
    inputs: &'a [Option<InputType>; 8],
    meters: Option<&'a [MeterLevel; 32]>,
    commands: &'a mut Vec<Command>,
    slot: MixerSlot,
    connected: bool,
    accent: Color32,
}
impl Widget for SendStrip<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let Self {
            panel,
            routing,
            inputs,
            meters,
            commands,
            slot,
            connected,
            accent,
        } = self;
        let sizes = MixerLayout::current(ui.ctx()).aura_metrics();
        let index = usize::from(slot.number() - 1);
        let empty = routing
            .source(slot)
            .is_some_and(|s| s.group() == SourceGroup::Mute);
        egui::Frame::new()
            .fill(crate::layout::strip_fill(ui.visuals(), index))
            .inner_margin(sizes.padding)
            .show(ui, |ui| {
                ui.set_width(sizes.width);
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.vertical_centered(|ui| {
                    crate::components::channel_label(
                        ui,
                        slot.number(),
                        accent,
                        ComponentSize::Small,
                    );
                    commands.extend(routing.selector_sized(
                        ui,
                        slot,
                        connected,
                        inputs,
                        ComponentSize::Small,
                    ));
                    crate::components::control_label(
                        ui,
                        "SEND",
                        Some(REVERB_COLOR),
                        ComponentSize::Small,
                    );
                    if let Some(command) = panel.send_knob(
                        ui,
                        slot,
                        connected,
                        ComponentSize::Small,
                        ControlAppearance::faded(empty),
                    ) {
                        commands.push(command);
                    }
                    ui.add(crate::meter::MiniLevelMeter {
                        width: sizes.knob,
                        level: meters.map(|m| m[index]),
                        input: index,
                    });
                    crate::components::control_label(
                        ui,
                        "PAN",
                        Some(REVERB_COLOR),
                        ComponentSize::Small,
                    );
                    if let Some(command) = panel.pan_knob(
                        ui,
                        slot,
                        connected,
                        ComponentSize::Small,
                        ControlAppearance::faded(empty),
                    ) {
                        commands.push(command);
                    }
                });
            })
            .response
    }
}

struct EnableToggle<'a> {
    on: &'a mut bool,
    accent: Color32,
}
impl Widget for EnableToggle<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let (rect, mut response) = ui.allocate_exact_size(vec2(44.0, 28.0), Sense::click());
        if response.clicked() {
            *self.on = !*self.on;
            response.mark_changed();
        }
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Checkbox,
                ui.is_enabled(),
                if *self.on {
                    "AuraVerb enabled"
                } else {
                    "AuraVerb disabled"
                },
            )
        });
        let visuals = ui.style().interact(&response);
        ui.painter().rect(
            rect,
            14,
            if *self.on {
                self.accent.gamma_multiply(0.65)
            } else {
                ui.visuals().faint_bg_color
            },
            Stroke::new(
                if response.has_focus() {
                    2.0_f32
                } else {
                    1.0_f32
                },
                visuals.fg_stroke.color,
            ),
            egui::StrokeKind::Inside,
        );
        let center = egui::pos2(
            if *self.on {
                rect.right() - 14.0
            } else {
                rect.left() + 14.0
            },
            rect.center().y,
        );
        ui.painter()
            .circle_filled(center, 10.0, ui.visuals().text_color());
        response.on_hover_text("Enable AuraVerb")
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
#[cfg(test)]
mod tests {
    use super::*;
    fn send_centers(output: &egui::FullOutput, layout: MixerLayout) -> Vec<egui::Pos2> {
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::epaint::Shape::Circle(circle)
                    if (circle.radius - layout.aura_metrics().knob * 0.35).abs() < 0.01 =>
                {
                    Some(circle.center)
                }
                _ => None,
            })
            .step_by(2)
            .collect()
    }
    #[test]
    fn send_pan_edits_preserve_level_and_other_slots() {
        let mut panel = AuraPanel::default();
        let slot = MixerSlot::new(2).unwrap();
        assert!(panel.edit_pan(slot, 12).is_none());
        let original = AuraSend::new(-23, 32).unwrap();
        panel.synchronize([original; 32]);
        for pan in [-30, -12, 0, 17, 30] {
            let command = panel.edit_pan(slot, pan).unwrap();
            assert_eq!(&command.report()[19..22], &[2, 23, (pan + 32) as u8]);
            assert_eq!(panel.send(slot).unwrap().pan(), Some(pan));
            assert_eq!(panel.send(MixerSlot::new(1).unwrap()), Some(original));
        }
        assert!(panel.edit_pan(slot, 31).is_none());
        assert!(panel.edit_pan(slot, 30).is_none());
    }

    #[test]
    fn disabled_reverb_dims_parameters_without_locking_edits_or_writing_on_render() {
        let mut colors = Vec::new();
        for enabled in [true, false] {
            let ctx = egui::Context::default();
            let snapshot = d8_engine::SimulatedTransport::default().snapshot();
            let mut panel = AuraPanel::default();
            panel.synchronize(snapshot.aura_sends);
            panel.synchronize_effect(
                snapshot.aura_config.with_enabled(enabled),
                snapshot.aura_returns,
            );
            let mut routing = SharedRouting::new(None);
            let mut draw = |events| {
                let mut commands = Vec::new();
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            vec2(1000.0, 700.0),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            commands = panel.ui(
                                ui,
                                true,
                                Color32::CYAN,
                                &mut routing,
                                &[Some(InputType::Mic); 8],
                                None,
                            );
                        });
                    },
                );
                (output, commands)
            };
            draw(vec![]);
            let (output, commands) = draw(vec![]);
            assert!(commands.is_empty());
            let circle = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::epaint::Shape::Circle(c) if c.radius > 15.0 => Some(c),
                    _ => None,
                })
                .min_by(|a, b| a.center.x.total_cmp(&b.center.x))
                .unwrap();
            colors.push(circle.fill.a());
            let center = circle.center;
            draw(vec![egui::Event::PointerMoved(center)]);
            let (_, commands) = draw(vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: vec2(0.0, 1.0),
                modifiers: egui::Modifiers::NONE,
            }]);
            assert_eq!(commands.len(), 1);
            assert_eq!(panel.config.unwrap().enabled(), enabled);
            assert!(panel.config.unwrap().bytes()[2] > snapshot.aura_config.bytes()[2]);
        }
        assert!(colors[1] < colors[0]);
    }

    #[test]
    fn mix_return_strip_preserves_sentinels_and_edits_only_its_shared_return() {
        for mix in Mix::ALL {
            let ctx = egui::Context::default();
            let snapshot = d8_engine::SimulatedTransport::default().snapshot();
            let mut panel = AuraPanel::default();
            let mut returns = snapshot.aura_returns;
            returns[mix.index()] = AuraReturn::from_raw(96).unwrap();
            panel.synchronize_effect(snapshot.aura_config, returns);
            let mut draw = |events, connected| {
                let mut command = None;
                let output = ctx.run(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            command = panel.return_strip(ui, mix, connected, 140.0, 150.0);
                        });
                    },
                );
                (output, command)
            };
            draw(vec![], true);
            let (output, command) = draw(vec![], true);
            assert!(command.is_none());
            let mute = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::epaint::Shape::Text(t) if t.galley.job.text == "M" => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .unwrap();
            draw(vec![egui::Event::PointerMoved(mute)], true);
            draw(
                vec![egui::Event::PointerButton {
                    pos: mute,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                }],
                true,
            );
            let (_, command) = draw(
                vec![egui::Event::PointerButton {
                    pos: mute,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                true,
            );
            let expected = returns[mix.index()].with_mute(true);
            assert_eq!(
                command,
                Some(Command::aura_return(mix.id(), expected).unwrap())
            );
            // The fader minimum and displayed infinity never normalize a loaded96.
            assert_eq!(panel.return_state(mix), Some(expected));
            for other in Mix::ALL {
                if other != mix {
                    assert_eq!(panel.return_state(other), Some(returns[other.index()]));
                }
            }
        }
    }

    #[test]
    fn sends_wrap_into_sixteen_columns_only_when_width_and_height_require_it() {
        for layout in MixerLayout::ALL {
            let ctx = egui::Context::default();
            layout.install(&ctx);
            let mut panel = AuraPanel::default();
            let mut routing = SharedRouting::new(None);
            let snapshot = d8_engine::SimulatedTransport::default().snapshot();
            panel.synchronize(snapshot.aura_sends);
            panel.synchronize_effect(snapshot.aura_config, snapshot.aura_returns);
            let before = (panel.sends, panel.config, panel.returns);
            for (width, height, two_rows) in [
                (1000.0, 400.0, false),
                (1000.0, 820.0, true),
                (2000.0, 820.0, false),
                (1000.0, 820.0, true),
                (1000.0, 400.0, false),
            ] {
                let mut output = None;
                for _ in 0..3 {
                    output = Some(ctx.run(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                vec2(width, height),
                            )),
                            ..Default::default()
                        },
                        |ctx| {
                            egui::CentralPanel::default().show(ctx, |ui| {
                                assert!(
                                    panel
                                        .ui(
                                            ui,
                                            true,
                                            Color32::YELLOW,
                                            &mut routing,
                                            &[None; 8],
                                            None
                                        )
                                        .is_empty()
                                );
                            });
                        },
                    ));
                }
                let output = output.unwrap();
                let centers = send_centers(&output, layout);
                if two_rows {
                    assert_eq!(centers.len(), 32, "all input knobs must be visible");
                    assert!(
                        centers[..16]
                            .iter()
                            .all(|p| (p.y - centers[0].y).abs() < 0.01)
                    );
                    assert!(
                        centers[16..]
                            .iter()
                            .all(|p| (p.y - centers[16].y).abs() < 0.01)
                    );
                    assert!(centers[16].y > centers[0].y);
                    for i in 0..16 {
                        assert!((centers[i].x - centers[i + 16].x).abs() < 0.01);
                    }
                    for name in ["Color", "Reverb Level", "Headphones 2"] {
                        let shape=output.shapes.iter().find(|shape|matches!(&shape.shape,egui::epaint::Shape::Text(text) if text.galley.job.text==name)).unwrap();
                        let egui::epaint::Shape::Text(text) = &shape.shape else {
                            unreachable!()
                        };
                        assert!(
                            shape.clip_rect.contains(text.visual_bounding_rect().max),
                            "controls below the sends must remain visible"
                        );
                    }
                } else {
                    assert!(centers.iter().all(|p| (p.y - centers[0].y).abs() < 0.01));
                }
                assert_eq!((panel.sends, panel.config, panel.returns), before);
            }
        }
    }
    #[test]
    fn resizing_retains_channel17_focus_and_edits_the_right_send_with_row2_meter_mapping() {
        let layout = MixerLayout::Regular;
        let ctx = egui::Context::default();
        layout.install(&ctx);
        let mut panel = AuraPanel::default();
        let mut routing = SharedRouting::new(None);
        let snapshot = d8_engine::SimulatedTransport::default().snapshot();
        panel.synchronize(std::array::from_fn(|i| {
            AuraSend::new(-30, i as u8 * 3).unwrap()
        }));
        panel.synchronize_effect(snapshot.aura_config, snapshot.aura_returns);
        let mut levels = [MeterLevel::FLOOR; 32];
        levels[31] = MeterLevel::from_raw(6);
        let mut draw = |height, events| {
            let mut commands = Vec::new();
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(1000.0, height),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        commands = panel.ui(
                            ui,
                            true,
                            Color32::YELLOW,
                            &mut routing,
                            &[None; 8],
                            Some(&levels),
                        );
                    });
                },
            );
            (commands, output)
        };
        for _ in 0..3 {
            assert!(draw(820.0, vec![]).0.is_empty());
        }
        let (_, output) = draw(820.0, vec![]);
        let centers = send_centers(&output, layout);
        assert_eq!(centers.len(), 32);
        let green = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::epaint::Shape::Rect(rect) if rect.fill == Color32::from_rgb(47, 191, 104) => {
                    Some(rect.rect)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(!green.is_empty());
        assert!(green.iter().all(|r| r.center().y > centers[31].y
            && (r.center().x - centers[31].x).abs() < layout.aura_metrics().knob * 0.5));
        let point = centers[16];
        draw(820.0, vec![egui::Event::PointerMoved(point)]);
        for pressed in [true, false] {
            assert!(
                draw(
                    820.0,
                    vec![egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE
                    }]
                )
                .0
                .is_empty()
            );
        }
        let focus = ctx.memory(|m| m.focused()).unwrap();
        for height in [400.0, 820.0] {
            for _ in 0..3 {
                assert!(draw(height, vec![]).0.is_empty());
                assert_eq!(ctx.memory(|m| m.focused()), Some(focus));
            }
        }
        let (commands, _) = draw(
            820.0,
            vec![egui::Event::Key {
                key: egui::Key::ArrowUp,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(
            commands,
            vec![Command::aura_send(
                MixerSlot::new(17).unwrap(),
                AuraSend::new(-29, 48).unwrap()
            )]
        );
        for slot in 1..=32 {
            assert_eq!(
                panel.send(MixerSlot::new(slot).unwrap()).unwrap(),
                AuraSend::new(if slot == 17 { -29 } else { -30 }, (slot - 1) * 3).unwrap()
            );
        }
    }

    #[test]
    fn return_groups_are_centered_and_aligned_in_every_layout_without_writes() {
        for layout in MixerLayout::ALL {
            for width in [768.0, 1100.0] {
                let ctx = egui::Context::default();
                layout.install(&ctx);
                let mut panel = AuraPanel::default();
                let mut routing = SharedRouting::new(None);
                let snapshot = d8_engine::SimulatedTransport::default().snapshot();
                panel.synchronize(snapshot.aura_sends);
                panel.synchronize_effect(snapshot.aura_config, snapshot.aura_returns);
                let mut output = None;
                for _ in 0..3 {
                    output = Some(ctx.run(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                vec2(width, 650.0),
                            )),
                            ..Default::default()
                        },
                        |ctx| {
                            egui::CentralPanel::default().show(ctx, |ui| {
                                assert!(
                                    panel
                                        .ui(
                                            ui,
                                            true,
                                            Color32::YELLOW,
                                            &mut routing,
                                            &[None; 8],
                                            None
                                        )
                                        .is_empty()
                                );
                            });
                        },
                    ));
                }
                let output = output.unwrap();
                let label = output
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::epaint::Shape::Text(text) if text.galley.job.text == "Monitor 1" => {
                            Some(text.visual_bounding_rect())
                        }
                        _ => None,
                    })
                    .unwrap();
                let mute_centers = output
                    .shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::epaint::Shape::Text(text) if text.galley.job.text == "M" => {
                            Some(text.visual_bounding_rect().center())
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                assert_eq!(mute_centers.len(), 4);
                let mut right = None;
                for point in mute_centers {
                    let button = output
                        .shapes
                        .iter()
                        .filter_map(|shape| match &shape.shape {
                            egui::epaint::Shape::Rect(rect) if rect.rect.contains(point) => {
                                Some(rect.rect)
                            }
                            _ => None,
                        })
                        .min_by(|a, b| a.area().total_cmp(&b.area()))
                        .unwrap();
                    assert!(right.is_none_or(|x: f32| (x - button.right()).abs() < 0.01));
                    right = Some(button.right());
                }
                assert!(
                    ((label.left() + right.unwrap()) * 0.5 - width * 0.5).abs() < 2.0,
                    "{} width {width}: label {label:?}, right {right:?}",
                    layout.name()
                );
                let toggle = output
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::epaint::Shape::Rect(rect) if rect.rect.size() == vec2(44.0, 28.0) => {
                            Some(rect.rect)
                        }
                        _ => None,
                    })
                    .unwrap();
                let color = output
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::epaint::Shape::Text(text) if text.galley.job.text == "Color" => {
                            Some(text.visual_bounding_rect())
                        }
                        _ => None,
                    })
                    .unwrap();
                assert!(color.left() - toggle.right() > 8.0, "gap before Color");
            }
        }
    }

    #[test]
    fn enable_toggle_changes_only_enabled_and_disabled_controls_never_write() {
        let ctx = egui::Context::default();
        let mut panel = AuraPanel::default();
        let mut routing = SharedRouting::new(None);
        let mut bytes = d8_engine::SimulatedTransport::default()
            .snapshot()
            .aura_config
            .bytes();
        bytes[4] = 77;
        panel.synchronize_effect(
            AuraConfig::from_bytes(bytes).unwrap(),
            [AuraReturn::from_raw(96).unwrap(); 4],
        );
        let mut draw = |connected, events| {
            let mut commands = Vec::new();
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(1000.0, 650.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        commands = panel.ui(
                            ui,
                            connected,
                            Color32::YELLOW,
                            &mut routing,
                            &[None; 8],
                            None,
                        );
                    });
                },
            );
            (commands, output, panel.config.unwrap())
        };
        let (commands, output, _) = draw(true, vec![]);
        assert!(commands.is_empty());
        let point = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::epaint::Shape::Rect(rect) if rect.rect.size() == vec2(44.0, 28.0) => {
                    Some(rect.rect.center())
                }
                _ => None,
            })
            .unwrap();
        for on in [false, true] {
            draw(true, vec![egui::Event::PointerMoved(point)]);
            draw(
                true,
                vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            let (commands, _, config) = draw(
                true,
                vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            assert_eq!(commands.len(), 1);
            assert_eq!(config.enabled(), on);
            assert_eq!(&config.bytes()[..10], &bytes[..10]);
            assert_eq!(commands[0], Command::aura_config(config));
        }
        for pressed in [true, false] {
            assert!(
                draw(
                    false,
                    vec![
                        egui::Event::PointerMoved(point),
                        egui::Event::PointerButton {
                            pos: point,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE
                        }
                    ]
                )
                .0
                .is_empty()
            );
        }
        assert!(draw(false, vec![]).2.enabled());
    }

    #[test]
    fn compact_strips_show_measured_input_and_parameters_are_centered() {
        for layout in MixerLayout::ALL {
            let ctx = egui::Context::default();
            layout.install(&ctx);
            let mut panel = AuraPanel::default();
            let mut routing = SharedRouting::new(None);
            let snapshot = d8_engine::SimulatedTransport::default().snapshot();
            panel.synchronize(snapshot.aura_sends);
            panel.synchronize_effect(snapshot.aura_config, snapshot.aura_returns);
            routing.synchronize(snapshot.routing, true);
            let mut levels = [MeterLevel::FLOOR; 32];
            levels[1] = MeterLevel::from_raw(6);
            let mut draw = |width, meters| {
                ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            vec2(width, 650.0),
                        )),
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            assert!(
                                panel
                                    .ui(
                                        ui,
                                        true,
                                        Color32::YELLOW,
                                        &mut routing,
                                        &[Some(InputType::Mic); 8],
                                        meters
                                    )
                                    .is_empty()
                            );
                        });
                    },
                )
            };
            let output = draw(768.0, Some(&levels));
            let headings=output.shapes.iter().filter(|shape|matches!(&shape.shape,egui::epaint::Shape::Text(text) if text.pos.y<30.0 && text.galley.job.text.len()==2 && text.galley.job.text.parse::<u8>().is_ok() && shape.clip_rect.contains(text.pos+text.galley.size()))).count();
            assert!(
                headings >= 14,
                "{headings} visible input headings for {}",
                layout.name()
            );
            let knob_centers = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::epaint::Shape::Circle(circle)
                        if (circle.radius - layout.aura_metrics().knob * 0.35).abs() < 0.01 =>
                    {
                        Some(circle.center.x)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            let input2_center = knob_centers[2];
            let green = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::epaint::Shape::Rect(rect)
                        if rect.fill == Color32::from_rgb(47, 191, 104) =>
                    {
                        Some(rect.rect)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert!(!green.is_empty());
            assert!(
                green.iter().all(|r| (r.height() - 7.0).abs() < 0.01
                    && (r.center().x - input2_center).abs() < layout.aura_metrics().knob * 0.5),
                "{} green {green:?}, input2 center {input2_center}",
                layout.name()
            );
            assert!(!draw(768.0,None).shapes.iter().any(|shape|matches!(&shape.shape,egui::epaint::Shape::Rect(rect) if rect.fill==Color32::from_rgb(47,191,104))));
            let output = draw(1100.0, None);
            let center = |label: &str| {
                output
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::epaint::Shape::Text(text) if text.galley.job.text == label => {
                            Some(text.visual_bounding_rect().center().x)
                        }
                        _ => None,
                    })
                    .unwrap()
            };
            assert!(center("REVERB") < center("Color"));
            let parameter_size =
                ComponentSize::parameter_for_width(1084.0, layout.component_size());
            let right = center("Reverb Level")
                + parameter_size.rotary() * 0.5
                + 8.0
                + 24.0
                + layout.component_size().room().x;
            assert!(((center("REVERB") - 24.0 + right) * 0.5 - 550.0).abs() < 2.0);
        }
    }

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
            assert!(label("REV") < label("PAN"));
            assert_eq!(
                aura.send(MixerSlot::new(1).unwrap()).unwrap(),
                AuraSend::new(-17, 211).unwrap()
            );
        }
    }

    #[test]
    fn room_diagram_fits_beside_reverb_level_at_regular_window_width_without_writes() {
        let ctx = egui::Context::default();
        let mut panel = AuraPanel::default();
        let mut routing = SharedRouting::new(None);
        let snapshot = d8_engine::SimulatedTransport::default().snapshot();
        panel.synchronize_effect(snapshot.aura_config, snapshot.aura_returns);
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(768.0, 600.0),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    assert!(
                        panel
                            .ui(ui, true, Color32::YELLOW, &mut routing, &[None; 8], None)
                            .is_empty()
                    );
                });
            },
        );
        let text_rect = |label: &str| {
            output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::epaint::Shape::Text(text) if text.galley.job.text == label => {
                        let rect = egui::Rect::from_min_size(text.pos, text.galley.size());
                        assert!(
                            shape.clip_rect.contains(rect.min)
                                && shape.clip_rect.contains(rect.max),
                            "{label} must be visible"
                        );
                        Some(rect)
                    }
                    _ => None,
                })
                .unwrap()
        };
        let reverb = text_rect("Reverb Level");
        let room_label = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::epaint::Shape::Text(text)
                    if text.galley.job.text == "25" && text.pos.y > reverb.bottom() =>
                {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            })
            .unwrap();
        assert!(room_label.left() > reverb.right());
        assert!(!output.shapes.iter().any(|shape|matches!(&shape.shape,egui::epaint::Shape::Text(text) if text.galley.job.text=="Room")));
        text_rect("Color");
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
                                .ui(
                                    ui,
                                    connected,
                                    Color32::YELLOW,
                                    &mut routing,
                                    &[None; 8],
                                    None
                                )
                                .is_empty()
                        );
                    });
                });
                assert_eq!((panel.sends, panel.config, panel.returns), before);
            }
        }
    }
}
