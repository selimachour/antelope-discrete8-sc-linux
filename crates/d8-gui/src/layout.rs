use eframe::egui;

/// Main mixer channel dimensions live here. Profiles change geometry, never device state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MixerLayout {
    Condensed,
    #[default]
    Regular,
    Comfortable,
}
#[derive(Clone, Copy)]
pub struct Metrics {
    pub strip_width: f32,
    pub padding: i8,
    pub strip_gap: f32,
    pub control_gap: f32,
    pub button: egui::Vec2,
    pub pan: f32,
    pub fader_width: f32,
    pub cap_width: f32,
    pub cap_height: f32,
    pub meter_width: f32,
    pub fader_gap: f32,
    pub source_width: f32,
    pub heading: f32,
}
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
    pub fn metrics(self) -> Metrics {
        match self {
            Self::Condensed => Metrics {
                strip_width: 38.0,
                padding: 2,
                strip_gap: 1.0,
                control_gap: 1.0,
                button: egui::vec2(16.0, 14.0),
                pan: 32.0,
                fader_width: 24.0,
                cap_width: 16.0,
                cap_height: 24.0,
                meter_width: 5.0,
                fader_gap: 1.0,
                source_width: 36.0,
                heading: 14.0,
            },
            Self::Regular => Metrics {
                strip_width: 60.0,
                padding: 4,
                strip_gap: 2.0,
                control_gap: 4.0,
                button: egui::vec2(28.0, 22.0),
                pan: 52.0,
                fader_width: 38.0,
                cap_width: 26.0,
                cap_height: 30.0,
                meter_width: 8.0,
                fader_gap: 3.0,
                source_width: 52.0,
                heading: 20.0,
            },
            Self::Comfortable => Metrics {
                strip_width: 74.0,
                padding: 6,
                strip_gap: 3.0,
                control_gap: 6.0,
                button: egui::vec2(34.0, 26.0),
                pan: 60.0,
                fader_width: 44.0,
                cap_width: 32.0,
                cap_height: 30.0,
                meter_width: 10.0,
                fader_gap: 4.0,
                source_width: 64.0,
                heading: 22.0,
            },
        }
    }
    pub fn install(self, ctx: &egui::Context) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("mixer-layout"), self));
    }
    pub fn current(ctx: &egui::Context) -> Self {
        ctx.data(|d| d.get_temp(egui::Id::new("mixer-layout")))
            .unwrap_or_default()
    }
}
