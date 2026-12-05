use crate::components::ComponentSize;
use d8_engine::{InputType, MixerSource, SourceGroup};
use eframe::egui::{self, Align2, Color32, FontId, Rect, Stroke, StrokeKind, Ui, vec2};

pub fn install_oscillator_state(context: &egui::Context, raw: Option<u8>) {
    context.data_mut(|data| {
        let id = egui::Id::new("source-oscillator-state");
        if let Some(raw) = raw {
            data.insert_temp(id, raw);
        } else {
            data.remove::<u8>(id);
        }
    });
}
fn oscillator_muted(source: MixerSource, raw: Option<u8>) -> bool {
    source.group() == SourceGroup::Oscillator
        && raw.is_some_and(|b| b & if source.channel() == 1 { 0x40 } else { 0x80 } != 0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Xlr,
    Jack,
    VintageMic,
    Computer,
    SquareWave,
    Cinch,
    Blank,
    SineWave,
    Unknown,
}

pub fn for_source(source: MixerSource, inputs: &[Option<InputType>; 8]) -> Icon {
    match source.group() {
        SourceGroup::Preamp => match inputs[usize::from(source.channel() - 1)] {
            Some(InputType::Mic) => Icon::Xlr,
            Some(InputType::Line | InputType::Instrument) => Icon::Jack,
            None => Icon::Unknown,
        },
        group => for_group(group),
    }
}

pub fn for_group(group: SourceGroup) -> Icon {
    match group {
        SourceGroup::Preamp => Icon::Xlr,
        SourceGroup::EmuMic => Icon::VintageMic,
        SourceGroup::ComputerPlay => Icon::Computer,
        SourceGroup::Adat => Icon::SquareWave,
        SourceGroup::Spdif => Icon::Cinch,
        SourceGroup::Mute => Icon::Blank,
        SourceGroup::Oscillator => Icon::SineWave,
    }
}

/// Source colors retain their category identity across OS and custom themes.
pub fn color(group: SourceGroup, dark: bool) -> Color32 {
    let (dark_rgb, light_rgb) = match group {
        SourceGroup::Preamp => ([103, 221, 147], [21, 123, 69]),
        SourceGroup::EmuMic => ([239, 202, 101], [143, 103, 12]),
        SourceGroup::ComputerPlay => ([108, 181, 255], [35, 105, 183]),
        SourceGroup::Adat => ([193, 153, 255], [124, 67, 181]),
        SourceGroup::Spdif => ([250, 158, 109], [177, 76, 28]),
        SourceGroup::Mute => ([155, 165, 175], [95, 105, 115]),
        SourceGroup::Oscillator => ([91, 214, 211], [0, 119, 125]),
    };
    let [r, g, b] = if dark { dark_rgb } else { light_rgb };
    Color32::from_rgb(r, g, b)
}

pub fn compact(
    ui: &Ui,
    rect: Rect,
    source: Option<MixerSource>,
    inputs: &[Option<InputType>; 8],
    size: ComponentSize,
) {
    let Some(source) = source else {
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            "?",
            FontId::proportional(size.source_number_font()),
            ui.visuals().weak_text_color(),
        );
        return;
    };
    if source.group() == SourceGroup::Mute {
        return;
    }
    let color = color(source.group(), ui.visuals().dark_mode);
    let number = ui.painter().layout_no_wrap(
        source.channel().to_string(),
        FontId::proportional(size.source_number_font()),
        color,
    );
    let icon_size = size.source_icon();
    let advance = icon_size + 4.0;
    let left = rect.center().x - (advance + number.size().x) / 2.0;
    let raw = ui
        .ctx()
        .data(|data| data.get_temp::<u8>(egui::Id::new("source-oscillator-state")));
    if oscillator_muted(source, raw) {
        ui.painter().rect_filled(
            Rect::from_min_size(
                egui::pos2(left + icon_size - 1.0, rect.center().y - icon_size * 0.5),
                vec2(5.0, 5.0),
            ),
            0,
            Color32::from_rgb(255, 35, 45),
        );
    }

    paint(
        ui,
        Rect::from_min_size(
            egui::pos2(left, rect.center().y - icon_size * 0.5),
            vec2(icon_size, icon_size),
        ),
        for_source(source, inputs),
        color,
    );
    ui.painter().galley(
        egui::pos2(left + advance, rect.center().y - number.size().y / 2.0),
        number,
        color,
    );
}

pub fn menu_icon(ui: &Ui, rect: Rect, icon: Icon, group: SourceGroup, size: ComponentSize) {
    let side = size.source_icon();
    paint(
        ui,
        Rect::from_min_size(
            egui::pos2(rect.left() + 5.0, rect.center().y - side * 0.5),
            vec2(side, side),
        ),
        icon,
        color(group, ui.visuals().dark_mode),
    );
}

/// Vector paths keep the tiny source symbols crisp without relying on symbol fonts.
fn paint(ui: &Ui, rect: Rect, icon: Icon, color: Color32) {
    let painter = ui.painter_at(rect);
    let point = |x, y| rect.min + vec2(x, y) * (rect.width() / 24.0);
    let stroke = Stroke::new((rect.width() / 16.0).clamp(0.8, 1.5), color);
    let line = |a: (f32, f32), b: (f32, f32)| {
        painter.line_segment([point(a.0, a.1), point(b.0, b.1)], stroke);
    };
    let rectangle = |a: (f32, f32), b: (f32, f32), radius| {
        painter.rect_stroke(
            Rect::from_min_max(point(a.0, a.1), point(b.0, b.1)),
            radius,
            stroke,
            StrokeKind::Middle,
        );
    };
    match icon {
        Icon::Xlr => {
            painter.circle_stroke(point(12.0, 12.0), rect.width() * 0.40, stroke);
            for (x, y) in [(8.0, 10.0), (16.0, 10.0), (12.0, 16.0)] {
                painter.circle_filled(point(x, y), (rect.width() / 16.0).clamp(0.75, 1.5), color);
            }
            line((10.0, 2.5), (14.0, 2.5));
        }
        Icon::Jack => {
            painter.add(egui::Shape::closed_line(
                vec![
                    point(9.0, 13.0),
                    point(9.0, 6.0),
                    point(12.0, 2.0),
                    point(15.0, 6.0),
                    point(15.0, 13.0),
                ],
                stroke,
            ));
            line((9.0, 7.0), (15.0, 7.0));
            rectangle((7.0, 13.0), (17.0, 20.0), 1);
            line((7.0, 16.0), (17.0, 16.0));
            line((12.0, 20.0), (12.0, 23.0));
        }
        Icon::VintageMic => {
            rectangle((6.0, 2.0), (18.0, 16.0), 4);
            for y in [5.0, 8.0, 11.0] {
                line((8.5, y), (15.5, y));
            }
            painter.add(egui::Shape::line(
                vec![
                    point(3.0, 10.0),
                    point(3.0, 16.0),
                    point(7.0, 20.0),
                    point(17.0, 20.0),
                    point(21.0, 16.0),
                    point(21.0, 10.0),
                ],
                stroke,
            ));
            line((12.0, 20.0), (12.0, 23.0));
            line((8.0, 23.0), (16.0, 23.0));
        }
        Icon::Computer => {
            rectangle((2.0, 3.0), (22.0, 17.0), 1);
            line((12.0, 17.0), (12.0, 21.0));
            line((6.0, 21.0), (18.0, 21.0));
        }
        Icon::SquareWave => {
            painter.add(egui::Shape::line(
                vec![
                    point(1.0, 18.0),
                    point(5.0, 18.0),
                    point(5.0, 6.0),
                    point(12.0, 6.0),
                    point(12.0, 18.0),
                    point(19.0, 18.0),
                    point(19.0, 6.0),
                    point(23.0, 6.0),
                ],
                stroke,
            ));
        }
        Icon::Cinch => {
            painter.circle_stroke(point(12.0, 12.0), rect.width() * 0.40, stroke);
            painter.circle_stroke(point(12.0, 12.0), rect.width() * 0.25, stroke);
            painter.circle_filled(point(12.0, 12.0), 1.8, color);
        }
        Icon::SineWave => {
            painter.add(egui::Shape::line(
                (0..=32)
                    .map(|i| {
                        let t = i as f32 / 32.0;
                        point(
                            1.0 + 22.0 * t,
                            12.0 - (t * std::f32::consts::TAU).sin() * 8.0,
                        )
                    })
                    .collect(),
                stroke,
            ));
        }
        Icon::Unknown => {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "?",
                FontId::proportional(16.0),
                color,
            );
        }
        Icon::Blank => {}
    }
}

#[cfg(test)]
mod oscillator_tests {
    use super::*;
    #[test]
    fn mute_markers_follow_the_assigned_oscillator_without_guessing_unknown_state() {
        let one = MixerSource::new(SourceGroup::Oscillator, 1).unwrap();
        let two = MixerSource::new(SourceGroup::Oscillator, 2).unwrap();
        for raw in 0..=255 {
            assert_eq!(oscillator_muted(one, Some(raw)), raw & 0x40 != 0);
            assert_eq!(oscillator_muted(two, Some(raw)), raw & 0x80 != 0);
            assert!(!oscillator_muted(
                MixerSource::new(SourceGroup::Preamp, 1).unwrap(),
                Some(raw)
            ));
        }
        assert!(!oscillator_muted(one, None));
        let ctx = egui::Context::default();
        install_oscillator_state(&ctx, Some(0x40));
        install_oscillator_state(&ctx, None);
        assert!(
            ctx.data(|d| d.get_temp::<u8>(egui::Id::new("source-oscillator-state")))
                .is_none()
        );
    }
}
