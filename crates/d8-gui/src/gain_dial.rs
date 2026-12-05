use crate::{
    components::ComponentSize,
    rotary::{Rotary, RotaryMode},
};
use d8_engine::Gain;
use eframe::egui::{Color32, Response, Ui, Widget};
pub struct GainDial<'a> {
    pub value: &'a mut i16,
    pub known: bool,
    pub accent: Color32,
}
impl Widget for GainDial<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        LevelDial {
            value: self.value,
            known: self.known,
            accent: self.accent,
            range: Gain::MIN..=Gain::MAX,
            label: "Preamp gain",
        }
        .ui(ui)
    }
}
pub struct LevelDial<'a> {
    pub value: &'a mut i16,
    pub known: bool,
    pub accent: Color32,
    pub range: std::ops::RangeInclusive<i16>,
    pub label: &'static str,
}
impl Widget for LevelDial<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        Rotary::new(self.value, self.range, RotaryMode::Level)
            .size(ComponentSize::Large)
            .color(self.accent)
            .known(self.known)
            .name(self.label)
            .ui(ui)
    }
}
pub use crate::rotary::dial_input;
#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui;
    use eframe::egui::vec2;

    #[test]
    fn dragging_the_dial_changes_gain_and_releasing_keeps_the_value() {
        let context = egui::Context::default();
        let mut value = 0;
        let mut draw = |events| {
            let mut response = None;
            let _ = context.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(1000.0, 760.0),
                    )),
                    events,
                    ..Default::default()
                },
                |context| {
                    egui::CentralPanel::default().show(context, |ui| {
                        response = Some(ui.add(GainDial {
                            value: &mut value,
                            known: true,
                            accent: Color32::YELLOW,
                        }));
                    });
                },
            );
            (value, response.unwrap())
        };
        let (_, response) = draw(Vec::new());
        let center = response.rect.center();
        draw(vec![egui::Event::PointerMoved(center + vec2(400.0, 400.0))]);
        let (gain, _) = draw(vec![
            egui::Event::PointerMoved(center),
            egui::Event::PointerButton {
                pos: center,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        assert_eq!(gain, 0, "movement before pressing must not change gain");
        let moved = center - vec2(0.0, 25.0);
        let (gain, response) = draw(vec![egui::Event::PointerMoved(moved)]);
        assert!(response.changed());
        assert_eq!(gain, 10);
        let (gain, _) = draw(vec![egui::Event::PointerButton {
            pos: moved,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert_eq!(gain, 10);
    }

    #[test]
    fn keyboard_changes_use_whole_db_steps_and_disabled_dial_cannot_change_gain() {
        let context = egui::Context::default();
        let mut value = 64;
        let mut draw = |enabled: bool, key: Option<egui::Key>| {
            let mut response = None;
            let _ = context.run(
                egui::RawInput {
                    events: key
                        .into_iter()
                        .map(|key| egui::Event::Key {
                            key,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: egui::Modifiers::NONE,
                        })
                        .collect(),
                    ..Default::default()
                },
                |context| {
                    egui::CentralPanel::default().show(context, |ui| {
                        response = Some(ui.add_enabled(
                            enabled,
                            GainDial {
                                value: &mut value,
                                known: true,
                                accent: Color32::YELLOW,
                            },
                        ));
                    });
                },
            );
            let response = response.unwrap();
            context.memory_mut(|memory| memory.request_focus(response.id));
            (value, response.changed())
        };
        assert_eq!(draw(true, None), (64, false));
        assert_eq!(draw(true, Some(egui::Key::ArrowUp)), (65, true));
        assert_eq!(draw(true, Some(egui::Key::ArrowRight)), (65, false));
        assert_eq!(draw(false, Some(egui::Key::Home)), (65, false));
        assert_eq!(draw(true, Some(egui::Key::Home)), (Gain::MIN, true));
        assert_eq!(draw(true, Some(egui::Key::ArrowDown)), (Gain::MIN, false));
    }
}
