//! Live unassigned status fields. All actions are local display actions.
use crate::{
    components::ComponentSize,
    meter::{MeterFeed, VariableReading},
};
#[cfg(test)]
use d8_engine::unknown_status_fields;
use d8_engine::{UnknownField, unknown_fields};
use eframe::egui::{self, RichText, Ui};
use std::time::{Duration, Instant};
#[derive(Default)]
pub struct VariablesPanel {
    paused: Option<[VariableReading; 2]>,
    only_changed: bool,
    family: Option<u8>,
}
impl VariablesPanel {
    pub fn ui(&mut self, ui: &mut Ui, feed: &MeterFeed, live: bool) {
        let now = Instant::now();
        let mut readings = self.paused.unwrap_or_else(|| feed.variable_readings(now));
        if !live && self.paused.is_none() {
            for r in &mut readings {
                r.frame = None;
            }
        }
        if self.paused.is_none() {
            for remaining in readings.iter().filter_map(|r| r.expires_in) {
                ui.ctx().request_repaint_after(remaining);
            }
        }
        ui.horizontal_wrapped(|ui| {
            let count = [0x73, 0x83]
                .into_iter()
                .filter(|f| self.family.is_none_or(|selected| *f == selected))
                .map(|f| unknown_fields(f).count())
                .sum::<usize>();
            ui.strong(format!("Unknown variables ({count})"));
            egui::ComboBox::from_id_salt("variable-family")
                .width(76.0)
                .selected_text(
                    self.family
                        .map_or_else(|| "All packets".into(), |f| format!("0x{f:02X}")),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.family, None, "All packets");
                    for family in [0x73, 0x83] {
                        ui.selectable_value(
                            &mut self.family,
                            Some(family),
                            format!("0x{family:02X}"),
                        );
                    }
                });
            if ui
                .button(if self.paused.is_some() {
                    "Resume"
                } else {
                    "Pause"
                })
                .clicked()
            {
                self.paused = if self.paused.is_some() {
                    None
                } else {
                    Some(readings)
                };
            }
            if ui.button("Reset changes").clicked() {
                feed.reset_variables();
                self.paused = None;
                readings = feed.variable_readings(now);
            }
            ui.checkbox(&mut self.only_changed, "Changed only");
        });
        if !live && self.paused.is_none() {
            for r in &mut readings {
                r.frame = None;
            }
        }
        ui.small(if self.paused.is_some() {
            "Paused snapshot · USB reading continues".into()
        } else {
            format!(
                "0x73 {} · 0x83 {} · unknown fields only",
                if readings[0].frame.is_some() {
                    "live"
                } else {
                    "unavailable"
                },
                if readings[1].frame.is_some() {
                    "live"
                } else {
                    "unavailable"
                }
            )
        });
        let size = ComponentSize::current(ui.ctx());
        let width = size.variable_width();
        let columns = ((ui.available_width() + 4.0) / (width + 4.0))
            .floor()
            .max(1.0) as usize;
        egui::ScrollArea::vertical()
            .scroll_source(crate::window_drag::scroll_source())
            .id_salt("unknown-variables")
            .show(ui, |ui| {
                let fields: Vec<_> = [0x73, 0x83]
                    .into_iter()
                    .filter(|f| self.family.is_none_or(|selected| *f == selected))
                    .flat_map(unknown_fields)
                    .filter(|f| {
                        !self.only_changed
                            || readings[usize::from(f.family == 0x83)].stats[f.offset - 16].changes
                                > 0
                    })
                    .collect();
                if fields.is_empty() {
                    ui.weak("No unknown fields changed since reset.");
                }
                egui::Grid::new("variable-cards")
                    .num_columns(columns)
                    .spacing(egui::vec2(4.0, 4.0))
                    .show(ui, |ui| {
                        for (index, field) in fields.into_iter().enumerate() {
                            variable_card(
                                ui,
                                field,
                                &readings[usize::from(field.family == 0x83)],
                                now,
                                size,
                            );
                            if (index + 1) % columns == 0 {
                                ui.end_row();
                            }
                        }
                    });
            });
    }
}
fn variable_card(
    ui: &mut Ui,
    field: UnknownField,
    reading: &VariableReading,
    now: Instant,
    size: ComponentSize,
) {
    let width = size.variable_width();
    let stat = reading.stats[field.offset - 16];
    let recent = stat
        .changed_at
        .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(1));
    if recent && let Some(t) = stat.changed_at {
        ui.ctx()
            .request_repaint_after(Duration::from_secs(1) - now.saturating_duration_since(t));
    }
    let accent = ui.visuals().selection.stroke.color;
    egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(egui::Stroke::new(
            1.0_f32,
            if recent {
                accent
            } else {
                ui.visuals().widgets.noninteractive.bg_stroke.color
            },
        ))
        .inner_margin(4)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.set_width(width - 8.0);
                ui.label(
                    RichText::new(format!("{:02X}#{}", field.family, field.number))
                        .size(size.caption_font())
                        .strong(),
                );
                let value = reading.frame.as_ref().and_then(|f| field.value(f));
                ui.label(
                    RichText::new(value.map_or_else(|| "—".into(), |v| format!("{v} 0x{v:02X}")))
                        .monospace()
                        .size(size.readout_font()),
                );
                ui.small(value.map_or_else(|| "--------".into(), |v| format!("{v:08b}")));
                ui.small(if stat.last.is_some() {
                    format!(
                        "Count {} · {}->{}",
                        stat.changes, stat.minimum, stat.maximum
                    )
                } else {
                    format!("Count {} · —->—", stat.changes)
                });
                let detail = details(field, reading);
                ui.label(mask_label(ui, field)).on_hover_text(detail);
            });
        });
}
fn mask_label(ui: &Ui, field: UnknownField) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let font = egui::TextStyle::Small.resolve(ui.style());
    job.append(
        &format!("0x{:02X}[{}] & ", field.family, field.offset),
        0.0,
        egui::TextFormat {
            font_id: font.clone(),
            color: ui.visuals().weak_text_color(),
            ..Default::default()
        },
    );
    job.append(
        &format!("{:02X}", field.mask),
        0.0,
        egui::TextFormat {
            font_id: font,
            color: if field.mask == 0xff {
                ui.visuals().weak_text_color()
            } else {
                ui.visuals().selection.stroke.color
            },
            ..Default::default()
        },
    );
    job
}
fn details(field: UnknownField, reading: &VariableReading) -> String {
    let mut text = format!(
        "Variable {:02X}#{} · zero-based byte {} · unknown-bit mask0x{:02X}\nKnown fields/bits are excluded. Values have no assigned meaning or units.",
        field.family, field.number, field.offset, field.mask
    );
    if field.mask == 0xff
        && let Some(frame) = &reading.frame
    {
        if let Some(value) = field.value(frame) {
            text += &format!("\ni8 interpretation: {}", value as i8);
        }
        for width in [2, 4] {
            if let Some(value) = field.unsigned_le(frame, width) {
                text += &format!("\nu{} LE at this byte: {value}", width * 8);
            }
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn afx_changes_are_independent_and_filters_pause_reset_and_partial_mask_colors_work() {
        let feed = MeterFeed::default();
        let now = Instant::now();
        let mut report = [0; 320];
        report[0] = 0x73;
        report[4..8].copy_from_slice(&[0x40, 1, 0, 0]);
        feed.publish_report(&report, now);
        report[0] = 0x83;
        report[45] = 12;
        feed.publish_report(&report, now);
        report[45] = 37;
        feed.publish_report(&report, now);
        report[45] = 12;
        feed.publish_report(&report, now);
        let readings = feed.variable_readings(now);
        assert_eq!(readings[1].stats[29].changes, 2);
        assert_eq!(
            (readings[1].stats[29].minimum, readings[1].stats[29].maximum),
            (12, 37)
        );
        assert_eq!(readings[0].stats[29].changes, 0);
        let later = now + crate::meter::STALE_AFTER;
        feed.publish_report(&report, later);
        let fresh = feed.variable_readings(later);
        assert!(fresh[0].frame.is_none());
        assert!(fresh[1].frame.is_some());
        let ctx = egui::Context::default();
        let mut panel = VariablesPanel {
            paused: Some(readings),
            only_changed: true,
            family: Some(0x83),
        };
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                panel.ui(ui, &feed, true);
                let partial =
                    mask_label(ui, unknown_status_fields().find(|f| f.mask != 255).unwrap());
                let full = mask_label(ui, unknown_fields(0x83).next().unwrap());
                assert_ne!(
                    partial.sections.last().unwrap().format.color,
                    partial.sections[0].format.color
                );
                assert_eq!(
                    full.sections.last().unwrap().format.color,
                    full.sections[0].format.color
                );
            });
        });
        for label in ["83#30", "12 0x0C", "Unknown variables (304)"] {
            assert!(
                output.shapes.iter().any(
                    |s| matches!(&s.shape,egui::epaint::Shape::Text(t) if t.galley.job.text==label)
                ),
                "{label}"
            );
        }
        assert!(
            !output.shapes.iter().any(
                |s| matches!(&s.shape,egui::epaint::Shape::Text(t) if t.galley.job.text=="73#1")
            )
        );
        feed.reset_variables();
        assert_eq!(feed.variable_readings(later)[1].stats[29].changes, 0);
        assert_eq!(panel.paused.unwrap()[1].stats[29].changes, 2);
        feed.clear();
        assert!(
            feed.variable_readings(later)
                .iter()
                .all(|r| r.frame.is_none() && r.stats.iter().all(|s| s.last.is_none()))
        );
    }
    #[test]
    fn card_fields_stack_vertically_even_inside_a_horizontal_grid_cell() {
        for size in ComponentSize::ALL {
            let ctx = egui::Context::default();
            let mut frame = d8_engine::RawMeterFrame {
                family: 0x83,
                payload: [255; 304],
            };
            frame.payload[0] = 255;
            let reading = VariableReading {
                frame: Some(frame),
                stats: [crate::meter::VariableStats {
                    last: Some(255),
                    minimum: 0,
                    maximum: 255,
                    ..Default::default()
                }; 304],
                expires_in: None,
            };
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    egui::Grid::new("readout-layout").show(ui, |ui| {
                        variable_card(
                            ui,
                            unknown_fields(0x83).last().unwrap(),
                            &reading,
                            Instant::now(),
                            size,
                        )
                    });
                });
            });
            let mut last_y = f32::NEG_INFINITY;
            for label in [
                "83#304",
                "255 0xFF",
                "11111111",
                "Count 0 · 0->255",
                "0x83[319] & FF",
            ] {
                let t = output
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::epaint::Shape::Text(t) if t.galley.job.text == label => Some(t),
                        _ => None,
                    })
                    .unwrap();
                assert!(
                    t.pos.y > last_y,
                    "{label} must not overlap the preceding field"
                );
                last_y = t.pos.y;
                assert!(
                    t.galley.size().x <= size.variable_width() - 8.0,
                    "{label} must fit its card"
                );
            }
        }
    }

    #[test]
    fn known_bits_do_not_count_but_unknown_transitions_are_retained_between_frames() {
        let feed = MeterFeed::default();
        let now = Instant::now();
        let mut report = [0; 320];
        report[0] = 0x73;
        report[4..8].copy_from_slice(&[0x40, 1, 0, 0]);
        report[116..].fill(96);
        feed.publish_report(&report, now);
        report[25] = 0x1d;
        feed.publish_report(&report, now);
        assert_eq!(feed.variable_reading(now).stats[25 - 16].changes, 0);
        report[25] |= 0x20;
        feed.publish_report(&report, now);
        report[25] &= !0x20;
        feed.publish_report(&report, now);
        let reading = feed.variable_reading(now);
        assert_eq!(reading.stats[9].changes, 2);
        assert_eq!(reading.stats[9].minimum, 0);
        assert_eq!(reading.stats[9].maximum, 0x20);
        let ctx = egui::Context::default();
        let mut panel = VariablesPanel {
            paused: Some([reading, feed.variable_readings(now)[1]]),
            only_changed: true,
            family: None,
        };
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| panel.ui(ui, &feed, true));
        });
        let expected = unknown_status_fields()
            .find(|f| f.offset == 25)
            .unwrap()
            .number;
        assert!(output.shapes.iter().any(|s|matches!(&s.shape,egui::epaint::Shape::Text(t) if t.galley.job.text==format!("73#{expected}"))));
        assert!(!output.shapes.iter().any(
            |s| matches!(&s.shape,egui::epaint::Shape::Text(t) if t.galley.job.text=="Variable 1")
        ));
        feed.reset_variables();
        assert!(
            feed.variable_reading(now)
                .stats
                .iter()
                .all(|s| s.changes == 0)
        );
        feed.clear();
        assert!(feed.variable_reading(now).frame.is_none());
    }
}
