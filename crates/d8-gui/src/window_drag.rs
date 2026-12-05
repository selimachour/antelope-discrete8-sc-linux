//! Drag the native window from noninteractive areas without stealing control gestures.
use eframe::egui::{self, Context, Id, ViewportCommand};
pub fn scroll_source() -> egui::scroll_area::ScrollSource {
    egui::scroll_area::ScrollSource {
        drag: false,
        ..Default::default()
    }
}
pub fn background(ctx: &Context) {
    let id = Id::new("native-window-drag");
    if ctx.input(|i| i.pointer.primary_pressed()) {
        let ids =
            ctx.interaction_snapshot(|s| s.contains_pointer.iter().copied().collect::<Vec<_>>());
        let blocked = ids.into_iter().any(|other| {
            ctx.read_response(other)
                .is_some_and(|r| r.enabled() && r.sense.interactive())
        });
        ctx.data_mut(|d| d.insert_temp(id, !blocked));
    }
    let moved = ctx.input(|i| {
        i.pointer.primary_down()
            && i.pointer
                .press_origin()
                .zip(i.pointer.interact_pos())
                .is_some_and(|(a, b)| a.distance(b) > 6.0)
    });
    if moved && ctx.data(|d| d.get_temp::<bool>(id).unwrap_or(false)) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        ctx.data_mut(|d| d.insert_temp(id, false));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use egui::Rect;
    #[test]
    fn blank_drag_moves_window_but_button_and_slider_drags_do_not() {
        for point in [
            egui::pos2(300.0, 200.0),
            egui::pos2(30.0, 18.0),
            egui::pos2(60.0, 44.0),
        ] {
            let ctx = Context::default();
            let mut value = 0.5;
            let mut frame = |events| {
                ctx.run(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(400.0, 300.0),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        background(ctx);
                        egui::CentralPanel::default().show(ctx, |ui| {
                            ui.button("A button").clicked();
                            ui.add(egui::Slider::new(&mut value, 0.0..=1.0));
                        });
                    },
                )
            };
            frame(vec![]);
            frame(vec![egui::Event::PointerMoved(point)]);
            let press = egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            };
            frame(vec![press]);
            let output = frame(vec![egui::Event::PointerMoved(
                point + egui::vec2(24.0, 8.0),
            )]);
            let dragging = output.viewport_output.values().any(|v| {
                v.commands
                    .iter()
                    .any(|c| matches!(c, ViewportCommand::StartDrag))
            });
            assert_eq!(dragging, point.x == 300.0, "origin {point:?}");
        }
    }
}
