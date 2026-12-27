//! Programme, die gerade Ton ausgeben: eigene Lautstaerke und auf Wunsch ein eigenes Profil.

use crate::audio::pipewire::tool;
use crate::hal::models::{Ae5FullState, UserProfile};
use crate::{profiles, put_profile, AppState};
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// So oft muss ein Programm in der Dreisekundenschleife fehlen, bis es als beendet gilt.
/// Zwischen zwei Liedern verschwindet der Ton kurz.
const GONE_AFTER: u32 = 3;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Program {
    /// So heisst es in PipeWire
    pub app: String,
    /// So steht es in der Oberflaeche
    pub name: String,
    /// 100 = unveraendert. Mehrere Toene eines Programms: der lauteste
    pub volume: u32,
    pub muted: bool,
    /// false = nur gemerkt, spielt gerade nichts
    pub playing: bool,
    pub profile: Option<String>,
    /// Sein Profil ist gerade eingestellt.
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProgramRule {
    pub app: String,
    /// Kennung des Profils
    pub profile: String,
}

/// Was vor dem Profil eines Programms eingestellt war. Steht in den Einstellungen, damit es auch
/// zurueckkommt, wenn die App dazwischen zu war.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeforeProgram {
    pub app: String,
    pub before: UserProfile,
    /// Klang direkt nach dem Umschalten. Stimmt er nicht mehr, hat jemand selbst etwas verstellt.
    pub sound: String,
}

struct Stream {
    index: u64,
    app: String,
    volume: u32,
    muted: bool,
}

fn parse_streams(raw: &str) -> Vec<Stream> {
    let list: Vec<Value> = serde_json::from_str(raw).unwrap_or_default();
    list.iter()
        .filter_map(|s| {
            let app = s["properties"]["application.name"].as_str()?.trim();
            // Testtoene dieser App und die Ausgabe von EasyEffects sind keine Programme.
            if app.is_empty() || app == "AE5 Studio" || app.to_lowercase().starts_with("easyeffects") {
                return None;
            }
            let volume = s["volume"].as_object()?.values().filter_map(|v| v["value"].as_u64()).max()?;
            Some(Stream {
                index: s["index"].as_u64()?,
                app: app.into(),
                volume: (volume * 100 + 32768).checked_div(65536)? as u32,
                muted: s["mute"].as_bool()?,
            })
        })
        .collect()
}

fn streams() -> Vec<Stream> {
    let out = tool("pactl").args(["--format=json", "list", "sink-inputs"]).output();
    out.map(|o| parse_streams(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default()
}

fn label(app: &str) -> String {
    app.strip_suffix(".exe").or_else(|| app.strip_suffix(".EXE")).unwrap_or(app).into()
}

fn group(streams: &[Stream], rules: &[ProgramRule], active: Option<&str>) -> Vec<Program> {
    let mut all: Vec<Program> = Vec::new();
    for s in streams {
        if let Some(p) = all.iter_mut().find(|p| p.app == s.app) {
            p.volume = p.volume.max(s.volume);
            p.muted &= s.muted;
        } else {
            all.push(Program { app: s.app.clone(), name: label(&s.app), volume: s.volume, muted: s.muted, playing: true, profile: None, active: false });
        }
    }
    for r in rules {
        if !all.iter().any(|p| p.app == r.app) {
            all.push(Program { app: r.app.clone(), name: label(&r.app), volume: 100, muted: false, playing: false, profile: None, active: false });
        }
    }
    for p in &mut all {
        p.profile = rules.iter().find(|r| r.app == p.app).map(|r| r.profile.clone());
        p.active = active == Some(p.app.as_str());
    }
    all.sort_by_key(|p| (!p.playing, p.name.to_lowercase()));
    all
}

pub fn list(state: &AppState) -> Vec<Program> {
    let s = state.settings.get();
    group(&streams(), &s.programs, s.before_program.as_ref().map(|b| b.app.as_str()))
}

fn each(app: &str, args: impl Fn(&str) -> Vec<String>) -> Result<()> {
    for s in streams().iter().filter(|s| s.app == app) {
        let out = tool("pactl").args(args(&s.index.to_string())).output()?;
        // Endet der Ton genau jetzt, ist das kein Fehler.
        let err = String::from_utf8_lossy(&out.stderr);
        if !out.status.success() && !err.contains("No such entity") {
            return Err(anyhow!("{} lässt sich nicht verstellen. {}", label(app), err.trim()));
        }
    }
    Ok(())
}

pub fn set_volume(app: &str, percent: u32) -> Result<()> {
    each(app, |i| vec!["set-sink-input-volume".into(), i.into(), format!("{}%", percent.min(100))])
}

pub fn set_mute(app: &str, muted: bool) -> Result<()> {
    each(app, |i| vec!["set-sink-input-mute".into(), i.into(), (muted as u8).to_string()])
}

/// Alles, was ein Profil einstellt, als Text zum Vergleichen
fn sound_of(s: &Ae5FullState) -> String {
    serde_json::to_string(&(&s.sbx, &s.eq, &s.soft_eq)).unwrap_or_default()
}

fn remember(s: &Ae5FullState) -> UserProfile {
    UserProfile {
        id: "vorher".into(),
        name: "Vorher".into(),
        category: "custom".into(),
        builtin: false,
        sbx_enabled: s.sbx.enabled,
        surround_on: s.sbx.surround_on,
        surround: s.sbx.surround,
        crystalizer_on: s.sbx.crystalizer_on,
        crystalizer: s.sbx.crystalizer,
        bass_on: s.sbx.bass_on,
        bass: s.sbx.bass,
        smart_vol_on: s.sbx.smart_vol_on,
        smart_vol: s.sbx.smart_vol,
        smart_vol_mode: s.sbx.smart_vol_mode,
        dialog_plus_on: s.sbx.dialog_plus_on,
        dialog_plus: s.sbx.dialog_plus,
        scout_mode: false,
        eq_enabled: s.eq.enabled,
        eq_bands_db: s.eq.bands_db,
        dac_filter: Some(s.output.dac_filter),
        direct_mode: s.capabilities.direct_mode.then_some(s.output.direct_mode),
        soft_eq: Some(s.soft_eq.clone()),
    }
}

/// Was ist zu tun? `gone` zaehlt, wie oft das aktive Programm schon gefehlt hat.
#[derive(Debug, PartialEq)]
enum Step {
    Nothing,
    Start(ProgramRule),
    End,
}

fn next_step(playing: &[String], rules: &[ProgramRule], active: Option<&str>, gone: &mut u32) -> Step {
    if let Some(app) = active {
        *gone = if playing.iter().any(|p| p == app) { 0 } else { *gone + 1 };
        // Wer die Regel loescht, will auch das Profil los sein.
        let kept = rules.iter().any(|r| r.app == app);
        return if *gone >= GONE_AFTER || !kept { Step::End } else { Step::Nothing };
    }
    *gone = 0;
    rules.iter().find(|r| playing.contains(&r.app)).cloned().map_or(Step::Nothing, Step::Start)
}

/// Alle drei Sekunden: laeuft ein Programm mit eigenem Profil an oder ist es zu Ende?
/// true = es wurde umgeschaltet
pub fn follow(state: &AppState, gone: &mut u32) -> bool {
    let set = state.settings.get();
    if set.programs.is_empty() && set.before_program.is_none() {
        return false;
    }
    let playing: Vec<String> = streams().into_iter().map(|s| s.app).collect();
    match next_step(&playing, &set.programs, set.before_program.as_ref().map(|b| b.app.as_str()), gone) {
        Step::Nothing => return false,
        Step::Start(rule) => {
            let Some(profile) = profiles::load_all_profiles().into_iter().find(|p| p.id == rule.profile) else {
                return false;
            };
            let before = remember(&state.build_fast_state());
            if let Err(e) = put_profile(state.core(), profile) {
                log::warn!("Profil für {}: {e}", rule.app);
                return false;
            }
            let sound = sound_of(&state.build_fast_state());
            state.settings.update(|s| s.before_program = Some(BeforeProgram { app: rule.app, before, sound }));
        }
        Step::End => {
            let Some(b) = set.before_program else { return false };
            *gone = 0;
            state.settings.update(|s| s.before_program = None);
            if sound_of(&state.build_fast_state()) == b.sound {
                if let Err(e) = put_profile(state.core(), b.before) {
                    log::warn!("Einstellungen nach {}: {e}", b.app);
                }
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const RAW: &str = r#"[
      {"index":1,"mute":false,"volume":{"front-left":{"value":65536},"front-right":{"value":32768}},"properties":{"application.name":"VRChat.exe"}},
      {"index":2,"mute":true,"volume":{"mono":{"value":32768}},"properties":{"application.name":"Discord"}},
      {"index":3,"mute":false,"volume":{"mono":{"value":51313}},"properties":{"application.name":"Discord"}},
      {"index":4,"mute":false,"volume":{"mono":{"value":65536}},"properties":{"application.name":"AE5 Studio"}},
      {"index":5,"mute":false,"volume":{"mono":{"value":65536}},"properties":{"media.name":"ohne Namen"}}]"#;

    fn rule(app: &str) -> ProgramRule {
        ProgramRule { app: app.into(), profile: "p".into() }
    }

    #[test]
    fn one_line_per_program() {
        let all = group(&parse_streams(RAW), &[rule("Spiel"), rule("VRChat.exe")], Some("VRChat.exe"));
        let short: Vec<_> = all.iter().map(|p| (p.name.as_str(), p.volume, p.muted, p.playing, p.active)).collect();
        assert_eq!(short, [("Discord", 78, false, true, false), ("VRChat", 100, false, true, true), ("Spiel", 100, false, false, false)]);
        assert_eq!(all[1].profile.as_deref(), Some("p"));
        assert!(parse_streams("kein json").is_empty());
    }

    #[test]
    fn profile_comes_with_the_program_and_goes_after_a_pause() {
        let rules = [rule("Spiel"), rule("Musik")];
        let on = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let mut gone = 0;
        assert_eq!(next_step(&on(&["Discord"]), &rules, None, &mut gone), Step::Nothing);
        assert_eq!(next_step(&on(&["Musik", "Spiel"]), &rules, None, &mut gone), Step::Start(rule("Spiel")));
        assert_eq!(next_step(&[], &rules, Some("Musik"), &mut gone), Step::Nothing);
        assert_eq!(next_step(&on(&["Musik"]), &rules, Some("Musik"), &mut gone), Step::Nothing);
        for _ in 1..GONE_AFTER {
            assert_eq!(next_step(&[], &rules, Some("Musik"), &mut gone), Step::Nothing);
        }
        assert_eq!(next_step(&[], &rules, Some("Musik"), &mut gone), Step::End);
        assert_eq!(next_step(&on(&["Alt"]), &rules, Some("Alt"), &mut 0), Step::End);
    }
}
