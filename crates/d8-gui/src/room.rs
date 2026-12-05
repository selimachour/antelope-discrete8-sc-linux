// Room display dimensions derived from AntelopeControl's stock Auraverb catalog.
// Source: https://github.com/bayanisms/AntelopeControl/blob/06ae61c3bb6db0dca9e90f560487cf0a2c00a02d/crates/ac-ui/ui/assets/reverb-catalog.js
// The lookup is display metadata; no physical unit or acoustic calibration is asserted.
// MIT License
//
// Copyright (c) 2026 AntelopeControl contributors
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all
// copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.

use crate::components::ComponentSize;
use eframe::egui::{self, Align2, Color32, FontId, Sense, Stroke, Widget, vec2};

const DIMENSIONS: [[u8; 3]; 101] = [
    [4, 2, 2],
    [5, 3, 2],
    [5, 3, 2],
    [5, 3, 2],
    [6, 3, 2],
    [6, 3, 2],
    [7, 4, 3],
    [7, 4, 3],
    [8, 4, 3],
    [8, 4, 3],
    [8, 5, 3],
    [9, 5, 3],
    [9, 5, 4],
    [10, 5, 4],
    [10, 6, 4],
    [10, 6, 4],
    [11, 6, 4],
    [11, 6, 4],
    [12, 6, 5],
    [12, 7, 5],
    [13, 7, 5],
    [13, 7, 5],
    [13, 7, 5],
    [14, 8, 5],
    [14, 8, 6],
    [15, 8, 6],
    [15, 8, 6],
    [16, 9, 6],
    [16, 9, 6],
    [16, 9, 6],
    [17, 9, 7],
    [17, 9, 7],
    [18, 10, 7],
    [18, 10, 7],
    [18, 10, 7],
    [19, 10, 7],
    [19, 11, 7],
    [20, 11, 8],
    [20, 11, 8],
    [21, 11, 8],
    [21, 12, 8],
    [21, 12, 8],
    [22, 12, 8],
    [22, 12, 9],
    [23, 12, 9],
    [23, 13, 9],
    [24, 13, 9],
    [24, 13, 9],
    [24, 13, 9],
    [25, 14, 10],
    [25, 14, 10],
    [26, 14, 10],
    [26, 14, 10],
    [26, 14, 10],
    [27, 15, 10],
    [27, 15, 11],
    [28, 15, 11],
    [28, 15, 11],
    [29, 16, 11],
    [29, 16, 11],
    [29, 16, 11],
    [30, 16, 12],
    [30, 17, 12],
    [31, 17, 12],
    [31, 17, 12],
    [32, 17, 12],
    [32, 17, 12],
    [32, 18, 13],
    [33, 18, 13],
    [33, 18, 13],
    [34, 18, 13],
    [34, 19, 13],
    [34, 19, 13],
    [35, 19, 14],
    [35, 19, 14],
    [36, 20, 14],
    [36, 20, 14],
    [37, 20, 14],
    [37, 20, 14],
    [37, 20, 15],
    [38, 21, 15],
    [38, 21, 15],
    [39, 21, 15],
    [39, 21, 15],
    [39, 22, 15],
    [40, 22, 15],
    [40, 22, 16],
    [41, 22, 16],
    [41, 23, 16],
    [42, 23, 16],
    [42, 23, 16],
    [42, 23, 16],
    [43, 23, 17],
    [43, 24, 17],
    [44, 24, 17],
    [44, 24, 17],
    [45, 24, 17],
    [45, 25, 17],
    [45, 25, 18],
    [46, 25, 18],
    [46, 25, 18],
];
const EDGES: [(usize, usize); 12] = [
    (0, 1),
    (2, 3),
    (4, 5),
    (6, 7),
    (0, 2),
    (1, 3),
    (4, 6),
    (5, 7),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];
// Three edges sharing the front lower corner, like CAD dimension axes.
const AXES: [(usize, usize); 3] = [(3, 2), (3, 1), (3, 7)];

fn corners(dimensions: [u8; 3]) -> [egui::Pos2; 8] {
    std::array::from_fn(|index| {
        let x = if index & 1 != 0 {
            f32::from(dimensions[0])
        } else {
            0.0
        };
        let y = if index & 2 != 0 {
            f32::from(dimensions[1])
        } else {
            0.0
        };
        let z = if index & 4 != 0 {
            f32::from(dimensions[2])
        } else {
            0.0
        };
        egui::pos2((x - y) * 0.75, (x + y) * 0.35 - z)
    })
}
/// One projection for every preset: fixed origin, directions and pixels per display unit.
fn project(rect: egui::Rect, dimensions: [u8; 3]) -> [egui::Pos2; 8] {
    let maximum = corners(DIMENSIONS[100]);
    let reference = maximum[3];
    let bounds = egui::Rect::from_points(&maximum.map(|p| egui::Pos2::ZERO + (p - reference)));
    let scale = 2.0 * (74.0 / bounds.width()).min(74.0 / bounds.height());
    let origin = egui::pos2(
        rect.right() - 24.0 - bounds.right() * scale,
        rect.bottom() - 18.0,
    );
    let points = corners(dimensions);
    points.map(|p| origin + (p - points[3]) * scale)
}
pub struct RoomDiagram {
    pub raw: u8,
    pub accent: Color32,
    pub size: ComponentSize,
}
impl Widget for RoomDiagram {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let Self { raw, accent, size } = self;
        let dimensions = DIMENSIONS[usize::from(raw.min(100))];
        let (rect, response) = ui.allocate_exact_size(size.room(), Sense::hover());
        if ui.is_rect_visible(rect) {
            let projected = project(rect, dimensions);
            for (from, to) in EDGES {
                let axis = AXES
                    .iter()
                    .any(|&(a, b)| (a == from && b == to) || (a == to && b == from));
                let rear = from == 0 || to == 0;
                ui.painter().line_segment(
                    [projected[from], projected[to]],
                    Stroke::new(
                        if axis { 1.5_f32 } else { 1.0_f32 },
                        accent.gamma_multiply(if rear {
                            0.25
                        } else if axis {
                            0.95
                        } else {
                            0.5
                        }),
                    ),
                );
            }
            for (axis, ((from, to), offset)) in AXES
                .into_iter()
                .zip([vec2(-7.0, 9.0), vec2(10.0, 9.0), vec2(12.0, -8.0)])
                .enumerate()
            {
                let center = projected[from] + (projected[to] - projected[from]) * 0.5 + offset;
                let text = dimensions[axis].to_string();
                let font = FontId::proportional(size.room_label_font());
                let galley = ui
                    .painter()
                    .layout_no_wrap(text, font, ui.visuals().text_color());
                ui.painter().rect_filled(
                    egui::Rect::from_center_size(center, galley.size() + vec2(3.0, 1.0)),
                    1,
                    ui.visuals().panel_fill,
                );
                ui.painter().text(
                    center,
                    Align2::CENTER_CENTER,
                    galley.job.text.clone(),
                    FontId::proportional(size.room_label_font()),
                    ui.visuals().text_color(),
                );
            }
        }
        response.on_hover_text(format!(
            "Room size {} · {}/{}/{} · display dimensions from the stock AuraVerb lookup",
            raw, dimensions[0], dimensions[1], dimensions[2]
        ))
    }
}

#[cfg(test)]
fn ui(ui: &mut egui::Ui, raw: u8, accent: Color32) {
    ui.add(RoomDiagram {
        raw,
        accent,
        size: ComponentSize::Small,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projection_keeps_origin_and_unit_scale_fixed_and_grows_each_axis_independently() {
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, ComponentSize::Small.room());
        let base = project(rect, DIMENSIONS[0]);
        let origin = base[3];
        let mut previous = [0.0; 3];
        for dimensions in DIMENSIONS {
            let points = project(rect, dimensions);
            assert_eq!(points[3], origin);
            assert!(points.iter().all(|&p| rect.contains(p)));
            for (axis, (from, to)) in AXES.into_iter().enumerate() {
                let length = (points[to] - points[from]).length();
                assert!(length + 0.001 >= previous[axis]);
                previous[axis] = length;
                let units = (base[to] - base[from]).length() / f32::from(DIMENSIONS[0][axis]);
                assert!((length / f32::from(dimensions[axis]) - units).abs() < 0.001);
            }
        }
        let base_dimensions = [10, 8, 6];
        let base = project(rect, base_dimensions);
        for changed_axis in 0..3 {
            let mut dimensions = base_dimensions;
            dimensions[changed_axis] += 5;
            let grown = project(rect, dimensions);
            for (axis, (_, end)) in AXES.into_iter().enumerate() {
                if axis == changed_axis {
                    assert!((grown[end] - origin).length() > (base[end] - origin).length());
                } else {
                    assert!((grown[end] - base[end]).length() < 0.001);
                }
            }
        }
    }

    #[test]
    fn drawing_has_twelve_edges_and_only_three_dimension_labels_that_follow_room_size() {
        for (raw, expected) in [(0, vec!["2", "2", "4"]), (100, vec!["18", "25", "46"])] {
            let ctx = egui::Context::default();
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_width(128.0);
                    super::ui(ui, raw, Color32::YELLOW);
                });
            });
            assert_eq!(
                output
                    .shapes
                    .iter()
                    .filter(|shape| matches!(shape.shape, egui::epaint::Shape::LineSegment { .. }))
                    .count(),
                12
            );
            let mut labels = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::epaint::Shape::Text(text)
                        if text.galley.job.text.parse::<u8>().is_ok() =>
                    {
                        Some(text.galley.job.text.as_str())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            labels.sort_unstable();
            assert_eq!(labels, expected);
        }
    }
    #[test]
    fn dimensions_match_every_archived_stock_label_and_axes_share_one_corner() {
        let source = include_str!(
            "../../../references/antelope-fx/upstream/AntelopeControl/crates/ac-ui/ui/assets/reverb-catalog.js"
        );
        let start = source.find("\"room\":[").unwrap() + 7;
        let mut stream =
            serde_json::Deserializer::from_str(&source[start..]).into_iter::<serde_json::Value>();
        let rows = stream.next().unwrap().unwrap();
        let rows = rows.as_array().unwrap();
        assert_eq!(rows.len(), 101);
        for (raw, dimensions) in DIMENSIONS.into_iter().enumerate() {
            assert_eq!(rows[raw]["raw"], raw);
            assert_eq!(
                rows[raw]["text"],
                format!("{}/{}/{}", dimensions[0], dimensions[1], dimensions[2])
            );
            assert!(dimensions.into_iter().all(|v| v > 0));
            let points = corners(dimensions);
            assert!(points.iter().all(|point| point.is_finite()));
            for (axis, (from, to)) in AXES.into_iter().enumerate() {
                assert_eq!(from, 3);
                assert_eq!((from ^ to).trailing_zeros() as usize, axis);
            }
        }
        let mut edges = std::collections::HashSet::new();
        for (from, to) in EDGES {
            assert_eq!((from ^ to).count_ones(), 1);
            assert!(edges.insert((from.min(to), from.max(to))));
        }
        assert_eq!(edges.len(), 12);
    }
}
