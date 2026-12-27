//! Befehle ohne Fenster, gedacht fuer Tastenkuerzel: `ae5-studio --lauter`. Laeuft die App schon,
//! erledigt sie es selbst, sonst macht es dieser Aufruf und beendet sich wieder.

use crate::audio::soft_eq::{ApplySoftEq, SoftEq};
use crate::hal::alsa_backend::AlsaHal;
use crate::settings::SettingsStore;
use crate::{profiles, put_profile, Core, HEADPHONES};
use anyhow::{anyhow, Result};
use std::sync::Mutex;
use zbus::blocking::{Connection, Proxy};

/// Ein Druck auf "lauter" oder "leiser", in dB
const STEP: i64 = 2;
const BUS: &str = "org.ae5studio.console.SingleInstance";
const BUS_PATH: &str = "/org/ae5studio/console/SingleInstance";

pub const HELP: &str = "\
ae5-studio                    Fenster öffnen
ae5-studio --lauter           2 dB lauter
ae5-studio --leiser           2 dB leiser
ae5-studio --stumm            Ton aus und wieder an
ae5-studio --eq               EQ aus und wieder an
ae5-studio --kopfhoerer       auf den Kopfhörer umschalten
ae5-studio --lautsprecher     auf die Lautsprecher umschalten
ae5-studio --mithoeren        sich selbst hören, an und wieder aus
ae5-studio --profil NAME      ein gespeichertes Profil einstellen
ae5-studio --profile          alle Profile auflisten";

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Volume(i64),
    Mute,
    Eq,
    Output(u32),
    Listen,
    Profile(String),
}

impl Action {
    /// None = kein Befehl, also das Fenster zeigen
    pub fn parse(args: &[String]) -> Option<Result<Self, String>> {
        let first = args.first()?;
        Some(Ok(match first.as_str() {
            "--lauter" => Self::Volume(STEP),
            "--leiser" => Self::Volume(-STEP),
            "--stumm" => Self::Mute,
            "--eq" => Self::Eq,
            "--kopfhoerer" | "--kopfhörer" => Self::Output(HEADPHONES as u32),
            "--lautsprecher" => Self::Output(0),
            "--mithoeren" | "--mithören" => Self::Listen,
            "--profil" => match args[1..].join(" ").trim() {
                "" => return Some(Err("Nach --profil fehlt der Name.".into())),
                name => Self::Profile(name.into()),
            },
            f if f.starts_with('-') => return Some(Err(format!("{f} kenne ich nicht.\n\n{HELP}"))),
            _ => return None,
        }))
    }

    /// Fuehrt den Befehl aus und sagt in wenigen Worten, was jetzt gilt.
    pub fn run(&self, core: Core) -> Result<(&'static str, String)> {
        let read = || core.hal.lock().unwrap().read_hardware_state(true, false, false, false);
        match self {
            Self::Volume(by) => {
                let out = read().4;
                let to = (out.master_volume + by).clamp(0, out.master_max);
                core.hal.lock().unwrap().write_int(&["Master Playback Volume"], &[to])?;
                Ok(("audio-volume-high", format!("AE-5: {:.0} dB", read().4.master_db).replace('-', "−")))
            }
            // Das Mithoeren endet mit dem Programm, das es gestartet hat.
            Self::Listen => Err(anyhow!("Zum Mithören muss AE5 Studio offen sein.")),
            Self::Mute => {
                let quiet = read().4.master_muted;
                core.hal.lock().unwrap().write_bool(&["Master Playback Switch"], quiet)?;
                Ok(if quiet { ("audio-volume-high", "AE-5: Ton an".into()) } else { ("audio-volume-muted", "AE-5: stumm".into()) })
            }
            Self::Eq => {
                let soft = core.settings.get().soft_eq;
                let on = if soft.thirds {
                    let on = !soft.bands_on;
                    use_soft_eq(core, SoftEq { bands_on: on, ..soft })?;
                    on
                } else {
                    let on = !read().3.enabled;
                    core.hal.lock().unwrap().write_bool(&["FX: Equalizer Playback Switch", "EQ Switch"], on)?;
                    on
                };
                Ok(("view-media-equalizer", format!("EQ {}", if on { "an" } else { "aus" })))
            }
            Self::Output(i) => {
                core.hal.lock().unwrap().write_enum(&["Output Select", "Head Unit Output"], *i)?;
                Ok(if *i as usize == HEADPHONES { ("audio-headphones", "Kopfhörer".into()) } else { ("audio-speakers", "Lautsprecher".into()) })
            }
            Self::Profile(name) => {
                let all = profiles::load_all_profiles();
                let wanted = name.to_lowercase();
                let p = all.iter().find(|p| p.name.to_lowercase() == wanted).ok_or_else(|| {
                    let names: Vec<_> = all.iter().map(|p| format!("  {}", p.name)).collect();
                    anyhow!("Ein Profil „{name}“ gibt es nicht. Vorhanden:\n{}", names.join("\n"))
                })?;
                put_profile(core, p.clone())?;
                Ok(("view-media-equalizer", format!("Profil: {}", p.name)))
            }
        }
    }
}

pub fn use_soft_eq(core: Core, eq: SoftEq) -> Result<()> {
    let eq = eq.tidy();
    core.settings.update(|s| s.soft_eq = eq.clone());
    core.soft_eq.apply(&eq, &crate::health::known_bdf()).map(|_| ())
}

/// Kurze Einblendung in KDE, wie bei den Lautstaerketasten. Andere Oberflaechen haben das nicht,
/// dann passiert einfach nichts.
pub fn show(icon: &str, text: &str) {
    let send = || -> zbus::Result<()> {
        let bus = Connection::session()?;
        let osd = Proxy::new(&bus, "org.kde.plasmashell", "/org/kde/osdService", "org.kde.osdService")?;
        osd.call_method("showText", &(icon, text)).map(|_| ())
    };
    if let Err(e) = send() {
        log::debug!("Keine Einblendung: {e}");
    }
}

/// Gibt den Aufruf an die laufende App weiter. false = sie laeuft nicht
pub fn hand_over() -> bool {
    let send = || -> zbus::Result<()> {
        let bus = Connection::session()?;
        let app = Proxy::new(&bus, BUS, BUS_PATH, "org.SingleInstance.DBus")?;
        let args: Vec<String> = std::env::args().collect();
        app.call_method("ExecuteCallback", &(args, "")).map(|_| ())
    };
    send().is_ok()
}

/// Der Aufruf kommt von der Befehlszeile. Rueckgabe: Fehlertext fuer den Nutzer
pub fn from_command_line(args: &[String]) -> Option<Result<(), String>> {
    match args.first().map(String::as_str) {
        Some("--hilfe" | "--help" | "-h") => {
            println!("{HELP}");
            return Some(Ok(()));
        }
        Some("--profile") => {
            for p in profiles::load_all_profiles() {
                println!("{}", p.name);
            }
            return Some(Ok(()));
        }
        _ => {}
    }
    let action = match Action::parse(args)? {
        Ok(a) => a,
        Err(e) => return Some(Err(e)),
    };
    // Vorher pruefen: die laufende App koennte einen falschen Namen hier nicht mehr melden.
    if let Action::Profile(name) = &action {
        if !profiles::load_all_profiles().iter().any(|p| p.name.to_lowercase() == name.to_lowercase()) {
            return Some(Err(format!("Ein Profil „{name}“ gibt es nicht. Alle zeigt: ae5-studio --profile")));
        }
    }
    if hand_over() {
        return Some(Ok(()));
    }
    let (hal, settings, soft_eq) = (Mutex::new(AlsaHal::open_detected()), SettingsStore::open(), ApplySoftEq::default());
    let done = action.run(Core { hal: &hal, settings: &settings, soft_eq: &soft_eq });
    Some(done.map(|(icon, text)| show(icon, &text)).map_err(|e| e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Option<Result<Action, String>> {
        Action::parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn commands_and_everything_else() {
        assert_eq!(parse("--leiser"), Some(Ok(Action::Volume(-2))));
        assert_eq!(parse("--profil Abends am Schreibtisch"), Some(Ok(Action::Profile("Abends am Schreibtisch".into()))));
        assert!(matches!(parse("--profil"), Some(Err(_))));
        assert!(matches!(parse("--lautr"), Some(Err(_))));
        assert_eq!(parse(""), None);
        assert_eq!(parse("datei.txt"), None);
    }

    #[test]
    fn menu_entries_are_real_commands() {
        let file = include_str!("../../system/ae5-studio.desktop");
        let args: Vec<_> = file.lines().filter_map(|l| l.strip_prefix("Exec=ae5-studio ")).collect();
        assert_eq!(args.len(), 7);
        assert!(args.iter().all(|a| matches!(parse(a), Some(Ok(_)))));
    }

    #[test]
    fn bus_name_fits_the_app() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let id = conf["identifier"].as_str().unwrap();
        assert_eq!(BUS, format!("{id}.SingleInstance"));
        assert_eq!(BUS_PATH, format!("/{}", BUS.replace('.', "/")));
    }
}
