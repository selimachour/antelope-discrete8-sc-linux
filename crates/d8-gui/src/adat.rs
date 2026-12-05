use d8_engine::{Command, InputType, MixerSource, RoutingTable};
use eframe::egui;

#[derive(Default)]
pub struct AdatPanel {
    table: Option<RoutingTable>,
}
impl AdatPanel {
    pub fn table(&self) -> Option<RoutingTable> {
        self.table
    }

    pub fn synchronize(&mut self, table: RoutingTable) {
        assert_eq!(table.bank(), 6);
        self.table = Some(table);
    }
    fn select(&mut self, channel: u8, source: MixerSource, enabled: bool) -> Option<Command> {
        if !enabled {
            return None;
        }
        let table = self.table.as_mut()?;
        if table.adat_source(channel).ok() == Some(source) {
            return None;
        }
        table.set_adat_source(channel, source).ok()?;
        Some(Command::routing(*table))
    }
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        enabled: bool,
        preamp_inputs: &[Option<InputType>; 8],
    ) -> Vec<Command> {
        let mut commands = Vec::new();
        egui::ScrollArea::vertical()
            .scroll_source(crate::window_drag::scroll_source())
            .show(ui, |ui| {
                ui.heading("ADAT OUT");
                let count = (ui.available_width() / 180.0).floor().clamp(1.0, 4.0) as usize;
                ui.columns(count, |columns| {
                    for (column, ui) in columns.iter_mut().enumerate() {
                        for row in 0..16_usize.div_ceil(count) {
                            let channel = (row * count + column + 1) as u8;
                            if channel > 16 {
                                break;
                            }
                            ui.push_id(channel, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(format!("{:02}", channel));
                                    let source = self
                                        .table
                                        .as_ref()
                                        .and_then(|t| t.adat_source(channel).ok());
                                    if let Some(choice) = crate::routing::source_selector(
                                        ui,
                                        source,
                                        enabled && self.table.is_some(),
                                        preamp_inputs,
                                        true,
                                    ) && let Some(command) =
                                        self.select(channel, choice, enabled)
                                    {
                                        commands.push(command);
                                    }
                                });
                                ui.add_space(8.0);
                            });
                        }
                    }
                });
            });
        commands
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use d8_engine::{CommandKind, SourceGroup};
    #[test]
    fn edits_preserve_other_outputs_opaque_tail_and_newer_drafts() {
        let mut entries = [[0xfe, 0xa5]; 32];
        entries[..16].fill([9, 0]);
        let mut panel = AdatPanel::default();
        let source = MixerSource::new(SourceGroup::Preamp, 8).unwrap();
        assert!(panel.select(1, source, true).is_none());
        panel.synchronize(RoutingTable::new(6, entries).unwrap());
        assert!(panel.select(1, source, false).is_none());
        let first = panel.select(1, source, true).unwrap();
        let second = panel.select(16, source, true).unwrap();
        let mut pending = crate::pending::PendingCommands::default();
        pending.push(first);
        pending.push(second);
        assert_eq!(pending.pop(), Some(second));
        assert!(pending.is_empty());
        for command in [first, second] {
            let CommandKind::Routing { table } = command.kind() else {
                panic!("routing")
            };
            assert_eq!(table.bank(), 6);
            assert_eq!(table.entries()[0], [0, 7]);
            assert_eq!(table.entries()[16..], entries[16..]);
        }
        assert_eq!(panel.table.unwrap().entries()[15], [0, 7]);
        assert!(panel.select(16, source, true).is_none());
    }
    #[test]
    fn sixteen_selectors_are_visible_and_aligned_at_default_and_narrow_widths() {
        for width in [750.0, 450.0] {
            let ctx = egui::Context::default();
            let mut panel = AdatPanel::default();
            panel.synchronize(RoutingTable::new(6, [[9, 0]; 32]).unwrap());
            let mut output = None;
            for _ in 0..3 {
                output = Some(ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 800.0),
                        )),
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            panel.ui(ui, true, &[None; 8]);
                        });
                    },
                ));
            }
            let labels: Vec<_> = output
                .unwrap()
                .shapes
                .into_iter()
                .filter_map(|shape| match shape.shape {
                    egui::epaint::Shape::Text(t) if t.galley.job.text == "MUTE" => Some(t.pos),
                    _ => None,
                })
                .collect();
            assert_eq!(labels.len(), 16);
            assert!(labels.iter().all(|p| p.x >= 0.0 && p.x + 40.0 < width));
            let mut rows = std::collections::BTreeMap::new();
            for p in labels {
                *rows.entry(p.y.round() as i32).or_insert(0) += 1;
            }
            assert!(
                rows.values()
                    .all(|count| *count == if width > 700.0 { 4 } else { 2 })
            );
        }
    }
    #[test]
    fn navigation_and_rendering_are_read_only() {
        let ctx = egui::Context::default();
        let mut panel = AdatPanel::default();
        for enabled in [false, true] {
            panel.synchronize(RoutingTable::new(6, [[9, 0]; 32]).unwrap());
            let before = panel.table;
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    assert!(panel.ui(ui, enabled, &[None; 8]).is_empty())
                });
            });
            assert_eq!(panel.table, before);
        }
    }
}
