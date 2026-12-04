use crate::gain_dial::dial_input;
use d8_engine::MixerState;
use eframe::egui::{self, Align2, Color32, FontId, Response, Sense, Stroke, Ui, Widget, vec2};

pub struct PanDial<'a> {
    pub value: &'a mut i16,
    pub accent: Color32,
}

impl Widget for PanDial<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let layout = crate::layout::MixerLayout::current(ui.ctx());
        let size = layout.metrics().pan;
        let scale = size / 52.0;
        let (rect, mut response) =
            ui.allocate_exact_size(vec2(size, size), Sense::click_and_drag());
        dial_input(
            ui,
            &mut response,
            self.value,
            MixerState::PAN_MIN,
            MixerState::PAN_MAX,
            Some(0),
        );
        response.widget_info(|| {
            egui::WidgetInfo::slider(ui.is_enabled(), f64::from(*self.value), "Pan")
        });
        if ui.is_rect_visible(rect) {
            let center = rect.center();
            let start = std::f32::consts::PI * 0.75;
            let sweep = std::f32::consts::PI * 1.5;
            let fraction = 0.5
                + 0.5 * f32::from(*self.value)
                    / f32::from(if *self.value < 0 {
                        -MixerState::PAN_MIN
                    } else {
                        MixerState::PAN_MAX
                    });
            let accent = if ui.is_enabled() {
                self.accent
            } else {
                ui.visuals().weak_text_color()
            };
            let visuals = ui.style().interact(&response);
            let arc = |from: f32, to: f32| {
                (0..=32)
                    .map(|i| {
                        let angle = start + sweep * (from + (to - from) * i as f32 / 32.0);
                        center + vec2(angle.cos(), angle.sin()) * (22.0 * scale)
                    })
                    .collect::<Vec<_>>()
            };
            ui.painter().add(egui::Shape::line(
                arc(0.0, 1.0),
                Stroke::new(2.5_f32, ui.visuals().widgets.noninteractive.bg_stroke.color),
            ));
            ui.painter().add(egui::Shape::line(
                arc(0.5, fraction),
                Stroke::new(2.5_f32, accent),
            ));
            ui.painter().circle(
                center,
                18.0 * scale,
                visuals.bg_fill,
                Stroke::new(
                    if response.has_focus() {
                        2.0_f32
                    } else {
                        1.0_f32
                    },
                    visuals.fg_stroke.color,
                ),
            );
            let angle = start + sweep * fraction;
            let direction = vec2(angle.cos(), angle.sin());
            ui.painter().line_segment(
                [
                    center + direction * (13.0 * scale),
                    center + direction * (18.0 * scale),
                ],
                Stroke::new(2.0_f32, accent),
            );
            ui.painter().text(
                center,
                Align2::CENTER_CENTER,
                if layout == crate::layout::MixerLayout::Condensed {
                    self.value.abs().to_string()
                } else if *self.value == 0 {
                    "C".into()
                } else if *self.value < 0 {
                    format!("{}", *self.value)
                } else {
                    format!("+{}", *self.value)
                },
                FontId::proportional((12.0 * scale).clamp(10.0, 14.0)),
                ui.visuals().text_color(),
            );
        }
        response
            .on_hover_text("Pan · drag up/down or scroll · arrows: 1 step · double-click: center")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn condensed_pan_text_is_unsigned_but_keeps_the_signed_value() {
        for layout in crate::layout::MixerLayout::ALL {
            let ctx = egui::Context::default();
            layout.install(&ctx);
            for value in [-15, 0, 15] {
                let mut pan = value;
                let output = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.add(PanDial {
                            value: &mut pan,
                            accent: Color32::YELLOW,
                        });
                    });
                });
                let expected = if layout == crate::layout::MixerLayout::Condensed {
                    value.abs().to_string()
                } else if value == 0 {
                    "C".into()
                } else {
                    format!("{value:+}")
                };
                assert!(output.shapes.iter().any(|s|matches!(&s.shape,egui::epaint::Shape::Text(t) if t.galley.job.text==expected)));
                assert_eq!(pan, value);
            }
        }
    }
    #[test]
    fn double_click_centers_pan_and_disabled_pan_retains_its_value() {
        let context = egui::Context::default();
        let mut value = 15;
        let mut time = 0.0;
        let mut draw = |enabled, events| {
            time += 0.05;
            let mut response = None;
            let _ = context.run(
                egui::RawInput {
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |context| {
                    egui::CentralPanel::default().show(context, |ui| {
                        response = Some(ui.add_enabled(
                            enabled,
                            PanDial {
                                value: &mut value,
                                accent: Color32::YELLOW,
                            },
                        ));
                    });
                },
            );
            (value, response.unwrap())
        };
        let (_, response) = draw(true, Vec::new());
        let center = response.rect.center();
        draw(true, vec![egui::Event::PointerMoved(center)]);
        for _ in 0..2 {
            draw(
                true,
                vec![egui::Event::PointerButton {
                    pos: center,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            draw(
                true,
                vec![egui::Event::PointerButton {
                    pos: center,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
        }
        let (value, response) = draw(false, Vec::new());
        assert_eq!(value, 0);
        context.memory_mut(|memory| memory.request_focus(response.id));
        let (value, _) = draw(
            false,
            vec![egui::Event::Key {
                key: egui::Key::End,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(value, 0);
    }
}
