pub mod tech;

use crate::hal::models::{HealthState, PcieBridgeInfo};
use anyhow::{anyhow, Result};
use std::fs;
use std::path::Path;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::Mutex;

/// Platzhalter, solange noch keine AE-5 gesehen wurde. Bewusst keine echte Adresse: dort koennte
/// auf einem anderen Rechner eine SSD oder Grafikkarte stecken.
const NO_CARD: &str = "0000:unbekannt";
const HELPER_PATHS: [&str; 2] = ["/usr/lib/ae5-studio/ae5-helper", "/usr/local/lib/ae5-studio/ae5-helper"];

/// Adresse der AE-5, nach einem Absturz die zuletzt gesehene.
pub fn known_bdf() -> String {
    static LAST: Mutex<Option<String>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if let Some(now) = find_ae5_pci_bdf() {
        *last = Some(now);
    }
    last.clone().unwrap_or_else(|| NO_CARD.to_string())
}

pub fn helper_bin() -> Option<&'static str> {
    HELPER_PATHS.into_iter().find(|p| Path::new(p).exists())
}

pub fn find_ae5_pci_bdf() -> Option<String> {
    let Ok(entries) = fs::read_dir("/sys/bus/pci/devices") else {
        return None;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let vendor = fs::read_to_string(p.join("vendor"))
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        let device = fs::read_to_string(p.join("device"))
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        let subdev = fs::read_to_string(p.join("subsystem_device"))
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        if vendor == "0x1102" && device == "0x0012" && (subdev == "0x0191" || subdev == "0x0051") {
            return Some(entry.file_name().to_string_lossy().to_string());
        }
    }
    None
}

pub fn is_helper_installed() -> bool {
    helper_bin().is_some()
}

pub fn inspect_health(card_index: i32) -> HealthState {
    let bdf = known_bdf();
    let dev_path = Path::new("/sys/bus/pci/devices").join(&bdf);
    let helper_installed = is_helper_installed();
    let sbae9_drv_installed = Path::new("/usr/local/bin/ae9-ae5-enable").exists()
        || Path::new("/usr/bin/ae9-ae5-enable").exists()
        || Path::new("/etc/modprobe.d/ae5-override.conf").exists();

    let driver_name = fs::read_link(dev_path.join("driver"))
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
        .unwrap_or_default();
    let sbae9_drv_active = driver_name.contains("ae9");

    if !dev_path.exists() {
        return HealthState {
            status: "missing".to_string(),
            pci_bdf: bdf,
            pci_vendor_device: "1102:0012".to_string(),
            pci_subsystem: "nicht erkannt".to_string(),
            mem_enabled: false,
            bus_master_enabled: false,
            command_reg_hex: "0x0000".to_string(),
            power_state: "OFF".to_string(),
            power_control: "n/a".to_string(),
            codec_power: "MISSING".to_string(),
            codec_healthy: false,
            irq_number: "-".to_string(),
            irq_count: 0,
            upstream_bridges: Vec::new(),
            aspm_warning: false,
            helper_installed,
            sbae9_drv_installed,
            sbae9_drv_active,
            issues: vec![
                "Die Karte ist nicht mehr auf dem PCIe-Bus.".to_string(),
            ],
        };
    }

    let vendor = fs::read_to_string(dev_path.join("vendor"))
        .unwrap_or_default()
        .trim()
        .trim_start_matches("0x")
        .to_string();
    let device = fs::read_to_string(dev_path.join("device"))
        .unwrap_or_default()
        .trim()
        .trim_start_matches("0x")
        .to_string();
    let subven = fs::read_to_string(dev_path.join("subsystem_vendor"))
        .unwrap_or_default()
        .trim()
        .trim_start_matches("0x")
        .to_string();
    let subdev = fs::read_to_string(dev_path.join("subsystem_device"))
        .unwrap_or_default()
        .trim()
        .trim_start_matches("0x")
        .to_string();

    // Read PCI Command Register (offset 0x04..0x06 in sysfs config space — world-readable first 64B!)
    let mut mem_enabled = false;
    let mut bus_master_enabled = false;
    let mut command_reg: u16 = 0;
    if let Ok(cfg) = fs::read(dev_path.join("config")) {
        if cfg.len() >= 6 {
            command_reg = u16::from_le_bytes([cfg[4], cfg[5]]);
            mem_enabled = (command_reg & 0x0002) != 0;
            bus_master_enabled = (command_reg & 0x0004) != 0;
        }
    }

    let power_state = fs::read_to_string(dev_path.join("power_state"))
        .unwrap_or_else(|_| "UNKNOWN".into())
        .trim()
        .to_string();
    let power_control = fs::read_to_string(dev_path.join("power/control"))
        .unwrap_or_else(|_| "unknown".into())
        .trim()
        .to_string();

    // Walk upstream PCIe bridges
    let mut upstream_bridges = Vec::new();
    if let Ok(real) = fs::canonicalize(&dev_path) {
        for anc in real.ancestors().skip(1) {
            if let Some(fname) = anc.file_name().map(|n| n.to_string_lossy().to_string()) {
                if fname.starts_with("0000:") && anc.join("power/control").exists() {
                    let ctrl = fs::read_to_string(anc.join("power/control"))
                        .unwrap_or_default()
                        .trim()
                        .to_string();
                    let st = fs::read_to_string(anc.join("power_state"))
                        .unwrap_or_default()
                        .trim()
                        .to_string();
                    upstream_bridges.push(PcieBridgeInfo {
                        bdf: fname,
                        power_control: ctrl,
                        power_state: st,
                    });
                }
            }
        }
    }
    upstream_bridges.reverse();

    // Inspect /proc/asound/cardN/codec#1 (stock ca0132) or SbAe9-Drv card status
    let mut codec_power = "D0".to_string();
    let mut codec_healthy = true;
    if card_index >= 0 {
        let codec_path = format!("/proc/asound/card{}/codec#1", card_index);
        if let Ok(codec_txt) = fs::read_to_string(&codec_path) {
            for line in codec_txt.lines() {
                let t = line.trim();
                if t.starts_with("Power:") {
                    codec_power = t.trim_start_matches("Power:").trim().to_string();
                    if codec_power.contains("UNKNOWN") || codec_power.contains("Error") {
                        codec_healthy = false;
                    }
                    break;
                }
            }
            if codec_txt.contains("Invalid AFG subtree") {
                codec_healthy = false;
            }
        } else if sbae9_drv_active {
            codec_power = "D0 (SbAe9-Drv)".to_string();
            codec_healthy = mem_enabled && bus_master_enabled;
        }
    } else {
        codec_power = "kein Tongerät".to_string();
        codec_healthy = false;
    }

    // Read IRQ count for card
    let irq_num = fs::read_to_string(dev_path.join("irq"))
        .unwrap_or_else(|_| "-".into())
        .trim()
        .to_string();
    let mut irq_count = 0u64;
    if let Ok(ints) = fs::read_to_string("/proc/interrupts") {
        let prefix = format!("{}:", irq_num);
        for line in ints.lines() {
            if line.trim_start().starts_with(&prefix) {
                for tok in line.split_whitespace().skip(1) {
                    if let Ok(n) = tok.parse::<u64>() {
                        irq_count += n;
                    } else {
                        break;
                    }
                }
                break;
            }
        }
    }

    // Check if upstream bridges are still on auto power control or ASPM policy might drop link
    let auto_bridges: Vec<&str> = upstream_bridges
        .iter()
        .filter(|b| b.power_control == "auto")
        .map(|b| b.bdf.as_str())
        .collect();
    let aspm_warning = !auto_bridges.is_empty() || power_control != "on";

    let mut issues = Vec::new();
    if !mem_enabled || !bus_master_enabled {
        issues.push(format!(
            "Die Karte hat ihren Speicherzugriff verloren (Befehlsregister 0x{:04x}).",
            command_reg
        ));
    }
    if !codec_healthy {
        issues.push(format!("Der Codec antwortet nicht ({}).", codec_power));
    }
    if !auto_bridges.is_empty() {
        issues.push(format!(
            "Der Weg zur Karte darf Strom sparen ({}). Das kann Abstürze begünstigen.",
            auto_bridges.join(", ")
        ));
    }

    let status = if !mem_enabled || !bus_master_enabled || !codec_healthy {
        "hung".to_string()
    } else if !issues.is_empty() {
        "warning".to_string()
    } else {
        "healthy".to_string()
    };

    HealthState {
        status,
        pci_bdf: bdf,
        pci_vendor_device: format!("{}:{}", vendor, device),
        pci_subsystem: format!("{}:{}", subven, subdev),
        mem_enabled,
        bus_master_enabled,
        command_reg_hex: format!("0x{:04x}", command_reg),
        power_state,
        power_control,
        codec_power,
        codec_healthy,
        irq_number: irq_num,
        irq_count,
        upstream_bridges,
        aspm_warning,
        helper_installed,
        sbae9_drv_installed,
        sbae9_drv_active,
        issues,
    }
}

/// Nur echte PCI-Adressen durchlassen, bevor etwas mit Root-Rechten laeuft.
fn valid_bdf(bdf: &str) -> bool {
    let b = bdf.as_bytes();
    b.len() == 12
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b':',
            10 => *c == b'.',
            _ => c.is_ascii_hexdigit(),
        })
}

/// Karte vom Bus nehmen und neu einlesen. `step` wird mit 1 (entfernen) und 2 (einlesen) gerufen.
pub fn recover_pcie_card(mut step: impl FnMut(u32)) -> Result<()> {
    // Entfernt wird nur, was gerade jetzt nachweislich eine AE-5 ist. Ist sie schon vom Bus
    // gefallen, bleibt es beim Einlesen.
    let card = find_ae5_pci_bdf().filter(|b| valid_bdf(b));
    let mut cmd = Command::new("pkexec");
    if let Some(helper) = helper_bin() {
        cmd.args([helper, "recover"]).args(&card);
    } else {
        let remove = card
            .map(|bdf| format!("echo 1 > /sys/bus/pci/devices/{bdf}/remove; sleep 1; "))
            .unwrap_or_default();
        let script = format!("echo schritt 1; {remove}echo schritt 2; echo 1 > /sys/bus/pci/rescan");
        cmd.args(["sh", "-c", &script]);
    }
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines().map_while(|l| l.ok()) {
            if let Some(n) = line.strip_prefix("schritt ").and_then(|n| n.trim().parse().ok()) {
                step(n);
            }
        }
    }
    let done = child.wait_with_output()?;
    if done.status.success() {
        return Ok(());
    }
    // pkexec: 126 = abgelehnt oder Fenster geschlossen, 127 = keine Berechtigung
    if matches!(done.status.code(), Some(126 | 127)) {
        return Err(anyhow!("Ohne Passwort geht es nicht. Es wurde nichts verändert."));
    }
    Err(anyhow!(
        "Neustart der Karte fehlgeschlagen. {}",
        String::from_utf8_lossy(&done.stderr).trim()
    ))
}

pub fn harden_pcie_chain() -> Result<()> {
    let bdf = find_ae5_pci_bdf().ok_or_else(|| anyhow!("Die Karte ist nicht auf dem Bus."))?;
    let Some(helper) = helper_bin() else {
        return Err(anyhow!("Dafür fehlt der Helfer. Er wird mit dem Paket installiert."));
    };
    let out = Command::new("pkexec").args([helper, "harden-pcie", &bdf]).output()?;
    if out.status.success() {
        return Ok(());
    }
    if matches!(out.status.code(), Some(126 | 127)) {
        return Err(anyhow!("Ohne Passwort geht es nicht. Es wurde nichts verändert."));
    }
    Err(anyhow!("Hat nicht geklappt. {}", String::from_utf8_lossy(&out.stderr).trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_pci_addresses_reach_root() {
        assert!(valid_bdf("0000:09:00.0"));
        assert!(!valid_bdf(NO_CARD));
        assert!(!Path::new("/sys/bus/pci/devices").join(NO_CARD).exists());
        for bad in ["", "0000:09:00", "0000:09:00.0;", "0000:09:0$.0", "../../../../x", "0000-09:00.0"] {
            assert!(!valid_bdf(bad), "{bad}");
        }
    }
}
