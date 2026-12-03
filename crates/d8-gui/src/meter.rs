use eframe::egui::{self, Color32, Response, Sense, Ui, Widget, vec2};

/// Reserved meter space. Every LED stays dark until meter data is decoded.
pub struct InactiveMeter {
    pub height: f32,
}
impl Widget for InactiveMeter {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) = ui.allocate_exact_size(vec2(8.0, self.height), Sense::hover());
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let clip = egui::Rect::from_min_size(rect.min, vec2(8.0, 5.0));
            painter.rect_filled(clip, 1, Color32::from_rgb(58, 22, 27));
            let step = (rect.height() - 11.0) / 14.0;
            for index in 0..14 {
                let color = if index == 0 {
                    Color32::from_rgb(52, 21, 24)
                } else if index < 4 {
                    Color32::from_rgb(49, 43, 19)
                } else {
                    Color32::from_rgb(17, 41, 29)
                };
                let led = egui::Rect::from_min_size(
                    rect.min + vec2(0.0, 11.0 + index as f32 * step),
                    vec2(8.0, (step - 2.0).max(1.0)),
                );
                painter.rect_filled(led, 1, color);
            }
        }
        response
            .on_hover_text("Meter unavailable · green/yellow/red and clip indicators are inactive")
    }
}
