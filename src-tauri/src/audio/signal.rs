//! Messwerte wie an einem Studio-Messgeraet: Lautheit nach ITU-R BS.1770, Spitze zwischen den
//! Abtastwerten, Dynamik, Stereobild. Gerechnet bei 48 kHz.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};

/// Zehntelsekunde, daraus setzen sich die Fenster zusammen
const TENTH: usize = 4800;
const SILENCE: f32 = -120.0;

/// Zaehlt hoch, sobald jemand "Gesamt" neu beginnen laesst.
pub static RESTART: AtomicU32 = AtomicU32::new(0);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SignalInfo {
    /// Lautheit in LUFS: 0,4 s, 3 s und seit dem letzten Zuruecksetzen
    pub momentary: f32,
    pub short_term: f32,
    pub integrated: f32,
    /// hoechste Spitze zwischen den Abtastwerten seit dem Zuruecksetzen, dBTP
    pub true_peak: f32,
    /// Effektivwert ueber 3 s in dBFS, links und rechts
    pub rms_l: f32,
    pub rms_r: f32,
    /// Abstand zwischen Spitze und Effektivwert ueber 3 s
    pub crest: f32,
    /// 1 = links und rechts gleich, 0 = nichts gemeinsam, -1 = gegenphasig
    pub correlation: f32,
}

impl Default for SignalInfo {
    fn default() -> Self {
        Self {
            momentary: SILENCE,
            short_term: SILENCE,
            integrated: SILENCE,
            true_peak: SILENCE,
            rms_l: SILENCE,
            rms_r: SILENCE,
            crest: 0.0,
            correlation: 0.0,
        }
    }
}

/// Filter zweiter Ordnung in transponierter Direktform II
#[derive(Clone, Copy, Default)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Biquad {
    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// K-Bewertung fuer 48 kHz, Koeffizienten aus BS.1770
fn k_weighting() -> [Biquad; 2] {
    [
        Biquad {
            b: [1.53512485958697, -2.69169618940638, 1.19839281085285],
            a: [-1.69065929318241, 0.73248077421585],
            z: [0.0; 2],
        },
        Biquad {
            b: [1.0, -2.0, 1.0],
            a: [-1.99004745483398, 0.99007225036621],
            z: [0.0; 2],
        },
    ]
}

const PHASES: usize = 4;
const TAPS: usize = 16;

/// Vierfach-Ueberabtastung: sinc mit Blackman-Fenster, je Zwischenstelle 16 Werte
fn oversampler() -> [[f32; TAPS]; PHASES] {
    let mut h = [[0.0f32; TAPS]; PHASES];
    let n = (PHASES * TAPS) as f64;
    for (p, row) in h.iter_mut().enumerate() {
        for (t, v) in row.iter_mut().enumerate() {
            let i = (t * PHASES + p) as f64;
            let x = (i - n / 2.0) / PHASES as f64;
            let sinc = if x == 0.0 { 1.0 } else { (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x) };
            let w = std::f64::consts::TAU * i / n;
            *v = (sinc * (0.42 - 0.5 * w.cos() + 0.08 * (2.0 * w).cos())) as f32;
        }
        let sum: f32 = row.iter().sum();
        row.iter_mut().for_each(|v| *v /= sum);
    }
    h
}

#[derive(Clone, Copy, Default)]
struct Tenth {
    k: f64,
    square: [f64; 2],
    peak: f32,
}

pub struct SignalMeter {
    k: [[Biquad; 2]; 2],
    fir: [[f32; TAPS]; PHASES],
    line: [[f32; TAPS]; 2],
    at: usize,
    part: Tenth,
    count: usize,
    past: VecDeque<Tenth>,
    /// Haeufigkeit der 0,4-s-Bloecke von -70 bis +10 LUFS in Zehntelschritten
    hist: Vec<u32>,
    true_peak: f32,
    cross: [f64; 3],
    seen: u32,
    pub info: SignalInfo,
}

fn lufs(energy: f64) -> f32 {
    if energy <= 1e-12 { SILENCE } else { (-0.691 + 10.0 * energy.log10()) as f32 }
}
fn db(power: f64) -> f32 {
    if power <= 1e-12 { SILENCE } else { (10.0 * power.log10()) as f32 }
}

impl SignalMeter {
    pub fn new() -> Self {
        Self {
            k: [k_weighting(); 2],
            fir: oversampler(),
            line: [[0.0; TAPS]; 2],
            at: 0,
            part: Tenth::default(),
            count: 0,
            past: VecDeque::with_capacity(30),
            hist: vec![0; 800],
            true_peak: 0.0,
            cross: [0.0; 3],
            seen: RESTART.load(Ordering::Relaxed),
            info: SignalInfo::default(),
        }
    }

    pub fn push(&mut self, frames: impl Iterator<Item = [f32; 2]>) {
        let now = RESTART.load(Ordering::Relaxed);
        if now != self.seen {
            self.seen = now;
            self.hist.fill(0);
            self.true_peak = 0.0;
            self.info.integrated = SILENCE;
        }
        let mut sums = [0.0f64; 3];
        let mut n = 0.0;
        for s in frames {
            n += 1.0;
            for c in 0..2 {
                let x = s[c] as f64;
                self.part.square[c] += x * x;
                let [a, b] = &mut self.k[c];
                let y = b.run(a.run(x));
                self.part.k += y * y;
                self.line[c][self.at] = s[c];
                for row in &self.fir {
                    let mut v = 0.0;
                    for (t, h) in row.iter().enumerate() {
                        v += h * self.line[c][(self.at + TAPS - t) % TAPS];
                    }
                    self.part.peak = self.part.peak.max(v.abs());
                }
            }
            self.at = (self.at + 1) % TAPS;
            sums[0] += (s[0] * s[0]) as f64;
            sums[1] += (s[1] * s[1]) as f64;
            sums[2] += (s[0] * s[1]) as f64;
            self.count += 1;
            if self.count == TENTH {
                self.close_tenth();
            }
        }
        // rund 0,3 s traege, sonst zappelt der Zeiger
        let k = 1.0 - (-n / 14400.0f64).exp();
        for (a, s) in self.cross.iter_mut().zip(sums) {
            *a += (s / f64::max(n, 1.0) - *a) * k;
        }
        let both = (self.cross[0] * self.cross[1]).sqrt();
        self.info.correlation = if both > 1e-12 { ((self.cross[2] / both) as f32).clamp(-1.0, 1.0) } else { 0.0 };
    }

    fn close_tenth(&mut self) {
        let mut t = std::mem::take(&mut self.part);
        self.count = 0;
        t.k /= TENTH as f64;
        t.square = t.square.map(|s| s / TENTH as f64);
        self.true_peak = self.true_peak.max(t.peak);
        if self.past.len() == 30 {
            self.past.pop_front();
        }
        self.past.push_back(t);

        let mean = |n: usize, f: &dyn Fn(&Tenth) -> f64| {
            let n = n.min(self.past.len());
            self.past.iter().rev().take(n).map(f).sum::<f64>() / n as f64
        };
        let i = &mut self.info;
        i.momentary = lufs(mean(4, &|t| t.k));
        i.short_term = lufs(mean(30, &|t| t.k));
        i.rms_l = db(mean(30, &|t| t.square[0]));
        i.rms_r = db(mean(30, &|t| t.square[1]));
        let loud = mean(30, &|t| t.square[0].max(t.square[1]));
        let peak = self.past.iter().map(|t| t.peak).fold(0.0, f32::max) as f64;
        i.crest = if loud > 1e-10 { db(peak * peak) - db(loud) } else { 0.0 };
        i.true_peak = db((self.true_peak as f64).powi(2));
        if self.past.len() >= 4 && i.momentary > -70.0 {
            let at = ((i.momentary + 70.0) * 10.0) as usize;
            self.hist[at.min(799)] += 1;
            i.integrated = integrated(&self.hist);
        }
    }
}

/// Mittel ueber alle Bloecke, ohne die, die 10 dB unter dem ersten Mittel liegen
fn integrated(hist: &[u32]) -> f32 {
    let mean = |from: f32| {
        let (mut e, mut n) = (0.0f64, 0u64);
        for (i, &c) in hist.iter().enumerate().filter(|(_, c)| **c > 0) {
            let l = i as f32 / 10.0 - 69.95;
            if l >= from {
                e += c as f64 * 10f64.powf((l as f64 + 0.691) / 10.0);
                n += c as u64;
            }
        }
        if n == 0 { SILENCE } else { lufs(e / n as f64) }
    };
    mean(mean(-70.0) - 10.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f64, amp: f32, phase: f64, seconds: usize, right: f32) -> SignalInfo {
        let mut m = SignalMeter::new();
        m.push((0..48000 * seconds).map(|i| {
            let s = (std::f64::consts::TAU * hz * i as f64 / 48000.0 + phase).sin() as f32 * amp;
            [s, s * right]
        }));
        m.info
    }

    #[test]
    fn loudness_matches_the_reference_tone() {
        // EBU Tech 3341, Fall 1: 1 kHz mit -23 dBFS auf beiden Seiten sind -23 LUFS
        let i = sine(1000.0, 10f32.powf(-23.0 / 20.0), 0.0, 5, 1.0);
        for v in [i.momentary, i.short_term, i.integrated] {
            assert!((v + 23.0).abs() < 0.1, "{v}");
        }
        assert!((i.rms_l + 26.01).abs() < 0.05 && (i.crest - 3.01).abs() < 0.1);
    }

    #[test]
    fn peaks_between_samples_are_found() {
        // Ein Viertel der Abtastrate, um 45 Grad verschoben: alle Abtastwerte liegen bei -3 dB
        let i = sine(12000.0, 1.0, std::f64::consts::FRAC_PI_4, 1, 1.0);
        assert!(i.true_peak.abs() < 0.3, "{}", i.true_peak);
    }

    #[test]
    fn stereo_image_has_a_sign() {
        assert!(sine(300.0, 0.5, 0.0, 1, 1.0).correlation > 0.99);
        assert!(sine(300.0, 0.5, 0.0, 1, -1.0).correlation < -0.99);
        assert_eq!(sine(300.0, 0.5, 0.0, 1, 0.0).correlation, 0.0);
    }
}
