use crate::{
    meter::{LevelMeter, output_levels},
    mixer::MixerPanel,
    routing::SharedRouting,
    volume_fader::wheel_level,
};
use d8_engine::{Command, InputType, MeterSnapshot, Mix, MixerSlot, MixerState, Output};
use eframe::egui::{
    self, Align2, Color32, FontId, Response, Sense, Stroke, StrokeKind, Ui, Widget, vec2,
};

const COLUMN: f32 = 64.0;
const HEADER: f32 = 116.0;
const ROW: f32 = 56.0;
const LABELS: f32 = 112.0;

#[derive(Default)]
pub struct MatrixPanel {
    scroll_to: Option<usize>,
    scroll_offset: f32,
}
pub struct MatrixView<'a> {
    pub connected: bool,
    pub accent: Color32,
    pub aura: Option<&'a mut crate::auraverb::AuraPanel>,
    pub mixers: &'a mut [MixerPanel; 4],
    pub routing: &'a mut SharedRouting,
    pub preamp_inputs: &'a [Option<InputType>; 8],
    pub meters: Option<&'a MeterSnapshot>,
}
impl MatrixPanel {
    pub fn ui(&mut self, ui: &mut Ui, mut view: MatrixView<'_>) -> Vec<Command> {
        let mut commands = Vec::new();
        for panel in view.mixers.iter_mut() {
            panel.end_interaction();
        }
        let jump = self.scroll_to.take();
        let any_solos = Mix::ALL.map(|mix| {
            (1..=32).any(|slot| {
                view.mixers[mix.index()]
                    .state(MixerSlot::new(slot).unwrap())
                    .solo()
            })
        });
        let mut content = 0.0;
        let mut viewport = 0.0;
        ui.horizontal_top(|ui| {
            let (labels, _) = ui.allocate_exact_size(vec2(LABELS, HEADER + ROW * 5.0), Sense::hover());
            for (row, (mix, output)) in Mix::ALL.into_iter().zip(Output::ALL).enumerate() {
                let y = labels.top() + HEADER + ROW * (row as f32 + 0.5);
                ui.painter().hline(labels.x_range(), y, Stroke::new(1.0_f32, view.accent.gamma_multiply(0.18)));
                let text = egui::Rect::from_center_size(egui::pos2(labels.left()+45.0,y), vec2(90.0,30.0));
                ui.painter().rect_filled(text, 2, ui.visuals().panel_fill);
                ui.painter().text(text.center(),Align2::CENTER_CENTER,mix.name(),FontId::proportional(12.0),view.accent);
                let levels = output_levels(output, view.meters);
                for (side, level) in levels.into_iter().enumerate() {
                    let rect=egui::Rect::from_min_size(egui::pos2(labels.right()-16.0+side as f32*7.0,y-21.0),vec2(5.0,42.0));
                    ui.put(rect,LevelMeter {height:42.0,width:5.0,clip_target:Some(32+2*output.index()+side),level,label:if side==0 {"Output bus · L · mirrors main output meter"} else {"Output bus · R · mirrors main output meter"}});
                }
            }
            ui.painter().text(egui::pos2(labels.left()+45.0,labels.top()+HEADER+ROW*4.5),Align2::CENTER_CENTER,"AuraVerb",FontId::proportional(12.0),view.accent);
            let scroll=egui::ScrollArea::horizontal().horizontal_scroll_offset(self.scroll_offset).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).animated(false).id_salt("matrix-input-columns").auto_shrink([false,true]).show(ui,|ui| {
                let (canvas,_) = ui.allocate_exact_size(vec2(COLUMN*32.0,HEADER+ROW*5.0),Sense::hover());
                let line = Stroke::new(1.0_f32,ui.visuals().weak_text_color().gamma_multiply(0.22));
                for row in 0..5 {
                    let y=canvas.top()+HEADER+ROW*(row as f32+0.5);
                    let stripe=egui::Rect::from_min_size(egui::pos2(canvas.left(),y-ROW*0.5),vec2(canvas.width(),ROW));
                    if row%2==0 {ui.painter().rect_filled(stripe,0,ui.visuals().faint_bg_color);}
                    ui.painter().hline(canvas.x_range(),y,line);
                }
                for index in 0..32 {
                    let x=canvas.left()+COLUMN*(index as f32+0.5);
                    ui.painter().vline(x,canvas.top()+102.0..=canvas.bottom()-ROW*0.5,line);
                    let header=egui::Rect::from_min_size(egui::pos2(x-28.0,canvas.top()),vec2(56.0,64.0));
                    let mut child=ui.new_child(egui::UiBuilder::new().id_salt(("matrix-source",index)).max_rect(header).layout(egui::Layout::top_down(egui::Align::Center)));
                    child.label(egui::RichText::new(format!("{:02}",index+1)).strong().color(view.accent));
                    let slot=MixerSlot::new(index as u8+1).expect("32 inputs");
                    commands.extend(view.routing.selector(&mut child,slot,view.connected,view.preamp_inputs));
                    let meter_label=format!("Input {} · before mix fader/pan",index+1);
                    let meter_rect=egui::Rect::from_min_size(egui::pos2(x-3.5,canvas.top()+64.0),vec2(7.0,38.0));
                    ui.put(meter_rect,LevelMeter {height:38.0,width:7.0,clip_target:Some(index),level:view.meters.map(|meters|meters.inputs[index]),label:&meter_label});
                    if jump==Some(index) {ui.scroll_to_rect(header,Some(egui::Align::Min));}
                    if let Some(aura)=view.aura.as_deref_mut() {
                        let rect=egui::Rect::from_center_size(egui::pos2(x,canvas.top()+HEADER+ROW*4.5),vec2(52.0,32.0));
                        ui.push_id(("matrix-aura-send",index),|ui| {
                            let known=aura.send(slot);
                            let mut level=known.map_or(-96,|s|s.level_db());
                            let response=ui.add_enabled_ui(view.connected && known.is_some(),|ui|ui.put(rect,AuraSendCell {value:&mut level,accent:view.accent,known:known.is_some()})).inner;
                            if response.changed() && let Some(command)=aura.edit_send(slot,level) {commands.push(command);}
                        });
                    }
                    for (row,mix) in Mix::ALL.into_iter().enumerate() {
                        let panel=&mut view.mixers[mix.index()];
                        let mut state=panel.state(slot);
                        let any_solo=any_solos[row];
                        let rect=egui::Rect::from_center_size(egui::pos2(x,canvas.top()+HEADER+ROW*(row as f32+0.5)),vec2(52.0,32.0));
                        ui.push_id(("matrix-cell",mix.id(),index),|ui| {
                            let response=ui.add_enabled_ui(view.connected,|ui|ui.put(rect,MatrixCell {state:&mut state,indirectly_muted:any_solo && !panel.state(slot).solo(),accent:view.accent})).inner;
                            panel.set_interacting(slot,response.dragged_by(egui::PointerButton::Primary) || response.is_pointer_button_down_on());
                            response.on_hover_text(format!("{} · input {}\nDrag up/down or wheel: level · Ctrl+wheel: pan · click: mute · right-click: solo\nLeft bar: volume · yellow bar below: pan · top meter: input signal. M = muted · S = solo\nPan: {:+} (−30 left · 0 center · +30 right)",mix.name(),index+1,state.pan()));
                        });
                        if view.connected && let Some(command)=panel.edit(slot,state) {commands.push(command);}
                    }
                }
            });
            self.scroll_offset=scroll.state.offset.x;
            content=scroll.content_size.x;
            viewport=scroll.inner_rect.width();
        });
        crate::navigator::navigator(
            ui,
            view.accent,
            view.meters.map(|m| &m.inputs),
            content,
            viewport,
            &mut self.scroll_offset,
        );
        commands
    }
}

struct AuraSendCell<'a> {
    value: &'a mut i16,
    accent: Color32,
    known: bool,
}
impl Widget for AuraSendCell<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, mut response) =
            ui.allocate_exact_size(vec2(52.0, 32.0), Sense::click_and_drag());
        crate::gain_dial::dial_input(ui, &mut response, self.value, -96, 0, None);
        let visuals = ui.style().interact(&response);
        ui.painter().rect(
            rect,
            3,
            visuals.bg_fill,
            Stroke::new(1.0_f32, ui.visuals().weak_text_color().gamma_multiply(0.3)),
            StrokeKind::Inside,
        );
        if self.known && *self.value > -96 {
            let height = rect.height() * f32::from(*self.value + 96) / 96.0;
            let bar = egui::Rect::from_min_size(
                egui::pos2(rect.left(), rect.bottom() - height),
                vec2(3.0, height),
            );
            ui.painter().rect_filled(bar, 1, self.accent);
        }
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            if !self.known {
                "—".into()
            } else if *self.value <= -96 {
                "−∞".into()
            } else {
                self.value.to_string()
            },
            FontId::proportional(13.0),
            if *self.value <= -96 {
                ui.visuals().weak_text_color()
            } else {
                ui.visuals().text_color()
            },
        );
        response.on_hover_text("AuraVerb send · drag or scroll: level · shared across all mixes")
    }
}

// A center-out indicator: neutral has no rail or bar.
fn pan_bar(rect: egui::Rect, pan: i8) -> Option<egui::Rect> {
    if pan == 0 {
        return None;
    }
    let center = rect.center().x;
    let extent = ((rect.width() * 0.5 - 4.0) * f32::from(pan).abs()
        / f32::from(if pan < 0 {
            -MixerState::PAN_MIN
        } else {
            MixerState::PAN_MAX
        }))
    .max(2.0);
    let end = center + extent * f32::from(pan).signum();
    Some(egui::Rect::from_min_max(
        egui::pos2(center.min(end), rect.bottom() + 3.0),
        egui::pos2(center.max(end), rect.bottom() + 6.0),
    ))
}

fn wheel_pan(ui: &mut Ui, response: &Response, pan: &mut i16) {
    if !response.hovered() {
        return;
    }
    let wheel = ui.input_mut(|input| {
        let mut amount = 0.0;
        let mut captured = false;
        input.raw.events.retain(|event| {
            if let egui::Event::MouseWheel {
                unit,
                delta,
                modifiers,
            } = event
                && modifiers.ctrl
                && *delta != egui::Vec2::ZERO
            {
                // Accept native horizontal wheel events as well as vertical ones.
                let delta = if delta.y != 0.0 { delta.y } else { delta.x };
                amount += delta
                    * match unit {
                        egui::MouseWheelUnit::Line => 1.0,
                        egui::MouseWheelUnit::Point => 1.0 / 40.0,
                        egui::MouseWheelUnit::Page => 10.0,
                    };
                captured = true;
                return false;
            }
            true
        });
        if captured || input.modifiers.ctrl {
            input.raw_scroll_delta = egui::Vec2::ZERO;
            input.smooth_scroll_delta = egui::Vec2::ZERO;
        }
        amount
    });
    if wheel != 0.0 {
        let value = ui.data_mut(|data| {
            let value = data.get_temp_mut_or(response.id.with("matrix-pan-wheel"), f32::from(*pan));
            if value.round() as i16 != *pan {
                *value = f32::from(*pan);
            }
            *value = (*value + wheel).clamp(
                f32::from(MixerState::PAN_MIN),
                f32::from(MixerState::PAN_MAX),
            );
            *value
        });
        *pan = value.round() as i16;
    }
}

struct MatrixCell<'a> {
    state: &'a mut MixerState,
    indirectly_muted: bool,
    accent: Color32,
}
impl Widget for MatrixCell<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, mut response) =
            ui.allocate_exact_size(vec2(52.0, 32.0), Sense::click_and_drag());
        let before = *self.state;
        if ui.is_enabled() {
            let mut volume = i16::from(self.state.volume_db());
            let mut pan = i16::from(self.state.pan());
            wheel_pan(ui, &response, &mut pan);
            wheel_level(ui, &response, &mut volume);
            let drag = egui::PointerButton::Primary;
            if response.drag_started_by(drag) {
                let origin = ui
                    .input(|input| input.pointer.press_origin())
                    .unwrap_or(rect.center());
                ui.data_mut(|data| {
                    data.insert_temp(
                        response.id.with("matrix-drag-origin"),
                        (f32::from(volume), origin.y),
                    );
                });
                response.request_focus();
            }
            if response.dragged_by(drag)
                && let Some(pointer) = response.interact_pointer_pos()
            {
                let (start, y) = ui
                    .data(|data| {
                        data.get_temp::<(f32, f32)>(response.id.with("matrix-drag-origin"))
                    })
                    .unwrap_or((f32::from(volume), pointer.y));
                volume = (start + (y - pointer.y) * 0.25).round().clamp(
                    f32::from(MixerState::VOLUME_MIN),
                    f32::from(MixerState::VOLUME_MAX),
                ) as i16;
            }
            *self.state = MixerState::new(volume, pan)
                .expect("bounded wheel")
                .with_mute(self.state.mute() ^ response.clicked())
                .with_solo(self.state.solo() ^ response.secondary_clicked());
            if response.clicked() || response.secondary_clicked() {
                response.request_focus();
            }
        }
        if before != *self.state {
            response.mark_changed();
        }
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                ui.is_enabled(),
                format!(
                    "{} dB, pan {}, mute {}, solo {}",
                    self.state.volume_db(),
                    self.state.pan(),
                    self.state.mute(),
                    self.state.solo()
                ),
            )
        });
        if ui.is_rect_visible(rect) {
            let red = Color32::from_rgb(210, 57, 64);
            let yellow = Color32::from_rgb(235, 192, 53);
            let visuals = ui.style().interact(&response);
            let fill = if self.state.mute() {
                visuals.bg_fill.lerp_to_gamma(red, 0.42)
            } else if self.state.solo() {
                visuals.bg_fill.lerp_to_gamma(yellow, 0.35)
            } else {
                visuals.bg_fill
            };
            let border = if self.indirectly_muted || self.state.mute() {
                red
            } else if self.state.solo() {
                yellow
            } else {
                ui.visuals().weak_text_color().gamma_multiply(0.45)
            };
            ui.painter().rect(
                rect,
                3,
                fill.gamma_multiply(0.78),
                Stroke::new(
                    if self.indirectly_muted {
                        1.5_f32
                    } else {
                        1.0_f32
                    },
                    border,
                ),
                StrokeKind::Inside,
            );
            let track = egui::Rect::from_min_size(rect.min + vec2(4.0, 5.0), vec2(3.0, 22.0));
            ui.painter().rect_filled(
                track,
                1,
                ui.visuals().weak_text_color().gamma_multiply(0.22),
            );
            let fraction = f32::from(i16::from(self.state.volume_db()) - MixerState::VOLUME_MIN)
                / f32::from(MixerState::VOLUME_MAX - MixerState::VOLUME_MIN);
            if fraction > 0.0 {
                let height = (track.height() * fraction).max(1.0);
                let bar = egui::Rect::from_min_max(
                    egui::pos2(track.left(), track.bottom() - height),
                    track.max,
                );
                let silenced = self.state.mute() || self.indirectly_muted;
                let color = if silenced {
                    red
                } else if self.state.solo() {
                    yellow
                } else {
                    self.accent
                };
                ui.painter().rect_filled(
                    bar,
                    1,
                    color.gamma_multiply(if silenced { 0.5 } else { 0.95 }),
                );
            }
            if let Some(bar) = pan_bar(rect, self.state.pan()) {
                ui.painter().rect_filled(bar, 1, yellow);
            }
            ui.painter().text(
                rect.center() - vec2(0.0, 2.0),
                Align2::CENTER_CENTER,
                format!("{}", self.state.volume_db()),
                FontId::monospace(13.0),
                if self.state.volume_db() == -90 {
                    ui.visuals().weak_text_color()
                } else {
                    ui.visuals().text_color()
                },
            );
            let flags = match (self.state.mute(), self.state.solo()) {
                (true, true) => "M S",
                (true, false) => "M",
                (false, true) => "S",
                _ => "",
            };
            ui.painter().text(
                rect.center() + vec2(0.0, 10.0),
                Align2::CENTER_CENTER,
                flags,
                FontId::proportional(8.0),
                if self.state.mute() { red } else { yellow },
            );
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn draw_cell(
        context: &egui::Context,
        state: &mut MixerState,
        enabled: bool,
        events: Vec<egui::Event>,
    ) -> Response {
        let mut response = None;
        let _ = context.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |context| {
                egui::CentralPanel::default().show(context, |ui| {
                    response = Some(ui.add_enabled(
                        enabled,
                        MatrixCell {
                            state,
                            indirectly_muted: false,
                            accent: Color32::LIGHT_GREEN,
                        },
                    ));
                });
            },
        );
        response.unwrap()
    }
    #[test]
    fn shift_wheel_retains_existing_one_db_volume_step() {
        let ctx = egui::Context::default();
        let mut state = MixerState::new(-20, 3).unwrap();
        let point = draw_cell(&ctx, &mut state, true, vec![]).rect.center();
        draw_cell(
            &ctx,
            &mut state,
            true,
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: vec2(0.0, 1.0),
                    modifiers: egui::Modifiers::SHIFT,
                },
            ],
        );
        assert_eq!(state, MixerState::new(-19, 3).unwrap());
    }

    #[test]
    fn ctrl_wheel_changes_only_pan_handles_horizontal_events_and_limits() {
        let context = egui::Context::default();
        let mut state = MixerState::new(-25, 0)
            .unwrap()
            .with_mute(true)
            .with_solo(true);
        let point = draw_cell(&context, &mut state, true, vec![]).rect.center();
        draw_cell(
            &context,
            &mut state,
            true,
            vec![egui::Event::PointerMoved(point)],
        );
        for (delta, unit, expected) in [
            (vec2(0.0, 1.0), egui::MouseWheelUnit::Line, 1),
            (vec2(0.0, 40.0), egui::MouseWheelUnit::Point, 2),
            (vec2(-5.0, 0.0), egui::MouseWheelUnit::Line, -3),
            (vec2(0.0, 10.0), egui::MouseWheelUnit::Page, 30),
            (vec2(0.0, -100.0), egui::MouseWheelUnit::Line, -30),
            (vec2(0.0, 30.0), egui::MouseWheelUnit::Line, 0),
        ] {
            draw_cell(
                &context,
                &mut state,
                true,
                vec![egui::Event::MouseWheel {
                    unit,
                    delta,
                    modifiers: egui::Modifiers::CTRL,
                }],
            );
            assert_eq!(
                state,
                MixerState::new(-25, expected)
                    .unwrap()
                    .with_mute(true)
                    .with_solo(true)
            );
            context.input(|input| {
                assert!(
                    !input
                        .raw
                        .events
                        .iter()
                        .any(|event| matches!(event, egui::Event::MouseWheel { .. }))
                );
                assert_eq!(input.raw_scroll_delta, egui::Vec2::ZERO);
                assert_eq!(input.smooth_scroll_delta, egui::Vec2::ZERO);
            });
        }
        // Fractional touchpad motion accumulates independently from volume.
        for _ in 0..4 {
            draw_cell(
                &context,
                &mut state,
                true,
                vec![egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, 10.0),
                    modifiers: egui::Modifiers::CTRL,
                }],
            );
        }
        assert_eq!(state.pan(), 1);
        draw_cell(
            &context,
            &mut state,
            false,
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: vec2(0.0, 10.0),
                modifiers: egui::Modifiers::CTRL,
            }],
        );
        assert_eq!(state.pan(), 1);
        assert_eq!(state.volume_db(), -25);
    }

    #[test]
    fn minimum_volume_text_is_dimmed_without_altering_the_cell_state() {
        let ctx = egui::Context::default();
        for volume in [-90, -89] {
            let mut state = MixerState::new(volume, 0).unwrap();
            let before = state;
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.add(MatrixCell {
                        state: &mut state,
                        indirectly_muted: false,
                        accent: Color32::YELLOW,
                    });
                });
            });
            let color = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::epaint::Shape::Text(t) if t.galley.job.text == volume.to_string() => {
                        Some(t.galley.job.sections[0].format.color)
                    }
                    _ => None,
                })
                .unwrap();
            assert_eq!(
                color,
                if volume == -90 {
                    ctx.style().visuals.weak_text_color()
                } else {
                    ctx.style().visuals.text_color()
                }
            );
            assert_eq!(state, before);
        }
    }
    #[test]
    fn pan_indicator_is_absent_at_center_and_extends_from_center_to_each_side() {
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), vec2(52.0, 32.0));
        assert!(pan_bar(rect, 0).is_none());
        let left = pan_bar(rect, -30).unwrap();
        let right = pan_bar(rect, 30).unwrap();
        assert_eq!(left.right(), rect.center().x);
        assert_eq!(left.left(), rect.left() + 4.0);
        assert_eq!(right.left(), rect.center().x);
        assert_eq!(right.right(), rect.right() - 4.0);
        assert_eq!(pan_bar(rect, -1).unwrap().width(), 2.0);
        assert_eq!(pan_bar(rect, 1).unwrap().width(), 2.0);
        assert_eq!(left.height(), 3.0);
        assert_eq!(left.top(), rect.bottom() + 3.0);
        assert!((pan_bar(rect, 15).unwrap().width() - right.width() * 15.0 / 30.0).abs() < 0.001);
    }

    #[test]
    fn wheel_and_primary_secondary_clicks_preserve_pan_and_companion_values() {
        let context = egui::Context::default();
        let mut state = MixerState::new(-30, 17).unwrap().with_solo(true);
        let point = draw_cell(&context, &mut state, true, vec![]).rect.center();
        draw_cell(
            &context,
            &mut state,
            true,
            vec![egui::Event::PointerMoved(point)],
        );
        let response = draw_cell(
            &context,
            &mut state,
            true,
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: vec2(0.0, 1.0),
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(response.changed());
        assert_eq!(state, MixerState::new(-29, 17).unwrap().with_solo(true));
        for (button, expected) in [
            (
                egui::PointerButton::Primary,
                MixerState::new(-29, 17)
                    .unwrap()
                    .with_mute(true)
                    .with_solo(true),
            ),
            (
                egui::PointerButton::Secondary,
                MixerState::new(-29, 17).unwrap().with_mute(true),
            ),
            (
                egui::PointerButton::Primary,
                MixerState::new(-29, 17).unwrap(),
            ),
        ] {
            for pressed in [true, false] {
                draw_cell(
                    &context,
                    &mut state,
                    true,
                    vec![egui::Event::PointerButton {
                        pos: point,
                        button,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    }],
                );
            }
            assert_eq!(state, expected);
        }
        let before = state;
        draw_cell(
            &context,
            &mut state,
            false,
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: vec2(0.0, 5.0),
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(state, before);
    }

    #[test]
    fn dragging_changes_level_without_toggling_mute_or_solo_and_respects_limits() {
        let context = egui::Context::default();
        let mut state = MixerState::new(-30, 17)
            .unwrap()
            .with_mute(true)
            .with_solo(true);
        let point = draw_cell(&context, &mut state, true, vec![]).rect.center();
        draw_cell(
            &context,
            &mut state,
            true,
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        for (dy, expected) in [(-40.0, -20), (-80.0, -10), (-800.0, 0), (800.0, -90)] {
            let response = draw_cell(
                &context,
                &mut state,
                true,
                vec![egui::Event::PointerMoved(point + vec2(0.0, dy))],
            );
            assert!(response.dragged_by(egui::PointerButton::Primary));
            assert_eq!(
                state,
                MixerState::new(expected, 17)
                    .unwrap()
                    .with_mute(true)
                    .with_solo(true)
            );
        }
        draw_cell(
            &context,
            &mut state,
            true,
            vec![egui::Event::PointerButton {
                pos: point + vec2(0.0, 800.0),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(
            state,
            MixerState::new(-90, 17)
                .unwrap()
                .with_mute(true)
                .with_solo(true),
            "releasing a drag must not count as mute click"
        );
    }

    #[test]
    fn matrix_navigator_reaches_last_channel_without_editing_shared_sends() {
        let ctx = egui::Context::default();
        let mut matrix = MatrixPanel::default();
        let mut routing = SharedRouting::new(None);
        let mut mixers = std::array::from_fn(|i| MixerPanel::new(Mix::from_id(i as u8).unwrap()));
        let mut aura = crate::auraverb::AuraPanel::default();
        aura.synchronize([d8_engine::AuraSend::new(-21, 219).unwrap(); 32]);
        let mut draw = |events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(740.0, 600.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        assert!(
                            matrix
                                .ui(
                                    ui,
                                    MatrixView {
                                        connected: true,
                                        accent: Color32::YELLOW,
                                        aura: Some(&mut aura),
                                        mixers: &mut mixers,
                                        routing: &mut routing,
                                        preamp_inputs: &[None; 8],
                                        meters: None
                                    }
                                )
                                .is_empty()
                        );
                    });
                },
            )
        };
        let output = draw(vec![]);
        let point = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::epaint::Shape::Text(text)
                    if text.galley.job.text == "32"
                        && text.galley.job.sections[0].format.font_id.size == 9.0 =>
                {
                    Some(text.pos + vec2(2.0, -17.0))
                }
                _ => None,
            })
            .expect("same numbered navigator as mix tabs");
        for pressed in [true, false] {
            draw(vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        assert!(matrix.scroll_offset > 1000.0);
        assert_eq!(
            aura.send(MixerSlot::new(32).unwrap()).unwrap(),
            d8_engine::AuraSend::new(-21, 219).unwrap()
        );
    }

    #[test]
    fn matrix_and_strips_share_state_without_default_writes_and_can_show_input32() {
        let context = egui::Context::default();
        let mut matrix = MatrixPanel::default();
        let mut routing = SharedRouting::new(None);
        routing.synchronize(
            d8_engine::SimulatedTransport::default().snapshot().routing,
            true,
        );
        let mut mixers =
            std::array::from_fn(|index| MixerPanel::new(Mix::from_id(index as u8).unwrap()));
        for panel in &mut mixers {
            panel.synchronize([MixerState::new(-60, 13).unwrap(); 32]);
        }
        let slot = MixerSlot::new(32).unwrap();
        let new = MixerState::new(-19, -13)
            .unwrap()
            .with_mute(true)
            .with_solo(true);
        let command = mixers[Mix::Monitor2.index()].edit(slot, new).unwrap();
        assert_eq!(command, Command::mixer(Mix::Monitor2, slot, new));
        assert_eq!(
            mixers[Mix::Monitor1.index()].state(slot),
            MixerState::new(-60, 13).unwrap()
        );
        let mut meters = MeterSnapshot::SILENT;
        meters.inputs[31] = d8_engine::MeterLevel::from_raw(6);
        matrix.scroll_to = Some(31);
        let mut last = None;
        for _ in 0..3 {
            last = Some(context.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(740.0, 470.0),
                    )),
                    ..Default::default()
                },
                |context| {
                    egui::CentralPanel::default().show(context, |ui| {
                        let commands = matrix.ui(
                            ui,
                            MatrixView {
                                connected: true,
                                accent: Color32::LIGHT_GREEN,
                                mixers: &mut mixers,
                                aura: None,
                                routing: &mut routing,
                                preamp_inputs: &[Some(InputType::Mic); 8],
                                meters: Some(&meters),
                            },
                        );
                        assert!(
                            commands.is_empty(),
                            "drawing and scrolling must not replay values"
                        );
                    });
                },
            ));
        }
        let last = last.unwrap();
        assert!(last.shapes.iter().any(|shape|matches!(&shape.shape,egui::epaint::Shape::Text(text) if text.galley.job.text=="32")),"last input must be reachable");
        assert!(last.shapes.iter().any(|shape|matches!(&shape.shape,egui::epaint::Shape::Rect(rect) if rect.fill==Color32::from_rgb(47,191,104))),"input32 header meter should render measured level");
        assert_eq!(mixers[Mix::Monitor2.index()].state(slot), new);
        // Newer strip readback appears in the matrix through the same state array.
        let read = MixerState::new(-11, 5).unwrap().with_solo(true);
        mixers[Mix::Monitor2.index()].synchronize([read; 32]);
        assert_eq!(mixers[Mix::Monitor2.index()].state(slot), read);
    }
}
