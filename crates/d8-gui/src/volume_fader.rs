use d8_engine::MixerState;
use eframe::egui::{self, Color32, Response, Sense, Stroke, StrokeKind, Ui, Widget, vec2};

pub struct VolumeFader<'a> {
    pub value: &'a mut i16,
    pub height: f32,
    pub minimum: i16,
}

/// Same track, cap and interaction as a channel fader, rotated so level rises to the right.
pub struct HorizontalVolumeFader<'a> {
    pub value: &'a mut i16,
    pub width: f32,
    pub minimum: i16,
}
impl Widget for VolumeFader<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        Fader {
            value: self.value,
            length: self.height,
            minimum: self.minimum,
            horizontal: false,
        }
        .ui(ui)
    }
}
impl Widget for HorizontalVolumeFader<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        Fader {
            value: self.value,
            length: self.width,
            minimum: self.minimum,
            horizontal: true,
        }
        .ui(ui)
    }
}
struct Fader<'a> {
    value: &'a mut i16,
    length: f32,
    minimum: i16,
    horizontal: bool,
}
#[derive(Clone, Copy)]
struct FaderGeometry {
    screen: egui::Rect,
    horizontal: bool,
}
impl FaderGeometry {
    fn screen_point(self, p: egui::Pos2) -> egui::Pos2 {
        if self.horizontal {
            egui::pos2(self.screen.right() - p.y, self.screen.top() + p.x)
        } else {
            self.screen.min + p.to_vec2()
        }
    }
    fn local_point(self, p: egui::Pos2) -> egui::Pos2 {
        if self.horizontal {
            egui::pos2(p.y - self.screen.top(), self.screen.right() - p.x)
        } else {
            egui::Pos2::ZERO + (p - self.screen.min)
        }
    }
    fn screen_rect(self, rect: egui::Rect) -> egui::Rect {
        egui::Rect::from_two_pos(self.screen_point(rect.min), self.screen_point(rect.max))
    }
}
/// Paint in the original vertical coordinate system; all horizontal details rotate together.
struct FaderPainter<'a> {
    painter: &'a egui::Painter,
    geometry: FaderGeometry,
}
impl FaderPainter<'_> {
    fn rect(&self, rect: egui::Rect, radius: u8, fill: Color32, stroke: Stroke, kind: StrokeKind) {
        self.painter
            .rect(self.geometry.screen_rect(rect), radius, fill, stroke, kind);
    }
    fn rect_filled(&self, rect: egui::Rect, radius: u8, fill: Color32) {
        self.painter
            .rect_filled(self.geometry.screen_rect(rect), radius, fill);
    }
    fn line_segment(&self, points: [egui::Pos2; 2], stroke: Stroke) {
        self.painter
            .line_segment(points.map(|p| self.geometry.screen_point(p)), stroke);
    }
}
impl Widget for Fader<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let sizes = crate::layout::MixerLayout::current(ui.ctx()).metrics();
        let size = if self.horizontal {
            vec2(self.length, sizes.fader_width)
        } else {
            vec2(sizes.fader_width, self.length)
        };
        let (screen, mut response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let geometry = FaderGeometry {
            screen,
            horizontal: self.horizontal,
        };
        let rect =
            egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(sizes.fader_width, self.length));
        let before = *self.value;
        let top = rect.top() + sizes.cap_height * 0.5;
        let bottom = rect.bottom() - sizes.cap_height * 0.5;
        let vertical = sizes.cap_height / 30.0;
        let position = |value: i16| {
            egui::remap(
                f32::from(value),
                f32::from(self.minimum)..=f32::from(MixerState::VOLUME_MAX),
                bottom..=top,
            )
        };
        let from_y = |y: f32| {
            egui::remap_clamp(
                y,
                top..=bottom,
                f32::from(MixerState::VOLUME_MAX)..=f32::from(self.minimum),
            )
            .round() as i16
        };
        let cap = egui::Rect::from_center_size(
            egui::pos2(rect.center().x, position(*self.value)),
            vec2(sizes.cap_width, sizes.cap_height),
        );
        if ui.is_enabled() {
            if response.drag_started() || response.clicked() {
                response.request_focus();
            }
            if response.drag_started() {
                let origin = ui
                    .input(|input| input.pointer.press_origin())
                    .map(|p| geometry.local_point(p));
                let offset = origin
                    .filter(|point| cap.contains(*point))
                    .map_or(0.0, |point| point.y - cap.center().y);
                ui.data_mut(|data| data.insert_temp(response.id.with("cap-offset"), offset));
            }
            if response.dragged()
                && let Some(pointer) = response
                    .interact_pointer_pos()
                    .map(|p| geometry.local_point(p))
            {
                let offset = ui
                    .data(|data| data.get_temp::<f32>(response.id.with("cap-offset")))
                    .unwrap_or(0.0);
                *self.value = from_y(pointer.y - offset);
            } else if response.clicked()
                && let Some(pointer) = response
                    .interact_pointer_pos()
                    .map(|p| geometry.local_point(p))
                && !cap.contains(pointer)
            {
                *self.value = from_y(pointer.y);
            }
            wheel_level_range(ui, &response, self.value, self.minimum);
            if response.has_focus() {
                ui.input(|input| {
                    for (key, step) in [
                        (egui::Key::ArrowUp, 1),
                        (egui::Key::ArrowRight, 1),
                        (egui::Key::ArrowDown, -1),
                        (egui::Key::ArrowLeft, -1),
                    ] {
                        if input.key_pressed(key) {
                            *self.value += step;
                        }
                    }
                    if input.key_pressed(egui::Key::Home) {
                        *self.value = self.minimum;
                    }
                    if input.key_pressed(egui::Key::End) {
                        *self.value = MixerState::VOLUME_MAX;
                    }
                });
            }
            *self.value = (*self.value).clamp(self.minimum, MixerState::VOLUME_MAX);
        }
        if *self.value != before {
            response.mark_changed();
        }
        response.widget_info(|| {
            egui::WidgetInfo::slider(ui.is_enabled(), f64::from(*self.value), "Volume in dB")
        });
        if ui.is_rect_visible(screen) {
            let painter = FaderPainter {
                painter: ui.painter(),
                geometry,
            };
            let x = rect.center().x;
            let rail =
                egui::Rect::from_min_max(egui::pos2(x - 3.0, top), egui::pos2(x + 3.0, bottom));
            painter.rect(
                rail,
                3,
                ui.visuals().extreme_bg_color,
                Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.bg_stroke.color),
                StrokeKind::Inside,
            );
            for value in [0, -12, -24, -48, -72, self.minimum] {
                let y = position(value);
                for sign in [-1.0, 1.0] {
                    painter.line_segment(
                        [
                            egui::pos2(x + sign * 7.0, y),
                            egui::pos2(x + sign * 13.0, y),
                        ],
                        Stroke::new(1.0_f32, ui.visuals().weak_text_color().gamma_multiply(0.45)),
                    );
                }
            }
            let cap = egui::Rect::from_center_size(
                egui::pos2(x, position(*self.value)),
                vec2(sizes.cap_width, sizes.cap_height),
            );
            painter.rect_filled(
                cap.translate(vec2(1.5, 2.0)),
                3,
                Color32::from_black_alpha(90),
            );
            painter.rect(
                cap,
                3,
                Color32::from_rgb(161, 169, 179),
                Stroke::new(
                    if response.has_focus() {
                        2.0_f32
                    } else {
                        1.0_f32
                    },
                    if response.has_focus() {
                        ui.visuals().selection.stroke.color
                    } else {
                        Color32::from_rgb(62, 68, 77)
                    },
                ),
                StrokeKind::Inside,
            );
            painter.rect_filled(
                egui::Rect::from_min_max(
                    cap.min + vec2(2.0, 2.0),
                    cap.max - vec2(2.0, 16.0 * vertical),
                ),
                2,
                Color32::from_rgb(199, 205, 212),
            );
            painter.rect_filled(
                egui::Rect::from_min_max(
                    cap.min + vec2(2.0, 17.0 * vertical),
                    cap.max - vec2(2.0, 2.0),
                ),
                2,
                Color32::from_rgb(132, 141, 153),
            );
            let grip = sizes.cap_width / 26.0;
            for dy in [-9.0, -6.0, 6.0, 9.0] {
                painter.line_segment(
                    [
                        cap.center() + vec2(-9.0 * grip, dy * vertical),
                        cap.center() + vec2(9.0 * grip, dy * vertical),
                    ],
                    Stroke::new(1.0_f32, Color32::from_rgb(98, 107, 119)),
                );
            }
            painter.line_segment(
                [
                    cap.center() + vec2(-11.0 * grip, 0.0),
                    cap.center() + vec2(11.0 * grip, 0.0),
                ],
                Stroke::new(3.0_f32, Color32::from_rgb(37, 43, 52)),
            );
            painter.line_segment(
                [
                    cap.center() + vec2(-10.0 * grip, 1.5),
                    cap.center() + vec2(10.0 * grip, 1.5),
                ],
                Stroke::new(1.0_f32, Color32::from_rgb(224, 228, 234)),
            );
        }
        response.on_hover_text("Volume · drag the cap or click the track · wheel/arrows: 1 dB")
    }
}

/// Shared volume-wheel behavior for faders and matrix intersections.
pub fn wheel_level(ui: &mut Ui, response: &Response, level: &mut i16) {
    wheel_level_range(ui, response, level, MixerState::VOLUME_MIN);
}

fn wheel_level_range(ui: &mut Ui, response: &Response, level: &mut i16, minimum: i16) {
    if !ui.is_enabled() {
        return;
    }
    if response.hovered() {
        let wheel = ui.input_mut(|input| {
            let amount = input
                .raw
                .events
                .iter()
                .filter_map(|event| {
                    if let egui::Event::MouseWheel { unit, delta, .. } = event {
                        Some(
                            delta.y
                                * match unit {
                                    egui::MouseWheelUnit::Line => 1.0,
                                    egui::MouseWheelUnit::Point => 1.0 / 40.0,
                                    egui::MouseWheelUnit::Page => 10.0,
                                },
                        )
                    } else {
                        None
                    }
                })
                .sum::<f32>();
            if amount != 0.0 {
                input.raw.events.retain(
                    |event| !matches!(event, egui::Event::MouseWheel {delta,..} if delta.y!=0.0),
                );
                input.raw_scroll_delta.y = 0.0;
                input.smooth_scroll_delta.y = 0.0;
            }
            amount
        });
        if wheel != 0.0 {
            let accumulated = ui.data_mut(|data| {
                let value =
                    data.get_temp_mut_or(response.id.with("fader-wheel"), f32::from(*level));
                if value.round() as i16 != *level {
                    *value = f32::from(*level);
                }
                *value =
                    (*value + wheel).clamp(f32::from(minimum), f32::from(MixerState::VOLUME_MAX));
                *value
            });
            *level = accumulated.round() as i16;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(
        context: &egui::Context,
        value: &mut i16,
        enabled: bool,
        events: Vec<egui::Event>,
    ) -> Response {
        let mut response = None;
        let _ = context.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(300.0, 400.0),
                )),
                events,
                ..Default::default()
            },
            |context| {
                egui::CentralPanel::default().show(context, |ui| {
                    response = Some(ui.add_enabled(
                        enabled,
                        VolumeFader {
                            value,
                            height: 190.0,
                            minimum: MixerState::VOLUME_MIN,
                        },
                    ));
                });
            },
        );
        response.unwrap()
    }

    fn wheel(lines: f32) -> egui::Event {
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: vec2(0.0, lines),
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn horizontal_fader_rotates_the_cap_and_preserves_grab_offset_for_each_layout() {
        for layout in crate::layout::MixerLayout::ALL {
            let ctx = egui::Context::default();
            layout.install(&ctx);
            let mut value = -45;
            let mut draw = |enabled, events| {
                let mut response = None;
                let output = ctx.run(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            response = Some(ui.add_enabled(
                                enabled,
                                HorizontalVolumeFader {
                                    value: &mut value,
                                    width: 190.0,
                                    minimum: -90,
                                },
                            ));
                        });
                    },
                );
                (value, response.unwrap(), output)
            };
            let (value, response, output) = draw(true, vec![]);
            assert_eq!(value, -45);
            assert!(!response.changed());
            let sizes = layout.metrics();
            assert_eq!(response.rect.size(), vec2(190.0, sizes.fader_width));
            assert!(output.shapes.iter().any(|shape|matches!(&shape.shape,egui::epaint::Shape::Rect(rect) if rect.fill==Color32::from_rgb(161,169,179) && rect.rect.size()==vec2(sizes.cap_height,sizes.cap_width))));
            let grip = response.rect.center() + vec2(8.0, 0.0);
            draw(true, vec![egui::Event::PointerMoved(grip)]);
            let (value, _, _) = draw(
                true,
                vec![egui::Event::PointerButton {
                    pos: grip,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            assert_eq!(value, -45);
            let moved = grip + vec2(20.0, 0.0);
            let (value, response, _) = draw(true, vec![egui::Event::PointerMoved(moved)]);
            assert!(response.changed());
            assert!((-35..=-33).contains(&value));
            let (off_axis, _, _) = draw(
                true,
                vec![egui::Event::PointerMoved(moved + vec2(0.0, 20.0))],
            );
            assert_eq!(off_axis, value);
            let (released, _, _) = draw(
                true,
                vec![egui::Event::PointerButton {
                    pos: moved + vec2(0.0, 20.0),
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            assert_eq!(released, value);
            let (disabled, _, _) = draw(false, vec![egui::Event::PointerMoved(grip), wheel(20.0)]);
            assert_eq!(disabled, value);
        }
    }

    #[test]
    fn wheel_over_empty_track_moves_one_db_consumes_scroll_and_respects_limits() {
        let context = egui::Context::default();
        let mut value = -20;
        let response = frame(&context, &mut value, true, Vec::new());
        let track = egui::pos2(response.rect.center().x, response.rect.bottom() - 40.0);
        frame(
            &context,
            &mut value,
            true,
            vec![egui::Event::PointerMoved(track)],
        );
        assert!(frame(&context, &mut value, true, vec![wheel(1.0)]).changed());
        assert_eq!(value, -19);
        assert_eq!(context.input(|input| input.raw_scroll_delta.y), 0.0);
        assert!(!frame(&context, &mut value, true, Vec::new()).changed());
        assert_eq!(value, -19, "idle rendering must not repeat a wheel event");
        value = 0;
        assert!(!frame(&context, &mut value, true, vec![wheel(10.0)]).changed());
        assert_eq!(value, 0);
        frame(&context, &mut value, true, vec![wheel(-200.0)]);
        assert_eq!(value, MixerState::VOLUME_MIN);
        assert!(!frame(&context, &mut value, false, vec![wheel(1.0)]).changed());
        assert_eq!(value, MixerState::VOLUME_MIN);
    }

    #[test]
    fn grabbing_cap_off_center_preserves_gain_until_dragged() {
        let context = egui::Context::default();
        let mut value = -45;
        let response = frame(&context, &mut value, true, Vec::new());
        let grip = response.rect.center() + vec2(0.0, 10.0);
        frame(
            &context,
            &mut value,
            true,
            vec![egui::Event::PointerMoved(grip)],
        );
        frame(
            &context,
            &mut value,
            true,
            vec![egui::Event::PointerButton {
                pos: grip,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(value, -45);
        let moved = grip - vec2(0.0, 20.0);
        assert!(
            frame(
                &context,
                &mut value,
                true,
                vec![egui::Event::PointerMoved(moved)]
            )
            .changed()
        );
        assert!(
            (-35..=-33).contains(&value),
            "drag must preserve grip offset: {value}"
        );
        let after = value;
        frame(
            &context,
            &mut value,
            true,
            vec![egui::Event::PointerButton {
                pos: moved,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(value, after);
    }
}
