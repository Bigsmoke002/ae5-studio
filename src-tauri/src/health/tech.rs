//! Alles, was der Kernel ueber Karte, Strom und Stromspar-Zustand verraet, nur gelesen.

use crate::hal::models::PipeWireState;
use serde::Serialize;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
pub struct TechGroup {
    pub title: String,
    pub rows: Vec<(String, String)>,
}

fn read(p: impl AsRef<Path>) -> String {
    fs::read_to_string(p).unwrap_or_default().trim().to_string()
}

/// "period_size: 1024" → 1024
fn field<'a>(text: &'a str, key: &str) -> &'a str {
    text.lines()
        .find_map(|l| l.split_once(':').filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim()))
        .unwrap_or("")
}

fn ms(frames: &str, rate: f32) -> String {
    match frames.parse::<f32>() {
        Ok(n) if rate > 0.0 => format!("{frames} Werte, {} ms", format!("{:.1}", n / rate * 1000.0).replace('.', ",")),
        _ => "–".into(),
    }
}

/// Verstaerkung am Wandler, links und rechts: 0x5a (90) sind 0 dB, darunter 1 dB je Stufe
pub fn dac_amp(codec: &str) -> Option<[i32; 2]> {
    let node = codec.split("\nNode ").find(|n| n.starts_with("0x02 "))?;
    let vals = node.lines().find(|l| l.trim().starts_with("Amp-Out vals:"))?;
    let hex: Vec<i32> = vals
        .split(['[', ']', ' '])
        .filter_map(|w| i32::from_str_radix(w.strip_prefix("0x")?, 16).ok())
        .collect();
    Some([*hex.first()?, *hex.get(1).or(hex.first())?])
}

fn amp_text(v: i32) -> String {
    let db = (v & 0x7f) - 90;
    format!("{}{}", format!("{db} dB").replace('-', "−"), if v & 0x80 != 0 { ", stumm" } else { "" })
}

fn total(aer: &str) -> String {
    let named = aer.lines().find_map(|l| l.strip_prefix("TOTAL_ERR_")?.split_once(' ').map(|(_, n)| n.trim().to_string()));
    named.unwrap_or_else(|| {
        let n: u64 = aer.lines().filter_map(|l| l.rsplit_once(' ')?.1.parse::<u64>().ok()).sum();
        if aer.is_empty() { "–".into() } else { n.to_string() }
    })
}

pub fn tech_info(card: i32, bdf: &str, pw: &PipeWireState) -> Vec<TechGroup> {
    let group = |title: &str, rows: Vec<(&str, String)>| TechGroup {
        title: title.into(),
        rows: rows.into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.into(), v)).collect(),
    };
    let proc = format!("/proc/asound/card{card}");
    let hw = read(format!("{proc}/pcm0p/sub0/hw_params"));
    let st = read(format!("{proc}/pcm0p/sub0/status"));
    let running = !field(&hw, "rate").is_empty();
    let rate: f32 = field(&hw, "rate").split(' ').next().and_then(|r| r.parse().ok()).unwrap_or(0.0);
    let state = match field(&st, "state") {
        "RUNNING" => "läuft",
        "XRUN" => "Aussetzer",
        "" => "geschlossen",
        other => other,
    };
    let mut play = vec![("Zustand", state.to_string())];
    if running {
        play.extend([
            ("Format", field(&hw, "format").replace("_LE", "")),
            ("Abtastrate", format!("{rate} Hz")),
            ("Kanäle", field(&hw, "channels").into()),
            ("Periode", ms(field(&hw, "period_size"), rate)),
            ("Puffer", ms(field(&hw, "buffer_size"), rate)),
            ("Davon voll", ms(field(&st, "delay"), rate)),
        ]);
    }
    play.push(("PipeWire-Takt", ms(&pw.quantum.to_string(), pw.sample_rate as f32)));

    let dev = Path::new("/sys/bus/pci/devices").join(bdf);
    let width = read(dev.join("current_link_width"));
    let speed = read(dev.join("current_link_speed")).replace(" PCIe", "").replace('.', ",");
    let runtime = match read(dev.join("power/runtime_status")).as_str() {
        "active" => "wach".to_string(),
        "suspended" => "schläft".to_string(),
        other => other.to_string(),
    };
    let irq = read(dev.join("irq"));
    let count: u64 = read("/proc/interrupts")
        .lines()
        .find(|l| l.trim_start().starts_with(&format!("{irq}:")))
        .map(|l| l.split_whitespace().skip(1).map_while(|n| n.parse::<u64>().ok()).sum())
        .unwrap_or(0);
    let bars: Vec<String> = read(dev.join("resource"))
        .lines()
        .take(6)
        .enumerate()
        .filter_map(|(i, l)| {
            let mut p = l.split(' ').map(|x| u64::from_str_radix(x.trim_start_matches("0x"), 16).unwrap_or(0));
            let (a, b) = (p.next()?, p.next()?);
            (a > 0).then(|| format!("BAR{i} 0x{a:x}, {} KB", (b - a + 1) / 1024))
        })
        .collect();
    let mut pcie = vec![
        ("Verbindung", if width.is_empty() { String::new() } else { format!("{speed}, {width} Leitung") }),
        ("Stromzustand", runtime),
        ("Stromsparen", read("/sys/module/pcie_aspm/parameters/policy").split(['[', ']']).nth(1).unwrap_or("").into()),
        ("Behobene Fehler", total(&read(dev.join("aer_dev_correctable")))),
        ("Schwere Fehler", {
            let (a, b) = (total(&read(dev.join("aer_dev_nonfatal"))), total(&read(dev.join("aer_dev_fatal"))));
            match (a.parse::<u64>(), b.parse::<u64>()) {
                (Ok(a), Ok(b)) => (a + b).to_string(),
                _ => a,
            }
        }),
        ("Interrupts", if count > 0 { format!("{count} (IRQ {irq})") } else { String::new() }),
    ];
    pcie.extend(bars.into_iter().map(|b| ("Speicher", b)));

    let codec = read(format!("{proc}/codec#1"));
    let amp = dac_amp(&codec);
    let mut chip = vec![
        ("Codec", field(&codec, "Codec").replace("Creative ", "")),
        ("Kennung", field(&codec, "Vendor Id").into()),
        ("Untersystem", field(&codec, "Subsystem Id").into()),
        ("Revision", field(&codec, "Revision Id").into()),
    ];
    if let Some([l, r]) = amp {
        chip.push(("Wandler links", format!("{} (0x{l:02x})", amp_text(l))));
        chip.push(("Wandler rechts", format!("{} (0x{r:02x})", amp_text(r))));
    }
    chip.push(("Kernel", read("/proc/sys/kernel/osrelease")));
    chip.push(("ALSA", read("/proc/asound/version").trim_start_matches("Advanced Linux Sound Architecture Driver Version ").trim_end_matches('.').into()));

    vec![group("Wiedergabe", play), group("Steckplatz", pcie), group("Chip und Treiber", chip)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amp_values_of_both_sides() {
        let codec = "Codec: X\nNode 0x02 [Audio Output] wcaps\n  Amp-Out caps: ofs=0x5a\n  Amp-Out vals:  [0x50 0xce]\nNode 0x03 [Audio Output]\n  Amp-Out vals:  [0x00 0x00]\n";
        let v = dac_amp(codec).unwrap();
        assert_eq!(v, [0x50, 0xce]);
        assert_eq!((amp_text(v[0]), amp_text(v[1])), ("−10 dB".into(), "−12 dB, stumm".into()));
        assert_eq!(dac_amp("Codec: X"), None);
    }

    #[test]
    fn error_counters_are_summed() {
        assert_eq!(total("RxErr 0\nBadTLP 3\nTOTAL_ERR_COR 3"), "3");
        assert_eq!(total("DLP 1\nSDES 2"), "3");
        assert_eq!(total(""), "–");
    }
}
