use crate::Tab;
use eframe::egui::{self, Color32, Painter, Pos2, Stroke, vec2};

#[derive(Clone, Copy)]
pub enum Icon {
    Speaker,
    Headphones,
    Gear,
}
pub fn for_tab(tab: Tab) -> Option<Icon> {
    match tab {
        Tab::Monitor1 | Tab::Monitor2 => Some(Icon::Speaker),
        Tab::Headphones1 | Tab::Headphones2 => Some(Icon::Headphones),
        Tab::Settings => Some(Icon::Gear),
        _ => None,
    }
}

// Vector strokes match the existing preamp icons without relying on symbol fonts.
pub fn paint(painter: &Painter, icon: Icon, center: Pos2, color: Color32) {
    let point = |x, y| center + vec2(x, y);
    let stroke = Stroke::new(1.4_f32, color);
    match icon {
        Icon::Speaker => {
            painter.add(egui::Shape::closed_line(
                vec![
                    point(-7.0, -3.0),
                    point(-4.0, -3.0),
                    point(0.0, -7.0),
                    point(0.0, 7.0),
                    point(-4.0, 3.0),
                    point(-7.0, 3.0),
                ],
                stroke,
            ));
            for (radius, spread) in [(4.0, 0.8_f32), (7.0, 0.9)] {
                painter.add(egui::Shape::line(
                    (0..=12)
                        .map(|i| {
                            let a = -spread + 2.0 * spread * i as f32 / 12.0;
                            point(radius * a.cos(), radius * a.sin())
                        })
                        .collect(),
                    stroke,
                ));
            }
        }
        Icon::Headphones => {
            painter.add(egui::Shape::line(
                (0..=20)
                    .map(|i| {
                        let a = std::f32::consts::PI * i as f32 / 20.0;
                        point(6.0 * a.cos(), -6.0 * a.sin())
                    })
                    .collect(),
                stroke,
            ));
            for x in [-6.0, 6.0] {
                painter.rect_stroke(
                    egui::Rect::from_center_size(point(x, 3.0), vec2(3.5, 7.0)),
                    1,
                    stroke,
                    egui::StrokeKind::Middle,
                );
            }
        }
        Icon::Gear => {
            let points = (0..32)
                .map(|i| {
                    let a = std::f32::consts::TAU * i as f32 / 32.0;
                    let r = if i % 4 == 1 || i % 4 == 2 { 8.0 } else { 6.0 };
                    point(r * a.cos(), r * a.sin())
                })
                .collect();
            painter.add(egui::Shape::closed_line(points, stroke));
            painter.circle_stroke(center, 2.7, stroke);
        }
    }
}
