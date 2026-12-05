use eframe::egui;

/// Main mixer channel dimensions live here. Profiles change geometry, never device state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MixerLayout {
    Condensed,
    #[default]
    Regular,
    Comfortable,
}
pub use crate::components::{AuraMetrics, Metrics};
impl MixerLayout {
    pub const ALL: [Self; 3] = [Self::Condensed, Self::Regular, Self::Comfortable];
    pub fn name(self) -> &'static str {
        match self {
            Self::Condensed => "Condensed",
            Self::Regular => "Regular",
            Self::Comfortable => "Comfortable",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Condensed => "condensed",
            Self::Regular => "regular",
            Self::Comfortable => "comfortable",
        }
    }
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.key() == key)
    }
    pub fn component_size(self) -> crate::components::ComponentSize {
        use crate::components::ComponentSize;
        match self {
            Self::Condensed => ComponentSize::Small,
            Self::Regular => ComponentSize::Medium,
            Self::Comfortable => ComponentSize::Large,
        }
    }
    pub fn metrics(self) -> Metrics {
        self.component_size().mixer_metrics()
    }
    pub fn aura_metrics(self) -> AuraMetrics {
        self.component_size().aura_metrics()
    }
    pub fn install(self, ctx: &egui::Context) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("mixer-layout"), self));
    }
    pub fn current(ctx: &egui::Context) -> Self {
        ctx.data(|d| d.get_temp(egui::Id::new("mixer-layout")))
            .unwrap_or_default()
    }
}

/// Shared alternating channel backgrounds for every mixer view.
pub fn strip_fill(visuals: &egui::Visuals, index: usize) -> egui::Color32 {
    visuals.faint_bg_color.lerp_to_gamma(
        if visuals.dark_mode {
            egui::Color32::WHITE
        } else {
            egui::Color32::BLACK
        },
        if index.is_multiple_of(2) { 0.015 } else { 0.04 },
    )
}

/// Center a known-width control group; retain horizontal access in narrow windows.
pub fn centered_row<R>(
    ui: &mut egui::Ui,
    id: &str,
    width: f32,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let padding = ((ui.available_width() - width) * 0.5).max(0.0);
    egui::ScrollArea::horizontal()
        .scroll_source(crate::window_drag::scroll_source())
        .id_salt(id)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(padding);
                ui.scope(|ui| {
                    ui.set_width(width);
                    contents(ui)
                })
                .inner
            })
            .inner
        })
        .inner
}
