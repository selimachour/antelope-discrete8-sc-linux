use d8_engine::{Command, CommandKind, Mix, Report};
use eframe::egui::{self, Color32, RichText};
use std::{
    fmt::Write as _,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Written,
    Preview,
    Failed(String),
}

pub struct Entry {
    pub command: Command,
    pub report: Report,
    pub time: SystemTime,
    pub elapsed: Duration,
    pub target: String,
    pub outcome: Outcome,
}

impl Entry {
    fn status(&self) -> &str {
        match self.outcome {
            Outcome::Written => "WRITTEN",
            Outcome::Preview => "PREVIEW",
            Outcome::Failed(_) => "FAILED",
        }
    }

    fn row(&self, index: usize) -> String {
        format!(
            "#{:05}  +{:.3}s  {}  OUT 01  {} B  {}",
            index + 1,
            self.elapsed.as_secs_f64(),
            self.status(),
            self.report.len(),
            self.command
        )
    }

    fn text(&self, index: usize) -> String {
        let mut text = self.row(index);
        let timestamp = self.time.duration_since(UNIX_EPOCH).unwrap_or_default();
        let _ = write!(
            text,
            "\nUnix time: {}.{:03} s\nTarget: {}\n",
            timestamp.as_secs(),
            timestamp.subsec_millis(),
            self.target
        );
        if let Outcome::Failed(error) = &self.outcome {
            let _ = writeln!(text, "Error: {error}");
        }
        for (offset, bytes) in self.report.chunks(16).enumerate() {
            let _ = write!(text, "{:04x}: ", offset * 16);
            for byte in bytes {
                let _ = write!(text, "{byte:02x} ");
            }
            text.push('\n');
        }
        text
    }
}

/// Retains user/startup attempts and one latest background query per mix.
pub struct LogPanel {
    entries: Vec<Entry>,
    polls: [Option<Entry>; 4],
    poll_counts: [u64; 4],
    selected: Option<usize>,
    follow: bool,
}

impl Default for LogPanel {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            polls: [None, None, None, None],
            poll_counts: [0; 4],
            selected: None,
            follow: true,
        }
    }
}

impl LogPanel {
    pub fn push_poll(&mut self, entry: Entry) {
        if let CommandKind::Query(query) = entry.command.kind()
            && let Some(mix) = Mix::ALL
                .into_iter()
                .find(|mix| query == d8_engine::Query::mixer(*mix))
        {
            self.poll_counts[mix.index()] += 1;
            self.polls[mix.index()] = Some(entry);
        }
    }

    pub fn push(&mut self, entry: Entry) {
        if self.entries.is_empty() || self.follow {
            self.selected = Some(self.entries.len());
        }
        self.entries.push(entry);
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(format!("{} reports", self.entries.len())).on_hover_text("User, startup and Refresh reports retained until the app closes. Edit-triggered mixer reads have separate bounded history. Preview reports never reach USB. Written means accepted by the OS; control state is read separately from device reports.");
            ui.checkbox(&mut self.follow, "Follow");
            if ui.add_enabled(self.selected.is_some(), egui::Button::new("Copy report")).clicked() {
                let index = self.selected.expect("selected report");
                ui.ctx().copy_text(self.entries[index].text(index));
            }
            if ui.add_enabled(!self.entries.is_empty(), egui::Button::new("Copy all")).clicked() {
                ui.ctx().copy_text(self.entries.iter().enumerate().map(|(index, entry)| entry.text(index)).collect::<Vec<_>>().join("\n"));
            }
        });
        ui.collapsing(
            format!(
                "Mixer readback · {} total",
                self.poll_counts.iter().sum::<u64>()
            ),
            |ui| {
                ui.weak(
                    "Latest exact query per mix and total attempts; background history is bounded.",
                );
                for mix in Mix::ALL {
                    let index = mix.index();
                    if let Some(entry) = &self.polls[index] {
                        ui.horizontal(|ui| {
                            ui.label(format!(
                                "{} · {} attempts · {}",
                                mix.name(),
                                self.poll_counts[index],
                                entry.status()
                            ));
                            if ui.small_button("Copy latest").clicked() {
                                ui.ctx().copy_text(entry.text(0));
                            }
                        });
                    }
                }
            },
        );
        let rows_height = (ui.available_height() * 0.35).clamp(80.0, 240.0);
        egui::ScrollArea::both()
            .id_salt("transport-log-rows")
            .max_height(rows_height)
            .min_scrolled_height(rows_height)
            .stick_to_bottom(self.follow)
            .show_rows(ui, 22.0, self.entries.len(), |ui, range| {
                for index in range {
                    let entry = &self.entries[index];
                    let color = match entry.outcome {
                        Outcome::Failed(_) => Color32::LIGHT_RED,
                        Outcome::Preview => Color32::LIGHT_BLUE,
                        Outcome::Written => Color32::LIGHT_GREEN,
                    };
                    if ui
                        .selectable_label(
                            self.selected == Some(index),
                            RichText::new(entry.row(index)).monospace().color(color),
                        )
                        .clicked()
                    {
                        self.selected = Some(index);
                        self.follow = false;
                    }
                }
            });
        ui.separator();
        if let Some(index) = self.selected {
            egui::ScrollArea::both()
                .id_salt("transport-log-report")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(self.entries[index].text(index)).monospace(),
                        )
                        .selectable(true)
                        .extend(),
                    );
                });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use d8_engine::{Channel, Gain};

    #[test]
    fn background_queries_keep_exact_latest_reports_and_counts_without_growing_history() {
        let mut log = LogPanel::default();
        for _ in 0..1000 {
            for mix in Mix::ALL {
                let command = Command::query(d8_engine::Query::mixer(mix));
                log.push_poll(Entry {
                    command,
                    report: command.report(),
                    time: UNIX_EPOCH,
                    elapsed: Duration::ZERO,
                    target: "test".into(),
                    outcome: Outcome::Preview,
                });
            }
        }
        assert!(log.entries.is_empty());
        assert_eq!(log.poll_counts, [1000; 4]);
        for mix in Mix::ALL {
            let entry = log.polls[mix.index()].as_ref().unwrap();
            assert_eq!(
                entry.report,
                Command::query(d8_engine::Query::mixer(mix)).report()
            );
        }
    }
    #[test]
    fn export_keeps_all_320_bytes_including_zeros_and_failed_attempts() {
        let command = Command::gain(Channel::new(1).unwrap(), Gain::new(20).unwrap());
        let entry = Entry {
            command,
            report: command.report(),
            time: UNIX_EPOCH + Duration::from_millis(1234),
            elapsed: Duration::from_millis(42),
            target: "test transport".into(),
            outcome: Outcome::Failed("broken pipe".into()),
        };
        let text = entry.text(0);
        assert!(text.contains("FAILED  OUT 01  320 B"));
        assert!(text.contains("Error: broken pipe"));
        assert!(text.contains("Unix time: 1.234 s"));
        let bytes: Vec<_> = text
            .lines()
            .filter(|line| line.len() > 5 && line.as_bytes()[4] == b':')
            .flat_map(|line| {
                line[6..]
                    .split_whitespace()
                    .map(|byte| u8::from_str_radix(byte, 16).unwrap())
            })
            .collect();
        assert_eq!(bytes, command.report());
        assert!(text.contains("0130: 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00"));
    }
}
