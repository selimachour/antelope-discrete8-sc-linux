use crate::{
    gain_dial::LevelDial,
    meter::{LevelMeter, output_levels},
    pending::PendingCommands,
};
use d8_engine::{Command, CommandKey, Output, OutputLevel, OutputState};
use eframe::egui::{self, Color32, RichText};
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
struct Control {
    level: i16,
    known: bool,
    mute: bool,
    dim: bool,
    observed: Option<OutputState>,
    waits: [Option<Instant>; 3],
}
impl Control {
    fn observe(&mut self, state: OutputState, protected: [bool; 3], now: Instant) {
        self.observed = Some(state);
        let matches = [
            state
                .level
                .is_some_and(|level| i16::from(level.db()) == self.level),
            state.muted == self.mute,
            state.dimmed == self.dim,
        ];
        for index in 0..3 {
            if !protected[index]
                && (matches[index] || self.waits[index].is_none_or(|deadline| now >= deadline))
            {
                match index {
                    0 => {
                        self.known = state.level.is_some();
                        if let Some(level) = state.level {
                            self.level = i16::from(level.db());
                        }
                    }
                    1 => self.mute = state.muted,
                    _ => self.dim = state.dimmed,
                }
                self.waits[index] = None;
            }
        }
    }
}

#[derive(Default)]
pub struct OutputPanel {
    controls: [Control; 4],
    reamp_preview: bool,
}
impl OutputPanel {
    pub fn synchronize(&mut self, states: [OutputState; 4]) {
        for (control, state) in self.controls.iter_mut().zip(states) {
            control.waits = [None; 3];
            control.observe(state, [false; 3], Instant::now());
        }
    }
    pub fn observe(
        &mut self,
        states: [OutputState; 4],
        pending: &PendingCommands,
        in_flight: Option<CommandKey>,
    ) {
        for output in Output::ALL {
            let protected = [
                CommandKey::OutputLevel(output),
                CommandKey::OutputMute(output),
                CommandKey::OutputDim(output),
            ]
            .map(|key| pending.contains(key) || in_flight == Some(key));
            self.controls[output.index()].observe(
                states[output.index()],
                protected,
                Instant::now(),
            );
        }
    }
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        connected: bool,
        preview: bool,
        accent: Color32,
        meters: Option<&d8_engine::MeterSnapshot>,
    ) -> Vec<Command> {
        let mut commands = Vec::new();
        ui.label(RichText::new("MAIN OUTPUTS").small().strong().color(accent));
        for row in [0, 2] {
            ui.columns(2,|columns| {
                for (offset,column) in columns.iter_mut().enumerate() {
                    let output=Output::ALL[row+offset];
                    let control=&mut self.controls[output.index()];
                    column.push_id(output.index(),|ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new(output.name()).strong());
                            ui.horizontal(|ui| {
                                let response=ui.add_enabled(connected && control.known && !(preview && self.reamp_preview && output==Output::Monitor2),LevelDial {
                                    value:&mut control.level,known:control.known,accent,range:OutputLevel::MIN..=OutputLevel::MAX,label:"Main output level",
                                });
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x=2.0;
                                    for side in 0..2 {
                                        let level = output_levels(output, meters)[side];
                                        let label = if output == Output::Monitor1 {
                                            if side == 0 {"Monitor 1 bus · L (master/Dim tap unconfirmed)"} else {"Monitor 1 bus · R (master/Dim tap unconfirmed)"}
                                        } else {"Output stereo meter mapping unconfirmed"};
                                        ui.add(LevelMeter {height:86.0,width:5.0,clip_target:(output == Output::Monitor1).then_some(32+side),level,label});
                                    }
                                });
                                if response.changed() {
                                    control.waits[0]=Some(Instant::now()+Duration::from_secs(1));
                                    commands.push(Command::output_level(output,OutputLevel::new(control.level).expect("bounded output dial")));
                                }
                            });
                            ui.weak(RichText::new(if output == Output::Monitor1 {"Bus L/R"} else {"Meter unavailable"}).size(10.0));
                            ui.add_enabled_ui(connected && control.observed.is_some(),|ui| {
                                ui.horizontal(|ui| {
                                    if ui.add_sized([43.0,24.0],egui::Button::new(RichText::new("Dim").strong().color(if control.dim {Color32::from_rgb(39,24,10)} else {ui.visuals().weak_text_color()}))
                                        .selected(control.dim).fill(if control.dim {Color32::from_rgb(239,141,49)} else {ui.visuals().faint_bg_color.lerp_to_gamma(Color32::from_rgb(216,121,39),0.04)})
                                        .stroke(egui::Stroke::new(if control.dim {1.5_f32} else {1.0_f32},if control.dim {Color32::from_rgb(224,135,49)} else {ui.visuals().weak_text_color().gamma_multiply(0.45)}))).clicked() {
                                        control.dim = !control.dim;control.waits[2]=Some(Instant::now()+Duration::from_secs(1));
                                        commands.push(Command::output_dim(output,control.dim));
                                    }
                                    if ui.add_sized([43.0,24.0],egui::Button::new(RichText::new("Mute").color(if control.mute {Color32::WHITE} else {ui.visuals().text_color()})).selected(control.mute).fill(if control.mute {Color32::from_rgb(210,57,64)} else {ui.visuals().faint_bg_color.lerp_to_gamma(Color32::from_rgb(136,110,113),0.25)})).clicked() {
                                        control.mute = !control.mute;control.waits[1]=Some(Instant::now()+Duration::from_secs(1));
                                        commands.push(Command::output_mute(output,control.mute));
                                    }
                                });
                            });
                            if output==Output::Monitor2 {
                                let mut unavailable=false;
                                ui.add_enabled(connected && preview,egui::Checkbox::new(if preview {&mut self.reamp_preview} else {&mut unavailable},"Reamp"))
                                    .on_hover_text("Preview only · disables this knob. Live Reamp switching requires a decoded USB command.");
                                ui.weak(RichText::new("Preview only").size(10.0));
                            } else {ui.add_space(34.0);}
                        });
                    });
                }
            });
            ui.add_space(8.0);
        }
        commands
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_drafts_survive_queued_and_older_reports_then_reconcile_independently() {
        let now = Instant::now();
        let original = OutputState::from_raw(Output::Monitor1, 60, 0);
        let mut control = Control::default();
        control.observe(original, [false; 3], now);
        control.level = -30;
        control.mute = true;
        control.dim = true;
        control.waits = [Some(now + Duration::from_secs(1)); 3];
        control.observe(original, [true; 3], now + Duration::from_secs(2));
        assert_eq!(
            (control.level, control.mute, control.dim),
            (-30, true, true)
        );
        control.observe(original, [false; 3], now);
        assert_eq!(
            (control.level, control.mute, control.dim),
            (-30, true, true)
        );
        let changed = OutputState::from_raw(Output::Monitor1, 30, Output::Monitor1.dim_mask());
        control.observe(changed, [false; 3], now);
        assert_eq!(
            control.waits,
            [None, Some(now + Duration::from_secs(1)), None]
        );
        control.observe(changed, [false; 3], now + Duration::from_secs(2));
        assert!(!control.mute);
        assert_eq!(control.level, -30);
        assert!(control.dim);
    }

    #[test]
    fn output_rendering_and_preview_reamp_never_queue_default_values() {
        let context = egui::Context::default();
        let mut panel = OutputPanel::default();
        panel.synchronize(Output::ALL.map(|output| OutputState::from_raw(output, 60, 0)));
        for preview in [true, false] {
            panel.reamp_preview = true;
            for connected in [false, true] {
                let _ = context.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(232.0, 500.0),
                        )),
                        ..Default::default()
                    },
                    |context| {
                        egui::CentralPanel::default().show(context, |ui| {
                            assert!(
                                panel
                                    .ui(ui, connected, preview, Color32::YELLOW, None)
                                    .is_empty()
                            );
                        });
                    },
                );
            }
        }
    }
}
