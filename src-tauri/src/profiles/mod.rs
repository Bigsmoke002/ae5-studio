use crate::hal::models::UserProfile;
use anyhow::Result;
use std::fs;
use std::path::PathBuf;

fn config_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("ae5-studio").join("profiles.json")
}

pub fn builtin_profiles() -> Vec<UserProfile> {
    vec![
        UserProfile {
            id: "builtin-studio-ref".into(),
            name: "Unverändert".into(),
            category: "studio".into(),
            builtin: true,
            sbx_enabled: false,
            surround_on: false,
            surround: 0,
            crystalizer_on: false,
            crystalizer: 0,
            bass_on: false,
            bass: 0,
            smart_vol_on: false,
            smart_vol: 0,
            smart_vol_mode: 0,
            dialog_plus_on: false,
            dialog_plus: 0,
            scout_mode: false,
            eq_enabled: false,
            eq_bands_db: [0.0; 10],
            dac_filter: Some(1),
            direct_mode: Some(true),
            soft_eq: None,
        },
        UserProfile {
            id: "builtin-music-warmth".into(),
            name: "Warm".into(),
            category: "music".into(),
            builtin: true,
            sbx_enabled: true,
            surround_on: false,
            surround: 0,
            crystalizer_on: true,
            crystalizer: 35,
            bass_on: true,
            bass: 25,
            smart_vol_on: false,
            smart_vol: 0,
            smart_vol_mode: 0,
            dialog_plus_on: false,
            dialog_plus: 0,
            scout_mode: false,
            eq_enabled: true,
            eq_bands_db: [3.0, 3.0, 2.0, 0.0, -1.0, -1.0, 0.0, 1.0, 2.0, 2.0],
            dac_filter: Some(0),
            direct_mode: Some(false),
            soft_eq: None,
        },
        UserProfile {
            id: "builtin-fps-tactical".into(),
            name: "Schritte hören".into(),
            category: "gaming".into(),
            builtin: true,
            sbx_enabled: true,
            surround_on: true,
            surround: 67,
            crystalizer_on: true,
            crystalizer: 55,
            bass_on: false,
            bass: 0,
            smart_vol_on: true,
            smart_vol: 45,
            smart_vol_mode: 0,
            dialog_plus_on: true,
            dialog_plus: 30,
            scout_mode: false,
            eq_enabled: true,
            eq_bands_db: [-4.0, -3.0, -2.0, 0.0, 1.0, 3.0, 5.0, 6.0, 4.0, 2.0],
            dac_filter: Some(2),
            direct_mode: Some(false),
            soft_eq: None,
        },
        UserProfile {
            id: "builtin-cinema-51".into(),
            name: "Kino".into(),
            category: "cinema".into(),
            builtin: true,
            sbx_enabled: true,
            surround_on: true,
            surround: 78,
            crystalizer_on: true,
            crystalizer: 50,
            bass_on: true,
            bass: 45,
            smart_vol_on: true,
            smart_vol: 55,
            smart_vol_mode: 0,
            dialog_plus_on: true,
            dialog_plus: 50,
            scout_mode: false,
            eq_enabled: true,
            eq_bands_db: [4.0, 3.0, 1.0, 0.0, 0.0, 1.0, 2.0, 2.0, 1.0, 0.0],
            dac_filter: Some(1),
            direct_mode: Some(false),
            soft_eq: None,
        },
        UserProfile {
            id: "builtin-night-mode".into(),
            name: "Nachts".into(),
            category: "cinema".into(),
            builtin: true,
            sbx_enabled: true,
            surround_on: true,
            surround: 40,
            crystalizer_on: false,
            crystalizer: 0,
            bass_on: false,
            bass: 0,
            smart_vol_on: true,
            smart_vol: 80,
            smart_vol_mode: 2, // Night
            dialog_plus_on: true,
            dialog_plus: 60,
            scout_mode: false,
            eq_enabled: true,
            eq_bands_db: [-4.0, -3.0, -1.0, 0.0, 1.0, 2.0, 3.0, 2.0, 0.0, -1.0],
            dac_filter: Some(1),
            direct_mode: Some(false),
            soft_eq: None,
        },
        UserProfile {
            id: "builtin-dt990-tame".into(),
            name: "Beyerdynamic, Höhen gezähmt".into(),
            category: "studio".into(),
            builtin: true,
            sbx_enabled: true,
            surround_on: false,
            surround: 0,
            crystalizer_on: false,
            crystalizer: 0,
            bass_on: false,
            bass: 0,
            smart_vol_on: false,
            smart_vol: 0,
            smart_vol_mode: 0,
            dialog_plus_on: false,
            dialog_plus: 0,
            scout_mode: false,
            eq_enabled: true,
            eq_bands_db: [3.0, 2.0, 0.0, -2.0, -1.0, 0.0, 1.0, -1.0, -5.0, -2.0],
            dac_filter: Some(1),
            direct_mode: Some(false),
            soft_eq: None,
        },
        // Aus Messungen berechnet (AutoEq-Verfahren, Ziel Harman), auf ganze dB gerundet und so
        // weit gesenkt, dass kein Band ueber 0 dB liegt: neutraler, ohne lauter zu werden.
        eq_only("builtin-dt700prox", "DT 700 PRO X, neutraler", [-3.0, -2.0, -8.0, 0.0, -4.0, -5.0, -5.0, -1.0, -4.0, -6.0]),
        eq_only("builtin-supermix5", "SuperMix 5, neutraler", [0.0, -1.0, -2.0, -3.0, -3.0, -2.0, -1.0, 0.0, 0.0, -4.0]),
    ]
}

fn eq_only(id: &str, name: &str, bands: [f32; 10]) -> UserProfile {
    UserProfile {
        id: id.into(),
        name: name.into(),
        category: "headphone".into(),
        builtin: true,
        sbx_enabled: true,
        surround_on: false,
        surround: 0,
        crystalizer_on: false,
        crystalizer: 0,
        bass_on: false,
        bass: 0,
        smart_vol_on: false,
        smart_vol: 0,
        smart_vol_mode: 0,
        dialog_plus_on: false,
        dialog_plus: 0,
        scout_mode: false,
        eq_enabled: true,
        eq_bands_db: bands,
        dac_filter: None,
        direct_mode: Some(false),
        soft_eq: None,
    }
}

pub fn load_all_profiles() -> Vec<UserProfile> {
    let mut all = builtin_profiles();
    let path = config_path();
    if let Ok(raw) = fs::read_to_string(path) {
        if let Ok(custom) = serde_json::from_str::<Vec<UserProfile>>(&raw) {
            all.extend(custom);
        }
    }
    all
}

pub fn save_custom_profile(mut profile: UserProfile) -> Result<Vec<UserProfile>> {
    profile.builtin = false;
    let path = config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut custom: Vec<UserProfile> = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    if let Some(existing) = custom.iter_mut().find(|p| p.id == profile.id) {
        *existing = profile;
    } else {
        custom.push(profile);
    }
    fs::write(&path, serde_json::to_string_pretty(&custom)?)?;
    Ok(load_all_profiles())
}

pub fn delete_custom_profile(id: &str) -> Result<Vec<UserProfile>> {
    let path = config_path();
    let mut custom: Vec<UserProfile> = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    custom.retain(|p| p.id != id);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, serde_json::to_string_pretty(&custom)?)?;
    Ok(load_all_profiles())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_profiles_are_unique_and_in_range() {
        let all = builtin_profiles();
        for (i, p) in all.iter().enumerate() {
            assert!(all[i + 1..].iter().all(|q| q.id != p.id && q.name != p.name), "{}", p.name);
            assert!(p.eq_bands_db.iter().all(|b| b.abs() <= 24.0 && b.fract() == 0.0 || !p.eq_enabled));
        }
    }
}
