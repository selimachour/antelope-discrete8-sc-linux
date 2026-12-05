//! The three reusable size presets and shared semantic styles.
use eframe::egui::{self, Color32, Response, RichText, Ui, vec2};
pub const MATRIX_CELL: egui::Vec2 = vec2(48.0, 32.0);
pub const MATRIX_COLUMN: f32 = 58.0;
pub const REVERB_COLOR: Color32 = Color32::from_rgb(255, 35, 176);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComponentSize {
    Small,
    Medium,
    Large,
}
impl ComponentSize {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];
    pub fn current(ctx: &egui::Context) -> Self {
        crate::layout::MixerLayout::current(ctx).component_size()
    }
    pub fn rotary(self) -> f32 {
        match self {
            Self::Small => 32.0,
            Self::Medium => 52.0,
            Self::Large => 86.0,
        }
    }
    pub fn button_font(self) -> f32 {
        match self {
            Self::Small => 10.0,
            Self::Medium => 14.0,
            Self::Large => 14.0,
        }
    }
    pub fn button_padding(self) -> egui::Vec2 {
        match self {
            Self::Small => vec2(2.0, 0.0),
            Self::Medium => vec2(4.0, 2.0),
            Self::Large => vec2(5.0, 3.0),
        }
    }
    pub fn caption_font(self) -> f32 {
        match self {
            Self::Small => 10.0,
            Self::Medium => 12.0,
            Self::Large => 14.0,
        }
    }
    pub fn parameter_label_height(self) -> f32 {
        match self {
            Self::Small => 26.0,
            Self::Medium => 32.0,
            Self::Large => 36.0,
        }
    }
    pub fn room_label_font(self) -> f32 {
        match self {
            Self::Small => 10.0,
            Self::Medium => 11.0,
            Self::Large => 12.0,
        }
    }
    pub fn source_icon(self) -> f32 {
        match self {
            Self::Small => 12.0,
            Self::Medium => 16.0,
            Self::Large => 20.0,
        }
    }
    pub fn source_number_font(self) -> f32 {
        match self {
            Self::Small => 10.0,
            Self::Medium => 12.0,
            Self::Large => 14.0,
        }
    }
    pub fn control_font(self) -> f32 {
        match self {
            Self::Small => 9.0,
            Self::Medium => 10.0,
            Self::Large => 11.0,
        }
    }
    pub fn talkback_button(self) -> egui::Vec2 {
        match self {
            Self::Small => vec2(32.0, 24.0),
            Self::Medium => vec2(40.0, 28.0),
            Self::Large => vec2(48.0, 32.0),
        }
    }
    pub fn talkback_source_width(self) -> f32 {
        match self {
            Self::Small => 70.0,
            Self::Medium => 84.0,
            Self::Large => 96.0,
        }
    }
    pub fn fieldset_padding(self) -> f32 {
        match self {
            Self::Small => 6.0,
            Self::Medium => 8.0,
            Self::Large => 12.0,
        }
    }
    pub fn fieldset_legend_font(self) -> f32 {
        match self {
            Self::Small => 11.0,
            Self::Medium => 12.0,
            Self::Large => 14.0,
        }
    }
    pub fn variable_width(self) -> f32 {
        match self {
            Self::Small => 84.0,
            Self::Medium => 96.0,
            Self::Large => 112.0,
        }
    }
    pub fn readout_font(self) -> f32 {
        match self {
            Self::Small => 14.0,
            Self::Medium => 16.0,
            Self::Large => 18.0,
        }
    }
    pub fn meter_tile(self) -> egui::Vec2 {
        match self {
            Self::Small => vec2(22.0, 86.0),
            Self::Medium => vec2(28.0, 104.0),
            Self::Large => vec2(36.0, 128.0),
        }
    }
    pub fn room(self) -> egui::Vec2 {
        match self {
            Self::Small => vec2(176.0, 148.0),
            Self::Medium => vec2(200.0, 164.0),
            Self::Large => vec2(224.0, 180.0),
        }
    }
    pub fn parameter_for_width(available: f32, room: Self) -> Self {
        let fixed = 48.0 + 8.0 + 8.0 + 24.0 + room.room().x;
        Self::ALL
            .into_iter()
            .rev()
            .filter(|size| *size != Self::Small)
            .find(|size| fixed + 8.0 * size.rotary() <= available)
            .unwrap_or(Self::Medium)
    }
    pub fn mixer_metrics(self) -> Metrics {
        match self {
            Self::Small => Metrics {
                strip_width: 32.0,
                padding: 2,
                strip_gap: 1.0,
                control_gap: 1.0,
                button: egui::vec2(14.0, 14.0),
                pan: 32.0,
                fader_width: 24.0,
                cap_width: 16.0,
                cap_height: 24.0,
                meter_width: 5.0,
                fader_gap: 1.0,
                source_width: 30.0,
                heading: 14.0,
            },
            Self::Medium => Metrics {
                strip_width: 54.0,
                padding: 4,
                strip_gap: 2.0,
                control_gap: 4.0,
                button: egui::vec2(25.0, 22.0),
                pan: 52.0,
                fader_width: 38.0,
                cap_width: 26.0,
                cap_height: 30.0,
                meter_width: 8.0,
                fader_gap: 3.0,
                source_width: 46.0,
                heading: 20.0,
            },
            Self::Large => Metrics {
                strip_width: 86.0,
                padding: 6,
                strip_gap: 3.0,
                control_gap: 6.0,
                button: egui::vec2(34.0, 26.0),
                pan: 86.0,
                fader_width: 44.0,
                cap_width: 32.0,
                cap_height: 30.0,
                meter_width: 10.0,
                fader_gap: 4.0,
                source_width: 58.0,
                heading: 22.0,
            },
        }
    }
    pub fn aura_metrics(self) -> AuraMetrics {
        match self {
            Self::Small => AuraMetrics {
                width: 34.0,
                knob: 32.0,
                padding: 1,
                gap: 1.0,
                heading: 14.0,
            },
            Self::Medium => AuraMetrics {
                width: 38.0,
                knob: 32.0,
                padding: 2,
                gap: 1.0,
                heading: 14.0,
            },
            Self::Large => AuraMetrics {
                width: 44.0,
                knob: 32.0,
                padding: 2,
                gap: 2.0,
                heading: 14.0,
            },
        }
    }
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
/// AuraVerb sends have their own compact strip geometry.
#[derive(Clone, Copy)]
pub struct AuraMetrics {
    pub width: f32,
    pub knob: f32,
    pub padding: i8,
    pub gap: f32,
    pub heading: f32,
}
impl AuraMetrics {
    pub fn row_width(self, channels: usize) -> f32 {
        channels as f32 * (self.width + 2.0 * f32::from(self.padding))
            + channels.saturating_sub(1) as f32 * self.gap
    }
}

pub fn channel_label(ui: &mut Ui, channel: u8, color: Color32, size: ComponentSize) -> Response {
    ui.label(
        RichText::new(format!("{channel:02}"))
            .size(size.mixer_metrics().heading)
            .color(color),
    )
}
pub fn control_label(
    ui: &mut Ui,
    label: &str,
    color: Option<Color32>,
    size: ComponentSize,
) -> Response {
    let text = RichText::new(label).size(size.control_font());
    ui.label(if let Some(color) = color {
        text.color(color)
    } else {
        text.weak()
    })
}
#[derive(Clone, Copy)]
pub struct ControlAppearance {
    pub enabled: bool,
    pub opacity: f32,
    pub saturation: f32,
}
impl Default for ControlAppearance {
    fn default() -> Self {
        Self {
            enabled: true,
            opacity: 1.0,
            saturation: 1.0,
        }
    }
}
impl ControlAppearance {
    pub fn faded(empty: bool) -> Self {
        Self {
            opacity: if empty { 0.5 } else { 1.0 },
            ..Self::default()
        }
    }
    pub fn color(self, color: Color32) -> Color32 {
        let gray = (0.2126 * f32::from(color.r())
            + 0.7152 * f32::from(color.g())
            + 0.0722 * f32::from(color.b()))
        .round() as u8;
        Color32::from_gray(gray).lerp_to_gamma(color, self.saturation.clamp(0.0, 1.0))
    }
}

pub fn parameter_label(ui: &mut Ui, name: &str, size: ComponentSize) -> Response {
    let bounds = vec2(size.rotary(), size.parameter_label_height());
    ui.allocate_ui_with_layout(bounds, egui::Layout::top_down(egui::Align::Center), |ui| {
        ui.set_min_size(bounds);
        ui.add(
            egui::Label::new(RichText::new(name).size(size.caption_font()))
                .wrap()
                .halign(egui::Align::Center),
        )
        .on_hover_text(name)
    })
    .inner
}

/// A shared outline with a legend cut into its top edge; content chooses its size.
pub fn fieldset_outline(ui: &Ui, title: &str, rect: egui::Rect, size: ComponentSize) {
    let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
    let legend = ui.painter().layout_no_wrap(
        title.into(),
        egui::FontId::proportional(size.fieldset_legend_font()),
        ui.visuals().text_color(),
    );
    let left = rect.left() + size.fieldset_padding();
    let right = left + legend.size().x + 8.0;
    ui.painter().line_segment(
        [rect.left_top(), egui::pos2(left - 4.0, rect.top())],
        stroke,
    );
    ui.painter()
        .line_segment([egui::pos2(right, rect.top()), rect.right_top()], stroke);
    ui.painter()
        .line_segment([rect.left_top(), rect.left_bottom()], stroke);
    ui.painter()
        .line_segment([rect.left_bottom(), rect.right_bottom()], stroke);
    ui.painter()
        .line_segment([rect.right_top(), rect.right_bottom()], stroke);
    ui.painter().galley(
        egui::pos2(left, rect.top() - legend.size().y * 0.5),
        legend,
        ui.visuals().text_color(),
    );
}
