//! One rotary renderer/interaction path; modes contain the simple label/arc differences.
use crate::components::{ComponentSize, ControlAppearance};
use eframe::egui::{self, Align2, Color32, FontId, Response, Sense, Stroke, Ui, Widget, vec2};
#[derive(Clone, Copy)]
pub enum RotaryMode {
    Pan,
    Send,
    Level,
    Parameter,
    ReverbLevel,
}
#[derive(Clone, Copy)]
pub enum ArcOrigin {
    Minimum,
    Value(i16),
}
pub struct Rotary<'a> {
    value: &'a mut i16,
    range: std::ops::RangeInclusive<i16>,
    mode: RotaryMode,
    size: ComponentSize,
    origin: ArcOrigin,
    color: Option<Color32>,
    known: bool,
    appearance: ControlAppearance,
    name: &'static str,
}
impl<'a> Rotary<'a> {
    pub fn new(value: &'a mut i16, range: std::ops::RangeInclusive<i16>, mode: RotaryMode) -> Self {
        Self {
            value,
            range,
            mode,
            size: ComponentSize::Medium,
            origin: if matches!(mode, RotaryMode::Pan) {
                ArcOrigin::Value(0)
            } else {
                ArcOrigin::Minimum
            },
            color: None,
            known: true,
            appearance: ControlAppearance::default(),
            name: "Rotary control",
        }
    }
    pub fn size(mut self, size: ComponentSize) -> Self {
        self.size = size;
        self
    }
    pub fn color(mut self, color: Color32) -> Self {
        self.color = Some(color);
        self
    }
    pub fn known(mut self, known: bool) -> Self {
        self.known = known;
        self
    }
    pub fn appearance(mut self, appearance: ControlAppearance) -> Self {
        self.appearance = appearance;
        self
    }
    pub fn name(mut self, name: &'static str) -> Self {
        self.name = name;
        self
    }
    pub fn arc_origin(mut self, origin: ArcOrigin) -> Self {
        self.origin = origin;
        self
    }
    fn text(&self) -> String {
        if !self.known {
            return "—".into();
        }
        match self.mode {
            RotaryMode::Pan if self.size == ComponentSize::Small => self.value.abs().to_string(),
            RotaryMode::Pan if *self.value == 0 => "C".into(),
            RotaryMode::Pan | RotaryMode::Level => format!("{:+}", self.value),
            RotaryMode::Send if *self.value <= -96 => "−∞".into(),
            RotaryMode::ReverbLevel => {
                format!("{:+.0}", 20.0 * (f64::from(*self.value) / 25.0).log10())
            }
            _ => self.value.to_string(),
        }
    }
}
impl Widget for Rotary<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let enabled = self.appearance.enabled && self.known;
        ui.scope(|ui| {
            if !enabled {
                ui.disable();
            }
            ui.multiply_opacity(self.appearance.opacity.clamp(0.0, 1.0));
            let size = self.size.rotary();
            let minimum = *self.range.start();
            let maximum = *self.range.end();
            let (rect, mut response) =
                ui.allocate_exact_size(vec2(size, size), Sense::click_and_drag());
            dial_input(
                ui,
                &mut response,
                self.value,
                minimum,
                maximum,
                if matches!(self.mode, RotaryMode::Pan) {
                    Some(0)
                } else {
                    None
                },
            );
            response.widget_info(|| {
                egui::WidgetInfo::slider(ui.is_enabled(), f64::from(*self.value), self.name)
            });
            if ui.is_rect_visible(rect) {
                let center = rect.center();
                let start = std::f32::consts::PI * 0.75;
                let sweep = std::f32::consts::PI * 1.5;
                let fraction = |v: i16| {
                    f32::from(v.clamp(minimum, maximum) - minimum) / f32::from(maximum - minimum)
                };
                let current = fraction(*self.value);
                let origin = match self.origin {
                    ArcOrigin::Minimum => 0.0,
                    ArcOrigin::Value(v) => fraction(v),
                };
                let arc = |from: f32, to: f32| {
                    (0..=48)
                        .map(|i| {
                            let a = start + sweep * (from + (to - from) * i as f32 / 48.0);
                            center + vec2(a.cos(), a.sin()) * size * 0.43
                        })
                        .collect::<Vec<_>>()
                };
                let accent = self.appearance.color(if ui.is_enabled() {
                    self.color.unwrap_or(ui.visuals().selection.stroke.color)
                } else {
                    ui.visuals().weak_text_color()
                });
                let thickness = match self.size {
                    ComponentSize::Small => 2.0_f32,
                    ComponentSize::Medium => 2.5_f32,
                    ComponentSize::Large => 4.0_f32,
                };
                ui.painter().add(egui::Shape::line(
                    arc(0.0, 1.0),
                    Stroke::new(
                        thickness,
                        self.appearance
                            .color(ui.visuals().widgets.noninteractive.bg_stroke.color),
                    ),
                ));
                if self.known && (origin - current).abs() > f32::EPSILON {
                    ui.painter().add(egui::Shape::line(
                        arc(origin, current),
                        Stroke::new(thickness, accent),
                    ));
                }
                let visuals = ui.style().interact(&response);
                ui.painter().circle(
                    center,
                    size * 0.35,
                    self.appearance.color(visuals.bg_fill),
                    Stroke::new(
                        if response.has_focus() {
                            2.0_f32
                        } else {
                            1.0_f32
                        },
                        self.appearance.color(visuals.fg_stroke.color),
                    ),
                );
                if self.known {
                    let a = start + sweep * current;
                    let dir = vec2(a.cos(), a.sin());
                    ui.painter().line_segment(
                        [center + dir * size * 0.27, center + dir * size * 0.33],
                        Stroke::new(2.0_f32, accent),
                    );
                }
                let units = matches!(self.mode, RotaryMode::Level | RotaryMode::ReverbLevel);
                ui.painter().text(
                    center - vec2(0.0, if units { size * 0.045 } else { 0.0 }),
                    Align2::CENTER_CENTER,
                    self.text(),
                    FontId::proportional((size * 0.24).clamp(10.0, 21.0)),
                    self.appearance.color(ui.visuals().text_color()),
                );
                if units {
                    ui.painter().text(
                        center + vec2(0.0, size * 0.17),
                        Align2::CENTER_CENTER,
                        "dB",
                        FontId::proportional((size * 0.13).clamp(8.0, 11.0)),
                        ui.visuals().weak_text_color(),
                    );
                }
            }
            response.on_hover_text(format!(
                "{} · drag or scroll · arrows: 1 step · Shift: fine drag",
                self.name
            ))
        })
        .inner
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
        if response.dragged() {
            let speed = if ui.input(|i| i.modifiers.shift) {
                0.1
            } else {
                0.4
            };
            let motion = if response.drag_started() {
                response
                    .interact_pointer_pos()
                    .zip(ui.input(|i| i.pointer.press_origin()))
                    .map_or(response.drag_delta().y, |(point, origin)| {
                        point.y - origin.y
                    })
            } else {
                response.drag_delta().y
            };
            let delta = motion * speed;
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
    fn draw(
        size: ComponentSize,
        mode: RotaryMode,
        color: Option<Color32>,
        appearance: ControlAppearance,
        known: bool,
        value: &mut i16,
    ) -> (Response, egui::FullOutput) {
        let ctx = egui::Context::default();
        ctx.style_mut(|style| {
            style.visuals.selection.stroke.color = Color32::from_rgb(13, 123, 234)
        });
        let mut response = None;
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut rotary = Rotary::new(value, -30..=30, mode)
                    .size(size)
                    .appearance(appearance)
                    .known(known);
                if let Some(color) = color {
                    rotary = rotary.color(color);
                }
                response = Some(ui.add(rotary));
            });
        });
        (response.unwrap(), output)
    }
    #[test]
    fn pan_and_send_share_geometry_but_have_different_arc_origins_and_labels() {
        for size in ComponentSize::ALL {
            let mut pan = 15;
            let mut send = 15;
            let (p, pan_output) = draw(
                size,
                RotaryMode::Pan,
                Some(Color32::YELLOW),
                ControlAppearance::default(),
                true,
                &mut pan,
            );
            let (s, send_output) = draw(
                size,
                RotaryMode::Send,
                Some(Color32::YELLOW),
                ControlAppearance::default(),
                true,
                &mut send,
            );
            assert_eq!(p.rect, s.rect);
            assert_eq!(p.rect.size(), vec2(size.rotary(), size.rotary()));
            let circle = |out: &egui::FullOutput| {
                out.shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::epaint::Shape::Circle(c) => {
                            Some((c.center, c.radius, c.fill, c.stroke))
                        }
                        _ => None,
                    })
                    .unwrap()
            };
            assert_eq!(circle(&pan_output), circle(&send_output));
            let active_arc = |out: &egui::FullOutput| {
                out.shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::epaint::Shape::Path(path) if path.points.len() == 49 => {
                            Some(path.points.clone())
                        }
                        _ => None,
                    })
                    .nth(1)
                    .unwrap()
            };
            let pan_arc = active_arc(&pan_output);
            let send_arc = active_arc(&send_output);
            assert!(
                (pan_arc[0].x - p.rect.center().x).abs() < 0.01 && pan_arc[0].y < p.rect.center().y
            );
            assert!(send_arc[0].x < s.rect.center().x && send_arc[0].y > s.rect.center().y);
            assert_eq!(pan_arc.last(), send_arc.last());
            assert_eq!((pan, send), (15, 15));
            assert!(!p.changed() && !s.changed());
        }
    }
    #[test]
    fn theme_override_and_common_disabled_desaturation_preserve_values() {
        let mut value = 15;
        for override_color in [None, Some(crate::components::REVERB_COLOR)] {
            let (_, out) = draw(
                ComponentSize::Medium,
                RotaryMode::Send,
                override_color,
                ControlAppearance::default(),
                true,
                &mut value,
            );
            let colors = out
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::epaint::Shape::Path(path) => match &path.stroke.color {
                        egui::epaint::ColorMode::Solid(color) => Some(*color),
                        _ => None,
                    },
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(
                colors[1],
                override_color.unwrap_or(Color32::from_rgb(13, 123, 234))
            );
        }
        let (response, out) = draw(
            ComponentSize::Small,
            RotaryMode::Send,
            Some(crate::components::REVERB_COLOR),
            ControlAppearance {
                enabled: false,
                opacity: 0.4,
                saturation: 0.0,
            },
            true,
            &mut value,
        );
        assert!(!response.enabled() && !response.changed());
        assert_eq!(value, 15);
        for shape in out.shapes {
            if let egui::epaint::Shape::Path(path) = shape.shape
                && let egui::epaint::ColorMode::Solid(color) = path.stroke.color
            {
                assert_eq!(color.r(), color.g());
                assert_eq!(color.g(), color.b());
            }
        }
        let mut unknown = 99;
        let (response, _) = draw(
            ComponentSize::Large,
            RotaryMode::Level,
            None,
            ControlAppearance::default(),
            false,
            &mut unknown,
        );
        assert_eq!(unknown, 99);
        assert!(!response.changed());
    }
}
