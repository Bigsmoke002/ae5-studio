use crate::hal::models::*;
use alsa::ctl::{ElemId, ElemIface, ElemType, ElemValue};
use alsa::hctl::HCtl;
use anyhow::{anyhow, Result};
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::fs;
use std::path::Path;
use std::ptr;

#[derive(Debug, Clone)]
pub struct DetectedCard {
    pub index: i32,
    pub id: String,
    pub name: String,
    pub backend: DriverBackend,
}

#[derive(Debug, Clone)]
struct ElemMeta {
    id: ElemId,
    etype: ElemType,
    count: u32,
    min: i64,
    max: i64,
    items: Vec<String>,
}

struct RawElemInfo(*mut alsa_sys::snd_ctl_elem_info_t);

impl RawElemInfo {
    fn new() -> Result<Self> {
        let mut p: *mut alsa_sys::snd_ctl_elem_info_t = ptr::null_mut();
        let rc = unsafe { alsa_sys::snd_ctl_elem_info_malloc(&mut p) };
        if rc < 0 || p.is_null() {
            return Err(anyhow!("snd_ctl_elem_info_malloc failed ({})", rc));
        }
        Ok(Self(p))
    }
}

impl Drop for RawElemInfo {
    fn drop(&mut self) {
        unsafe { alsa_sys::snd_ctl_elem_info_free(self.0) };
    }
}

struct RawCtl(*mut alsa_sys::snd_ctl_t);

impl RawCtl {
    fn open(card_index: i32) -> Result<Self> {
        let name = CString::new(format!("hw:{}", card_index))?;
        let mut p: *mut alsa_sys::snd_ctl_t = ptr::null_mut();
        let rc = unsafe { alsa_sys::snd_ctl_open(&mut p, name.as_ptr(), 0) };
        if rc < 0 || p.is_null() {
            return Err(anyhow!("snd_ctl_open(hw:{}) failed ({})", card_index, rc));
        }
        Ok(Self(p))
    }

    fn query_meta(&self, id: &ElemId) -> Result<ElemMeta> {
        let info = RawElemInfo::new()?;
        let id_cstr = CString::new(id.get_name().unwrap_or(""))?;
        unsafe {
            alsa_sys::snd_ctl_elem_info_set_interface(info.0, id.get_interface() as u32);
            alsa_sys::snd_ctl_elem_info_set_name(info.0, id_cstr.as_ptr());
            alsa_sys::snd_ctl_elem_info_set_index(info.0, id.get_index());
            alsa_sys::snd_ctl_elem_info_set_device(info.0, id.get_device());
            alsa_sys::snd_ctl_elem_info_set_subdevice(info.0, id.get_subdevice());
            alsa_sys::snd_ctl_elem_info_set_numid(info.0, id.get_numid());

            let rc = alsa_sys::snd_ctl_elem_info(self.0, info.0);
            if rc < 0 {
                return Err(anyhow!("snd_ctl_elem_info failed ({})", rc));
            }
            let raw_t = alsa_sys::snd_ctl_elem_info_get_type(info.0);
            let etype = match raw_t {
                x if x == alsa_sys::SND_CTL_ELEM_TYPE_BOOLEAN => ElemType::Boolean,
                x if x == alsa_sys::SND_CTL_ELEM_TYPE_INTEGER => ElemType::Integer,
                x if x == alsa_sys::SND_CTL_ELEM_TYPE_ENUMERATED => ElemType::Enumerated,
                x if x == alsa_sys::SND_CTL_ELEM_TYPE_BYTES => ElemType::Bytes,
                x if x == alsa_sys::SND_CTL_ELEM_TYPE_IEC958 => ElemType::IEC958,
                x if x == alsa_sys::SND_CTL_ELEM_TYPE_INTEGER64 => ElemType::Integer64,
                _ => ElemType::None,
            };
            let count = alsa_sys::snd_ctl_elem_info_get_count(info.0);
            let (min, max) = if etype == ElemType::Integer {
                (
                    alsa_sys::snd_ctl_elem_info_get_min(info.0) as i64,
                    alsa_sys::snd_ctl_elem_info_get_max(info.0) as i64,
                )
            } else {
                (0, 0)
            };

            let mut items = Vec::new();
            if etype == ElemType::Enumerated {
                let n = alsa_sys::snd_ctl_elem_info_get_items(info.0);
                for i in 0..n {
                    alsa_sys::snd_ctl_elem_info_set_item(info.0, i);
                    if alsa_sys::snd_ctl_elem_info(self.0, info.0) >= 0 {
                        let ptr_name = alsa_sys::snd_ctl_elem_info_get_item_name(info.0);
                        if !ptr_name.is_null() {
                            items.push(CStr::from_ptr(ptr_name).to_string_lossy().to_string());
                        } else {
                            items.push(format!("Item {}", i));
                        }
                    }
                }
            }

            Ok(ElemMeta {
                id: id.clone(),
                etype,
                count,
                min,
                max,
                items,
            })
        }
    }
}

impl Drop for RawCtl {
    fn drop(&mut self) {
        unsafe { alsa_sys::snd_ctl_close(self.0) };
    }
}

pub fn detect_ae5_card() -> DetectedCard {
    for idx in 0..16 {
        let base = format!("/proc/asound/card{}", idx);
        if !Path::new(&base).exists() {
            continue;
        }
        let id = fs::read_to_string(format!("{}/id", base))
            .unwrap_or_default()
            .trim()
            .to_string();

        let sys_subsys = fs::read_to_string(format!(
            "/sys/class/sound/card{}/device/subsystem_device",
            idx
        ))
        .unwrap_or_default()
        .trim()
        .to_lowercase();
        let sys_vendor = fs::read_to_string(format!("/sys/class/sound/card{}/device/vendor", idx))
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        let sys_driver = fs::read_link(format!("/sys/class/sound/card{}/device/driver", idx))
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_default();

        let is_ae5_pci =
            sys_vendor == "0x1102" && (sys_subsys == "0x0191" || sys_subsys == "0x0051");

        if is_ae5_pci || id.eq_ignore_ascii_case("AE5") {
            let backend = if sys_driver.contains("ae9") || id.eq_ignore_ascii_case("AE5") {
                DriverBackend::SbAe9Drv
            } else {
                DriverBackend::StockCa0132
            };
            let name = if sys_subsys == "0x0191" {
                "Sound BlasterX AE-5 Plus".to_string()
            } else {
                "Sound BlasterX AE-5".to_string()
            };
            return DetectedCard {
                index: idx,
                id,
                name,
                backend,
            };
        }

    }

    DetectedCard {
        index: -1,
        id: "Offline".to_string(),
        name: "Sound BlasterX AE-5 Plus (Offline)".to_string(),
        backend: DriverBackend::Offline,
    }
}

pub struct AlsaHal {
    pub card: DetectedCard,
}

impl AlsaHal {
    pub fn open_detected() -> Self {
        Self {
            card: detect_ae5_card(),
        }
    }

    pub fn refresh_detection(&mut self) {
        self.card = detect_ae5_card();
    }

    fn open_hctl(&self) -> Result<(HCtl, RawCtl)> {
        if self.card.index < 0 {
            return Err(anyhow!("Keine AE-5 Plus Soundkarte gefunden"));
        }
        let name = format!("hw:{}", self.card.index);
        let hctl = HCtl::new(&name, false).map_err(|e| anyhow!("HCtl open {}: {}", name, e))?;
        hctl.load().map_err(|e| anyhow!("HCtl load: {}", e))?;
        let raw = RawCtl::open(self.card.index)?;
        Ok((hctl, raw))
    }

    fn build_meta_map(hctl: &HCtl, raw: &RawCtl) -> HashMap<String, ElemMeta> {
        let mut map = HashMap::new();
        for elem in hctl.elem_iter() {
            if let Ok(id) = elem.get_id() {
                if let Ok(name) = id.get_name() {
                    let key = name.to_string();
                    let is_mixer = id.get_interface() == ElemIface::Mixer;
                    if !map.contains_key(&key) || is_mixer {
                        if let Ok(meta) = raw.query_meta(&id) {
                            map.insert(key, meta);
                        }
                    }
                }
            }
        }
        map
    }

    fn read_bool(hctl: &HCtl, map: &HashMap<String, ElemMeta>, names: &[&str], default: bool) -> bool {
        for &name in names {
            if let Some(meta) = map.get(name) {
                if let Some(elem) = hctl.find_elem(&meta.id) {
                    if let Ok(val) = elem.read() {
                        if let Some(b) = val.get_boolean(0) {
                            return b;
                        }
                    }
                }
            }
        }
        default
    }

    fn read_int_info(
        hctl: &HCtl,
        map: &HashMap<String, ElemMeta>,
        names: &[&str],
    ) -> Option<(Vec<i64>, i64, i64)> {
        for &name in names {
            if let Some(meta) = map.get(name) {
                if meta.etype == ElemType::Integer {
                    if let Some(elem) = hctl.find_elem(&meta.id) {
                        if let Ok(val) = elem.read() {
                            let mut vals = Vec::with_capacity(meta.count as usize);
                            for i in 0..meta.count {
                                vals.push(val.get_integer(i).map(|v| v as i64).unwrap_or(meta.min));
                            }
                            return Some((vals, meta.min, meta.max));
                        }
                    }
                }
            }
        }
        None
    }

    fn read_enum(
        hctl: &HCtl,
        map: &HashMap<String, ElemMeta>,
        names: &[&str],
    ) -> Option<(usize, Vec<String>)> {
        for &name in names {
            if let Some(meta) = map.get(name) {
                if meta.etype == ElemType::Enumerated {
                    if let Some(elem) = hctl.find_elem(&meta.id) {
                        if let Ok(val) = elem.read() {
                            let cur = val.get_enumerated(0).unwrap_or(0) as usize;
                            return Some((cur, meta.items.clone()));
                        }
                    }
                }
            }
        }
        None
    }

    pub fn write_bool(&self, names: &[&str], value: bool) -> Result<()> {
        let (hctl, raw) = self.open_hctl()?;
        let map = Self::build_meta_map(&hctl, &raw);
        for &name in names {
            if let Some(meta) = map.get(name) {
                if let Some(elem) = hctl.find_elem(&meta.id) {
                    let mut val = elem.read()?;
                    for i in 0..meta.count {
                        val.set_boolean(i, value);
                    }
                    elem.write(&val)?;
                    return Ok(());
                }
            }
        }
        Err(anyhow!("Control {:?} nicht vorhanden auf diesem Treiber", names))
    }

    pub fn write_int(&self, names: &[&str], values: &[i64]) -> Result<()> {
        let (hctl, raw) = self.open_hctl()?;
        let map = Self::build_meta_map(&hctl, &raw);
        for &name in names {
            if let Some(meta) = map.get(name) {
                if let Some(elem) = hctl.find_elem(&meta.id) {
                    let mut val = elem.read()?;
                    for i in 0..meta.count {
                        let v = values
                            .get(i as usize)
                            .copied()
                            .unwrap_or(values[0])
                            .clamp(meta.min, meta.max);
                        val.set_integer(i, v as i32);
                    }
                    elem.write(&val)?;
                    return Ok(());
                }
            }
        }
        Err(anyhow!("Integer-Control {:?} nicht vorhanden", names))
    }

    pub fn write_enum(&self, names: &[&str], index: u32) -> Result<()> {
        let (hctl, raw) = self.open_hctl()?;
        let map = Self::build_meta_map(&hctl, &raw);
        for &name in names {
            if let Some(meta) = map.get(name) {
                if let Some(elem) = hctl.find_elem(&meta.id) {
                    let clamped = index.min((meta.items.len() as u32).saturating_sub(1));
                    let mut val = elem.read()?;
                    val.set_enumerated(0, clamped);
                    elem.write(&val)?;
                    return Ok(());
                }
            }
        }
        Err(anyhow!("Enum-Control {:?} nicht vorhanden", names))
    }

    pub fn write_bytes(&self, names: &[&str], data: &[u8]) -> Result<()> {
        let (hctl, raw) = self.open_hctl()?;
        let map = Self::build_meta_map(&hctl, &raw);
        for &name in names {
            if let Some(meta) = map.get(name) {
                if let Some(elem) = hctl.find_elem(&meta.id) {
                    let mut val = elem.read().unwrap_or_else(|_| ElemValue::new(ElemType::Bytes).unwrap());
                    let n = (meta.count as usize).min(data.len());
                    for (i, &b) in data.iter().take(n).enumerate() {
                        val.set_byte(i as u32, b);
                    }
                    elem.write(&val)?;
                    return Ok(());
                }
            }
        }
        Err(anyhow!("Bytes-Control {:?} nicht vorhanden", names))
    }

    fn has(&self, name: &str) -> bool {
        self.open_hctl()
            .map(|(h, r)| Self::build_meta_map(&h, &r).contains_key(name))
            .unwrap_or(false)
    }

    /// Kennt der laufende Treiber LED-Regler?
    pub fn has_led_controls(&self) -> bool {
        self.has("AE-5 On-Card LEDs") || self.has("LED Internal Colors")
    }

    /// X-Bass-Grenze in Hertz. Kernel-Treiber: Stufe N = N * 10 Hz.
    pub fn write_xbass_hz(&self, hz: i64) -> Result<()> {
        if self.has("FX: X-Bass Crossover Playback Volume") {
            self.write_int(&["FX: X-Bass Crossover Playback Volume"], &[(hz / 10).clamp(1, 100)])
        } else {
            self.write_int(&["FX Bass Crossover"], &[hz])
        }
    }

    /// Grenze der Bassumleitung in Hertz. Der Kernel-Treiber liest seine Tabelle hier um
    /// einen Platz verschoben (Stufe N = (N + 1) * 10 Hz) und bei Stufe 100 hinter ihrem
    /// Ende, darum hoechstens 99.
    pub fn write_redirect_hz(&self, hz: i64) -> Result<()> {
        if self.has("Bass Redirection Crossover") {
            let step = (hz / 10 - 1).clamp(1, 99);
            // Gleiche Werte verwirft der Treiber, darum einmal daneben schreiben.
            let other = if step < 99 { step + 1 } else { step - 1 };
            self.write_int(&["Bass Redirection Crossover"], &[other])?;
            self.write_int(&["Bass Redirection Crossover"], &[step])
        } else {
            self.write_int(&["Bass Redirect Crossover"], &[hz])
        }
    }

    /// Alle beschreibbaren Mixer-Regler merken, um sie nach einem Neustart der Karte
    /// zurueckzuschreiben.
    pub fn snapshot(&self) -> Result<Vec<SavedControl>> {
        let (hctl, raw) = self.open_hctl()?;
        let mut out = Vec::new();
        for elem in hctl.elem_iter() {
            let Ok(id) = elem.get_id() else { continue };
            if id.get_interface() != ElemIface::Mixer {
                continue;
            }
            let Ok(name) = id.get_name() else { continue };
            // Die EQ-Voreinstellung wuerde die Baender ueberschreiben, ohne es zu zeigen.
            if name == "FX: Equalizer Preset Switch" || name.starts_with("IEC958 Playback ") && name != "IEC958 Playback Switch" {
                continue;
            }
            let Ok(meta) = raw.query_meta(&id) else { continue };
            let Ok(val) = elem.read() else { continue };
            let values: Option<Vec<i64>> = (0..meta.count)
                .map(|i| match meta.etype {
                    ElemType::Boolean => val.get_boolean(i).map(|b| b as i64),
                    ElemType::Integer => val.get_integer(i).map(|v| v as i64),
                    ElemType::Enumerated => val.get_enumerated(i).map(|v| v as i64),
                    _ => None,
                })
                .collect();
            if let Some(values) = values {
                if !values.is_empty() {
                    out.push(SavedControl { name: name.to_string(), values });
                }
            }
        }
        Ok(out)
    }

    /// Gemerkte Regler zurueckschreiben. Schalter und Lautstaerke des Masters zuletzt,
    /// damit waehrenddessen nichts laut wird.
    pub fn restore(&self, saved: &[SavedControl]) -> Result<usize> {
        let (hctl, raw) = self.open_hctl()?;
        let map = Self::build_meta_map(&hctl, &raw);
        let mut order: Vec<&SavedControl> = saved.iter().collect();
        order.sort_by_key(|c| match c.name.as_str() {
            "Output Select" | "Head Unit Output" => 0,
            "Front Playback Volume" => 2,
            "Master Playback Volume" => 3,
            "Front Playback Switch" => 4,
            "Master Playback Switch" => 5,
            _ => 1,
        });
        let mut done = 0;
        for c in order {
            let Some(meta) = map.get(&c.name) else { continue };
            let Some(elem) = hctl.find_elem(&meta.id) else { continue };
            let Ok(mut val) = elem.read() else { continue };
            for (i, &v) in c.values.iter().enumerate().take(meta.count as usize) {
                let i = i as u32;
                match meta.etype {
                    ElemType::Boolean => val.set_boolean(i, v != 0).unwrap_or(()),
                    ElemType::Integer => {
                        val.set_integer(i, v.clamp(meta.min, meta.max) as i32).unwrap_or(())
                    }
                    ElemType::Enumerated => val.set_enumerated(i, v as u32).unwrap_or(()),
                    _ => {}
                }
            }
            if elem.write(&val).is_ok() {
                done += 1;
            }
        }
        Ok(done)
    }

    /// Behebt den bekannten Kernel-Bug im snd-hda-codec-ca0132 Treiber:
    /// Nach Boot/Wake/Rescan steht der Hardware-DSP-EQ auf 0 dB flat, obwohl der ALSA-Cache
    /// die gespeicherten Werte meldet. Ein +/-1 Nudge zwingt `dspio_set_param` zum Senden.
    pub fn sync_hardware_eq_nudge(&self) -> Result<()> {
        let (hctl, raw) = self.open_hctl()?;
        let map = Self::build_meta_map(&hctl, &raw);
        for band in 0..10 {
            let candidates = [
                format!("EQ Band{} Playback Volume", band),
                format!("EQ Band{} Volume", band),
            ];
            for name in &candidates {
                if let Some(meta) = map.get(name) {
                    if let Some(elem) = hctl.find_elem(&meta.id) {
                        if let Ok(mut val) = elem.read() {
                            let cur = val.get_integer(0).unwrap_or(24) as i64;
                            let nudged = if cur < meta.max {
                                cur + 1
                            } else {
                                (cur - 1).max(meta.min)
                            };
                            val.set_integer(0, nudged as i32);
                            let _ = elem.write(&val);
                            val.set_integer(0, cur as i32);
                            let _ = elem.write(&val);
                        }
                    }
                    break;
                }
            }
        }
        Ok(())
    }

    pub fn set_eq_band(&self, band: usize, db: f32) -> Result<()> {
        if band >= 10 {
            return Err(anyhow!("Ungültiges EQ-Band {}", band));
        }
        let (hctl, raw) = self.open_hctl()?;
        let map = Self::build_meta_map(&hctl, &raw);
        let candidates = [
            format!("EQ Band{} Playback Volume", band),
            format!("EQ Band{} Volume", band),
        ];
        for name in &candidates {
            if let Some(meta) = map.get(name) {
                if let Some(elem) = hctl.find_elem(&meta.id) {
                    let raw_val = if meta.max == 48 && meta.min == 0 {
                        (db.round() as i64 + 24).clamp(0, 48)
                    } else if meta.max == 240 && meta.min == 0 {
                        ((db * 5.0).round() as i64 + 120).clamp(0, 240)
                    } else {
                        let mid = (meta.min + meta.max) / 2;
                        let half = (meta.max - meta.min) as f32 / 2.0;
                        (mid as f32 + (db / 24.0) * half).round() as i64
                    };
                    let mut val = elem.read()?;
                    val.set_integer(0, raw_val.clamp(meta.min, meta.max) as i32);
                    elem.write(&val)?;
                    return Ok(());
                }
            }
        }
        Err(anyhow!("EQ Band {} nicht gefunden", band))
    }

    pub fn read_hardware_state(
        &self,
        dsp_synced: bool,
        helper_rgb_available: bool,
        ac3_ready: bool,
        dts_ready: bool,
    ) -> (DriverCapabilities, JackStatus, SbxState, EqState, OutputState, MicState) {
        let Ok((hctl, raw)) = self.open_hctl() else {
            return default_offline_hardware(helper_rgb_available, ac3_ready, dts_ready);
        };
        let map = Self::build_meta_map(&hctl, &raw);

        let caps = DriverCapabilities {
            direct_mode: map.contains_key("Direct Mode Switch"),
            scout_mode: map.contains_key("Scout Mode Switch"),
            optical_mirror: map.contains_key("Optical Out Mirror Switch"),
            line_out_virtualization: map.contains_key("Line Out Virtualization Switch"),
            mic_monitor: map.contains_key("Mic Monitor Playback Switch"),
            headphone_profiles: map.contains_key("Headphone Profile"),
            headphone_virtualization: map.contains_key("Headphone Virtualization Switch"),
            speaker_distances: map.contains_key("Front Left Speaker Distance"),
            eq_pregain: map.contains_key("EQ Pre-gain Volume"),
            alsa_oncard_rgb: map.contains_key("AE-5 On-Card LEDs")
                || map.contains_key("LED Internal Colors"),
            alsa_strip_rgb: map.contains_key("AE-5 LED Strip")
                || map.contains_key("LED External Colors"),
            helper_rgb_available,
            ac3_encoder_ready: ac3_ready,
            dts_encoder_ready: dts_ready,
        };

        let jacks = JackStatus {
            headphone: Self::read_bool(
                &hctl,
                &map,
                &["Headphone Jack", "Card Headphone Headset-out Plugged"],
                false,
            ),
            line_out_front: Self::read_bool(&hctl, &map, &["Line Out Front Jack"], false),
            line_out_clfe: Self::read_bool(&hctl, &map, &["Line Out CLFE Jack"], false),
            mic: Self::read_bool(
                &hctl,
                &map,
                &["Mic Jack", "Card Line-in Mic-in Plugged"],
                false,
            ),
        };

        let (sv_mode, sv_modes) = Self::read_enum(
            &hctl,
            &map,
            &["FX: Smart Volume Setting", "FX Smart Volume Mode"],
        )
        .unwrap_or((0, vec!["Normal".into(), "Loud".into(), "Night".into()]));

        let sbx = SbxState {
            enabled: Self::read_bool(
                &hctl,
                &map,
                &["Enable OutFX Playback Switch", "SBX Switch"],
                true,
            ),
            surround_on: Self::read_bool(
                &hctl,
                &map,
                &["FX: Surround Playback Switch", "FX Surround Switch"],
                false,
            ),
            surround: Self::read_int_info(
                &hctl,
                &map,
                &["FX: Surround Playback Volume", "FX Surround Volume"],
            )
            .map(|(v, _, _)| v[0])
            .unwrap_or(0),
            crystalizer_on: Self::read_bool(
                &hctl,
                &map,
                &["FX: Crystalizer Playback Switch", "FX Crystalizer Switch"],
                false,
            ),
            crystalizer: Self::read_int_info(
                &hctl,
                &map,
                &["FX: Crystalizer Playback Volume", "FX Crystalizer Volume"],
            )
            .map(|(v, _, _)| v[0])
            .unwrap_or(0),
            bass_on: Self::read_bool(
                &hctl,
                &map,
                &["FX: X-Bass Playback Switch", "FX Bass Switch"],
                false,
            ),
            bass: Self::read_int_info(
                &hctl,
                &map,
                &["FX: X-Bass Playback Volume", "FX Bass Volume"],
            )
            .map(|(v, _, _)| v[0])
            .unwrap_or(0),
            bass_crossover: Self::read_int_info(
                &hctl,
                &map,
                &["FX: X-Bass Crossover Playback Volume", "FX Bass Crossover"],
            )
            .map(|(v, _, max)| if max == 100 { v[0] * 10 } else { v[0] })
            .unwrap_or(80),
            smart_vol_on: Self::read_bool(
                &hctl,
                &map,
                &["FX: Smart Volume Playback Switch", "FX Smart Volume Switch"],
                false,
            ),
            smart_vol: Self::read_int_info(
                &hctl,
                &map,
                &["FX: Smart Volume Playback Volume", "FX Smart Volume Volume"],
            )
            .map(|(v, _, _)| v[0])
            .unwrap_or(0),
            smart_vol_mode: sv_mode,
            smart_vol_modes: sv_modes,
            dialog_plus_on: Self::read_bool(
                &hctl,
                &map,
                &["FX: Dialog Plus Playback Switch", "FX Dialog Plus Switch"],
                false,
            ),
            dialog_plus: Self::read_int_info(
                &hctl,
                &map,
                &["FX: Dialog Plus Playback Volume", "FX Dialog Plus Volume"],
            )
            .map(|(v, _, _)| v[0])
            .unwrap_or(0),
            scout_mode: Self::read_bool(&hctl, &map, &["Scout Mode Switch"], false),
        };

        let (preset_index, presets) = Self::read_enum(
            &hctl,
            &map,
            &["FX: Equalizer Preset Switch", "EQ Preset"],
        )
        .unwrap_or((0, vec!["Flat".into()]));

        let mut bands_db = [0.0f32; 10];
        for b in 0..10 {
            let n1 = format!("EQ Band{} Playback Volume", b);
            let n2 = format!("EQ Band{} Volume", b);
            if let Some((vals, min, max)) = Self::read_int_info(&hctl, &map, &[&n1, &n2]) {
                let cur = vals[0];
                bands_db[b] = if max == 48 && min == 0 {
                    (cur - 24) as f32
                } else if max == 240 && min == 0 {
                    (cur - 120) as f32 / 5.0
                } else {
                    let mid = (min + max) as f32 / 2.0;
                    let half = ((max - min) as f32 / 2.0).max(1.0);
                    ((cur as f32 - mid) / half) * 24.0
                };
            }
        }
        let pregain_db = Self::read_int_info(&hctl, &map, &["EQ Pre-gain Volume"])
            .map(|(vals, min, max)| {
                let mid = (min + max) as f32 / 2.0;
                (vals[0] as f32 - mid) * 0.5
            })
            .unwrap_or(0.0);

        let eq = EqState {
            enabled: Self::read_bool(
                &hctl,
                &map,
                &["FX: Equalizer Playback Switch", "EQ Switch"],
                false,
            ),
            preset_index,
            presets,
            bands_db,
            pregain_db,
            dsp_synced,
        };

        let (master_vol, master_max, master_db) =
            Self::read_int_info(&hctl, &map, &["Master Playback Volume"])
                .map(|(v, _min, max)| {
                    let cur = v[0];
                    let db = if max == 254 {
                        (cur - 254) as f32 * 0.5
                    } else {
                        (cur - max) as f32
                    };
                    (cur, max, db)
                })
                .unwrap_or((80, 99, -19.0));

        let master_muted = !Self::read_bool(&hctl, &map, &["Master Playback Switch"], true);
        let pcm_volume = Self::read_int_info(&hctl, &map, &["PCM Playback Volume"])
            .map(|(v, _, _)| v[0])
            .unwrap_or(255);

        let (output_select, output_options) =
            Self::read_enum(&hctl, &map, &["Output Select", "Head Unit Output"]).unwrap_or((
                1,
                vec!["Speakers".into(), "Headphone".into()],
            ));

        let (hp_gain, hp_gain_opts) =
            Self::read_enum(&hctl, &map, &["AE-5: Headphone Gain", "Headphone Gain"]).unwrap_or((
                0,
                vec![
                    "Low (16-31 Ohms)".into(),
                    "Medium (32-149 Ohms)".into(),
                    "High (150-600 Ohms)".into(),
                ],
            ));

        let (dac_filter, dac_filter_opts) =
            Self::read_enum(&hctl, &map, &["AE-5: Sound Filter", "DAC Filter"]).unwrap_or((
                1,
                vec![
                    "Slow Roll Off".into(),
                    "Minimum Phase".into(),
                    "Fast Roll Off".into(),
                ],
            ));

        let (hp_prof, hp_prof_opts) =
            Self::read_enum(&hctl, &map, &["Headphone Profile"]).unwrap_or((0, vec!["Off".into()]));

        let (surr_cfg, surr_cfg_opts) =
            Self::read_enum(&hctl, &map, &["Surround Channel Config", "Speaker Config"]).unwrap_or(
                (
                    0,
                    vec![
                        "2.0".into(),
                        "2.1".into(),
                        "4.0".into(),
                        "4.1".into(),
                        "5.1".into(),
                    ],
                ),
            );

        let front_vol = Self::read_int_info(&hctl, &map, &["Front Playback Volume"])
            .map(|(v, _, _)| [v[0], *v.get(1).unwrap_or(&v[0])])
            .unwrap_or([90, 90]);
        let surround_vol = Self::read_int_info(&hctl, &map, &["Surround Playback Volume"])
            .map(|(v, _, _)| [v[0], *v.get(1).unwrap_or(&v[0])])
            .unwrap_or([90, 90]);
        let center_vol = Self::read_int_info(&hctl, &map, &["Center Playback Volume"])
            .map(|(v, _, _)| v[0])
            .unwrap_or(90);
        let lfe_vol = Self::read_int_info(&hctl, &map, &["LFE Playback Volume"])
            .map(|(v, _, _)| v[0])
            .unwrap_or(90);

        let dist_names = [
            "Front Left Speaker Distance",
            "Front Right Speaker Distance",
            "Center Speaker Distance",
            "Subwoofer Speaker Distance",
            "Rear Left Speaker Distance",
            "Rear Right Speaker Distance",
        ];
        let mut speaker_distances_cm = [100i64; 6];
        for (i, &dn) in dist_names.iter().enumerate() {
            if let Some((v, _, _)) = Self::read_int_info(&hctl, &map, &[dn]) {
                speaker_distances_cm[i] = v[0];
            }
        }

        // PCM ist ein Software-Regler vor der Karte (0,2 dB je Schritt), Front sitzt auf
        // demselben Wandler wie der Kopfhoerer und wird vom Master zusaetzlich verschoben.
        let pcm_db = (pcm_volume - 255) as f32 * 0.2;
        let front_db = if self.card.backend == DriverBackend::StockCa0132 {
            (front_vol[0].max(front_vol[1]) - 90) as f32
        } else {
            0.0
        };

        let output = OutputState {
            master_volume: master_vol,
            master_max,
            master_db,
            master_muted,
            pcm_volume,
            level_db: master_db + pcm_db + front_db,
            output_select,
            output_options,
            auto_detect: Self::read_bool(
                &hctl,
                &map,
                &["HP/Speaker Auto Detect Playback Switch", "Head Unit Auto Switch"],
                false,
            ),
            headphone_gain: hp_gain,
            headphone_gain_options: hp_gain_opts,
            dac_filter,
            dac_filter_options: dac_filter_opts,
            direct_mode: Self::read_bool(&hctl, &map, &["Direct Mode Switch"], false),
            headphone_virtualization: Self::read_bool(
                &hctl,
                &map,
                &["Headphone Virtualization Switch"],
                false,
            ),
            line_out_virtualization: Self::read_bool(
                &hctl,
                &map,
                &["Line Out Virtualization Switch"],
                false,
            ),
            headphone_profile: hp_prof,
            headphone_profile_options: hp_prof_opts,
            surround_config: surr_cfg,
            surround_config_options: surr_cfg_opts,
            full_range_front: Self::read_bool(&hctl, &map, &["Full-Range Front Speakers"], false),
            full_range_rear: Self::read_bool(&hctl, &map, &["Full-Range Rear Speakers"], false),
            bass_redirection: Self::read_bool(
                &hctl,
                &map,
                &["Bass Redirection", "Bass Redirect Switch"],
                false,
            ),
            bass_redirection_crossover: Self::read_int_info(
                &hctl,
                &map,
                &["Bass Redirection Crossover", "Bass Redirect Crossover"],
            )
            .map(|(v, _, max)| if max == 100 { (v[0] + 1) * 10 } else { v[0] })
            .unwrap_or(80),
            front_vol,
            front_on: Self::read_bool(&hctl, &map, &["Front Playback Switch"], true),
            surround_vol,
            surround_on: Self::read_bool(&hctl, &map, &["Surround Playback Switch"], false),
            center_vol,
            center_on: Self::read_bool(&hctl, &map, &["Center Playback Switch"], false),
            lfe_vol,
            lfe_on: Self::read_bool(&hctl, &map, &["LFE Playback Switch"], false),
            optical_out: Self::read_bool(
                &hctl,
                &map,
                &["IEC958 Playback Switch", "Optical Out Playback Switch"],
                false,
            ),
            optical_default_pcm: Self::read_bool(
                &hctl,
                &map,
                &["IEC958 Default PCM Playback Switch"],
                false,
            ),
            optical_mirror: Self::read_bool(&hctl, &map, &["Optical Out Mirror Switch"], false),
            speaker_distances_cm,
        };

        let (mic_boost, mic_boost_options) =
            Self::read_enum(&hctl, &map, &["Mic Boost Capture Switch"]).unwrap_or_else(|| {
                let raw_v = Self::read_int_info(&hctl, &map, &["Mic Gain Capture Volume"])
                    .map(|(v, _, _)| v[0] as usize)
                    .unwrap_or(0);
                (
                    raw_v,
                    vec!["0 dB".into(), "+10 dB".into(), "+20 dB".into(), "+30 dB".into()],
                )
            });

        let (input_source, input_source_options) =
            Self::read_enum(&hctl, &map, &["Input Source", "Multipurpose Input Select"]).unwrap_or(
                (
                    0,
                    vec![
                        "Microphone".into(),
                        "Line In".into(),
                        "Front Microphone".into(),
                    ],
                ),
            );

        let (voice_fx, voice_fx_options) =
            Self::read_enum(&hctl, &map, &["VoiceFX Capture Switch", "Voice Morphing Capture Enum"])
                .unwrap_or((0, vec!["Neutral".into()]));

        let mic = MicState {
            capture_volume: Self::read_int_info(&hctl, &map, &["Capture Volume"])
                .map(|(v, _, _)| v[0])
                .unwrap_or(90),
            capture_muted: !Self::read_bool(&hctl, &map, &["Capture Switch"], true),
            mic_boost,
            mic_boost_options,
            input_source,
            input_source_options,
            infx_enabled: Self::read_bool(
                &hctl,
                &map,
                &["Enable InFX Capture Switch", "Voice Clarity Capture Switch"],
                false,
            ),
            noise_reduction: Self::read_bool(
                &hctl,
                &map,
                &["FX: Noise Reduction Capture Switch", "Noise Reduction Capture Switch"],
                false,
            ),
            noise_reduction_level: Self::read_int_info(
                &hctl,
                &map,
                &["Noise Reduction Capture Volume"],
            )
            .map(|(v, _, _)| v[0])
            .unwrap_or(50),
            mic_svm: Self::read_bool(
                &hctl,
                &map,
                &["FX: Mic SVM Capture Switch", "Mic Smart Volume Capture Switch"],
                false,
            ),
            svm_level: Self::read_int_info(&hctl, &map, &["SVM Level Capture Volume"])
                .map(|(v, _, _)| v[0])
                .unwrap_or(74),
            voice_focus: Self::read_bool(
                &hctl,
                &map,
                &["FX: Voice Focus Capture Switch", "Voice Focus Capture Switch"],
                false,
            ),
            wedge_angle: Self::read_int_info(&hctl, &map, &["Wedge Angle Capture Volume"])
                .map(|(v, _, _)| v[0].clamp(20, 180))
                .unwrap_or(60),
            voice_fx,
            voice_fx_options,
            mic_monitor: Self::read_bool(&hctl, &map, &["Mic Monitor Playback Switch"], false),
            what_u_hear_volume: Self::read_int_info(&hctl, &map, &["What U Hear Capture Volume"])
                .map(|(v, _, _)| v[0])
                .unwrap_or(90),
            what_u_hear_on: Self::read_bool(&hctl, &map, &["What U Hear Capture Switch"], true),
        };

        (caps, jacks, sbx, eq, output, mic)
    }

    pub fn dump_all_controls_text(&self) -> String {
        let Ok((hctl, raw)) = self.open_hctl() else {
            return "ALSA Control Device nicht erreichbar.".to_string();
        };
        let mut out = String::new();
        for elem in hctl.elem_iter() {
            if let Ok(id) = elem.get_id() {
                let name = id.get_name().unwrap_or("?");
                if let Ok(meta) = raw.query_meta(&id) {
                    out.push_str(&format!(
                        "{:?} | {} | {:?} (cnt={}, range={}..{})\n",
                        id.get_interface(),
                        name,
                        meta.etype,
                        meta.count,
                        meta.min,
                        meta.max
                    ));
                }
            }
        }
        out
    }
}

pub fn default_offline_hardware(
    helper_rgb_available: bool,
    ac3_ready: bool,
    dts_ready: bool,
) -> (DriverCapabilities, JackStatus, SbxState, EqState, OutputState, MicState) {
    (
        DriverCapabilities {
            direct_mode: false,
            scout_mode: false,
            optical_mirror: false,
            line_out_virtualization: false,
            mic_monitor: false,
            headphone_profiles: false,
            headphone_virtualization: false,
            speaker_distances: false,
            eq_pregain: false,
            alsa_oncard_rgb: false,
            alsa_strip_rgb: false,
            helper_rgb_available,
            ac3_encoder_ready: ac3_ready,
            dts_encoder_ready: dts_ready,
        },
        JackStatus {
            headphone: false,
            line_out_front: false,
            line_out_clfe: false,
            mic: false,
        },
        SbxState {
            enabled: false,
            surround_on: false,
            surround: 0,
            crystalizer_on: false,
            crystalizer: 0,
            bass_on: false,
            bass: 0,
            bass_crossover: 80,
            smart_vol_on: false,
            smart_vol: 0,
            smart_vol_mode: 0,
            smart_vol_modes: vec!["Normal".into(), "Loud".into(), "Night".into()],
            dialog_plus_on: false,
            dialog_plus: 0,
            scout_mode: false,
        },
        EqState {
            enabled: false,
            preset_index: 0,
            presets: vec!["Flat".into()],
            bands_db: [0.0; 10],
            pregain_db: 0.0,
            dsp_synced: false,
        },
        OutputState {
            master_volume: 0,
            master_max: 99,
            master_db: -99.0,
            master_muted: true,
            pcm_volume: 255,
            level_db: -99.0,
            output_select: 1,
            output_options: vec!["Speakers".into(), "Headphone".into()],
            auto_detect: false,
            headphone_gain: 0,
            headphone_gain_options: vec![
                "Low (16-31 Ohms)".into(),
                "Medium (32-149 Ohms)".into(),
                "High (150-600 Ohms)".into(),
            ],
            dac_filter: 1,
            dac_filter_options: vec![
                "Slow Roll Off".into(),
                "Minimum Phase".into(),
                "Fast Roll Off".into(),
            ],
            direct_mode: false,
            headphone_virtualization: false,
            line_out_virtualization: false,
            headphone_profile: 0,
            headphone_profile_options: vec!["Off".into()],
            surround_config: 0,
            surround_config_options: vec![
                "2.0".into(),
                "2.1".into(),
                "4.0".into(),
                "4.1".into(),
                "5.1".into(),
            ],
            full_range_front: false,
            full_range_rear: false,
            bass_redirection: false,
            bass_redirection_crossover: 80,
            front_vol: [90, 90],
            front_on: false,
            surround_vol: [0, 0],
            surround_on: false,
            center_vol: 0,
            center_on: false,
            lfe_vol: 0,
            lfe_on: false,
            optical_out: false,
            optical_default_pcm: false,
            optical_mirror: false,
            speaker_distances_cm: [100; 6],
        },
        MicState {
            capture_volume: 0,
            capture_muted: true,
            mic_boost: 0,
            mic_boost_options: vec!["0 dB".into(), "10 dB".into(), "20 dB".into(), "30 dB".into()],
            input_source: 0,
            input_source_options: vec![
                "Microphone".into(),
                "Line In".into(),
                "Front Microphone".into(),
            ],
            infx_enabled: false,
            noise_reduction: false,
            noise_reduction_level: 50,
            mic_svm: false,
            svm_level: 74,
            voice_focus: false,
            wedge_angle: 60,
            voice_fx: 0,
            voice_fx_options: vec!["Neutral".into()],
            mic_monitor: false,
            what_u_hear_volume: 90,
            what_u_hear_on: false,
        },
    )
}
