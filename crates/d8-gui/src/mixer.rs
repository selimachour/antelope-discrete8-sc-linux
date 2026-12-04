use crate::{
    meter::LevelMeter, pan_dial::PanDial, pending::PendingCommands, routing::SharedRouting,
    volume_fader::VolumeFader,
};
use d8_engine::{
    Command, CommandKey, CommandKind, InputType, Mix, MixerSlot, MixerState, SourceGroup,
};
use eframe::egui::{self, Color32, RichText};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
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

impl From<MixerState> for Strip {
    fn from(state: MixerState) -> Self {
        Self {
            volume_db: i16::from(state.volume_db()),
            pan: i16::from(state.pan()),
            mute: state.mute(),
            solo: state.solo(),
        }
    }
}

#[derive(Default)]
pub struct MixerPanel {
    mix: Mix,
    strips: [Strip; 32],
    scroll_to: Option<usize>,
    scroll_offset: f32,
    last_layout: Option<crate::layout::MixerLayout>,
    active: [bool; 32],
    deferred: [bool; 32],
    edited: [Option<Instant>; 32],
    waits: [Option<Instant>; 32],
}

impl MixerPanel {
    pub fn new(mix: Mix) -> Self {
        Self {
            mix,
            ..Self::default()
        }
    }

    pub fn synchronize(&mut self, states: [MixerState; 32]) {
        self.strips = states.map(Strip::from);
        self.active.fill(false);
        self.deferred.fill(false);
        self.edited.fill(None);
        self.waits.fill(None);
    }

    pub fn state(&self, slot: MixerSlot) -> MixerState {
        let strip = self.strips[usize::from(slot.number() - 1)];
        MixerState::new(strip.volume_db, strip.pan)
            .expect("bounded strip")
            .with_mute(strip.mute)
            .with_solo(strip.solo)
    }
    pub fn edit(&mut self, slot: MixerSlot, state: MixerState) -> Option<Command> {
        if self.state(slot) == state {
            return None;
        }
        self.strips[usize::from(slot.number() - 1)] = Strip::from(state);
        let command = Command::mixer(self.mix, slot, state);
        self.protect(command, Instant::now());
        Some(command)
    }

    pub fn protect(&mut self, command: Command, now: Instant) {
        if let CommandKind::Mixer { mix, slot, .. } = command.kind()
            && mix == self.mix
        {
            let index = usize::from(slot.number() - 1);
            self.edited[index] = Some(now);
            self.waits[index] = Some(now + Duration::from_secs(1));
        }
    }
    pub fn set_interacting(&mut self, slot: MixerSlot, active: bool) {
        self.active[usize::from(slot.number() - 1)] = active;
    }
    pub fn end_interaction(&mut self) {
        self.active.fill(false);
    }
    pub fn readback_paused(&mut self) {
        self.waits.fill(None);
        self.deferred.fill(false);
    }
    pub fn waiting(&self) -> bool {
        let now = Instant::now();
        self.waits
            .iter()
            .any(|deadline| deadline.is_some_and(|deadline| now < deadline))
            || self.deferred.iter().any(|waiting| *waiting)
    }

    pub fn observe(
        &mut self,
        states: [MixerState; 32],
        pending: &PendingCommands,
        in_flight: Option<CommandKey>,
        requested: Instant,
        now: Instant,
    ) {
        for (index, state) in states.into_iter().enumerate() {
            let key = CommandKey::Mixer {
                mix: self.mix,
                slot: MixerSlot::new(index as u8 + 1).expect("32 strips"),
            };
            if self.active[index]
                || pending.contains(key)
                || in_flight == Some(key)
                || self.edited[index].is_some_and(|edited| requested < edited)
            {
                self.deferred[index] = true;
                continue;
            }
            let observed = Strip::from(state);
            if observed == self.strips[index]
                || self.waits[index].is_none_or(|deadline| now >= deadline)
            {
                self.strips[index] = observed;
                self.waits[index] = None;
                self.deferred[index] = false;
            }
        }
    }

    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        connected: bool,
        accent: Color32,
        routing: &mut SharedRouting,
        preamp_inputs: &[Option<InputType>; 8],
        meters: Option<&[d8_engine::MeterLevel; 32]>,
    ) -> Vec<Command> {
        let layout = crate::layout::MixerLayout::current(ui.ctx());
        let sizes = layout.metrics();
        if let Some(old) = self.last_layout
            && old != layout
        {
            let old = old.metrics();
            let pitch = |s: crate::layout::Metrics| {
                s.strip_width + 2.0 * f32::from(s.padding) + s.strip_gap
            };
            self.scroll_offset *= pitch(sizes) / pitch(old);
        }
        self.last_layout = Some(layout);
        ui.spacing_mut().item_spacing.y = 2.0;
        let mut commands = Vec::new();
        let before = self.strips;
        self.active.fill(false);
        let any_solo = self.strips.iter().any(|strip| strip.solo);
        let mut clear_mutes = false;
        let mut clear_solos = false;
        let scroll_to = self.scroll_to.take();
        let fader_height = (ui.available_height() - 298.0).clamp(100.0, 190.0);
        let scroll=egui::ScrollArea::both()
            .max_height((ui.available_height()-58.0).max(180.0))
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .horizontal_scroll_offset(self.scroll_offset)
            .id_salt(("mix-strips", self.mix.id()))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = sizes.strip_gap;
                    for (index, strip) in self.strips.iter_mut().enumerate() {
                        let slot = MixerSlot::new(index as u8 + 1).expect("32 strips");
                        let active = &mut self.active[index];
                        let indirectly_muted = any_solo && !strip.solo;
                        let empty = routing.source(slot).is_some_and(|s|s.group()==SourceGroup::Mute);
                        let stripe = ui.visuals().faint_bg_color.lerp_to_gamma(
                            if ui.visuals().dark_mode { Color32::WHITE } else { Color32::BLACK },
                            if index % 2 == 0 { 0.015 } else { 0.04 },
                        );
                        let card = ui
                            .push_id((self.mix.id(), index), |ui| {
                                egui::Frame::new()
                                    .fill(stripe)
                                    .inner_margin(sizes.padding)
                                    .show(ui, |ui| {
                                        ui.set_width(sizes.strip_width);
                                        if layout==crate::layout::MixerLayout::Condensed { ui.style_mut().override_font_id=Some(egui::FontId::proportional(11.0)); }
                                        ui.spacing_mut().item_spacing = egui::vec2(sizes.control_gap,sizes.control_gap);
                                        ui.vertical_centered(|ui| {
                                            ui.label(
                                                RichText::new(format!("{:02}", slot.number()))
                                                    .size(sizes.heading)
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
                                                    if layout==crate::layout::MixerLayout::Condensed {ui.spacing_mut().item_spacing.x=3.0;}
                                                    let mute = switch_button(ui, "M", strip.mute, true, indirectly_muted, empty)
                                                        .on_hover_text(if indirectly_muted {"Silenced by solo on another channel. The red border does not change this Mute flag. Ctrl-click: clear every mute in this mix"} else {"Mute · Ctrl-click: clear every mute in this mix"});
                                                    if mute.clicked() {
                                                        if ui.input(|i| i.modifiers.ctrl) { clear_mutes = true; }
                                                        else { strip.mute = !strip.mute; }
                                                    }
                                                    let solo = switch_button(ui, "S", strip.solo, false, false, empty)
                                                        .on_hover_text("Solo · Ctrl-click: clear every solo in this mix");
                                                    if solo.clicked() {
                                                        if ui.input(|i| i.modifiers.ctrl) { clear_solos = true; }
                                                        else { strip.solo = !strip.solo; }
                                                    }
                                                });
                                                ui.add_space(3.0);
                                                ui.label(RichText::new("PAN").size(10.0).weak());
                                                *active |= ui.scope(|ui| { if empty {ui.multiply_opacity(0.5);}
                                                    ui.add(PanDial { value: &mut strip.pan, accent })
                                                }).inner.dragged();
                                                ui.add_space(4.0);
                                                let opacity = if empty { 0.08 } else if strip.mute || indirectly_muted { 0.35 } else { 1.0 };
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x=sizes.fader_gap;
                                                    ui.scope(|ui| {
                                                        ui.multiply_opacity(opacity);
                                                        *active |= ui.add(VolumeFader { value: &mut strip.volume_db, height: fader_height, minimum: MixerState::VOLUME_MIN })
                                                            .on_hover_text(format!("{} · channel {} volume", self.mix.name(), slot.number())).dragged();
                                                    });
                                                    // Shared input tap: never synthesize or fade it from per-mix controls.
                                                    ui.add(LevelMeter {height:fader_height, width:sizes.meter_width, clip_target:Some(index), level:meters.map(|levels| levels[index]), label:"Shared input · before mix fader/pan"});
                                                });
                                                ui.scope(|ui| {
                                                    ui.multiply_opacity(opacity);
                                                    ui.spacing_mut().interact_size.x=sizes.strip_width;
                                                    let response=ui.add(
                                                        egui::DragValue::new(&mut strip.volume_db)
                                                            .range(MixerState::VOLUME_MIN..=MixerState::VOLUME_MAX)
                                                            .speed(1.0).suffix(if layout==crate::layout::MixerLayout::Condensed {""} else {" dB"}),
                                                    );
                                                    *active |= response.dragged() || (response.has_focus() && ui.ctx().wants_keyboard_input());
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
        self.scroll_offset = scroll.state.offset.x;
        self.navigator(
            ui,
            accent,
            meters,
            scroll.content_size.x,
            scroll.inner_rect.width(),
        );
        if connected {
            self.clear_switches(clear_mutes, clear_solos);
            commands.extend(self.changed_commands(&before));
            for command in &commands {
                self.protect(*command, Instant::now());
            }
        }
        commands
    }

    fn navigator(
        &mut self,
        ui: &mut egui::Ui,
        accent: Color32,
        meters: Option<&[d8_engine::MeterLevel; 32]>,
        content: f32,
        viewport: f32,
    ) {
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), 48.0),
            egui::Sense::click_and_drag(),
        );
        let cell = rect.width() / 32.0;
        for index in 0..32 {
            let tile = egui::Rect::from_min_size(
                rect.min + egui::vec2(index as f32 * cell, 0.0),
                egui::vec2(cell, rect.height()),
            );
            ui.painter().rect_filled(
                tile,
                0,
                ui.visuals()
                    .faint_bg_color
                    .lerp_to_gamma(accent, if index % 2 == 0 { 0.035 } else { 0.09 }),
            );
            ui.painter().vline(
                tile.right(),
                tile.y_range(),
                egui::Stroke::new(1.0_f32, ui.visuals().weak_text_color().gamma_multiply(0.18)),
            );
            ui.painter().text(
                egui::pos2(tile.center().x, tile.bottom() - 7.0),
                egui::Align2::CENTER_CENTER,
                format!("{}", index + 1),
                egui::FontId::monospace(9.0),
                ui.visuals().text_color(),
            );
            let meter = egui::Rect::from_min_size(
                egui::pos2(tile.center().x - 1.5, tile.top() + 3.0),
                egui::vec2(3.0, 30.0),
            );
            ui.put(
                meter,
                LevelMeter {
                    height: 30.0,
                    clip_target: Some(index),
                    width: 3.0,
                    level: meters.map(|m| m[index]),
                    label: "Input signal · mixer navigator",
                },
            );
        }
        let total = content.max(viewport).max(1.0);
        if response.contains_pointer() {
            let wheel: f32 = crate::routing::take_wheel(ui)
                .into_iter()
                .map(|(amount, _)| amount)
                .sum();
            if wheel != 0.0 {
                self.scroll_offset = (self.scroll_offset + wheel * total / 32.0)
                    .clamp(0.0, (content - viewport).max(0.0));
                ui.ctx().request_repaint();
            }
        }
        let width = (rect.width() * viewport / total).clamp(1.0, rect.width());
        let left = rect.left() + self.scroll_offset / total * rect.width();
        let overlay = egui::Rect::from_min_size(
            egui::pos2(left, rect.top()),
            egui::vec2(width, rect.height()),
        );
        if response.drag_started() {
            let origin = ui
                .input(|i| i.pointer.press_origin())
                .unwrap_or(overlay.center());
            let grab = if overlay.contains(origin) {
                origin.x - overlay.left()
            } else {
                width * 0.5
            };
            ui.data_mut(|data| data.insert_temp(response.id.with("navigator-grab"), grab));
        }
        if (response.dragged() || response.clicked())
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let grab = if response.dragged() {
                ui.data(|data| data.get_temp::<f32>(response.id.with("navigator-grab")))
                    .unwrap_or(width * 0.5)
            } else {
                width * 0.5
            };
            self.scroll_offset = ((pointer.x - rect.left() - grab) / rect.width() * total)
                .clamp(0.0, (content - viewport).max(0.0));
            ui.ctx().request_repaint();
        }
        let overlay = overlay.translate(egui::vec2(
            rect.left() + self.scroll_offset / total * rect.width() - left,
            0.0,
        ));
        let hovered = response.hovered()
            && ui
                .input(|i| i.pointer.hover_pos())
                .is_some_and(|p| overlay.contains(p));
        let (fill, stroke) = navigator_colors(
            accent,
            ui.visuals().weak_text_color(),
            hovered || response.dragged(),
        );
        ui.painter().rect(
            overlay,
            3,
            fill,
            egui::Stroke::new(1.0_f32, stroke),
            egui::StrokeKind::Inside,
        );
        response.on_hover_text(
            "Wheel left/right or drag the viewport outline to navigate all 32 channels; click to center the view.",
        );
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

fn navigator_colors(accent: Color32, neutral: Color32, hovered: bool) -> (Color32, Color32) {
    if hovered {
        let color = accent.lerp_to_gamma(neutral, 0.55);
        (color.gamma_multiply(0.05), color.gamma_multiply(0.7))
    } else {
        (Color32::TRANSPARENT, neutral.gamma_multiply(0.4))
    }
}

fn switch_button(
    ui: &mut egui::Ui,
    label: &str,
    on: bool,
    mute: bool,
    indirectly_muted: bool,
    empty: bool,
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
    ui.scope(|ui| {
        if empty {
            ui.multiply_opacity(0.5);
        }
        ui.add_sized(
            crate::layout::MixerLayout::current(ui.ctx())
                .metrics()
                .button,
            egui::Button::new(
                RichText::new(label)
                    .size(
                        if crate::layout::MixerLayout::current(ui.ctx())
                            == crate::layout::MixerLayout::Condensed
                        {
                            10.0
                        } else {
                            14.0
                        },
                    )
                    .strong()
                    .color(foreground),
            )
            .selected(on)
            .fill(fill)
            .stroke(if indirectly_muted {
                egui::Stroke::new(2.0_f32, Color32::from_rgb(210, 57, 64))
            } else {
                egui::Stroke::new(1.0_f32, fill.lerp_to_gamma(active, 0.3))
            }),
        )
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigator_overlay_is_neutral_at_rest_and_softly_colored_on_hover() {
        let neutral = Color32::from_gray(150);
        let idle = navigator_colors(Color32::RED, neutral, false);
        assert_eq!(idle.0, Color32::TRANSPARENT);
        assert_eq!(idle, navigator_colors(Color32::BLUE, neutral, false));
        let hovered = navigator_colors(Color32::RED, neutral, true);
        assert_ne!(hovered, idle);
        assert!(hovered.1.r() - hovered.1.g() < 255);
        assert!(hovered.0.a() < 30);
    }
    #[test]
    fn empty_channel_switches_use_half_opacity_without_altering_flags_or_sending_commands() {
        for empty in [true, false] {
            let ctx = egui::Context::default();
            let mut sources = d8_engine::SimulatedTransport::default().snapshot().routing;
            for channel in 1..=32 {
                sources
                    .set(
                        MixerSlot::new(channel).unwrap(),
                        if empty { "mute" } else { "preamp:1" }.parse().unwrap(),
                    )
                    .unwrap();
            }
            let mut routing = SharedRouting::new(None);
            routing.synchronize(sources, true);
            let mut panel = MixerPanel::new(Mix::Monitor1);
            panel.synchronize(
                [MixerState::new(-20, 15)
                    .unwrap()
                    .with_mute(true)
                    .with_solo(true); 32],
            );
            let before = panel.strips;
            let mut output = None;
            for _ in 0..3 {
                output = Some(ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        assert!(
                            panel
                                .ui(ui, true, Color32::CYAN, &mut routing, &[None; 8], None)
                                .is_empty()
                        );
                    });
                }));
            }
            let output = output.unwrap();
            for color in [
                Color32::from_rgb(210, 57, 64),
                Color32::from_rgb(235, 192, 53),
            ] {
                let expected = color.gamma_multiply(if empty { 0.5 } else { 1.0 });
                assert!(
                    output.shapes.iter().any(
                        |s| matches!(&s.shape,egui::epaint::Shape::Rect(r) if r.fill==expected)
                    )
                );
            }
            assert_eq!(panel.strips, before);
        }
    }
    #[test]
    fn density_profiles_change_visible_strip_count_without_changing_values_or_sending_commands() {
        let mut counts = Vec::new();
        for layout in crate::layout::MixerLayout::ALL {
            let ctx = egui::Context::default();
            layout.install(&ctx);
            let mut routing = SharedRouting::new(None);
            let mut sources = d8_engine::SimulatedTransport::default().snapshot().routing;
            for channel in 1..=32 {
                sources
                    .set(
                        MixerSlot::new(channel).unwrap(),
                        "preamp:1".parse().unwrap(),
                    )
                    .unwrap();
            }
            routing.synchronize(sources, true);
            let mut panel = MixerPanel::new(Mix::Monitor1);
            panel.synchronize([MixerState::new(-20, 15).unwrap(); 32]);
            let before = panel.strips;
            let mut output = None;
            for _ in 0..3 {
                output = Some(ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1000.0, 760.0),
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
                ));
            }
            assert_eq!(panel.strips, before);
            let caps: Vec<_> = output
                .unwrap()
                .shapes
                .into_iter()
                .filter_map(|s| match s.shape {
                    egui::epaint::Shape::Rect(r) if r.fill == Color32::from_rgb(161, 169, 179) => {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .collect();
            assert!(!caps.is_empty());
            assert!(
                caps.iter()
                    .all(|r| (r.width() - layout.metrics().cap_width).abs() < 0.01)
            );
            counts.push(caps.len());
        }
        assert!(
            counts[0] > counts[1] && counts[1] > counts[2],
            "visible caps: {counts:?}"
        );
    }
    #[test]
    fn scrolling_full_mixer_navigator_preserves_sources_and_sends_no_commands() {
        let ctx = egui::Context::default();
        let mut panel = MixerPanel::default();
        panel.synchronize([MixerState::new(-30, 0).unwrap(); 32]);
        let mut routing = SharedRouting::new(None);
        routing.synchronize(
            d8_engine::SimulatedTransport::default().snapshot().routing,
            true,
        );
        let sources: Vec<_> = (1..=32)
            .map(|i| routing.source(MixerSlot::new(i).unwrap()))
            .collect();
        let mut point = egui::Pos2::ZERO;
        for frame in 0..4 {
            let events = if frame == 1 {
                vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Line,
                        delta: egui::vec2(0.0, 10.0),
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            } else {
                vec![]
            };
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(740.0, 600.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    crate::routing::suppress_source_scroll_tail(ctx);
                    egui::CentralPanel::default().show(ctx, |ui| {
                        assert!(
                            panel
                                .ui(
                                    ui,
                                    true,
                                    Color32::GREEN,
                                    &mut routing,
                                    &[Some(InputType::Mic); 8],
                                    None
                                )
                                .is_empty()
                        );
                        if frame == 0 {
                            point = egui::pos2(100.0, ui.cursor().top() - 24.0);
                        }
                    });
                },
            );
        }
        assert!(panel.scroll_offset > 0.0);
        assert_eq!(
            sources,
            (1..=32)
                .map(|i| routing.source(MixerSlot::new(i).unwrap()))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn navigator_wheel_moves_both_directions_clamps_and_never_edits_channels() {
        let context = egui::Context::default();
        let mut panel = MixerPanel::default();
        let before = panel.strips;
        let _ = context.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                panel.navigator(ui, Color32::GREEN, None, 2240.0, 740.0)
            });
        });
        for (delta, unit, expected) in [
            (egui::vec2(0.0, 1.0), egui::MouseWheelUnit::Line, 70.0),
            (egui::vec2(40.0, 0.0), egui::MouseWheelUnit::Point, 140.0),
            (egui::vec2(0.0, -1.0), egui::MouseWheelUnit::Line, 70.0),
            (egui::vec2(0.0, 100.0), egui::MouseWheelUnit::Line, 1500.0),
            (egui::vec2(0.0, -100.0), egui::MouseWheelUnit::Line, 0.0),
        ] {
            let _ = context.run(
                egui::RawInput {
                    events: vec![
                        egui::Event::PointerMoved(egui::pos2(50.0, 25.0)),
                        egui::Event::MouseWheel {
                            unit,
                            delta,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        panel.navigator(ui, Color32::GREEN, None, 2240.0, 740.0)
                    });
                },
            );
            assert_eq!(panel.scroll_offset, expected);
            context.input(|input| {
                assert_eq!(input.raw_scroll_delta, egui::Vec2::ZERO);
                assert_eq!(input.smooth_scroll_delta, egui::Vec2::ZERO);
            });
        }
        assert!(panel.strips == before);
    }

    #[test]
    fn navigator_drag_moves_viewport_and_clamps_at_last_channel() {
        let context = egui::Context::default();
        let mut panel = MixerPanel::default();
        let mut frame = |events| {
            let _ = context.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(740.0, 100.0),
                    )),
                    events,
                    ..Default::default()
                },
                |context| {
                    egui::CentralPanel::default().show(context, |ui| {
                        panel.navigator(ui, Color32::GREEN, None, 2240.0, 740.0)
                    });
                },
            );
            panel.scroll_offset
        };
        frame(vec![]);
        let point = egui::pos2(50.0, 25.0);
        frame(vec![
            egui::Event::PointerMoved(point),
            egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        assert!(frame(vec![egui::Event::PointerMoved(egui::pos2(600.0, 25.0))]) > 1000.0);
        assert_eq!(
            frame(vec![egui::Event::PointerMoved(egui::pos2(2000.0, 25.0))]),
            1500.0
        );
    }

    #[test]
    fn external_reads_update_all_fields_and_channels_without_clobbering_local_edits() {
        let now = Instant::now();
        let old = MixerState::new(-60, 0).unwrap();
        let external = MixerState::new(-20, 15)
            .unwrap()
            .with_mute(true)
            .with_solo(true);
        let mut panel = MixerPanel::new(Mix::Headphones2);
        panel.synchronize([old; 32]);
        let pending = PendingCommands::default();
        panel.observe([external; 32], &pending, None, now, now);
        assert_eq!(panel.strips, [Strip::from(external); 32]);
        let slot = MixerSlot::new(32).unwrap();
        let local = MixerState::new(-10, -15).unwrap();
        let command = Command::mixer(Mix::Headphones2, slot, local);
        panel.strips[31] = Strip::from(local);
        panel.protect(command, now);
        let mut queued = PendingCommands::default();
        queued.push(command);
        // Queued and in-flight whole-strip writes stay intact beyond the wait deadline.
        panel.observe(
            [external; 32],
            &queued,
            None,
            now + Duration::from_secs(2),
            now + Duration::from_secs(2),
        );
        assert_eq!(panel.strips[31], Strip::from(local));
        panel.observe(
            [external; 32],
            &pending,
            Some(command.key()),
            now + Duration::from_secs(2),
            now + Duration::from_secs(2),
        );
        assert_eq!(panel.strips[31], Strip::from(local));
        // An old query cannot roll back the edit even if its reply arrives late.
        panel.observe(
            [external; 32],
            &pending,
            None,
            now - Duration::from_millis(1),
            now + Duration::from_secs(3),
        );
        assert_eq!(panel.strips[31], Strip::from(local));
        // A currently held fader/pan or numeric edit is also protected.
        panel.active[31] = true;
        panel.observe(
            [external; 32],
            &pending,
            None,
            now + Duration::from_secs(3),
            now + Duration::from_secs(3),
        );
        assert_eq!(panel.strips[31], Strip::from(local));
        panel.end_interaction();
        panel.observe(
            [external; 32],
            &pending,
            None,
            now + Duration::from_secs(3),
            now + Duration::from_secs(3),
        );
        assert_eq!(panel.strips, [Strip::from(external); 32]);
        // Matching readback reconciles promptly; rendering remote state emits no changes.
        panel.strips[31] = Strip::from(local);
        panel.protect(command, now);
        let mut confirmed = [external; 32];
        confirmed[31] = local;
        panel.observe(confirmed, &pending, None, now, now);
        assert!(panel.waits[31].is_none());
        assert!(panel.changed_commands(&panel.strips).is_empty());
    }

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
                                    &[Some(InputType::Mic); 8],
                                    None,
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
                            None,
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
                            None,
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
