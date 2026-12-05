//! Read-only meter overview and stable byte identities for the owner's listening tests.
use crate::{
    components::ComponentSize,
    meter::{LevelMeter, MeterFeed, PREAMP_CLIP_START},
};
use d8_engine::{
    MeterLevel, MeterSnapshot, Output, RawMeterFrame, UNMAPPED_METER_COUNT, unmapped_meter_address,
};
use eframe::egui::{self, Color32, Response, Sense, Ui, Widget, vec2};
use std::time::Instant;

#[derive(Clone, Copy, Default)]
pub struct MeterRouting {
    pub adat: Option<d8_engine::RoutingTable>,
    pub inputs: Option<d8_engine::RoutingLayout>,
}
struct OverviewChannel {
    label: String,
    detail: String,
    level: Option<MeterLevel>,
    target: Option<usize>,
}
struct MeterGroup {
    legend: String,
    channels: Vec<OverviewChannel>,
}
impl MeterGroup {
    fn show(&self, ui: &mut Ui, max_width: f32) -> Response {
        let size = ComponentSize::Small;
        let tile = size.meter_tile();
        let pad = size.fieldset_padding();
        let capacity = ((max_width - 2.0 * pad) / tile.x).floor().max(1.0) as usize;
        let rows = self.channels.len().div_ceil(capacity);
        let columns = self.channels.len().div_ceil(rows);
        let legend = ui.painter().layout_no_wrap(
            self.legend.clone(),
            egui::FontId::proportional(size.fieldset_legend_font()),
            ui.visuals().text_color(),
        );
        let width = (columns as f32 * tile.x + 2.0 * pad).max(legend.size().x + 2.0 * pad + 8.0);
        let top = legend.size().y + pad;
        let height = top + rows as f32 * tile.y + (rows - 1) as f32 * 4.0 + pad;
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        // Positioned tiles must not move the wrapping parent's cursor backwards.
        let mut content = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("meter-group", &self.legend))
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let ui = &mut content;
        crate::components::fieldset_outline(
            ui,
            &self.legend,
            egui::Rect::from_min_max(rect.min + vec2(0.0, legend.size().y * 0.5), rect.max),
            size,
        );
        for (index, channel) in self.channels.iter().enumerate() {
            let tile_rect = egui::Rect::from_min_size(
                rect.min
                    + vec2(
                        pad + (index % columns) as f32 * tile.x,
                        top + (index / columns) as f32 * (tile.y + 4.0),
                    ),
                tile,
            );
            ui.painter()
                .rect_filled(tile_rect, 0, crate::layout::strip_fill(ui.visuals(), index));
            ui.push_id((&self.legend, index), |ui| {
                ui.put(
                    tile_rect,
                    MeterTile {
                        label: &channel.label,
                        detail: &channel.detail,
                        reading: TileReading::Known(channel.level, channel.target),
                        size,
                        changed_at: None,
                    },
                )
            });
        }
        response
    }
}
fn numbered_group(
    legend: &str,
    count: usize,
    mut channel: impl FnMut(usize) -> (Option<MeterLevel>, Option<usize>, String),
) -> MeterGroup {
    MeterGroup {
        legend: legend.into(),
        channels: (0..count)
            .map(|i| {
                let (level, target, detail) = channel(i);
                OverviewChannel {
                    label: (i + 1).to_string(),
                    detail,
                    level,
                    target,
                }
            })
            .collect(),
    }
}
fn placeholder_group(legend: &str, count: usize) -> MeterGroup {
    numbered_group(&format!("{legend} (soon)"), count, |_| {
        (None, None, "Meter mapping not identified yet".into())
    })
}
/// ADAT outputs mirror a measured source, never an invented output-stream address.
fn source_meter(
    source: d8_engine::MixerSource,
    known: Option<&MeterSnapshot>,
    routing: Option<d8_engine::RoutingLayout>,
) -> (Option<MeterLevel>, Option<usize>) {
    let Some(known) = known else {
        return (None, None);
    };
    match source.group() {
        d8_engine::SourceGroup::Preamp => {
            let index = usize::from(source.channel() - 1);
            (Some(known.preamps[index]), Some(PREAMP_CLIP_START + index))
        }
        d8_engine::SourceGroup::Mute => (Some(MeterLevel::from_raw(96)), None),
        _ => {
            if let Some(routing) = routing {
                for i in 0..32 {
                    if routing
                        .get(d8_engine::MixerSlot::new(i as u8 + 1).unwrap())
                        .ok()
                        == Some(source)
                    {
                        return (Some(known.inputs[i]), Some(i));
                    }
                }
            }
            (None, None)
        }
    }
}
fn meter_groups(
    known: Option<&MeterSnapshot>,
    status: Option<&RawMeterFrame>,
    routing: MeterRouting,
) -> Vec<MeterGroup> {
    let mut groups = vec![
        numbered_group("Preamps", 8, |i| {
            (
                known.map(|m| m.preamps[i]),
                Some(PREAMP_CLIP_START + i),
                "Physical preamp".into(),
            )
        }),
        numbered_group("Preamp mirrors", 8, |i| {
            (
                status
                    .and_then(|r| r.byte(192 + i))
                    .map(MeterLevel::from_raw),
                Some(PREAMP_CLIP_START + i),
                "Observed preamp copy · 0x73 bytes 192–199".into(),
            )
        }),
        numbered_group("Mixer Inputs", 32, |i| {
            (
                known.map(|m| m.inputs[i]),
                Some(i),
                "Shared input · before mix fader/pan and AuraVerb send".into(),
            )
        }),
    ];
    groups.push(MeterGroup {
        legend: "Mix buses".into(),
        channels: Output::ALL
            .into_iter()
            .zip(["M1", "M2", "H1", "H2"])
            .flat_map(|(output, label)| {
                ["L", "R"]
                    .into_iter()
                    .enumerate()
                    .map(move |(side, name)| OverviewChannel {
                        label: format!("{label}{name}"),
                        detail: format!("{} · {name}", output.name()),
                        level: known.map(|m| m.output(output)[side]),
                        target: Some(32 + 2 * output.index() + side),
                    })
            })
            .collect(),
    });
    groups.push(placeholder_group("Line Outs", 8));
    groups.push(placeholder_group("ADAT In", 16));
    groups.push(numbered_group("ADAT Out", 16, |i| {
        let source = routing.adat.and_then(|t| t.adat_source(i as u8 + 1).ok());
        let (level, target) =
            source.map_or((None, None), |s| source_meter(s, known, routing.inputs));
        let detail = source.map_or_else(
            || "ADAT source routing unavailable".into(),
            |s| {
                format!(
                    "{} source mirror · not an independently measured ADAT output tap",
                    s.label()
                )
            },
        );
        (level, target, detail)
    }));
    groups.push(placeholder_group("S/PDIF In", 2));
    groups.push(placeholder_group("S/PDIF Out", 2));
    groups.push(MeterGroup {
        legend: "AuraVerb".into(),
        channels: ["IN", "L", "R"]
            .into_iter()
            .enumerate()
            .map(|(i, label)| OverviewChannel {
                label: label.into(),
                detail: if i == 0 {
                    "AuraVerb mono input".into()
                } else {
                    "AuraVerb stereo output / return".into()
                },
                level: known.map(|m| {
                    if i == 0 {
                        m.aura_input
                    } else {
                        m.aura_output[i - 1]
                    }
                }),
                target: Some(crate::meter::AURA_CLIP_START + i),
            })
            .collect(),
    });
    groups
}

pub struct MetersPanel {
    show_unknown: bool,
}
impl Default for MetersPanel {
    fn default() -> Self {
        Self { show_unknown: true }
    }
}
impl MetersPanel {
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        known: Option<&MeterSnapshot>,
        feed: &MeterFeed,
        live: bool,
        routing: MeterRouting,
    ) {
        let visible_bottom = ui.cursor().top() + ui.available_height();
        let now = Instant::now();
        let status = live.then(|| feed.raw_reading(0x73, now)).flatten();
        let afx = live.then(|| feed.raw_reading(0x83, now)).flatten();
        for (_, remaining) in status.iter().chain(afx.iter()) {
            ui.ctx().request_repaint_after(*remaining);
        }
        let status = status.map(|(raw, _)| raw);
        let afx = afx.map(|(raw, _)| raw);
        egui::ScrollArea::vertical()
            .scroll_source(crate::window_drag::scroll_source())
            .id_salt("meter-explorer")
            .show(ui, |ui| {
                let width = ui.available_width();
                ui.with_layout(
                    egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true),
                    |ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 10.0);
                        for group in meter_groups(known, status.as_ref(), routing) {
                            group.show(ui, width);
                        }
                    },
                );
                ui.add_space(8.0);
                ui.separator();
                let count = (1..=UNMAPPED_METER_COUNT)
                    .filter(|&n| d8_engine::is_unknown_meter(n))
                    .count();
                ui.checkbox(
                    &mut self.show_unknown,
                    egui::RichText::new(format!("Unknown meters ({count})")).strong(),
                );
                if self.show_unknown {
                    ui.weak("Raw bytes 0–255; scale and destination unknown");
                    ui.horizontal(|ui| {
                        ui.small(if status.is_some() {
                            "73 live"
                        } else {
                            "73 unavailable"
                        });
                        ui.small(if afx.is_some() {
                            "83 live"
                        } else {
                            "83 unavailable"
                        });
                        ui.small("Hover for packet/offset. Some fields may be padding or flags.");
                    });
                    let remaining = (visible_bottom - ui.cursor().top()).max(0.0);
                    unknown_grid(
                        ui,
                        status.as_ref(),
                        afx.as_ref(),
                        remaining,
                        &feed.unknown_meter_changes(),
                    );
                }
            });
    }
}
fn unknown_grid(
    ui: &mut Ui,
    status: Option<&RawMeterFrame>,
    afx: Option<&RawMeterFrame>,
    height: f32,
    changes: &[Option<Instant>; UNMAPPED_METER_COUNT],
) {
    let bounds = ComponentSize::Small.meter_tile();
    let row_pitch = bounds.y + 4.0;
    let scroll = ui.spacing().scroll;
    let usable =
        height - scroll.bar_width - scroll.bar_inner_margin - scroll.bar_outer_margin - 4.0;
    let rows = ((usable + 4.0) / row_pitch)
        .floor()
        .clamp(1.0, UNMAPPED_METER_COUNT as f32) as usize;
    let numbers: Vec<_> = (1..=UNMAPPED_METER_COUNT)
        .filter(|&n| d8_engine::is_unknown_meter(n))
        .collect();
    let columns = numbers.len().div_ceil(rows);
    egui::ScrollArea::horizontal().scroll_source(crate::window_drag::scroll_source()).id_salt("meter-unknown-row").animated(false).show_viewport(ui,|ui,viewport| {
        let pitch=bounds.x+1.0;
        let (canvas,_)=ui.allocate_exact_size(vec2(pitch*columns as f32-1.0,rows as f32*row_pitch-4.0),Sense::hover());
        let tile_rect=|index:usize|egui::Rect::from_min_size(canvas.min+vec2((index%columns) as f32*pitch,(index/columns) as f32*row_pitch),bounds);
        let start=(viewport.left()/pitch).floor().max(0.0) as usize;
        let end=((viewport.right()/pitch).ceil() as usize+1).min(columns);
        for row in 0..rows {
            for column in start..end {
                let index=row*columns+column;
                let Some(&number)=numbers.get(index) else {break;};
                let (family,offset)=unmapped_meter_address(number).unwrap();
                let frame=if family==0x73 {status} else {afx};
                let raw=frame.and_then(|r|r.byte(offset));
                ui.painter().rect_filled(tile_rect(index),0,crate::layout::strip_fill(ui.visuals(),index));
                ui.push_id(("unmapped-meter",number),|ui|ui.put(tile_rect(index),MeterTile {
                    label:&number.to_string(),
                    detail:&format!("Unknown {number} · report {family:02X} · zero-based byte {offset}\nRaw byte only: no established unit, tap, clip flag or FX identity"),
                    reading:TileReading::Raw(raw),size:ComponentSize::Small,changed_at:changes[number-1],
                }));
            }
        }
    });
}
#[derive(Clone, Copy)]
enum TileReading {
    Known(Option<MeterLevel>, Option<usize>),
    Raw(Option<u8>),
}
/// Shared labelled tile; only the bar's interpretation differs for unknown bytes.
struct MeterTile<'a> {
    label: &'a str,
    detail: &'a str,
    reading: TileReading,
    size: ComponentSize,
    changed_at: Option<Instant>,
}
const CHANGE_HIGHLIGHT: std::time::Duration = std::time::Duration::from_secs(3);
fn highlight_remaining(changed_at: Option<Instant>, now: Instant) -> Option<std::time::Duration> {
    changed_at
        .and_then(|time| CHANGE_HIGHLIGHT.checked_sub(now.saturating_duration_since(time)))
        .filter(|remaining| !remaining.is_zero())
}
impl Widget for MeterTile<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let bounds = self.size.meter_tile();
        let raw = match self.reading {
            TileReading::Known(level, _) => level.map(MeterLevel::raw),
            TileReading::Raw(raw) => raw,
        };
        ui.allocate_ui_with_layout(bounds, egui::Layout::top_down(egui::Align::Center), |ui| {
            ui.set_min_size(bounds);
            ui.spacing_mut().item_spacing.y = 2.0;
            crate::components::control_label(ui, self.label, None, self.size);
            match self.reading {
                TileReading::Known(level, clip_target) => {
                    ui.add(LevelMeter {
                        height: bounds.y - 32.0,
                        width: 10.0,
                        level,
                        clip_target,
                        label: self.detail,
                    });
                }
                TileReading::Raw(raw) => {
                    ui.add(RawByteMeter {
                        raw,
                        height: bounds.y - 32.0,
                        width: 10.0,
                    });
                }
            }
            let highlight = matches!(self.reading, TileReading::Raw(Some(_)))
                .then(|| highlight_remaining(self.changed_at, Instant::now()))
                .flatten();
            if let Some(remaining) = highlight {
                ui.ctx().request_repaint_after(remaining);
            }
            crate::components::control_label(
                ui,
                &raw.map_or_else(|| "—".into(), |r| r.to_string()),
                highlight.map(|_| ui.visuals().selection.stroke.color),
                self.size,
            );
        })
        .response
        .on_hover_text(format!(
            "{}\nRaw {}",
            self.detail,
            raw.map_or_else(|| "unavailable".into(), |r| format!("{r} (0x{r:02X})"))
        ))
    }
}
/// Linear byte value, deliberately without dB labels or a clip latch.
struct RawByteMeter {
    raw: Option<u8>,
    height: f32,
    width: f32,
}
impl Widget for RawByteMeter {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, response) =
            ui.allocate_exact_size(vec2(self.width, self.height), Sense::hover());
        if ui.is_rect_visible(rect) {
            crate::meter::paint_meter_background(ui, rect);
            let step = rect.height() / 16.0;
            for i in 0..16 {
                let active = self.raw.is_some_and(|raw| usize::from(raw) * 16 > i * 255);
                let led = egui::Rect::from_min_size(
                    egui::pos2(rect.left(), rect.bottom() - (i + 1) as f32 * step),
                    vec2(rect.width(), (step - 1.0).max(1.0)),
                );
                ui.painter().rect_filled(
                    led,
                    0,
                    if active {
                        Color32::from_rgb(230, 188, 48)
                    } else {
                        Color32::from_rgb(28, 31, 34)
                    },
                );
            }
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn groups_wrap_without_stretching_overlapping_or_losing_channels() {
        for width in [440.0, 760.0, 1400.0] {
            let ctx = egui::Context::default();
            let groups = meter_groups(None, None, MeterRouting::default());
            let mut rects = Vec::new();
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(width, 2200.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let available = ui.available_width();
                        ui.with_layout(
                            egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true),
                            |ui| {
                                ui.spacing_mut().item_spacing = vec2(8.0, 10.0);
                                for group in &groups {
                                    rects.push(group.show(ui, available).rect);
                                }
                            },
                        );
                    });
                },
            );
            assert_eq!(rects.len(), 10);
            for (i, rect) in rects.iter().enumerate() {
                assert!(
                    rect.left() >= 8.0 && rect.right() <= width - 8.0 + 0.1,
                    "width{width}: {rect:?}"
                );
                for other in &rects[i + 1..] {
                    assert!(!rect.intersects(*other), "{rect:?} {other:?}");
                }
            }
            assert!(
                rects[0].width() < 200.0 && rects[1].width() < 200.0,
                "eight-channel groups remain compact"
            );
            assert_eq!(rects[0].top(), rects[1].top());
            assert!(rects[2].top() >= rects[1].top());
        }
    }
    #[test]
    fn adat_mirrors_only_measured_selected_sources_and_soon_groups_stay_empty() {
        use d8_engine::{MixerSlot, MixerSource, SourceGroup};
        let mut known = MeterSnapshot::SILENT;
        known.preamps[7] = MeterLevel::from_raw(12);
        known.inputs[31] = MeterLevel::from_raw(33);
        let mut snapshot = d8_engine::SimulatedTransport::default().snapshot();
        let preamp = MixerSource::new(SourceGroup::Preamp, 8).unwrap();
        let computer = MixerSource::new(SourceGroup::ComputerPlay, 24).unwrap();
        let unknown = MixerSource::new(SourceGroup::Adat, 16).unwrap();
        snapshot.adat_routing.set_adat_source(1, preamp).unwrap();
        snapshot.adat_routing.set_adat_source(2, preamp).unwrap();
        snapshot.adat_routing.set_adat_source(3, computer).unwrap();
        snapshot.adat_routing.set_adat_source(4, unknown).unwrap();
        snapshot
            .routing
            .set(MixerSlot::new(32).unwrap(), computer)
            .unwrap();
        let routing = MeterRouting {
            adat: Some(snapshot.adat_routing),
            inputs: Some(snapshot.routing),
        };
        let groups = meter_groups(Some(&known), None, routing);
        let adat = groups.iter().find(|g| g.legend == "ADAT Out").unwrap();
        assert_eq!(adat.channels.len(), 16);
        assert_eq!(
            adat.channels[..4]
                .iter()
                .map(|c| c.level.map(MeterLevel::raw))
                .collect::<Vec<_>>(),
            [Some(12), Some(12), Some(33), None]
        );
        assert_eq!(adat.channels[0].target, Some(PREAMP_CLIP_START + 7));
        assert_eq!(adat.channels[2].target, Some(31));
        for group in groups.iter().filter(|g| g.legend.ends_with("(soon)")) {
            assert!(
                group
                    .channels
                    .iter()
                    .all(|c| c.level.is_none() && c.target.is_none())
            );
        }
        assert_eq!(
            groups.iter().map(|g| g.legend.as_str()).collect::<Vec<_>>(),
            [
                "Preamps",
                "Preamp mirrors",
                "Mixer Inputs",
                "Mix buses",
                "Line Outs (soon)",
                "ADAT In (soon)",
                "ADAT Out",
                "S/PDIF In (soon)",
                "S/PDIF Out (soon)",
                "AuraVerb"
            ]
        );
        assert_eq!(source_meter(preamp, None, routing.inputs), (None, None));
        assert!(
            meter_groups(Some(&known), None, MeterRouting::default())
                .iter()
                .find(|g| g.legend == "ADAT Out")
                .unwrap()
                .channels
                .iter()
                .all(|c| c.level.is_none())
        );
    }
    #[test]
    fn changed_unknown_values_highlight_only_the_numeric_readout_for_three_seconds() {
        let now = Instant::now();
        assert_eq!(
            highlight_remaining(Some(now), now + std::time::Duration::from_secs(2)),
            Some(std::time::Duration::from_secs(1))
        );
        assert_eq!(highlight_remaining(Some(now), now + CHANGE_HIGHLIGHT), None);
        let render = |reading, changed_at| {
            let ctx = egui::Context::default();
            ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.add(MeterTile {
                        label: "149",
                        detail: "Test",
                        reading,
                        changed_at,
                        size: ComponentSize::Small,
                    });
                });
            })
        };
        let normal = render(TileReading::Raw(Some(37)), None);
        let changed = render(TileReading::Raw(Some(37)), Some(now));
        let expired = render(TileReading::Raw(Some(37)), Some(now - CHANGE_HIGHLIGHT));
        let text_color = |output: &egui::FullOutput, label: &str| {
            output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::epaint::Shape::Text(t) if t.galley.job.text == label => {
                        Some(t.galley.job.sections[0].format.color)
                    }
                    _ => None,
                })
                .unwrap()
        };
        assert_ne!(text_color(&normal, "37"), text_color(&changed, "37"));
        assert_eq!(text_color(&normal, "37"), text_color(&expired, "37"));
        assert_eq!(text_color(&normal, "149"), text_color(&changed, "149"));
        let fills = |output: &egui::FullOutput| {
            output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::epaint::Shape::Rect(r) => Some(r.fill),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(fills(&normal), fills(&changed));
        let missing = render(TileReading::Raw(None), Some(now));
        assert_eq!(text_color(&missing, "—"), text_color(&normal, "37"));
        let known = render(
            TileReading::Known(Some(MeterLevel::from_raw(37)), None),
            Some(now),
        );
        assert_eq!(text_color(&known, "37"), text_color(&normal, "37"));
    }
    #[test]
    fn incoming_changes_include_both_families_and_brief_excursions_without_initial_or_known_flashes()
     {
        let feed = MeterFeed::default();
        let now = Instant::now();
        let mut report = [0; 320];
        report[0] = 0x73;
        report[4..8].copy_from_slice(&[0x40, 1, 0, 0]);
        report[116..].fill(96);
        feed.publish_report(&report, now);
        assert!(feed.unknown_meter_changes().iter().all(Option::is_none));
        report[126] = 17;
        feed.publish_report(&report, now + std::time::Duration::from_millis(1));
        report[126] = 96;
        report[116] = 0;
        report[240] = 0;
        feed.publish_report(&report, now + std::time::Duration::from_millis(2));
        let changes = feed.unknown_meter_changes();
        assert_eq!(changes[2], Some(now + std::time::Duration::from_millis(2)));
        assert_eq!(changes.iter().flatten().count(), 1);
        report[0] = 0x83;
        feed.publish_report(&report, now);
        assert_eq!(feed.unknown_meter_changes(), changes);
        report[16] = 44;
        feed.publish_report(&report, now + std::time::Duration::from_millis(3));
        let changes = feed.unknown_meter_changes();
        assert_eq!(
            changes[148],
            Some(now + std::time::Duration::from_millis(3))
        );
        // Steady packets and Variables' reset do not retrigger/clear meter highlights.
        feed.publish_report(&report, now + std::time::Duration::from_millis(4));
        feed.reset_variables();
        assert_eq!(feed.unknown_meter_changes(), changes);
        feed.clear();
        assert!(feed.unknown_meter_changes().iter().all(Option::is_none));
        feed.publish_report(&report, now);
        assert!(feed.unknown_meter_changes().iter().all(Option::is_none));
    }
    #[test]
    fn unknown_grid_uses_available_height_and_reflows_without_changing_identities() {
        let ctx = egui::Context::default();
        for height in [140.0, 350.0, 600.0, 140.0] {
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(700.0, height),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        unknown_grid(
                            ui,
                            None,
                            None,
                            ui.available_height(),
                            &[None; UNMAPPED_METER_COUNT],
                        )
                    });
                },
            );
            let labels: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::epaint::Shape::Text(t) if t.galley.job.text.parse::<usize>().is_ok() => {
                        Some((t.galley.job.text.parse::<usize>().unwrap(), t.pos.y))
                    }
                    _ => None,
                })
                .collect();
            let mut row_y = labels
                .iter()
                .map(|(_, y)| y.round() as i32)
                .collect::<Vec<_>>();
            row_y.sort_unstable();
            row_y.dedup();
            let wanted = if height == 140.0 {
                1
            } else if height == 350.0 {
                3
            } else {
                6
            };
            assert_eq!(row_y.len(), wanted, "height {height}");
            assert!(
                labels
                    .iter()
                    .all(|(n, y)| (1..=452).contains(n) && *y < height)
            );
            let ids = labels
                .iter()
                .map(|(n, _)| *n)
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(ids.len(), labels.len());
        }
    }

    #[test]
    fn overview_labels_known_and_numbered_values_without_counting_unknown_bytes_as_clips() {
        let ctx = egui::Context::default();
        let feed = MeterFeed::default();
        feed.install(&ctx);
        let mut report = [96; 320];
        report[..16].fill(0);
        report[0] = 0x73;
        report[4..8].copy_from_slice(&[0x40, 1, 0, 0]);
        report[116] = 20;
        report[192] = 20;
        report[208] = 12;
        report[126] = 87;
        feed.publish_report(&report, Instant::now());
        report[0] = 0x83;
        report[16] = 211;
        report[319] = 255;
        feed.publish_report(&report, Instant::now());
        let before = feed.clips();
        let mut panel = MetersPanel::default();
        assert!(panel.show_unknown);
        let mut render = |events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(1400.0, 1000.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        panel.ui(
                            ui,
                            feed.current(Instant::now()).as_ref(),
                            &feed,
                            true,
                            MeterRouting::default(),
                        )
                    });
                },
            )
        };
        render(vec![]);
        let output = render(vec![]);
        for label in [
            "AuraVerb",
            "Preamps",
            "Preamp mirrors",
            "Mix buses",
            "Mixer Inputs",
            "Unknown meters (449)",
            "87",
        ] {
            assert!(
                output.shapes.iter().any(
                    |s| matches!(&s.shape,egui::epaint::Shape::Text(t) if t.galley.job.text==label)
                ),
                "missing {label}"
            );
        }
        let header = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::epaint::Shape::Text(t) if t.galley.job.text == "Unknown meters (449)" => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap();
        render(vec![egui::Event::PointerMoved(header)]);
        render(vec![egui::Event::PointerButton {
            pos: header,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        }]);
        render(vec![egui::Event::PointerButton {
            pos: header,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }]);
        let hidden = render(vec![]);
        assert!(!hidden.shapes.iter().any(|s|matches!(&s.shape,egui::epaint::Shape::Text(t) if t.galley.job.text=="87" || t.galley.job.text=="73 live")));
        assert!(!panel.show_unknown);
        assert_eq!(feed.clips(), before);
        assert_eq!(feed.current(Instant::now()).unwrap().inputs[0].raw(), 12);
    }
}
