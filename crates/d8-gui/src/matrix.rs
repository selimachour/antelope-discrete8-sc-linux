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
const ROW: f32 = 64.0;
const LABELS: f32 = 112.0;

#[derive(Default)]
pub struct MatrixPanel {
    scroll_to: Option<usize>,
}
pub struct MatrixView<'a> {
    pub connected: bool,
    pub accent: Color32,
    pub mixers: &'a mut [MixerPanel; 4],
    pub routing: &'a mut SharedRouting,
    pub preamp_inputs: &'a [Option<InputType>; 8],
    pub meters: Option<&'a MeterSnapshot>,
}
impl MatrixPanel {
    pub fn ui(&mut self, ui: &mut Ui, view: MatrixView<'_>) -> Vec<Command> {
        let mut commands = Vec::new();
        for panel in view.mixers.iter_mut() {
            panel.end_interaction();
        }
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("INPUTS → MIXES")
                    .small()
                    .strong()
                    .color(view.accent),
            );
            for first in [0, 8, 16, 24] {
                if ui
                    .small_button(format!("{}–{}", first + 1, first + 8))
                    .clicked()
                {
                    self.scroll_to = Some(first);
                }
            }
        });
        let jump = self.scroll_to.take();
        let any_solos = Mix::ALL.map(|mix| {
            (1..=32).any(|slot| {
                view.mixers[mix.index()]
                    .state(MixerSlot::new(slot).unwrap())
                    .solo()
            })
        });
        ui.horizontal_top(|ui| {
            let (labels, _) = ui.allocate_exact_size(vec2(LABELS, HEADER + ROW * 4.0), Sense::hover());
            for (row, (mix, output)) in Mix::ALL.into_iter().zip(Output::ALL).enumerate() {
                let y = labels.top() + HEADER + ROW * (row as f32 + 0.5);
                ui.painter().hline(labels.x_range(), y, Stroke::new(1.0_f32, view.accent.gamma_multiply(0.18)));
                let text = egui::Rect::from_center_size(egui::pos2(labels.left()+45.0,y), vec2(90.0,30.0));
                ui.painter().rect_filled(text, 2, ui.visuals().panel_fill);
                ui.painter().text(text.center(),Align2::CENTER_CENTER,mix.name(),FontId::proportional(12.0),view.accent);
                let levels = output_levels(output, view.meters);
                for (side, level) in levels.into_iter().enumerate() {
                    let rect=egui::Rect::from_min_size(egui::pos2(labels.right()-16.0+side as f32*7.0,y-21.0),vec2(5.0,42.0));
                    ui.put(rect,LevelMeter {height:42.0,width:5.0,level,label:if side==0 {"Output bus · L · mirrors main output meter"} else {"Output bus · R · mirrors main output meter"}});
                }
            }
            egui::ScrollArea::horizontal().animated(false).id_salt("matrix-input-columns").auto_shrink([false,true]).show(ui,|ui| {
                let (canvas,_) = ui.allocate_exact_size(vec2(COLUMN*32.0,HEADER+ROW*4.0),Sense::hover());
                let line = Stroke::new(1.0_f32,ui.visuals().weak_text_color().gamma_multiply(0.22));
                for row in 0..4 {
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
                    ui.put(meter_rect,LevelMeter {height:38.0,width:7.0,level:view.meters.map(|meters|meters.inputs[index]),label:&meter_label});
                    if jump==Some(index) {ui.scroll_to_rect(header,Some(egui::Align::Min));}
                    for (row,mix) in Mix::ALL.into_iter().enumerate() {
                        let panel=&mut view.mixers[mix.index()];
                        let mut state=panel.state(slot);
                        let any_solo=any_solos[row];
                        let rect=egui::Rect::from_center_size(egui::pos2(x,canvas.top()+HEADER+ROW*(row as f32+0.5)),vec2(52.0,32.0));
                        ui.push_id(("matrix-cell",mix.id(),index),|ui| {
                            let response=ui.add_enabled_ui(view.connected,|ui|ui.put(rect,MatrixCell {state:&mut state,indirectly_muted:any_solo && !panel.state(slot).solo(),accent:view.accent})).inner;
                            panel.set_interacting(slot,response.dragged_by(egui::PointerButton::Primary) || response.is_pointer_button_down_on());
                            response.on_hover_text(format!("{} · input {}\nDrag up/down or wheel: level · click: mute · right-click: solo\nBar: channel level · top meter: input signal. Pan is preserved. M = muted · S = solo",mix.name(),index+1));
                        });
                        if view.connected && let Some(command)=panel.edit(slot,state) {commands.push(command);}
                    }
                }
            });
        });
        ui.weak(
            "Drag / wheel: level · Click: mute · Right-click: solo · Use ranges to browse inputs",
        );
        commands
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
            *self.state = MixerState::new(volume, i16::from(self.state.pan()))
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
                    "{} dB, mute {}, solo {}",
                    self.state.volume_db(),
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
            ui.painter().text(
                rect.center() - vec2(0.0, 2.0),
                Align2::CENTER_CENTER,
                format!("{}", self.state.volume_db()),
                FontId::monospace(13.0),
                ui.visuals().text_color(),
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
