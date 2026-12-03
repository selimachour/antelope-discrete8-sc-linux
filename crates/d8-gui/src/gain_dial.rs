use d8_engine::Gain;
use eframe::egui::{self, Align2, Color32, FontId, Response, Sense, Stroke, Ui, Widget, vec2};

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
        let minimum = *self.range.start();
        let maximum = *self.range.end();
        let (rect, mut response) = ui.allocate_exact_size(vec2(86.0, 86.0), Sense::drag());
        dial_input(ui, &mut response, self.value, minimum, maximum, None);
        response.widget_info(|| {
            egui::WidgetInfo::slider(ui.is_enabled(), f64::from(*self.value), self.label)
        });
        if ui.is_rect_visible(rect) {
            let visuals = ui.style().interact(&response);
            let center = rect.center();
            let start = std::f32::consts::PI * 0.75;
            let sweep = std::f32::consts::PI * 1.5;
            let fraction = f32::from(*self.value - minimum) / f32::from(maximum - minimum);
            let arc = |fraction: f32| {
                (0..=64)
                    .map(|i| {
                        let angle = start + sweep * fraction * i as f32 / 64.0;
                        center + vec2(angle.cos(), angle.sin()) * 37.0
                    })
                    .collect::<Vec<_>>()
            };
            let accent = if ui.is_enabled() {
                self.accent
            } else {
                ui.visuals().weak_text_color()
            };
            ui.painter().add(egui::Shape::line(
                arc(1.0),
                Stroke::new(4.0_f32, ui.visuals().widgets.noninteractive.bg_stroke.color),
            ));
            if self.known {
                ui.painter().add(egui::Shape::line(
                    arc(fraction),
                    Stroke::new(4.0_f32, accent),
                ));
            }
            ui.painter().circle(
                center,
                30.0,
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
            if self.known {
                let angle = start + sweep * fraction;
                let direction = vec2(angle.cos(), angle.sin());
                ui.painter().line_segment(
                    [center + direction * 23.0, center + direction * 28.0],
                    Stroke::new(3.0_f32, accent),
                );
            }
            ui.painter().text(
                center - vec2(0.0, 4.0),
                Align2::CENTER_CENTER,
                if self.known {
                    format!("{:+}", *self.value)
                } else {
                    "—".into()
                },
                FontId::proportional(21.0),
                ui.visuals().text_color(),
            );
            ui.painter().text(
                center + vec2(0.0, 15.0),
                Align2::CENTER_CENTER,
                "dB",
                FontId::proportional(11.0),
                ui.visuals().weak_text_color(),
            );
        }
        response.on_hover_text(format!(
            "{} · drag up/down or scroll · arrows: 1 dB · Shift: fine drag",
            self.label
        ))
    }
}

/// Shared integer dial interaction; pointer reads happen before temporary-data writes.
pub fn dial_input(
    ui: &mut Ui,
    response: &mut Response,
    value: &mut i16,
    minimum: i16,
    maximum: i16,
    reset: Option<i16>,
) {
    let before = *value;
    if ui.is_enabled() {
        if response.drag_started() || response.clicked() {
            response.request_focus();
        }
        let accumulator = response.id.with("dial-drag");
        if response.drag_started() {
            ui.data_mut(|data| data.insert_temp(accumulator, f32::from(*value)));
        }
        if response.dragged() && !response.drag_started() {
            let speed = if ui.input(|i| i.modifiers.shift) {
                0.1
            } else {
                0.4
            };
            let delta = response.drag_delta().y * speed;
            let accumulated = ui.data_mut(|data| {
                let accumulated = data.get_temp_mut_or(accumulator, f32::from(*value));
                *accumulated = (*accumulated - delta).clamp(f32::from(minimum), f32::from(maximum));
                *accumulated
            });
            *value = accumulated.round() as i16;
        }
        if response.hovered() {
            let scroll = ui.input_mut(|i| {
                let scroll = i.smooth_scroll_delta.y;
                i.smooth_scroll_delta.y = 0.0;
                scroll
            });
            if scroll.abs() > 0.0 {
                let accumulated = ui.data_mut(|data| {
                    let accumulated = data.get_temp_mut_or(accumulator, f32::from(*value));
                    if accumulated.round() as i16 != *value {
                        *accumulated = f32::from(*value);
                    }
                    *accumulated = (*accumulated + scroll / 20.0)
                        .clamp(f32::from(minimum), f32::from(maximum));
                    *accumulated
                });
                *value = accumulated.round() as i16;
            }
        }
        if response.has_focus() {
            ui.input(|i| {
                for (key, step) in [
                    (egui::Key::ArrowUp, 1),
                    (egui::Key::ArrowRight, 1),
                    (egui::Key::ArrowDown, -1),
                    (egui::Key::ArrowLeft, -1),
                ] {
                    if i.key_pressed(key) {
                        *value += step;
                    }
                }
                if i.key_pressed(egui::Key::Home) {
                    *value = minimum;
                }
                if i.key_pressed(egui::Key::End) {
                    *value = maximum;
                }
            });
        }
        if response.double_clicked()
            && let Some(reset) = reset
        {
            *value = reset;
        }
        *value = (*value).clamp(minimum, maximum);
    }
    if before != *value {
        response.mark_changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
