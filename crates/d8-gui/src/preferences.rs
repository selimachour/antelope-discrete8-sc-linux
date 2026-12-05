use eframe::egui;
use std::path::PathBuf;

pub const PREAMP_THRESHOLDS: [u8; 4] = [95, 80, 65, 50];
pub const DEFAULT_PREAMP_THRESHOLD: u8 = 65;
const KEY: &str = "preamp_meter_threshold_dbfs";

pub struct Preferences {
    threshold: u8,
    show_aura_send: bool,
    layout: crate::layout::MixerLayout,
    path: Option<PathBuf>,
    document: serde_json::Value,
    error: Option<String>,
}
impl Default for Preferences {
    fn default() -> Self {
        #[cfg(not(test))]
        let path = std::env::var_os("XDG_STATE_HOME")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/state")))
            .map(|p| p.join("d8control/preferences.json"));
        #[cfg(test)]
        let path = None;
        Self::load(path)
    }
}
impl Preferences {
    fn load(path: Option<PathBuf>) -> Self {
        let mut result = Self {
            threshold: DEFAULT_PREAMP_THRESHOLD,
            show_aura_send: false,
            layout: crate::layout::MixerLayout::default(),
            path,
            document: serde_json::json!({"version":1}),
            error: None,
        };
        if let Some(path) = &result.path {
            match std::fs::read(path) {
                Ok(bytes) => match serde_json::from_slice::<serde_json::Value>(&bytes) {
                    Ok(document) if document.is_object() => {
                        if let Some(db) = document[KEY].as_i64() {
                            if let Some(raw) = db.checked_neg().and_then(|v| u8::try_from(v).ok())
                                && PREAMP_THRESHOLDS.contains(&raw)
                            {
                                result.threshold = raw;
                            } else {
                                result.error = Some(
                                    "Invalid saved preamp meter threshold; using −65 dBFS".into(),
                                );
                            }
                        }
                        if let Some(key) = document["mixer_layout"].as_str() {
                            result.layout =
                                crate::layout::MixerLayout::from_key(key).unwrap_or_default();
                        }
                        result.show_aura_send =
                            document["show_auraverb_send"].as_bool().unwrap_or(false);
                        result.document = document;
                    }
                    _ => {
                        result.error =
                            Some("Cannot read saved app preferences; using defaults".into())
                    }
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => result.error = Some(format!("Cannot read app preferences: {e}")),
            }
        }
        result
    }
    fn select(&mut self, raw: u8) {
        if !PREAMP_THRESHOLDS.contains(&raw) {
            return;
        }
        self.threshold = raw;
        self.document[KEY] = serde_json::json!(-i16::from(raw));
        self.save();
    }
    fn save(&mut self) {
        self.document["show_auraverb_send"] = serde_json::json!(self.show_aura_send);
        self.document["mixer_layout"] = serde_json::json!(self.layout.key());
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let path = self
                .path
                .as_ref()
                .ok_or("No user state directory available to save preferences")?;
            std::fs::create_dir_all(path.parent().ok_or("Invalid preferences path")?)?;
            let temporary = path.with_file_name(format!(".preferences-{}.tmp", std::process::id()));
            let saved = (|| -> std::io::Result<()> {
                std::fs::write(&temporary, serde_json::to_vec_pretty(&self.document)?)?;
                std::fs::rename(&temporary, path)
            })();
            if saved.is_err() {
                let _ = std::fs::remove_file(&temporary);
            }
            saved?;
            Ok(())
        })();
        self.error = result
            .err()
            .map(|e| format!("Could not save app preferences: {e}"));
    }
    pub fn install(&self, context: &egui::Context) {
        self.layout.install(context);
        context.data_mut(|data| {
            data.insert_temp(egui::Id::new("show-auraverb-send"), self.show_aura_send)
        });
        context.data_mut(|data| {
            data.insert_temp(egui::Id::new("preamp-meter-threshold"), self.threshold)
        });
    }
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let before = self.threshold;
        ui.horizontal(|ui| {
            ui.label("Preamp meter threshold");
            egui::ComboBox::from_id_salt("preamp-meter-threshold")
                .width(90.0).selected_text(format!("−{} dBFS",self.threshold)).show_ui(ui, |ui| {
                    for value in PREAMP_THRESHOLDS { ui.selectable_value(&mut self.threshold,value,format!("−{value} dBFS")); }
                }).response.on_hover_text("Hide preamp readings below this level. Display only; gain and audio are unchanged. Saved between sessions.");
        });
        if before != self.threshold {
            self.select(self.threshold);
            self.install(ui.ctx());
            ui.ctx().request_repaint();
        }
        let before_layout = self.layout;
        ui.horizontal(|ui| {
            ui.label("Mixer layout");
            egui::ComboBox::from_id_salt("mixer-layout")
                .width(120.0)
                .selected_text(self.layout.name())
                .show_ui(ui, |ui| {
                    for layout in crate::layout::MixerLayout::ALL {
                        ui.selectable_value(&mut self.layout, layout, layout.name());
                    }
                });
        });
        if before_layout != self.layout {
            self.save();
            self.install(ui.ctx());
            ui.ctx().request_repaint();
        }
        if ui
            .checkbox(&mut self.show_aura_send, "Show AuraVerb send")
            .on_hover_text("Show the shared AuraVerb send above PAN in every mix window")
            .changed()
        {
            self.save();
            self.install(ui.ctx());
            ui.ctx().request_repaint();
        }
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
    }
}

/// Display preference only; no USB write is made when it changes.
pub fn show_aura_send(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(egui::Id::new("show-auraverb-send")))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn threshold_persists_across_instances_preserves_other_fields_and_rejects_invalid_saved_values()
    {
        let dir = std::env::temp_dir().join(format!("d8-threshold-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("preferences.json");
        let mut prefs = Preferences::load(Some(path.clone()));
        assert_eq!(prefs.threshold, 65);
        assert!(!path.exists());
        prefs.document["unrelated"] = serde_json::json!(123);
        for raw in PREAMP_THRESHOLDS {
            prefs.select(raw);
            assert!(prefs.error.is_none());
            let restored = Preferences::load(Some(path.clone()));
            assert_eq!(restored.threshold, raw);
            assert_eq!(restored.document["unrelated"], 123);
        }
        prefs.show_aura_send = true;
        for layout in crate::layout::MixerLayout::ALL {
            prefs.layout = layout;
            prefs.save();
            assert!(prefs.error.is_none());
            let restored = Preferences::load(Some(path.clone()));
            assert_eq!(restored.layout, layout);
            assert!(restored.show_aura_send);
            let context = egui::Context::default();
            restored.install(&context);
            assert!(show_aura_send(&context));
            assert_eq!(restored.threshold, 50);
            assert_eq!(restored.document["unrelated"], 123);
        }
        std::fs::write(&path, r#"{"preamp_meter_threshold_dbfs": -96}"#).unwrap();
        assert_eq!(Preferences::load(Some(path.clone())).threshold, 65);
        std::fs::write(
            &path,
            r#"{"preamp_meter_threshold_dbfs": -9223372036854775808}"#,
        )
        .unwrap();
        assert_eq!(Preferences::load(Some(path.clone())).threshold, 65);
        std::fs::write(&path, "bad json").unwrap();
        let invalid = Preferences::load(Some(path.clone()));
        assert_eq!(invalid.threshold, 65);
        assert!(invalid.error.is_some());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "bad json");
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn save_failure_is_visible_without_changing_the_file() {
        let path = std::env::temp_dir().join(format!("d8-threshold-block-{}", std::process::id()));
        std::fs::write(&path, "sentinel").unwrap();
        let mut prefs = Preferences::load(Some(path.join("preferences.json")));
        prefs.select(80);
        assert_eq!(prefs.threshold, 80);
        assert!(prefs.error.is_some());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "sentinel");
        std::fs::remove_file(path).unwrap();
    }
}
