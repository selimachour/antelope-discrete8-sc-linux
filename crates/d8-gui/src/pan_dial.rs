use crate::{
    components::{ComponentSize, ControlAppearance},
    rotary::{ArcOrigin, Rotary, RotaryMode},
};
use d8_engine::MixerState;
use eframe::egui::{Color32, Response, Ui, Widget};
pub struct PanDial<'a> {
    pub value: &'a mut i16,
    pub accent: Color32,
    pub appearance: ControlAppearance,
}
impl Widget for PanDial<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let size = ComponentSize::current(ui.ctx());
        Rotary::new(
            self.value,
            MixerState::PAN_MIN..=MixerState::PAN_MAX,
            RotaryMode::Pan,
        )
        .size(size)
        .arc_origin(ArcOrigin::Value(0))
        .color(self.accent)
        .appearance(self.appearance)
        .name("Pan")
        .ui(ui)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui;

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
                            appearance: ControlAppearance::default(),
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
                                appearance: ControlAppearance::default(),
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
