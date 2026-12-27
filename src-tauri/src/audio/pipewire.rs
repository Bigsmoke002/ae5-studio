use crate::audio::listen::Mic;
use crate::hal::models::{PipeWireProfile, PipeWireState};
use anyhow::{anyhow, Result};
use std::process::Command;

/// Programme immer auf Englisch aufrufen: ihre Ausgabe wird gelesen, und auf einem deutschen
/// System heisst "Active Profile" sonst "Aktives Profil".
pub fn tool(bin: &str) -> Command {
    let mut c = Command::new(bin);
    // Englische Ausgabe zum Auswerten. Ohne UTF-8 lehnt parecord Namen mit Umlauten ab.
    c.env("LC_ALL", "C.UTF-8").env("LANGUAGE", "");
    c
}

fn run_cmd(bin: &str, args: &[&str]) -> Option<String> {
    let out = tool(bin).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).to_string())
}

fn run_ok(bin: &str, args: &[&str], what: &str) -> Result<()> {
    let out = tool(bin).args(args).output()?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    Err(anyhow!("{} hat nicht geklappt. {}", what, err))
}

fn is_ae5(name: &str, bdf_norm: &str) -> bool {
    // Ohne Karte ist die Adresse leer, und die steckt in jedem Namen.
    (!bdf_norm.is_empty() && name.contains(bdf_norm)) || name.contains("AE5")
}

fn norm(pci_bdf: &str) -> String {
    pci_bdf.replace(':', "_")
}

/// `kind` ist "sinks", "sources", "sink-inputs" oder "source-outputs"
pub fn list(kind: &str) -> Vec<serde_json::Value> {
    run_cmd("pactl", &["--format=json", "list", kind])
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn text(v: &serde_json::Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

pub fn default_sink() -> String {
    run_cmd("pactl", &["get-default-sink"])
        .unwrap_or_default()
        .trim()
        .to_string()
}

pub fn find_ae5_sink(pci_bdf: &str) -> Option<(String, Vec<String>)> {
    let bdf = norm(pci_bdf);
    list("sinks").iter().find_map(|s| {
        let name = text(s, "name");
        is_ae5(&name, &bdf).then(|| {
            let ch = text(s, "channel_map")
                .split(',')
                .map(|c| c.trim().to_string())
                .filter(|c| !c.is_empty())
                .collect();
            (name, ch)
        })
    })
}

/// Der Ausgang der AE-5, wie PipeWire ihn gerade fuehrt
pub struct Ae5Node {
    pub id: u32,
    /// laufende Nummer, denn `id` wird wiederverwendet
    pub serial: String,
    pub channels: usize,
    pub name: String,
    /// false = er schlaeft oder ist kurz davor
    pub running: bool,
}

pub fn ae5_node(pci_bdf: &str) -> Option<Ae5Node> {
    let bdf = norm(pci_bdf);
    let sinks = list("sinks");
    let s = sinks.iter().find(|s| is_ae5(&text(s, "name"), &bdf))?;
    let props = s.get("properties")?;
    Some(Ae5Node {
        id: text(props, "object.id").parse().ok()?,
        serial: text(props, "object.serial"),
        channels: text(s, "channel_map").split(',').count(),
        name: text(s, "name"),
        running: text(s, "state") == "RUNNING",
    })
}

/// Karten-Block aus `pactl list cards`
pub fn parse_card(raw: &str, bdf_norm: &str) -> Option<(String, String, Vec<PipeWireProfile>)> {
    for block in raw.split("Card #") {
        let mut name = String::new();
        let mut active = String::new();
        let mut profiles = Vec::new();
        let mut in_profiles = false;
        for line in block.lines() {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix("Name:") {
                name = rest.trim().to_string();
            } else if t == "Profiles:" {
                in_profiles = true;
            } else if let Some(rest) = t.strip_prefix("Active Profile:") {
                in_profiles = false;
                active = rest.trim().to_string();
            } else if t.starts_with("Ports:") {
                in_profiles = false;
            } else if in_profiles {
                // "output:analog-stereo+input:analog-stereo: Beschreibung (sinks: 1, ...)"
                if let Some((n, d)) = t.split_once(": ") {
                    profiles.push(PipeWireProfile {
                        name: n.trim().to_string(),
                        description: d.split(" (sinks:").next().unwrap_or(d).trim().to_string(),
                    });
                }
            }
        }
        if is_ae5(&name, bdf_norm) {
            return Some((name, active, profiles));
        }
    }
    None
}

pub fn parse_clock(meta: &str) -> (u32, u32, u32, u32) {
    let (mut rate, mut quantum, mut force_rate, mut force_quantum) = (48000, 1024, 0, 0);
    for line in meta.lines() {
        let Some(v) = extract_quoted_u32(line) else { continue };
        if line.contains("'clock.force-rate'") {
            force_rate = v;
        } else if line.contains("'clock.force-quantum'") {
            force_quantum = v;
        } else if line.contains("'clock.rate'") {
            rate = v;
        } else if line.contains("'clock.quantum'") {
            quantum = v;
        }
    }
    (rate, quantum, force_rate, force_quantum)
}

fn extract_quoted_u32(line: &str) -> Option<u32> {
    let rest = &line[line.find("value:'")? + 7..];
    rest[..rest.find('\'')?].trim().parse().ok()
}

pub fn query_pipewire_state(pci_bdf: &str) -> PipeWireState {
    let bdf = norm(pci_bdf);
    let (card_name, active_profile, profiles) = run_cmd("pactl", &["list", "cards"])
        .and_then(|raw| parse_card(&raw, &bdf))
        .unwrap_or_default();

    let def = default_sink();
    let sinks = list("sinks");
    let mut default_sink_label = String::new();
    let mut sink_channels = Vec::new();
    let mut active_port = String::new();
    let mut fixed_rate = 0;
    for s in &sinks {
        let name = text(s, "name");
        if name == def {
            default_sink_label = text(s, "description");
        }
        if is_ae5(&name, &bdf) {
            sink_channels = text(s, "channel_map")
                .split(',')
                .map(|c| c.trim().to_string())
                .filter(|c| !c.is_empty())
                .collect();
            active_port = text(s, "active_port");
            fixed_rate = fixed_rate_of(s);
        }
    }

    let (mics, default_mic) = other_mics(pci_bdf);
    let (rate, quantum, force_rate, force_quantum) =
        parse_clock(&run_cmd("pw-metadata", &["-n", "settings"]).unwrap_or_default());

    PipeWireState {
        card_name,
        active_profile,
        profiles,
        is_default_sink: is_ae5(&def, &bdf),
        default_sink_name: def,
        sample_rate: if force_rate > 0 { force_rate } else { rate },
        quantum: if force_quantum > 0 { force_quantum } else { quantum },
        force_rate,
        force_quantum,
        default_sink_label,
        sink_channels,
        active_port,
        card_rate: 0,
        fixed_rate,
        mics,
        default_mic,
    }
}

/// `audio.rate` steht nur am Ausgang, wenn eine Regel es setzt. ALSA bekommt dann nie etwas anderes,
/// egal worauf PipeWire gestellt ist.
fn fixed_rate_of(sink: &serde_json::Value) -> u32 {
    sink.get("properties").and_then(|p| text(p, "audio.rate").parse().ok()).unwrap_or(0)
}

pub fn set_card_profile(card_name: &str, profile: &str) -> Result<()> {
    if card_name.is_empty() {
        return Err(anyhow!("PipeWire zeigt die Karte gerade nicht an."));
    }
    run_ok("pactl", &["set-card-profile", card_name, profile], "Profil wechseln")
}

pub fn set_default_sink(name: &str) -> Result<()> {
    run_ok("pactl", &["set-default-sink", name], "Ausgabe wechseln")
}

pub fn set_ae5_as_default_sink(pci_bdf: &str) -> Result<String> {
    let (name, _) = find_ae5_sink(pci_bdf)
        .ok_or_else(|| anyhow!("PipeWire hat gerade keinen Ausgang für die AE-5. Unter „Ausgang“ ein Profil mit Ausgabe wählen."))?;
    set_default_sink(&name)?;
    Ok(name)
}

/// Mikrofoneingang der AE-5
pub fn find_ae5_source(pci_bdf: &str) -> Option<String> {
    let bdf = norm(pci_bdf);
    let sources = run_cmd("pactl", &["list", "short", "sources"])?;
    let mut names = sources.lines().filter_map(|l| l.split_whitespace().nth(1));
    names.find(|n| !n.ends_with(".monitor") && is_ae5(n, &bdf)).map(String::from)
}

/// Alle Mikrofone, die nicht an der AE-5 haengen, und das Standardmikrofon des Systems
pub fn other_mics(pci_bdf: &str) -> (Vec<Mic>, String) {
    let default = run_cmd("pactl", &["get-default-source"]).unwrap_or_default().trim().to_string();
    (mics_in(&list("sources"), &norm(pci_bdf)), default)
}

fn mics_in(sources: &[serde_json::Value], bdf: &str) -> Vec<Mic> {
    let mic = |s: &serde_json::Value| {
        let (name, p) = (text(s, "name"), s.get("properties")?);
        // Mitschnitte und gerechnete Mikrofone (EasyEffects) gehoeren zu keiner Karte.
        let card = text(p, "alsa.card");
        if name.ends_with(".monitor") || is_ae5(&name, bdf) || card.is_empty() {
            return None;
        }
        let label = ["alsa.card_name", "device.product.name", "device.description"].iter().map(|k| text(p, k)).find(|t| !t.is_empty());
        Some(Mic {
            text: label.unwrap_or_else(|| text(s, "description")),
            muted: s.get("mute").and_then(|m| m.as_bool()).unwrap_or(false),
            device: card.parse().ok().zip(text(p, "alsa.device").parse().ok()),
            name,
        })
    };
    sources.iter().filter_map(mic).collect()
}

/// Mit wie viel Hertz die Karte gerade wirklich abspielt. 0, wenn der Ausgang zu ist
pub fn card_rate(card: i32) -> u32 {
    let hw = std::fs::read_to_string(format!("/proc/asound/card{card}/pcm0p/sub0/hw_params")).unwrap_or_default();
    parse_rate(&hw)
}

fn parse_rate(hw: &str) -> u32 {
    hw.lines()
        .find_map(|l| l.strip_prefix("rate: ")?.split(' ').next()?.parse().ok())
        .unwrap_or(0)
}

/// Mitgehoerter Ausgang: (Quelle, Beschriftung, ist es die AE-5?)
pub fn find_ae5_monitor_source(pci_bdf: &str) -> Option<(String, String, bool)> {
    let bdf = norm(pci_bdf);
    let sources = run_cmd("pactl", &["list", "short", "sources"]).unwrap_or_default();
    for line in sources.lines() {
        if let Some(src) = line.split_whitespace().nth(1) {
            if src.ends_with(".monitor") && is_ae5(src, &bdf) {
                return Some((src.to_string(), "AE-5".to_string(), true));
            }
        }
    }
    // Ohne AE-5-Ausgang wenigstens das Spektrum der aktuellen Ausgabe zeigen.
    let def = default_sink();
    (!def.is_empty()).then(|| (format!("{}.monitor", def), "andere Ausgabe".to_string(), false))
}

fn set_clock(key: &str, value: u32, allowed: &[u32]) -> Result<()> {
    if !allowed.contains(&value) {
        return Err(anyhow!("{} wird nicht unterstützt.", value));
    }
    run_ok(
        "pw-metadata",
        &["-n", "settings", "0", key, &value.to_string()],
        "PipeWire umstellen",
    )
}

/// Mit dem Kernel-Treiber geht alles durch den DSP, und der schafft hoechstens 96 kHz.
pub fn set_sample_rate(rate: u32, direct_mode: bool) -> Result<()> {
    let rates = [0, 44100, 48000, 88200, 96000, 192000, 384000];
    set_clock("clock.force-rate", rate, if direct_mode { &rates } else { &rates[..5] })
}

pub fn set_quantum(quantum: u32) -> Result<()> {
    set_clock("clock.force-quantum", quantum, &[0, 64, 128, 256, 512, 1024, 2048])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_microphones_of_other_cards_are_offered() {
        let raw = r#"[
          {"name":"alsa_input.pci-0000_09_00.0.analog-stereo","mute":false,"properties":{"alsa.card":"2","alsa.device":"0"}},
          {"name":"alsa_output.usb-X.monitor","mute":false,"properties":{"alsa.card":"0"}},
          {"name":"easyeffects_source","mute":false,"properties":{}},
          {"name":"alsa_input.usb-FOX","mute":true,"description":"FOX Mono","properties":{"alsa.card":"6","alsa.device":"0","alsa.card_name":"FOX"}}]"#;
        let mics = mics_in(&serde_json::from_str::<Vec<serde_json::Value>>(raw).unwrap(), "0000_09_00.0");
        assert_eq!(mics, [Mic { name: "alsa_input.usb-FOX".into(), text: "FOX".into(), muted: true, device: Some((6, 0)) }]);
    }

    #[test]
    fn card_block_with_colons_in_profile_names() {
        let raw = "Card #49\n\tName: alsa_card.pci-0000_0b_00.4\n\tProfiles:\n\t\toff: Aus (sinks: 0)\n\tActive Profile: off\n\nCard #50\n\tName: alsa_card.pci-0000_09_00.0\n\tProfiles:\n\t\toff: Aus (sinks: 0, sources: 0)\n\t\toutput:analog-stereo+input:analog-stereo: Analoges Stereo Duplex (sinks: 1, sources: 1)\n\tActive Profile: output:analog-stereo+input:analog-stereo\n\tPorts:\n\t\tx: y\n";
        let (name, active, profiles) = parse_card(raw, "0000_09_00.0").unwrap();
        assert_eq!(name, "alsa_card.pci-0000_09_00.0");
        assert_eq!(active, "output:analog-stereo+input:analog-stereo");
        assert_eq!(profiles.len(), 2);
        assert_eq!(profiles[1].name, "output:analog-stereo+input:analog-stereo");
        assert_eq!(profiles[1].description, "Analoges Stereo Duplex");
    }

    #[test]
    fn rate_fixed_by_a_rule() {
        let sink = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap();
        assert_eq!(fixed_rate_of(&sink(r#"{"name":"a","properties":{"audio.rate":"48000"}}"#)), 48000);
        assert_eq!(fixed_rate_of(&sink(r#"{"name":"a","properties":{"audio.channels":"2"}}"#)), 0);
        assert_eq!(fixed_rate_of(&sink(r#"{"name":"a"}"#)), 0);
    }

    #[test]
    fn real_rate_of_the_card() {
        assert_eq!(parse_rate("access: MMAP_INTERLEAVED\nchannels: 2\nrate: 48000 (48000/1)\nperiod_size: 1024\n"), 48000);
        assert_eq!(parse_rate("closed\n"), 0);
    }

    #[test]
    fn too_fast_for_the_kernel_driver() {
        assert!(set_sample_rate(192000, false).is_err());
    }

    #[test]
    fn clock_keeps_forced_and_free_values_apart() {
        let m = "update: id:0 key:'clock.rate' value:'48000' type:''\nupdate: id:0 key:'clock.quantum' value:'1024' type:''\nupdate: id:0 key:'clock.min-quantum' value:'256' type:''\nupdate: id:0 key:'clock.force-quantum' value:'0' type:''\nupdate: id:0 key:'clock.force-rate' value:'96000' type:''";
        assert_eq!(parse_clock(m), (48000, 1024, 96000, 0));
    }
}
