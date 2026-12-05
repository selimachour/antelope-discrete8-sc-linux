//! Shared channel controls: semantic mute/solo colours and one solo-exclusion rule.
use crate::components::ComponentSize;
use eframe::egui::{self, Color32, Response, RichText, Stroke, Ui, Widget};

pub const MUTE_COLOR: Color32 = Color32::from_rgb(210, 57, 64);
pub const SOLO_COLOR: Color32 = Color32::from_rgb(235, 192, 53);
#[derive(Clone, Copy)]
pub enum ChannelSwitch {
    Mute,
    Solo,
}
impl ChannelSwitch {
    fn label(self) -> &'static str {
        match self {
            Self::Mute => "M",
            Self::Solo => "S",
        }
    }
    fn description(self) -> &'static str {
        match self {
            Self::Mute => "Mute",
            Self::Solo => "Solo",
        }
    }
    fn inactive_border_strength(self) -> f32 {
        match self {
            Self::Mute => 0.3,
            Self::Solo => 0.2,
        }
    }
    fn color(self) -> Color32 {
        match self {
            Self::Mute => MUTE_COLOR,
            Self::Solo => SOLO_COLOR,
        }
    }
}
pub fn solo_excluded(solo: bool, any_solo: bool) -> bool {
    any_solo && !solo
}
/// Solo exclusion never changes fill or the real mute flag, only this border.
pub fn solo_border(excluded: bool) -> Option<Stroke> {
    excluded.then(|| Stroke::new(2.0_f32, MUTE_COLOR))
}

pub struct ChannelButton {
    pub size: ComponentSize,
    pub kind: ChannelSwitch,
    pub on: bool,
    pub solo_excluded: bool,
    pub empty: bool,
}
impl Widget for ChannelButton {
    fn ui(self, ui: &mut Ui) -> Response {
        let Self {
            kind,
            size,
            on,
            solo_excluded: indirectly_muted,
            empty,
        } = self;
        let label = kind.label();
        let mute = matches!(kind, ChannelSwitch::Mute);
        let active = kind.color();
        let tint = if mute {
            Color32::from_rgb(136, 110, 113)
        } else {
            Color32::from_rgb(136, 130, 109)
        };
        let fill = if on {
            active
        } else {
            ui.visuals().faint_bg_color.lerp_to_gamma(tint, 0.35)
        };
        let foreground = if on {
            if mute {
                Color32::WHITE
            } else {
                Color32::from_rgb(41, 35, 17)
            }
        } else {
            ui.visuals().text_color()
        };
        ui.scope(|ui| {
            ui.spacing_mut().button_padding = size.button_padding();
            ui.spacing_mut().interact_size = size.mixer_metrics().button;
            if empty {
                ui.multiply_opacity(0.5);
            }
            ui.add_sized(
                size.mixer_metrics().button,
                egui::Button::new(
                    RichText::new(label)
                        .size(size.button_font())
                        .strong()
                        .color(foreground),
                )
                .selected(on)
                .fill(fill)
                .stroke(solo_border(indirectly_muted).unwrap_or_else(|| {
                    egui::Stroke::new(
                        1.0_f32,
                        fill.lerp_to_gamma(
                            active,
                            if on {
                                0.3
                            } else {
                                kind.inactive_border_strength()
                            },
                        ),
                    )
                })),
            )
        })
        .inner
    }
}

/// Top-align the pair explicitly; nested widget scopes must not shift the second button.
pub fn button_pair(
    ui: &mut Ui,
    mute: bool,
    solo: bool,
    excluded: bool,
    empty: bool,
) -> (Response, Response) {
    let size = ComponentSize::current(ui.ctx());
    ui.horizontal_top(|ui| {
        if crate::layout::MixerLayout::current(ui.ctx()) == crate::layout::MixerLayout::Condensed {
            ui.spacing_mut().item_spacing.x = 3.0;
        }
        let mute = ui.add(ChannelButton {
            size,
            kind: ChannelSwitch::Mute,
            on: mute,
            solo_excluded: excluded,
            empty,
        });
        let solo = ui.add(ChannelButton {
            size,
            kind: ChannelSwitch::Solo,
            on: solo,
            solo_excluded: false,
            empty,
        });
        (mute, solo)
    })
    .inner
}

pub fn mini_button(
    ui: &mut Ui,
    rect: egui::Rect,
    id: egui::Id,
    kind: ChannelSwitch,
    active: bool,
) -> Response {
    ui.push_id(id, |ui| {
        ui.put(
            rect,
            ChannelButton {
                size: ComponentSize::Small,
                kind,
                on: active,
                solo_excluded: false,
                empty: false,
            },
        )
    })
    .inner
    .on_hover_text(kind.description())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paired_buttons_share_exact_top_and_bottom_in_all_layouts_and_scales() {
        for layout in crate::layout::MixerLayout::ALL {
            for scale in [1.0, 1.25, 2.0] {
                let ctx = egui::Context::default();
                ctx.set_pixels_per_point(scale);
                layout.install(&ctx);
                for (mute, solo, excluded, empty) in [
                    (false, false, false, false),
                    (true, false, false, false),
                    (false, true, false, false),
                    (false, false, true, true),
                ] {
                    let _ = ctx.run(egui::RawInput::default(), |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            ui.add_space(0.5);
                            let (m, s) = button_pair(ui, mute, solo, excluded, empty);
                            assert_eq!(m.rect.top(), s.rect.top(), "{} at {scale}x", layout.name());
                            assert_eq!(
                                m.rect.bottom(),
                                s.rect.bottom(),
                                "{} at {scale}x",
                                layout.name()
                            );
                        });
                    });
                }
            }
        }
    }
}
