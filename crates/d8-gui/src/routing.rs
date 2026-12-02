use d8_engine::{Command, MixerSlot, MixerSource, RoutingLayout, RoutingTable, SourceGroup};
use eframe::egui;
use std::path::PathBuf;

/// Shared across all mix panels; source routing is not a per-mix strip property.
pub struct SharedRouting {
    layout: Option<RoutingLayout>,
    blocked: bool,
    path: PathBuf,
    origin: String,
    accepted: Option<RoutingLayout>,
    error: Option<String>,
}

impl SharedRouting {
    pub fn new(path: Option<PathBuf>) -> Self {
        let explicit = path.is_some();
        let path = path.unwrap_or_else(|| PathBuf::from("routing.d8routes"));
        let (layout, origin, error) = if path.exists() || explicit {
            match RoutingLayout::load(&path) {
                Ok(map) => (Some(map), format!("Saved layout: {}", path.display()), None),
                Err(error) => (
                    None,
                    "Routing layout unavailable".into(),
                    Some(error.to_string()),
                ),
            }
        } else {
            (
                Some(d8_engine::SimulatedTransport::default().snapshot().routing),
                "Synthetic preview layout".into(),
                None,
            )
        };
        Self {
            layout,
            blocked: false,
            path,
            origin,
            accepted: layout,
            error,
        }
    }

    pub fn preview_layout(&self) -> Option<RoutingLayout> {
        self.layout
    }

    pub fn synchronize(&mut self, layout: RoutingLayout, preview: bool) {
        self.layout = Some(layout);
        self.accepted = Some(layout);
        self.blocked = false;
        self.error = None;
        self.origin = if preview {
            "Synthetic preview state".into()
        } else {
            "Read from device".into()
        };
        if !preview && let Err(error) = layout.save(&self.path) {
            self.blocked = true;
            self.error = Some(format!(
                "Routing was read, but saving {} failed: {error}",
                self.path.display()
            ));
        }
    }

    pub fn reset_session(&mut self) {
        self.blocked = false;
    }

    pub fn written(&mut self, table: RoutingTable, preview: bool) -> bool {
        if let Some(accepted) = &mut self.accepted {
            accepted.replace(table);
            // Write receipts update accepted history, never newer queued drafts.
            if !preview {
                if let Err(error) = accepted.save(&self.path) {
                    self.error = Some(format!(
                        "Routing was written, but saving {} failed: {error}",
                        self.path.display()
                    ));
                    self.blocked = true;
                } else {
                    self.origin = format!("Saved layout: {}", self.path.display());
                    self.error = None;
                }
            }
        }
        !self.blocked
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn select(&mut self, slot: MixerSlot, source: MixerSource, connected: bool) -> Vec<Command> {
        if !connected || self.blocked {
            return Vec::new();
        }
        if let Some(layout) = &mut self.layout {
            match layout.set(slot, source) {
                Ok(tables) => {
                    self.error = None;
                    return tables.into_iter().map(Command::routing).collect();
                }
                Err(error) => self.error = Some(error.to_string()),
            }
        }
        Vec::new()
    }

    pub fn selector(
        &mut self,
        ui: &mut egui::Ui,
        slot: MixerSlot,
        connected: bool,
    ) -> Vec<Command> {
        let selected = self
            .layout
            .as_ref()
            .and_then(|layout| layout.get(slot).ok());
        let caption = selected.map_or_else(
            || "?".into(),
            |source| {
                let group = match source.group() {
                    SourceGroup::ComputerPlay => "PLAY",
                    SourceGroup::Oscillator => "OSC",
                    _ => return source.label(),
                };
                format!("{group} {}", source.channel())
            },
        );
        let mut choice = None;
        let response = ui
            .add_enabled_ui(connected && !self.blocked && self.layout.is_some(), |ui| {
                egui::containers::menu::MenuButton::from_button(
                    egui::Button::new(caption)
                        .wrap()
                        .min_size(egui::vec2(72.0, 32.0)),
                )
                .ui(ui, |ui| {
                    for group in SourceGroup::ALL {
                        if group == SourceGroup::Mute {
                            let source = MixerSource::new(group, 1).expect("mute");
                            if ui
                                .selectable_label(selected == Some(source), "MUTE")
                                .clicked()
                            {
                                choice = Some(source);
                                ui.close();
                            }
                        } else {
                            ui.menu_button(group.label(), |ui| {
                                egui::ScrollArea::vertical()
                                    .max_height(420.0)
                                    .show(ui, |ui| {
                                        for channel in 1..=group.count() {
                                            let source = MixerSource::new(group, channel)
                                                .expect("bounded source group");
                                            if ui
                                                .selectable_label(
                                                    selected == Some(source),
                                                    source.label(),
                                                )
                                                .clicked()
                                            {
                                                choice = Some(source);
                                                ui.close();
                                            }
                                        }
                                    });
                            });
                        }
                    }
                    if choice.is_some() {
                        ui.close();
                    }
                })
                .0
            })
            .inner;
        response.on_hover_text(format!(
            "Shared source for mixer slot {}. Changes affect every mix.\n{}\n{}\nOnly the tables affected by a selection are sent.",
            slot.number(), selected.map_or_else(|| "Unknown source".into(), MixerSource::label), self.origin
        ));
        if let Some(source) = choice {
            return self.select(slot, source, connected);
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> SharedRouting {
        let layout: RoutingLayout = include_str!("../../../routing-captured.d8routes")
            .parse()
            .unwrap();
        SharedRouting {
            layout: Some(layout),
            accepted: Some(layout),
            blocked: false,
            path: std::env::temp_dir().join(format!(
                "d8-routing-preview-{}.d8routes",
                std::process::id()
            )),
            origin: "Captured draft".into(),
            error: None,
        }
    }

    #[test]
    fn explicit_choices_send_only_affected_tables_and_disconnected_choices_send_nothing() {
        let mut model = model();
        let slot = MixerSlot::new(1).unwrap();
        let before = model.layout;
        assert!(
            model
                .select(slot, "preamp:8".parse().unwrap(), false)
                .is_empty()
        );
        assert_eq!(model.layout, before);
        let commands = model.select(slot, "preamp:8".parse().unwrap(), true);
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].report()[18], 8);
        let commands = model.select(MixerSlot::new(32).unwrap(), "mute".parse().unwrap(), true);
        assert_eq!(commands.len(), 4);
        assert_eq!(
            commands
                .iter()
                .map(|cmd| cmd.report()[18])
                .collect::<Vec<_>>(),
            [9, 10, 11, 12]
        );
    }

    #[test]
    fn receipt_keeps_newer_drafts_and_preview_does_not_persist() {
        let mut model = model();
        assert!(!model.path.exists());
        let slot = MixerSlot::new(32).unwrap();
        let earlier = model
            .layout
            .as_mut()
            .unwrap()
            .set(slot, "mute".parse().unwrap())
            .unwrap();
        model
            .layout
            .as_mut()
            .unwrap()
            .set(slot, "computer-play:24".parse().unwrap())
            .unwrap();
        for table in earlier {
            assert!(model.written(table, true));
        }
        assert_eq!(
            model
                .layout
                .as_ref()
                .unwrap()
                .get(slot)
                .unwrap()
                .to_string(),
            "computer-play:24"
        );
        assert_eq!(
            model
                .accepted
                .as_ref()
                .unwrap()
                .get(slot)
                .unwrap()
                .to_string(),
            "mute"
        );
        assert!(!model.path.exists());
        model.reset_session();
        assert!(!model.blocked);
    }

    #[test]
    fn missing_explicit_layout_is_reported_without_silent_fallback() {
        let model = SharedRouting::new(Some(PathBuf::from("/does/not/exist")));
        assert!(model.layout.is_none());
        assert!(model.error.is_some());
        assert!(!model.blocked);
    }

    #[test]
    fn save_failure_disables_routing_without_reverting_the_draft() {
        let mut model = model();
        model.path = PathBuf::from("/does/not/exist/routing.d8routes");
        let tables = model
            .layout
            .as_mut()
            .unwrap()
            .set(MixerSlot::new(1).unwrap(), "preamp:8".parse().unwrap())
            .unwrap();
        assert!(!model.written(tables[0], false));
        assert!(model.blocked);
        assert!(model.error.as_deref().unwrap().contains("saving"));
        assert_eq!(
            model
                .layout
                .unwrap()
                .get(MixerSlot::new(1).unwrap())
                .unwrap()
                .to_string(),
            "preamp:8"
        );
    }
    #[test]
    fn device_readback_replaces_stale_layout_and_preview_never_saves() {
        let mut model = model();
        let mut device = model.layout.unwrap();
        device
            .set(MixerSlot::new(1).unwrap(), "preamp:7".parse().unwrap())
            .unwrap();
        model.synchronize(device, true);
        assert_eq!(model.layout, Some(device));
        assert_eq!(model.accepted, Some(device));
        assert!(!model.path.exists());
        assert_eq!(model.origin, "Synthetic preview state");
    }
}
