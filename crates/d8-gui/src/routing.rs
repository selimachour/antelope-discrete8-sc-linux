use crate::components::ComponentSize;
use crate::source_icons;
use d8_engine::{Command, MixerSlot, MixerSource, RoutingLayout, RoutingTable, SourceGroup};
use eframe::egui::{self, RichText};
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

    pub fn source(&self, slot: MixerSlot) -> Option<MixerSource> {
        self.layout
            .as_ref()
            .and_then(|layout| layout.get(slot).ok())
    }

    pub fn selector(
        &mut self,
        ui: &mut egui::Ui,
        slot: MixerSlot,
        connected: bool,
        preamp_inputs: &[Option<d8_engine::InputType>; 8],
    ) -> Vec<Command> {
        self.selector_sized(
            ui,
            slot,
            connected,
            preamp_inputs,
            ComponentSize::current(ui.ctx()),
        )
    }
    pub fn selector_sized(
        &mut self,
        ui: &mut egui::Ui,
        slot: MixerSlot,
        connected: bool,
        preamp_inputs: &[Option<d8_engine::InputType>; 8],
        size: ComponentSize,
    ) -> Vec<Command> {
        let selected = self.source(slot);
        let choice = source_selector_sized(
            ui,
            selected,
            connected && !self.blocked && self.layout.is_some(),
            preamp_inputs,
            false,
            size,
        );
        if let Some(source) = choice {
            return self.select(slot, source, connected);
        }
        Vec::new()
    }
}

pub fn source_selector(
    ui: &mut egui::Ui,
    selected: Option<MixerSource>,
    enabled: bool,
    preamp_inputs: &[Option<d8_engine::InputType>; 8],
    labeled: bool,
) -> Option<MixerSource> {
    source_selector_sized(
        ui,
        selected,
        enabled,
        preamp_inputs,
        labeled,
        ComponentSize::current(ui.ctx()),
    )
}
pub fn source_selector_sized(
    ui: &mut egui::Ui,
    selected: Option<MixerSource>,
    enabled: bool,
    preamp_inputs: &[Option<d8_engine::InputType>; 8],
    labeled: bool,
    size: ComponentSize,
) -> Option<MixerSource> {
    let mut choice = None;
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            if labeled {
                let stroke =
                    egui::Stroke::new(1.0_f32, ui.visuals().weak_text_color().gamma_multiply(0.5));
                ui.visuals_mut().widgets.inactive.bg_stroke = stroke;
            }
            egui::containers::menu::MenuButton::from_button(
                egui::Button::new(if labeled {
                    selected.map_or_else(|| "Unknown".into(), MixerSource::label)
                } else {
                    String::new()
                })
                .min_size(egui::vec2(
                    if labeled {
                        140.0
                    } else {
                        crate::layout::MixerLayout::current(ui.ctx())
                            .metrics()
                            .source_width
                            .min(ui.available_width())
                            .max(28.0)
                    },
                    30.0,
                )),
            )
            .ui(ui, |ui| {
                for group in source_order() {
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
                        let response = ui
                            .menu_button(
                                (
                                    egui::Atom::custom(
                                        ui.id().with("source-icon"),
                                        egui::vec2(20.0, 20.0),
                                    ),
                                    RichText::new(group.label())
                                        .color(source_icons::color(group, ui.visuals().dark_mode)),
                                ),
                                |ui| {
                                    egui::ScrollArea::vertical()
                                        .scroll_source(crate::window_drag::scroll_source())
                                        .max_height(420.0)
                                        .show(ui, |ui| {
                                            for channel in 1..=group.count() {
                                                let source = MixerSource::new(group, channel)
                                                    .expect("bounded source group");
                                                let response = ui.selectable_label(
                                                    selected == Some(source),
                                                    (
                                                        egui::Atom::custom(
                                                            ui.id().with("source-icon"),
                                                            egui::vec2(20.0, 20.0),
                                                        ),
                                                        RichText::new(source.label()).color(
                                                            source_icons::color(
                                                                group,
                                                                ui.visuals().dark_mode,
                                                            ),
                                                        ),
                                                    ),
                                                );
                                                source_icons::menu_icon(
                                                    ui,
                                                    response.rect,
                                                    source_icons::for_source(source, preamp_inputs),
                                                    group,
                                                    size,
                                                );
                                                if response.clicked() {
                                                    choice = Some(source);
                                                    ui.close();
                                                }
                                            }
                                        });
                                },
                            )
                            .response;
                        source_icons::menu_icon(
                            ui,
                            response.rect,
                            source_icons::for_group(group),
                            group,
                            size,
                        );
                    }
                }
                if choice.is_some() {
                    ui.close();
                }
            })
            .0
        })
        .inner;
    if response.contains_pointer() {
        for (wheel, category) in take_wheel(ui) {
            if response.enabled() && wheel != 0.0 {
                let steps = ui.data_mut(|data| {
                    let remainder =
                        data.get_temp_mut_or(response.id.with(("source-wheel", category)), 0.0_f32);
                    *remainder -= wheel;
                    let steps = remainder.trunc() as i32;
                    *remainder -= steps as f32;
                    steps
                });
                if steps != 0
                    && let Some(selected) = choice.or(selected)
                {
                    choice = Some(if category {
                        step_category(selected, steps)
                    } else {
                        step_source(selected, steps)
                    });
                }
            }
        }
    }
    if !labeled {
        source_icons::compact(ui, response.rect, selected, preamp_inputs, size);
    }
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            response.enabled(),
            selected.map_or_else(|| "Unknown source".into(), MixerSource::label),
        )
    });
    response.on_hover_text(format!(
        "{}\nWheel: cycle sources · Ctrl+wheel: previous/next category",
        selected.map_or_else(|| "Unknown source".into(), MixerSource::label)
    ));
    choice
}

// Clear every smoothed axis even on frames without a new raw wheel event.
// Otherwise egui's residual scroll can reach an enclosing narrow scroll area.
pub fn suppress_source_scroll_tail(context: &egui::Context) {
    if context.input(|input| {
        input
            .raw
            .events
            .iter()
            .any(|event| matches!(event, egui::Event::MouseWheel { .. }))
    }) {
        // A new gesture elsewhere must keep its own normal scrolling/momentum.
        // A selector under the pointer will re-arm capture when it renders.
        context.data_mut(|data| data.remove::<f64>(egui::Id::new("source-wheel-tail")));
        return;
    }
    let until = context
        .data(|data| data.get_temp::<f64>(egui::Id::new("source-wheel-tail")))
        .unwrap_or(0.0);
    context.input_mut(|input| {
        if input.time <= until
            && !input
                .raw
                .events
                .iter()
                .any(|event| matches!(event, egui::Event::MouseWheel { .. }))
        {
            input.raw_scroll_delta = egui::Vec2::ZERO;
            input.smooth_scroll_delta = egui::Vec2::ZERO;
        }
    });
}

pub fn take_wheel(ui: &mut egui::Ui) -> Vec<(f32, bool)> {
    let (time, has_wheel) = ui.input(|input| {
        (
            input.time,
            input
                .raw
                .events
                .iter()
                .any(|event| matches!(event, egui::Event::MouseWheel { .. })),
        )
    });
    if has_wheel {
        ui.ctx()
            .data_mut(|data| data.insert_temp(egui::Id::new("source-wheel-tail"), time + 0.5));
    }
    ui.input_mut(|input| {
        let amount = input
            .raw
            .events
            .iter()
            .filter_map(|event| {
                if let egui::Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                } = event
                {
                    let axis = if delta.y != 0.0 { delta.y } else { delta.x };
                    Some((
                        axis * match unit {
                            egui::MouseWheelUnit::Line => 1.0,
                            egui::MouseWheelUnit::Point => 1.0 / 40.0,
                            egui::MouseWheelUnit::Page => 10.0,
                        },
                        modifiers.ctrl,
                    ))
                } else {
                    None
                }
            })
            .collect();
        input
            .raw
            .events
            .retain(|event| !matches!(event, egui::Event::MouseWheel { .. }));
        input.raw_scroll_delta = egui::Vec2::ZERO;
        input.smooth_scroll_delta = egui::Vec2::ZERO;
        amount
    })
}

fn source_order() -> [SourceGroup; 7] {
    [
        SourceGroup::Preamp,
        SourceGroup::EmuMic,
        SourceGroup::ComputerPlay,
        SourceGroup::Adat,
        SourceGroup::Spdif,
        SourceGroup::Oscillator,
        SourceGroup::Mute,
    ]
}
fn step_source(current: MixerSource, steps: i32) -> MixerSource {
    let sources: Vec<_> = source_order()
        .into_iter()
        .flat_map(|group| {
            (1..=group.count()).map(move |channel| MixerSource::new(group, channel).unwrap())
        })
        .collect();
    let index = sources
        .iter()
        .position(|source| *source == current)
        .unwrap();
    sources[(index as i64 + i64::from(steps)).rem_euclid(sources.len() as i64) as usize]
}

fn step_category(current: MixerSource, steps: i32) -> MixerSource {
    let groups = source_order();
    let index = groups
        .iter()
        .position(|group| *group == current.group())
        .unwrap();
    let group = groups[(index as i64 + i64::from(steps)).rem_euclid(groups.len() as i64) as usize];
    MixerSource::new(group, 1).expect("category first input")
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
    fn source_and_category_wheels_wrap_both_directions_and_categories_start_at_one() {
        let source = |group, channel| MixerSource::new(group, channel).unwrap();
        assert_eq!(
            step_source(source(SourceGroup::Preamp, 1), -1),
            source(SourceGroup::Mute, 1)
        );
        assert_eq!(
            step_source(source(SourceGroup::Mute, 1), 1),
            source(SourceGroup::Preamp, 1)
        );
        for (i, group) in source_order().into_iter().enumerate() {
            let current = source(group, group.count());
            assert_eq!(
                step_category(current, 1),
                source(source_order()[(i + 1) % 7], 1)
            );
            assert_eq!(
                step_category(current, -1),
                source(source_order()[(i + 6) % 7], 1)
            );
            assert_eq!(step_category(current, 7), source(group, 1));
        }
        let ctx = egui::Context::default();
        let mut model = model();
        let slot = MixerSlot::new(1).unwrap();
        model.select(slot, source(SourceGroup::Preamp, 5), true);
        for frame in 0..3 {
            let events = if frame == 0 {
                vec![]
            } else {
                vec![
                    egui::Event::PointerMoved(egui::pos2(20.0, 18.0)),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Line,
                        delta: egui::vec2(0.0, -1.0),
                        modifiers: egui::Modifiers::CTRL,
                    },
                ]
            };
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        model.selector(ui, slot, true, &[Some(d8_engine::InputType::Mic); 8]);
                    });
                },
            );
            if frame == 1 {
                assert_eq!(model.source(slot), Some(source(SourceGroup::EmuMic, 1)));
            }
            if frame == 2 {
                assert_eq!(
                    model.source(slot),
                    Some(source(SourceGroup::ComputerPlay, 1))
                );
            }
        }
    }

    #[test]
    fn source_wheel_never_moves_a_small_parent_scroll_area_including_smoothing_frames() {
        for connected in [true, false] {
            let context = egui::Context::default();
            let mut routing = model();
            routing.synchronize(
                d8_engine::SimulatedTransport::default().snapshot().routing,
                true,
            );
            let slot = MixerSlot::new(1).unwrap();
            let before = routing.source(slot).unwrap();
            for frame in 0..14 {
                let mut events = vec![egui::Event::PointerMoved(if frame > 2 {
                    egui::pos2(100.0, 60.0)
                } else {
                    egui::pos2(28.0, 20.0)
                })];
                if frame == 2 {
                    events.push(egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(12.0, -40.0),
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                let _ = context.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(160.0, 100.0),
                        )),
                        events,
                        ..Default::default()
                    },
                    |context| {
                        suppress_source_scroll_tail(context);
                        egui::CentralPanel::default().show(context, |ui| {
                            let scroll = egui::ScrollArea::both()
                                .scroll_source(crate::window_drag::scroll_source())
                                .max_height(70.0)
                                .show(ui, |ui| {
                                    routing.selector(
                                        ui,
                                        slot,
                                        connected,
                                        &[Some(d8_engine::InputType::Mic); 8],
                                    );
                                    ui.set_min_size(egui::vec2(600.0, 600.0));
                                });
                            assert_eq!(
                                scroll.state.offset,
                                egui::Vec2::ZERO,
                                "source wheel escaped to parent on frame {frame}"
                            );
                        });
                    },
                );
            }
            assert_eq!(
                routing.source(slot).unwrap(),
                if connected {
                    step_source(before, 1)
                } else {
                    before
                }
            );
        }
    }

    #[test]
    fn wheel_steps_cross_categories_and_mute_is_last() {
        let source = |group, ch| MixerSource::new(group, ch).unwrap();
        assert_eq!(
            step_source(source(SourceGroup::Preamp, 8), 1),
            source(SourceGroup::EmuMic, 1)
        );
        assert_eq!(
            step_source(source(SourceGroup::EmuMic, 1), -1),
            source(SourceGroup::Preamp, 8)
        );
        assert_eq!(
            step_source(source(SourceGroup::Oscillator, 2), 1),
            source(SourceGroup::Mute, 1)
        );
        assert_eq!(
            step_source(source(SourceGroup::Mute, 1), -1),
            source(SourceGroup::Oscillator, 2)
        );
        assert_eq!(
            step_source(source(SourceGroup::Mute, 1), 1),
            source(SourceGroup::Preamp, 1)
        );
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
