use d8_engine::InputType;
use eframe::egui::{self, Color32, Response, Sense, Stroke, StrokeKind, Ui, Vec2, vec2};

/// Draw vector icons so the controls do not depend on installed symbol fonts.
pub fn button(ui: &mut Ui, kind: InputType, selected: bool, accent: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    let label = match kind {
        InputType::Mic => "Microphone",
        InputType::Line => "Line · TS jack",
        InputType::Instrument => "Instrument · guitar",
    };
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            selected,
            label,
        )
    });
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact_selectable(&response, selected);
        let color = if !ui.is_enabled() {
            ui.visuals().weak_text_color()
        } else if selected {
            accent
        } else {
            visuals.fg_stroke.color
        };
        let fill = if selected {
            accent.gamma_multiply(0.15)
        } else {
            visuals.bg_fill
        };
        ui.painter().rect_filled(rect, 0, fill);
        let border = if selected || response.has_focus() {
            Stroke::new(1.0_f32, color)
        } else {
            visuals.bg_stroke
        };
        ui.painter()
            .rect_stroke(rect, 0, border, StrokeKind::Inside);
        let painter = ui.painter_at(rect.shrink(2.0));
        let origin = rect.center() - vec2(12.0, 12.0);
        let point = |x: f32, y: f32| origin + vec2(x, y) * 0.75;
        let stroke = Stroke::new(1.4_f32, color);
        match kind {
            InputType::Mic => {
                painter.rect_stroke(
                    egui::Rect::from_min_max(point(12.0, 3.0), point(20.0, 19.0)),
                    4,
                    stroke,
                    StrokeKind::Middle,
                );
                painter.line_segment([point(12.0, 8.0), point(20.0, 8.0)], stroke);
                painter.line_segment([point(12.0, 11.0), point(20.0, 11.0)], stroke);
                painter.add(egui::Shape::line(
                    vec![
                        point(8.0, 14.0),
                        point(8.0, 19.0),
                        point(11.0, 23.0),
                        point(21.0, 23.0),
                        point(24.0, 19.0),
                        point(24.0, 14.0),
                    ],
                    stroke,
                ));
                painter.line_segment([point(16.0, 23.0), point(16.0, 29.0)], stroke);
                painter.line_segment([point(10.0, 29.0), point(22.0, 29.0)], stroke);
            }
            InputType::Line => {
                // A mono TS plug: one insulating band between tip and sleeve.
                painter.add(egui::Shape::closed_line(
                    vec![
                        point(13.0, 17.0),
                        point(13.0, 6.0),
                        point(16.0, 2.0),
                        point(19.0, 6.0),
                        point(19.0, 17.0),
                    ],
                    stroke,
                ));
                painter.line_segment([point(13.0, 8.0), point(19.0, 8.0)], stroke);
                painter.rect_stroke(
                    egui::Rect::from_min_max(point(10.0, 17.0), point(22.0, 27.0)),
                    1,
                    stroke,
                    StrokeKind::Middle,
                );
                painter.line_segment([point(10.0, 21.0), point(22.0, 21.0)], stroke);
                painter.line_segment([point(16.0, 27.0), point(16.0, 32.0)], stroke);
            }
            InputType::Instrument => {
                let guitar = |x: f32, y: f32| {
                    let offset = vec2(x - 12.0, y - 16.0);
                    let (sin, cos) = 0.55_f32.sin_cos();
                    rect.center()
                        + Vec2::new(
                            (offset.x * cos - offset.y * sin) * 0.75,
                            (offset.x * sin + offset.y * cos) * 0.75,
                        )
                };
                let body = [
                    (10.0, 17.0),
                    (8.0, 16.0),
                    (6.0, 18.0),
                    (7.0, 21.0),
                    (4.0, 24.0),
                    (4.0, 27.0),
                    (7.0, 30.0),
                    (12.0, 31.0),
                    (17.0, 30.0),
                    (20.0, 27.0),
                    (20.0, 24.0),
                    (17.0, 21.0),
                    (18.0, 18.0),
                    (16.0, 16.0),
                    (14.0, 17.0),
                ];
                painter.add(egui::Shape::line(
                    body.into_iter().map(|(x, y)| guitar(x, y)).collect(),
                    stroke,
                ));
                painter.add(egui::Shape::closed_line(
                    vec![
                        guitar(10.0, 17.0),
                        guitar(10.0, 5.0),
                        guitar(14.0, 5.0),
                        guitar(14.0, 17.0),
                    ],
                    stroke,
                ));
                painter.add(egui::Shape::closed_line(
                    vec![
                        guitar(9.0, 5.0),
                        guitar(9.0, 0.0),
                        guitar(15.0, 0.0),
                        guitar(15.0, 5.0),
                    ],
                    stroke,
                ));
                painter.circle_stroke(guitar(12.0, 23.0), 2.3, stroke);
                painter.line_segment([guitar(9.0, 28.0), guitar(15.0, 28.0)], stroke);
            }
        }
    }
    response.on_hover_text(label)
}
