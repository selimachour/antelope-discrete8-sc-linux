use eframe::egui::{self, Color32};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Os,
    Midnight,
    Copper,
    Paper,
}

impl Theme {
    pub const ALL: [Self; 4] = [Self::Os, Self::Midnight, Self::Copper, Self::Paper];

    pub fn name(self) -> &'static str {
        match self {
            Self::Os => "OS theme",
            Self::Midnight => "Midnight",
            Self::Copper => "Copper",
            Self::Paper => "Paper",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Os => "Follows Omarchy colors live, or your system light/dark preference.",
            Self::Midnight => "Deep blue panels with a cool cyan accent.",
            Self::Copper => "Warm charcoal panels with a copper accent.",
            Self::Paper => "Soft ivory panels with a deep teal accent.",
        }
    }
}

pub struct Appearance {
    pub selected: Theme,
    pub accent: Color32,
    next_check: Instant,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            selected: Theme::Os,
            accent: Color32::from_rgb(255, 214, 10),
            next_check: Instant::now(),
        }
    }
}

impl Appearance {
    pub fn apply(&mut self, context: &egui::Context, force: bool) {
        if !force && Instant::now() < self.next_check {
            return;
        }
        self.next_check = Instant::now() + Duration::from_secs(2);
        let mut visuals;
        let panel;
        let card;
        match self.selected {
            Theme::Os => {
                let colors = omarchy_colors();
                let background = color(&colors, "background");
                let dark = background.map_or_else(
                    || context.system_theme() != Some(egui::Theme::Light),
                    |bg| {
                        u32::from(bg.r()) * 299 + u32::from(bg.g()) * 587 + u32::from(bg.b()) * 114
                            < 128000
                    },
                );
                visuals = if dark {
                    egui::Visuals::dark()
                } else {
                    egui::Visuals::light()
                };
                panel = background.unwrap_or(visuals.panel_fill);
                card =
                    panel.lerp_to_gamma(if dark { Color32::WHITE } else { Color32::BLACK }, 0.04);
                self.accent = color(&colors, "accent").unwrap_or(if dark {
                    Color32::from_rgb(255, 214, 10)
                } else {
                    Color32::from_rgb(0, 105, 115)
                });
                visuals.override_text_color = color(&colors, "foreground");
            }
            Theme::Midnight => {
                visuals = egui::Visuals::dark();
                panel = Color32::from_rgb(14, 22, 36);
                card = Color32::from_rgb(24, 37, 55);
                self.accent = Color32::from_rgb(92, 207, 230);
                visuals.override_text_color = Some(Color32::from_rgb(220, 232, 245));
            }
            Theme::Copper => {
                visuals = egui::Visuals::dark();
                panel = Color32::from_rgb(30, 25, 23);
                card = Color32::from_rgb(45, 36, 31);
                self.accent = Color32::from_rgb(229, 158, 103);
                visuals.override_text_color = Some(Color32::from_rgb(240, 225, 209));
            }
            Theme::Paper => {
                visuals = egui::Visuals::light();
                panel = Color32::from_rgb(241, 238, 229);
                card = Color32::from_rgb(252, 250, 244);
                self.accent = Color32::from_rgb(0, 112, 111);
                visuals.override_text_color = Some(Color32::from_rgb(37, 53, 52));
            }
        }
        visuals.panel_fill = panel;
        visuals.window_fill = card;
        visuals.faint_bg_color = card;
        visuals.extreme_bg_color = panel;
        visuals.selection.bg_fill = self.accent.gamma_multiply(0.22);
        visuals.selection.stroke.color = self.accent;
        visuals.hyperlink_color = self.accent;
        visuals.widgets.inactive.bg_fill = card;
        visuals.widgets.inactive.weak_bg_fill = card;
        visuals.widgets.hovered.bg_fill = card.lerp_to_gamma(self.accent, 0.15);
        visuals.widgets.hovered.weak_bg_fill = visuals.widgets.hovered.bg_fill;
        visuals.widgets.active.bg_fill = card.lerp_to_gamma(self.accent, 0.25);
        visuals.widgets.active.weak_bg_fill = visuals.widgets.active.bg_fill;
        for widget in [
            &mut visuals.widgets.noninteractive,
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
            &mut visuals.widgets.open,
        ] {
            widget.corner_radius = egui::CornerRadius::same(4);
        }
        context.set_theme(if visuals.dark_mode {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        context.set_visuals(visuals);
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.style_mut().interaction.tooltip_delay = 1.2;
        let before = self.selected;
        ui.horizontal(|ui| {
            ui.label("Theme");
            egui::ComboBox::from_id_salt("app-theme")
                .selected_text(self.selected.name())
                .show_ui(ui, |ui| {
                    for theme in Theme::ALL {
                        ui.selectable_value(&mut self.selected, theme, theme.name());
                    }
                })
                .response
                .on_hover_text(self.selected.description());
        });
        if self.selected != before {
            self.apply(ui.ctx(), true);
        }
    }
}

fn omarchy_colors() -> String {
    std::env::var_os("HOME")
        .and_then(|home| {
            std::fs::read_to_string(
                PathBuf::from(home).join(".local/state/omarchy/current/theme/colors.toml"),
            )
            .ok()
        })
        .unwrap_or_default()
}

fn color(text: &str, name: &str) -> Option<Color32> {
    text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        if key.trim() != name {
            return None;
        }
        let value = value.trim().trim_matches(['"', '\'']).strip_prefix('#')?;
        if value.len() != 6 {
            return None;
        }
        let rgb = u32::from_str_radix(value, 16).ok()?;
        Some(Color32::from_rgb(
            (rgb >> 16) as u8,
            (rgb >> 8) as u8,
            rgb as u8,
        ))
    })
}
