//! Was die App sich zwischen zwei Starts merkt (~/.config/ae5-studio/settings.json).

use crate::audio::listen::ListenSettings;
use crate::audio::soft_eq::SoftEq;
use crate::hal::models::{RgbZoneConfig, SavedControl};
use crate::programs::{BeforeProgram, ProgramRule};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

/// Einstellungen von vor dem Scout Mode, damit Ausschalten sie zurueckbringt.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ScoutMemory {
    pub sbx_enabled: bool,
    pub smart_vol_on: bool,
    pub smart_vol: i64,
    pub smart_vol_mode: usize,
    pub eq_enabled: bool,
    pub eq_bands_db: [f32; 10],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredRgb {
    pub master_enabled: bool,
    pub internal: RgbZoneConfig,
    pub external: RgbZoneConfig,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub scout: Option<ScoutMemory>,
    /// Kopfhoererweg offen halten, auch wenn PipeWire "Front" stummschaltet
    pub keep_front_open: bool,
    /// Nicht hinter dem DSP messen, damit andere Programme "What U Hear" aufnehmen koennen
    pub dsp_meter_off: bool,
    pub rgb: Option<StoredRgb>,
    pub soft_eq: SoftEq,
    /// Beim allerersten Start wurde alles ausser dem EQ ausgeschaltet
    pub only_eq_done: bool,
    /// Letzter Reglerstand, solange die Karte gesund war
    pub last_good: Vec<SavedControl>,
    /// Programme mit eigenem Profil
    pub programs: Vec<ProgramRule>,
    pub before_program: Option<BeforeProgram>,
    pub listen: ListenSettings,
    /// Eingang der Karte, bevor das Kabel ihn auf Line gestellt hat
    pub input_before: Option<usize>,
}

pub struct SettingsStore {
    path: PathBuf,
    data: Mutex<Settings>,
}

impl SettingsStore {
    pub fn open() -> Self {
        let base = dirs::config_dir().unwrap_or_else(std::env::temp_dir);
        Self::at(base.join("ae5-studio").join("settings.json"))
    }

    pub fn at(path: PathBuf) -> Self {
        let data = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Self { path, data: Mutex::new(data) }
    }

    pub fn get(&self) -> Settings {
        self.data.lock().unwrap().clone()
    }

    pub fn update(&self, f: impl FnOnce(&mut Settings)) {
        let mut d = self.data.lock().unwrap();
        f(&mut d);
        if let Err(e) = self.write(&d) {
            log::warn!("Einstellungen nicht gespeichert: {e}");
        }
    }

    // Erst daneben schreiben, dann umbenennen: ein Absturz hinterlaesst nie eine halbe Datei.
    fn write(&self, d: &Settings) -> anyhow::Result<()> {
        if let Some(p) = self.path.parent() {
            fs::create_dir_all(p)?;
        }
        let tmp = self.path.with_extension("json.neu");
        fs::write(&tmp, serde_json::to_string_pretty(d)?)?;
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_restart_and_unknown_fields() {
        let dir = std::env::temp_dir().join(format!("ae5-settings-{}", std::process::id()));
        let path = dir.join("settings.json");
        SettingsStore::at(path.clone()).update(|s| s.keep_front_open = true);
        assert!(SettingsStore::at(path.clone()).get().keep_front_open);
        fs::write(&path, r#"{"keep_front_open":true,"neu":1}"#).unwrap();
        assert!(SettingsStore::at(path).get().keep_front_open);
        fs::remove_dir_all(dir).unwrap();
    }
}
