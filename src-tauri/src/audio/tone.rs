//! Testton zum Einstellen und Pruefen: Sinus, Durchlauf, rosa Rauschen, auch einzeln links und
//! rechts. Er laeuft ueber den Ausgang der AE-5, also durch EQ, Effekte und Lautstaerke.

use crate::audio::pipewire::{find_ae5_sink, tool};
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::thread;

const RATE: f32 = 48000.0;
const BLOCK: usize = 480;
/// Lauter wird der Testton nie, egal was von der Oberflaeche kommt.
const LOUDEST_DB: f32 = -20.0;
/// Nach fuenf Minuten ist Schluss, falls jemand ihn vergisst.
const LONGEST: usize = 5 * 60 * 100;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ToneSettings {
    /// "sinus", "durchlauf" oder "rauschen"
    pub kind: String,
    pub hz: f32,
    /// Effektivwert in dBFS
    pub db: f32,
    /// "beide", "links", "rechts" oder "gegen"
    pub side: String,
}

struct Maker {
    phase: f32,
    sweep: f32,
    level: f32,
    seed: u32,
    pink: [f32; 3],
}

impl Maker {
    fn new() -> Self {
        Self { phase: 0.0, sweep: 0.0, level: 0.0, seed: 0x9e37_79b9, pink: [0.0; 3] }
    }

    /// Ein Block Stereo. Lautstaerke und Seite gleiten, damit nichts knackt.
    fn block(&mut self, t: &ToneSettings, on: bool) -> Vec<u8> {
        let db = if t.db.is_finite() { t.db.clamp(-80.0, LOUDEST_DB) } else { -80.0 };
        let target = if on { 10f32.powf(db / 20.0) } else { 0.0 };
        let mut out = Vec::with_capacity(BLOCK * 8);
        for _ in 0..BLOCK {
            self.level += (target - self.level) * 0.004;
            let s = if t.kind == "rauschen" {
                self.noise()
            } else {
                let hz = if t.kind == "durchlauf" {
                    // 20 Hz bis 20 kHz in 20 Sekunden
                    self.sweep = (self.sweep + 1.0 / (RATE * 20.0)).fract();
                    20.0 * 1000f32.powf(self.sweep)
                } else {
                    t.hz.clamp(10.0, 20000.0)
                };
                self.phase = (self.phase + hz / RATE).fract();
                (self.phase * std::f32::consts::TAU).sin() * std::f32::consts::SQRT_2
            } * self.level;
            let (l, r) = match t.side.as_str() {
                "links" => (s, 0.0),
                "rechts" => (0.0, s),
                "gegen" => (s, -s),
                _ => (s, s),
            };
            out.extend_from_slice(&l.clamp(-0.9, 0.9).to_le_bytes());
            out.extend_from_slice(&r.clamp(-0.9, 0.9).to_le_bytes());
        }
        out
    }

    fn noise(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        let w = self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
        let [a, b, c] = &mut self.pink;
        *a = 0.99765 * *a + w * 0.0990460;
        *b = 0.96300 * *b + w * 0.2965164;
        *c = 0.57000 * *c + w * 1.0526913;
        (*a + *b + *c + w * 0.1848) * 0.576
    }
}

#[derive(Default)]
pub struct TonePlayer {
    now: Arc<Mutex<Option<ToneSettings>>>,
    busy: Arc<Mutex<()>>,
}

impl TonePlayer {
    /// Startet oder veraendert den Ton, None beendet ihn.
    pub fn set(&self, t: Option<ToneSettings>, pci_bdf: &str) -> Result<()> {
        let start = t.is_some() && {
            let mut now = self.now.lock().unwrap();
            let idle = now.is_none();
            now.clone_from(&t);
            idle
        };
        if t.is_none() {
            *self.now.lock().unwrap() = None;
        }
        if !start {
            return Ok(());
        }
        let run = || -> Result<_> {
            let (sink, _) = find_ae5_sink(pci_bdf).ok_or_else(|| anyhow!("PipeWire hat gerade keinen Ausgang für die AE-5."))?;
            let mut child = tool("pacat")
                .args(["--playback", "--raw", "--format=float32le", "--rate=48000", "--channels=2", "--latency-msec=40"])
                .args(["--client-name=AE5 Studio", "--stream-name=Testton", "-d", &sink])
                .stdin(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()?;
            let pipe = child.stdin.take().ok_or_else(|| anyhow!("pacat nimmt keinen Ton an."))?;
            Ok((child, pipe))
        };
        let (mut child, mut pipe) = match run() {
            Ok(v) => v,
            Err(e) => {
                *self.now.lock().unwrap() = None;
                return Err(e);
            }
        };
        let (now, busy) = (Arc::clone(&self.now), Arc::clone(&self.busy));
        thread::spawn(move || {
            let _one = busy.lock().unwrap();
            let mut maker = Maker::new();
            let mut last = None;
            for _ in 0..LONGEST {
                let Some(t) = now.lock().unwrap().clone() else { break };
                if pipe.write_all(&maker.block(&t, true)).is_err() {
                    break;
                }
                last = Some(t);
            }
            *now.lock().unwrap() = None;
            if let Some(t) = last {
                for _ in 0..12 {
                    let _ = pipe.write_all(&maker.block(&t, false));
                }
            }
            drop(pipe);
            let _ = child.wait();
        });
        Ok(())
    }

    pub fn playing(&self) -> bool {
        self.now.lock().unwrap().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(kind: &str, db: f32, side: &str) -> (f32, f32) {
        let t = ToneSettings { kind: kind.into(), hz: 1000.0, db, side: side.into() };
        let mut m = Maker::new();
        (0..20).for_each(|_| drop(m.block(&t, true)));
        let (mut l, mut r, mut n) = (0.0f64, 0.0f64, 0.0);
        for _ in 0..400 {
            for f in m.block(&t, true).chunks_exact(8) {
                l += (f32::from_le_bytes(f[..4].try_into().unwrap()) as f64).powi(2);
                r += (f32::from_le_bytes(f[4..].try_into().unwrap()) as f64).powi(2);
                n += 1.0;
            }
        }
        ((10.0 * (l / n).log10()) as f32, (10.0 * (r / n + 1e-20).log10()) as f32)
    }

    #[test]
    fn level_and_side_are_right_and_never_too_loud() {
        for kind in ["sinus", "durchlauf", "rauschen"] {
            let (l, r) = rms(kind, -40.0, "beide");
            assert!((l + 40.0).abs() < 1.0 && l == r, "{kind}: {l}");
        }
        assert!(rms("sinus", -40.0, "links").1 < -150.0);
        assert!(rms("sinus", 6.0, "beide").0 < LOUDEST_DB + 0.1);
    }
}
