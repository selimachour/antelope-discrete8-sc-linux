use eframe::egui::{self, Color32, RichText};

pub fn window(context: &egui::Context, open: &mut bool, accent: Color32) {
    egui::Window::new("Keyboard shortcuts")
        .open(open)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .collapsible(false)
        .resizable(false)
        .default_width(510.0)
        .show(context, |ui| {
            ui.label(
                RichText::new("Mixing & navigation")
                    .size(17.0)
                    .strong()
                    .color(accent),
            );
            ui.add_space(10.0);
            egui::Grid::new("shortcut-table")
                .num_columns(2)
                .striped(true)
                .spacing(egui::vec2(20.0, 8.0))
                .show(ui, |ui| {
                    ui.weak("SHORTCUT");
                    ui.weak("ACTION");
                    ui.end_row();
                    for (key, action) in [
                        ("Q", "Close the app"),
                        ("?  /  F1", "Show or hide shortcuts"),
                        ("Tab / Shift+Tab", "Next / previous control"),
                        ("Arrow keys", "Adjust the focused dial or fader"),
                        ("Enter / Space", "Activate a focused button"),
                        ("Drag / wheel", "Adjust a dial or fader"),
                        (
                            "Ctrl+wheel (matrix)",
                            "Adjust pan; regular wheel adjusts volume",
                        ),
                        ("Ctrl+wheel (input)", "Jump to a category’s first input"),
                        ("Wheel over navigator", "Scroll the mixer left / right"),
                        ("Ctrl-click M", "Clear every mute in the current mix"),
                        ("Ctrl-click S", "Clear every solo in the current mix"),
                        ("Double-click pan", "Center pan"),
                    ] {
                        egui::Frame::new()
                            .fill(ui.visuals().extreme_bg_color)
                            .corner_radius(4)
                            .inner_margin(egui::Margin::symmetric(7, 3))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(key)
                                        .monospace()
                                        .size(12.0)
                                        .strong()
                                        .color(accent),
                                );
                            });
                        ui.label(action);
                        ui.end_row();
                    }
                });
            ui.add_space(10.0);
            ui.weak("Press ? or F1 to close this window.");
        });
}
