//! "Mich selbst hoeren" auf drei Wegen: das Mikrofon an der AE-5 mischt der DSP, ein USB-Mikrofon geht
//! am kurzen Weg durch PipeWire, und mit einem Kabel vom Mikrofon in den Line-Eingang mischt wieder
//! der DSP. Es laeuft immer nur einer.

use super::loopback::{filter_path, Loopback, LOUDEST_DB, QUIETEST_DB};
use super::monitor::MicMonitor;
use super::{delay, pipewire};
use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

const HOLD: Duration = Duration::from_secs(4);
pub const BUFFERS: [u32; 4] = [32, 64, 128, 256];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Way {
    /// Mikrofon steckt in der AE-5
    Karte,
    Usb,
    /// Mikrofon mit eigenem Kopfhoererausgang, von dort per Kabel in den Line-Eingang
    Kabel,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ListenSettings {
    /// None = noch nie gewaehlt
    pub way: Option<Way>,
    /// PipeWire-Name des USB-Mikrofons, leer = das Standardmikrofon
    pub source: String,
    pub db: f32,
    /// Puffer in Werten bei 48 kHz
    pub buffer: u32,
    /// Rauschunterdrueckung, nur beim USB-Mikrofon
    pub denoise: bool,
    /// 1 = leicht, 2 = mittel, 3 = stark
    pub strength: u32,
}

impl Default for ListenSettings {
    fn default() -> Self {
        Self { way: None, source: String::new(), db: 0.0, buffer: 128, denoise: false, strength: 2 }
    }
}

impl ListenSettings {
    pub fn tidy(mut self) -> Self {
        self.db = if self.db.is_finite() { self.db.clamp(QUIETEST_DB + 10.0, LOUDEST_DB) } else { 0.0 };
        if !BUFFERS.contains(&self.buffer) {
            self.buffer = Self::default().buffer;
        }
        self.strength = self.strength.clamp(1, 3);
        self
    }

    /// 0 = aus
    pub fn noise(&self) -> u32 {
        if self.denoise { self.strength } else { 0 }
    }
}

/// Mikrofon, das nicht an der AE-5 haengt
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mic {
    pub name: String,
    pub text: String,
    pub muted: bool,
    #[serde(skip)]
    pub device: Option<(i32, u32)>,
}

/// Das gemerkte Mikrofon, sonst das Standardmikrofon, sonst irgendeins
pub fn pick_mic<'a>(mics: &'a [Mic], wanted: &str, default: &str) -> Option<&'a Mic> {
    let named = |n: &str| mics.iter().find(|m| m.name == n);
    named(wanted).or_else(|| named(default)).or_else(|| mics.first())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListenState {
    pub on: bool,
    pub way: Way,
    pub source: String,
    pub mics: Vec<Mic>,
    pub db: f32,
    pub buffer: u32,
    pub denoise: bool,
    pub strength: u32,
    /// false = der Filter fehlt oder PipeWire kann ihn nicht laden
    pub has_filter: bool,
    /// aus den Puffern gerechnet, nur beim USB-Mikrofon
    pub delay_ms: Option<f32>,
    /// mit Klicks am Mikrofon gemessen
    pub measured_ms: Option<f32>,
}

#[derive(Default)]
pub struct Listening {
    dsp: MicMonitor,
    usb: Mutex<Option<Loopback>>,
    /// Ergebnis der letzten Messung, gilt nur fuer dieses Mikrofon und diesen Puffer
    measured: Mutex<Option<f32>>,
    measuring: Mutex<()>,
}

impl Listening {
    pub fn is_on(&self) -> bool {
        self.dsp.is_on() || self.usb.lock().unwrap().is_some()
    }

    pub fn start_dsp(&self, card: i32, bdf: &str) -> Result<()> {
        self.stop();
        self.dsp.start(card, bdf)
    }

    pub fn start_usb(&self, want: &ListenSettings, card: i32, bdf: &str) -> Result<()> {
        self.stop();
        let mut slot = self.usb.lock().unwrap();
        let (mics, default) = pipewire::other_mics(bdf);
        let mic = pick_mic(&mics, &want.source, &default).ok_or_else(|| anyhow!("Es ist kein USB-Mikrofon angeschlossen."))?;
        let (sink, _) = pipewire::find_ae5_sink(bdf).ok_or_else(|| anyhow!("PipeWire hat gerade keinen Ausgang für die AE-5."))?;
        *slot = Some(Loopback::start(&mic.name, &sink, card, mic.device, want, filter_path().as_deref())?);
        Ok(())
    }

    pub fn stop(&self) {
        self.dsp.stop();
        *self.usb.lock().unwrap() = None;
    }

    /// Beenden, wenn einer der beteiligten Teile weg ist. true = es hat gepfiffen
    pub fn check(&self) -> bool {
        self.dsp.check();
        let mut usb = self.usb.lock().unwrap();
        let howled = usb.as_ref().is_some_and(Loopback::howled);
        if howled || usb.as_mut().is_some_and(Loopback::broken) {
            *usb = None;
        }
        howled
    }

    /// Was sich im laufenden Betrieb aendern laesst
    pub fn adjust(&self, want: &ListenSettings) {
        if let Some(l) = &*self.usb.lock().unwrap() {
            l.set_db(want.db);
            l.set_noise(want.noise());
        }
    }

    pub fn has_filter(&self) -> bool {
        let running = self.usb.try_lock().ok().and_then(|l| l.as_ref().map(|l| l.has_filter));
        running.unwrap_or_else(|| filter_path().is_some())
    }

    pub fn forget_measurement(&self) {
        *self.measured.lock().unwrap() = None;
    }

    pub fn measured_ms(&self) -> Option<f32> {
        *self.measured.lock().unwrap()
    }

    pub fn delay_ms(&self) -> Option<f32> {
        self.usb.try_lock().ok()?.as_ref()?.delay_ms()
    }

    /// Spitze seit der letzten Abfrage, None = Mithoeren ist aus
    pub fn level(&self) -> Option<f32> {
        if let Ok(usb) = self.usb.try_lock() {
            if let Some(l) = &*usb {
                return Some(l.level());
            }
        }
        self.dsp.level()
    }

    /// Solange gemessen wird, bleibt der Weg leise.
    pub fn measure(&self, bdf: &str) -> Result<()> {
        let Ok(_one) = self.measuring.try_lock() else { bail!("Die Messung läuft schon.") };
        let Some(quiet) = self.usb.lock().unwrap().as_ref().map(Loopback::quiet) else {
            bail!("Zum Messen muss das USB-Mikrofon mitlaufen.")
        };
        let (sink, _) = pipewire::find_ae5_sink(bdf).ok_or_else(|| anyhow!("PipeWire hat gerade keinen Ausgang für die AE-5."))?;
        // Zeit, den Kopfhoerer ans Mikrofon zu halten und danach wieder aufzusetzen. Solange beides so
        // nah beieinander ist, wuerde es in normaler Lautstaerke pfeifen.
        thread::sleep(HOLD);
        let res = delay::measure(&sink);
        thread::spawn(move || {
            thread::sleep(HOLD);
            drop(quiet);
        });
        *self.measured.lock().unwrap() = Some(res?);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_stay_in_bounds() {
        let s = ListenSettings { db: 90.0, buffer: 7, strength: 9, ..Default::default() }.tidy();
        assert_eq!((s.db, s.buffer, s.strength), (LOUDEST_DB, 128, 3));
        assert_eq!(s.noise(), 0, "aus, solange niemand sie einschaltet");
        assert_eq!(ListenSettings { denoise: true, ..Default::default() }.noise(), 2);
        assert_eq!(ListenSettings { db: f32::NAN, ..Default::default() }.tidy().db, 0.0);
        let old: ListenSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(old, ListenSettings::default());
        assert_eq!(serde_json::to_string(&Way::Usb).unwrap(), "\"usb\"");
    }

    #[test]
    fn the_remembered_microphone_comes_first() {
        let mic = |n: &str| Mic { name: n.into(), text: n.into(), muted: false, device: None };
        let all = [mic("kamera"), mic("fox")];
        assert_eq!(pick_mic(&all, "fox", "kamera").unwrap().name, "fox");
        assert_eq!(pick_mic(&all, "weg", "fox").unwrap().name, "fox");
        assert_eq!(pick_mic(&all, "", "easyeffects_source").unwrap().name, "kamera");
        assert!(pick_mic(&[], "", "").is_none());
    }
}
