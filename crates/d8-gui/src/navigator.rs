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
) {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 48.0),
        egui::Sense::click_and_drag(),
    );
    let cell = rect.width() / 32.0;
    for index in 0..32 {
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
            format!("{}", index + 1),
            egui::FontId::monospace(9.0),
            ui.visuals().text_color(),
        );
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
    let total = content.max(viewport).max(1.0);
    if response.contains_pointer() {
        let wheel: f32 = crate::routing::take_wheel(ui)
            .into_iter()
            .map(|(amount, _)| amount)
            .sum();
        if wheel != 0.0 {
            *offset = (*offset + wheel * total / 32.0).clamp(0.0, (content - viewport).max(0.0));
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
            "Wheel left/right or drag the viewport outline to navigate all 32 channels; click to center the view.",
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
