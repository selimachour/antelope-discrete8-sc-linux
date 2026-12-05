use crate::meter::LevelMeter;
use eframe::egui::{self, Color32};

/// Shared overview and viewport interaction for strip and matrix layouts.
pub fn navigator(
    ui: &mut egui::Ui,
    accent: Color32,
    meters: Option<&[d8_engine::MeterLevel; 32]>,
    content: f32,
    viewport: f32,
    offset: &mut f32,
    include_return: bool,
) {
    if !needed(content, viewport) {
        *offset = 0.0;
        return;
    }
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 48.0),
        egui::Sense::click_and_drag(),
    );
    let columns = if include_return { 33 } else { 32 };
    let cell = rect.width() / columns as f32;
    for index in 0..columns {
        let tile = egui::Rect::from_min_size(
            rect.min + egui::vec2(index as f32 * cell, 0.0),
            egui::vec2(cell, rect.height()),
        );
        ui.painter().rect_filled(
            tile,
            0,
            ui.visuals()
                .faint_bg_color
                .lerp_to_gamma(accent, if index % 2 == 0 { 0.035 } else { 0.09 }),
        );
        ui.painter().vline(
            tile.right(),
            tile.y_range(),
            egui::Stroke::new(1.0_f32, ui.visuals().weak_text_color().gamma_multiply(0.18)),
        );
        ui.painter().text(
            egui::pos2(tile.center().x, tile.bottom() - 7.0),
            egui::Align2::CENTER_CENTER,
            if index == 32 {
                "RV".into()
            } else {
                format!("{}", index + 1)
            },
            egui::FontId::monospace(9.0),
            ui.visuals().text_color(),
        );
        if index < 32 {
            let meter = egui::Rect::from_min_size(
                egui::pos2(tile.center().x - 1.5, tile.top() + 3.0),
                egui::vec2(3.0, 30.0),
            );
            ui.put(
                meter,
                LevelMeter {
                    height: 30.0,
                    clip_target: Some(index),
                    width: 3.0,
                    level: meters.map(|m| m[index]),
                    label: "Input signal · mixer navigator",
                },
            );
        }
    }
    let total = content.max(viewport).max(1.0);
    if response.contains_pointer() {
        let wheel: f32 = crate::routing::take_wheel(ui)
            .into_iter()
            .map(|(amount, _)| amount)
            .sum();
        if wheel != 0.0 {
            *offset = (*offset + wheel * total / columns as f32)
                .clamp(0.0, (content - viewport).max(0.0));
            ui.ctx().request_repaint();
        }
    }
    let width = (rect.width() * viewport / total).clamp(1.0, rect.width());
    let left = rect.left() + *offset / total * rect.width();
    let overlay = egui::Rect::from_min_size(
        egui::pos2(left, rect.top()),
        egui::vec2(width, rect.height()),
    );
    if response.drag_started() {
        let origin = ui
            .input(|i| i.pointer.press_origin())
            .unwrap_or(overlay.center());
        let grab = if overlay.contains(origin) {
            origin.x - overlay.left()
        } else {
            width * 0.5
        };
        ui.data_mut(|data| data.insert_temp(response.id.with("navigator-grab"), grab));
    }
    if (response.dragged() || response.clicked())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let grab = if response.dragged() {
            ui.data(|data| data.get_temp::<f32>(response.id.with("navigator-grab")))
                .unwrap_or(width * 0.5)
        } else {
            width * 0.5
        };
        *offset = ((pointer.x - rect.left() - grab) / rect.width() * total)
            .clamp(0.0, (content - viewport).max(0.0));
        ui.ctx().request_repaint();
    }
    let overlay = overlay.translate(egui::vec2(
        rect.left() + *offset / total * rect.width() - left,
        0.0,
    ));
    let hovered = response.hovered()
        && ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|p| overlay.contains(p));
    let (fill, stroke) = navigator_colors(
        accent,
        ui.visuals().weak_text_color(),
        hovered || response.dragged(),
    );
    ui.painter().rect(
        overlay,
        3,
        fill,
        egui::Stroke::new(1.0_f32, stroke),
        egui::StrokeKind::Inside,
    );
    response.on_hover_text(
            if include_return {"Wheel or drag to navigate inputs 1–32 and RV (AuraVerb returns); click to center the view."} else {"Wheel left/right or drag the viewport outline to navigate all 32 channels; click to center the view."},
        );
}

pub(crate) fn navigator_colors(
    accent: Color32,
    neutral: Color32,
    hovered: bool,
) -> (Color32, Color32) {
    if hovered {
        let color = accent.lerp_to_gamma(neutral, 0.55);
        (color.gamma_multiply(0.05), color.gamma_multiply(0.7))
    } else {
        (Color32::TRANSPARENT, neutral.gamma_multiply(0.4))
    }
}

/// Ignore subpixel rounding when the complete strip row already fits.
pub fn needed(content: f32, viewport: f32) -> bool {
    content > viewport + 0.5
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fitted_rows_hide_navigation_and_clear_an_old_scroll_offset() {
        let ctx = egui::Context::default();
        let mut offset = 400.0;
        for (content, visible) in [(900.0, true), (200.0, false), (900.0, true)] {
            let mut consumed = 0.0;
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let top = ui.cursor().top();
                    navigator(ui, Color32::CYAN, None, content, 300.0, &mut offset, true);
                    consumed = ui.cursor().top() - top;
                });
            });
            assert_eq!(consumed > 0.0, visible);
            assert_eq!(
                output.shapes.iter().any(
                    |s| matches!(&s.shape,egui::epaint::Shape::Text(t) if t.galley.job.text=="RV")
                ),
                visible
            );
            if !visible {
                assert_eq!(offset, 0.0);
            }
        }
    }
}
