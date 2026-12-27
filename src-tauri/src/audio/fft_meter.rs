use crate::health::known_bdf;
use crate::audio::pipewire::{find_ae5_monitor_source, tool};
use crate::audio::signal::{SignalInfo, SignalMeter};
use crate::hal::models::{AudioTelemetry, DspTelemetry};
use rustfft::{num_complex::Complex, Fft, FftPlanner};
use std::collections::VecDeque;
use std::io::Read;
use std::process::{Child, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::thread;
use std::time::{Duration, Instant};

pub const FFT_SIZE: usize = 4096;
/// Baender fuer die Lautheit
pub const NUM_BANDS: usize = 64;
/// Feinere Baender fuer die Anzeige. Unter `FINE_BELOW` rechnet eine doppelt so lange FFT,
/// sonst waere der Bass eine Treppe.
pub const NUM_SHOWN: usize = 128;
const LONG_FFT: usize = 8192;
const FINE_BELOW: f32 = 700.0;
pub const SAMPLE_RATE: f32 = 48000.0;
/// Neue Stereo-Abtastwerte je Durchlauf, rund 47 Durchlaeufe pro Sekunde
pub const CHUNK: usize = 1024;
/// Mittelung fuer die Lautheit: die letzten 1,5 s, danach ist ein Ton ganz vergessen. Ein
/// ausklingendes Mittel haelt laute Stellen und Einschaltknackse viel zu lange fest.
const MEAN_BLOCKS: usize = 70;
const F_MIN: f32 = 24.0;
const F_MAX: f32 = 19500.0;

#[derive(Debug, Clone, Default)]
pub struct AudioEnergy {
    pub bass: f32,
    pub mid: f32,
    pub high: f32,
    pub peak: f32,
}

/// Rechnet laufendes Stereo in Baender um: 128 schnelle fuer die Anzeige und 64 mit der echten
/// Leistung in dBFS fuer die Lautheit.
pub struct BandMeter {
    fft: Arc<dyn Fft<f32>>,
    long_fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    long_window: Vec<f32>,
    /// Anzeige: untere Kante, Mitte und obere Kante je Band in Hz
    shown_hz: Vec<(f32, f32, f32)>,
    /// je Band: erste und letzte Linie und der Anteil, der wirklich ins Band faellt
    bins: Vec<(usize, usize, f32)>,
    // Links als Realteil, rechts als Imaginaerteil: eine FFT liefert beide Kanaele, ohne dass
    // sich gegenphasige Anteile ausloeschen.
    ring: Vec<Complex<f32>>,
    buf: Vec<Complex<f32>>,
    long_buf: Vec<Complex<f32>>,
    pub shown: Vec<f32>,
    pub power: Vec<f32>,
    past: VecDeque<Vec<f32>>,
}

impl BandMeter {
    pub fn new() -> Self {
        let bin_hz = SAMPLE_RATE / FFT_SIZE as f32;
        let edge = |b: usize| F_MIN * (F_MAX / F_MIN).powf(b as f32 / NUM_BANDS as f32);
        let bins = (0..NUM_BANDS)
            .map(|b| {
                let (f0, f1) = (edge(b), edge(b + 1));
                let lo = ((f0 / bin_hz).floor() as usize).clamp(1, FFT_SIZE / 2 - 2);
                let hi = ((f1 / bin_hz).ceil() as usize).clamp(lo + 1, FFT_SIZE / 2 - 1);
                // Schmale Tiefbass-Baender teilen sich Linien: anteilig zaehlen, sonst waere
                // der Bass lauter als in Wirklichkeit.
                let share = ((f1 - f0) / ((hi - lo) as f32 * bin_hz)).min(1.0);
                (lo, hi, share)
            })
            .collect();
        Self {
            fft: FftPlanner::<f32>::new().plan_fft_forward(FFT_SIZE),
            long_fft: FftPlanner::<f32>::new().plan_fft_forward(LONG_FFT),
            window: hann(FFT_SIZE),
            long_window: hann(LONG_FFT),
            shown_hz: (0..NUM_SHOWN)
                .map(|b| {
                    let at = |x: f32| F_MIN * (F_MAX / F_MIN).powf(x / NUM_SHOWN as f32);
                    (at(b as f32), at(b as f32 + 0.5), at(b as f32 + 1.0))
                })
                .collect(),
            bins,
            ring: vec![Complex::default(); LONG_FFT],
            buf: vec![Complex::default(); FFT_SIZE],
            long_buf: vec![Complex::default(); LONG_FFT],
            shown: vec![0.0; NUM_SHOWN],
            power: vec![0.0; NUM_BANDS],
            past: VecDeque::with_capacity(MEAN_BLOCKS),
        }
    }

    pub fn push(&mut self, frames: &[Complex<f32>]) {
        let n = frames.len();
        self.ring.copy_within(n.., 0);
        self.ring[LONG_FFT - n..].copy_from_slice(frames);
        for ((b, r), w) in self.buf.iter_mut().zip(&self.ring[LONG_FFT - FFT_SIZE..]).zip(&self.window) {
            *b = r * w;
        }
        for ((b, r), w) in self.long_buf.iter_mut().zip(&self.ring).zip(&self.long_window) {
            *b = r * w;
        }
        self.fft.process(&mut self.buf);
        self.long_fft.process(&mut self.long_buf);

        // Mittel aus links und rechts; ein Sinus mit Vollausschlag auf beiden Kanaelen ergibt
        // zusammen 1,0. Die Summe der quadrierten Hann-Fensterwerte ist 3/8 * N.
        let mut block = if self.past.len() == MEAN_BLOCKS {
            self.past.pop_front().unwrap()
        } else {
            vec![0.0; NUM_BANDS]
        };
        let norm = 4.0 / (FFT_SIZE as f32 * FFT_SIZE as f32 * 0.375);
        for (i, &(lo, hi, share)) in self.bins.iter().enumerate() {
            let mut sum = 0.0f32;
            for k in lo..hi {
                sum += 0.25 * norm * (self.buf[k].norm_sqr() + self.buf[FFT_SIZE - k].norm_sqr());
            }
            block[i] = sum * share;
        }
        // Anzeige: -80 … 0 dB, zu den Hoehen hin leicht angehoben
        for (i, &(lo, mid, hi)) in self.shown_hz.iter().enumerate() {
            let buf = if mid < FINE_BELOW { &self.long_buf } else { &self.buf };
            let db = peak_db(buf, lo, mid, hi);
            let tilt = i as f32 / NUM_SHOWN as f32 * 5.5;
            let v = ((db + tilt + 80.0) / 80.0).clamp(0.0, 1.0);
            let k = if v > self.shown[i] { 0.65 } else { 0.18 };
            self.shown[i] += (v - self.shown[i]) * k;
        }
        self.past.push_back(block);
        let n = self.past.len() as f32;
        for (i, p) in self.power.iter_mut().enumerate() {
            *p = self.past.iter().map(|b| b[i]).sum::<f32>() / n;
        }
    }

    pub fn power_db(&self) -> Vec<f32> {
        self.power.iter().map(|p| rounded(10.0 * (p + 1e-12).log10(), 100.0)).collect()
    }

    /// Werte 0 … 1 fuer die Anzeige
    pub fn shown(&self) -> Vec<f32> {
        self.shown.iter().map(|v| rounded(*v, 1000.0)).collect()
    }
}

impl Default for BandMeter {
    fn default() -> Self {
        Self::new()
    }
}

fn hann(n: usize) -> Vec<f32> {
    (0..n).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()).collect()
}

/// Staerkste Linie zwischen `lo` und `hi`. Ist das Band schmaler als eine Linie, wird zwischen den
/// Nachbarn gemittelt, damit die Kurve im Bass weich bleibt.
fn peak_db(buf: &[Complex<f32>], lo: f32, mid: f32, hi: f32) -> f32 {
    let n = buf.len();
    let hz = SAMPLE_RATE / n as f32;
    let norm = 1.0 / (n as f32 * n as f32 * 0.375);
    let db = |k: usize| 10.0 * (norm * (buf[k].norm_sqr() + buf[n - k].norm_sqr()) + 1e-12).log10();
    let (a, b) = ((lo / hz).ceil() as usize, (hi / hz).floor() as usize);
    if a >= 1 && b > a {
        return (a..=b.min(n / 2 - 1)).map(db).fold(-120.0, f32::max);
    }
    let x = (mid / hz).max(1.0);
    let k = (x as usize).min(n / 2 - 2);
    let t = x - k as f32;
    db(k) * (1.0 - t) + db(k + 1) * t
}

/// 30-mal pro Sekunde gehen diese Zahlen als Text an die Oberflaeche: kurz halten.
fn rounded(v: f32, steps: f32) -> f32 {
    (v * steps).round() / steps
}

/// Spitzen und Mittelwerte neben den Baendern
struct Levels {
    hold: [f32; 2],
    rms: [f32; 2],
    clip_until: [Instant; 2],
    signal: SignalInfo,
    /// letzte Abtastwerte links/rechts fuer das Stereobild, nur solange es jemand sieht
    scope: Vec<i8>,
}

/// Der Bereich "Messen" ist offen und zeigt das Stereobild.
pub static SCOPE_OPEN: AtomicBool = AtomicBool::new(false);
const SCOPE_POINTS: usize = 256;

fn scope_points(frames: &[Complex<f32>]) -> Vec<i8> {
    let peak = frames.iter().map(|f| f.re.abs().max(f.im.abs())).fold(0.0, f32::max);
    if peak < 1e-5 {
        return Vec::new();
    }
    frames
        .iter()
        .step_by(CHUNK / SCOPE_POINTS)
        .flat_map(|f| [f.re, f.im].map(|v| (v / peak * 127.0) as i8))
        .collect()
}

/// Liest Stereo als float32 und meldet nach jedem Block den Stand, bis der Strom endet oder
/// `each` abwinkt.
fn measure(out: &mut impl Read, clip_at: f32, mut each: impl FnMut(&BandMeter, &Levels) -> bool) {
    let mut meter = BandMeter::new();
    let mut bytes = vec![0u8; CHUNK * 8];
    let mut frames = vec![Complex::<f32>::default(); CHUNK];
    let mut signal = SignalMeter::new();
    let mut lv = Levels {
        hold: [0.0; 2],
        rms: [0.0; 2],
        clip_until: [Instant::now(); 2],
        signal: SignalInfo::default(),
        scope: Vec::new(),
    };
    while out.read_exact(&mut bytes).is_ok() {
        let mut peak = [0.0f32; 2];
        let mut sum = [0.0f32; 2];
        for (f, b) in frames.iter_mut().zip(bytes.chunks_exact(8)) {
            let s = [
                f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                f32::from_le_bytes([b[4], b[5], b[6], b[7]]),
            ];
            for c in 0..2 {
                peak[c] = peak[c].max(s[c].abs());
                sum[c] += s[c] * s[c];
            }
            *f = Complex::new(s[0], s[1]);
        }
        for c in 0..2 {
            // sofort hoch, weich wieder herunter
            lv.hold[c] = peak[c].max(lv.hold[c] * 0.86 + peak[c] * 0.14);
            lv.rms[c] = (sum[c] / CHUNK as f32).sqrt();
            if peak[c] >= clip_at {
                lv.clip_until[c] = Instant::now() + Duration::from_millis(1200);
            }
        }
        meter.push(&frames);
        signal.push(frames.iter().map(|f| [f.re, f.im]));
        lv.signal = signal.info.clone();
        lv.scope = if SCOPE_OPEN.load(Ordering::Relaxed) { scope_points(&frames) } else { Vec::new() };
        if !each(&meter, &lv) {
            break;
        }
    }
}

/// Karte und Geraet der Aufnahme "What U Hear", etwa ("Creative", 2)
fn find_hear_device(pci_bdf: &str) -> Option<(String, u32)> {
    let dir = std::fs::read_dir(format!("/sys/bus/pci/devices/{pci_bdf}/sound")).ok()?;
    let card = dir
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .find(|n| n.starts_with("card"))?;
    let id = std::fs::read_to_string(format!("/proc/asound/{card}/id")).ok()?;
    let dev = (0..12).find(|d| {
        std::fs::read_to_string(format!("/proc/asound/{card}/pcm{d}c/info"))
            .is_ok_and(|i| i.contains("What U Hear"))
    })?;
    Some((id.trim().to_string(), dev))
}

pub struct FftMeterHandle {
    pub latest: Arc<Mutex<AudioTelemetry>>,
    pub energy: Arc<Mutex<AudioEnergy>>,
    running: Arc<AtomicBool>,
    hear: Arc<Hear>,
}

/// Zweite Messung: der Ton nach EQ und Effekten, vor dem Lautstaerkeregler
#[derive(Default)]
struct Hear {
    latest: Mutex<Option<DspTelemetry>>,
    /// vom Nutzer gewuenscht
    wanted: AtomicBool,
    /// die App braucht das Geraet gerade selbst (optische Ausgabe, Neustart der Karte)
    held: AtomicBool,
    open: AtomicBool,
    /// Geraet laesst sich nicht oeffnen, meist weil ein anderes Programm aufnimmt
    blocked: AtomicBool,
}

impl Hear {
    fn may_run(&self) -> bool {
        self.wanted.load(Ordering::Relaxed) && !self.held.load(Ordering::Relaxed)
    }
}

fn idle(label: &str) -> AudioTelemetry {
    AudioTelemetry {
        spectrum: vec![0.0; NUM_SHOWN],
        peak_l: 0.0,
        peak_r: 0.0,
        rms_l: 0.0,
        rms_r: 0.0,
        clip_l: false,
        clip_r: false,
        bands_db: vec![-120.0; NUM_BANDS],
        from_ae5: false,
        source_label: label.to_string(),
        active: false,
        signal: SignalInfo::default(),
        scope: Vec::new(),
        dsp: None,
        dsp_blocked: false,
        listen: None,
    }
}

fn record(target: &str) -> std::io::Result<Child> {
    tool("parecord")
        .args([
            "--raw",
            "--format=float32le",
            "--rate=48000",
            "--channels=2",
            "--latency-msec=20",
            "--client-name=AE5 Studio",
            "--stream-name=Pegelanzeige",
            "-d",
            target,
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
}

fn record_hear(card: &str, dev: u32) -> std::io::Result<Child> {
    tool("arecord")
        .args(["-q", "-D", &format!("plughw:CARD={card},DEV={dev}")])
        .args(["-t", "raw", "-f", "FLOAT_LE", "-c", "2", "-r", "48000"])
        .args(["--period-time=20000", "--buffer-time=160000"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
}

impl FftMeterHandle {
    pub fn start(hear_wanted: bool) -> Self {
        let latest = Arc::new(Mutex::new(idle("")));
        let energy = Arc::new(Mutex::new(AudioEnergy::default()));
        let running = Arc::new(AtomicBool::new(true));
        let hear = Arc::new(Hear::default());
        hear.wanted.store(hear_wanted, Ordering::Relaxed);

        {
            let (latest, energy, running) =
                (Arc::clone(&latest), Arc::clone(&energy), Arc::clone(&running));
            thread::spawn(move || {
                while running.load(Ordering::Relaxed) {
                    let Some((target, label, from_ae5)) = find_ae5_monitor_source(&known_bdf()) else {
                        *latest.lock().unwrap() = idle("");
                        thread::sleep(Duration::from_millis(1200));
                        continue;
                    };
                    let Ok(mut child) = record(&target) else {
                        thread::sleep(Duration::from_millis(1500));
                        continue;
                    };
                    if let Some(mut out) = child.stdout.take() {
                        let mut checked = Instant::now();
                        measure(&mut out, 0.99, |meter, lv| {
                            let avg = |r: std::ops::Range<usize>| {
                                let n = r.len() as f32;
                                meter.shown[r].iter().sum::<f32>() / n
                            };
                            *energy.lock().unwrap() = AudioEnergy {
                                bass: avg(0..28),
                                mid: avg(28..80),
                                high: avg(80..NUM_SHOWN),
                                peak: lv.hold[0].max(lv.hold[1]),
                            };
                            let now = Instant::now();
                            *latest.lock().unwrap() = AudioTelemetry {
                                spectrum: meter.shown(),
                                peak_l: lv.hold[0].min(1.0),
                                peak_r: lv.hold[1].min(1.0),
                                rms_l: lv.rms[0].min(1.0),
                                rms_r: lv.rms[1].min(1.0),
                                clip_l: now < lv.clip_until[0],
                                clip_r: now < lv.clip_until[1],
                                bands_db: meter.power_db(),
                                from_ae5,
                                source_label: label.clone(),
                                active: true,
                                signal: lv.signal.clone(),
                                scope: lv.scope.clone(),
                                dsp: None,
                                dsp_blocked: false,
                                listen: None,
                            };
                            // Hat sich die Ausgabe geaendert?
                            if checked.elapsed() > Duration::from_secs(4) {
                                checked = now;
                                if !matches!(find_ae5_monitor_source(&known_bdf()), Some((t, _, _)) if t == target) {
                                    return false;
                                }
                            }
                            running.load(Ordering::Relaxed)
                        });
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    *latest.lock().unwrap() = idle("");
                    thread::sleep(Duration::from_millis(250));
                }
            });
        }

        {
            let (latest, running, hear) =
                (Arc::clone(&latest), Arc::clone(&running), Arc::clone(&hear));
            thread::spawn(move || {
                while running.load(Ordering::Relaxed) {
                    let on_card = || latest.lock().unwrap().from_ae5;
                    if !hear.may_run() || !on_card() {
                        hear.blocked.store(false, Ordering::Relaxed);
                        thread::sleep(Duration::from_millis(250));
                        continue;
                    }
                    // Erst belegt melden, dann noch einmal nachsehen: so kann pause_dsp() nicht
                    // genau zwischen Pruefung und Oeffnen durchrutschen.
                    hear.open.store(true, Ordering::SeqCst);
                    let mut heard = false;
                    if hear.may_run() {
                        if let Some(mut child) = find_hear_device(&known_bdf())
                            .and_then(|(card, dev)| record_hear(&card, dev).ok())
                        {
                            if let Some(mut out) = child.stdout.take() {
                                measure(&mut out, 0.9999, |meter, lv| {
                                    heard = true;
                                    hear.blocked.store(false, Ordering::Relaxed);
                                    let now = Instant::now();
                                    *hear.latest.lock().unwrap() = Some(DspTelemetry {
                                        spectrum: meter.shown(),
                                        bands_db: meter.power_db(),
                                        peak_l: lv.hold[0].min(1.0),
                                        peak_r: lv.hold[1].min(1.0),
                                        clip: now < lv.clip_until[0] || now < lv.clip_until[1],
                                        signal: lv.signal.clone(),
                                        scope: lv.scope.clone(),
                                    });
                                    running.load(Ordering::Relaxed) && hear.may_run() && on_card()
                                });
                            }
                            let _ = child.kill();
                            let _ = child.wait();
                        }
                    }
                    *hear.latest.lock().unwrap() = None;
                    hear.open.store(false, Ordering::SeqCst);
                    if !heard && hear.may_run() {
                        hear.blocked.store(true, Ordering::Relaxed);
                        thread::sleep(Duration::from_secs(4));
                    }
                }
            });
        }

        Self { latest, energy, running, hear }
    }

    /// Beide Messungen zusammen
    pub fn telemetry(&self) -> AudioTelemetry {
        let mut t = self.latest.lock().unwrap().clone();
        t.dsp = self.hear.latest.lock().unwrap().clone();
        t.dsp_blocked = self.hear.blocked.load(Ordering::Relaxed);
        t
    }

    pub fn want_dsp(&self, on: bool) {
        self.hear.wanted.store(on, Ordering::Relaxed);
    }

    /// Gibt "What U Hear" frei und wartet, bis das Geraet wirklich zu ist.
    pub fn pause_dsp(&self) {
        self.hear.held.store(true, Ordering::SeqCst);
        for _ in 0..50 {
            if !self.hear.open.load(Ordering::SeqCst) {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn resume_dsp(&self) {
        self.hear.held.store(false, Ordering::SeqCst);
    }
}

impl Drop for FftMeterHandle {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shown_peak_sits_at_the_right_place_even_in_the_bass() {
        for f in [40.0f32, 100.0, 400.0, 1000.0, 8000.0] {
            let mut m = BandMeter::new();
            for b in 0..60 {
                let frames: Vec<_> = (0..CHUNK)
                    .map(|i| {
                        let t = (b * CHUNK + i) as f64 / SAMPLE_RATE as f64;
                        let s = (std::f64::consts::TAU * f as f64 * t).sin() as f32;
                        Complex::new(s, s)
                    })
                    .collect();
                m.push(&frames);
            }
            let top = (0..NUM_SHOWN).max_by(|&a, &b| m.shown[a].total_cmp(&m.shown[b])).unwrap();
            let hz = m.shown_hz[top].1;
            assert!((hz / f).log2().abs() < 0.16, "{f} Hz erscheint bei {hz}");
            assert!(m.shown[top] > 0.96, "{f} Hz: {}", m.shown[top]);
        }
    }

    #[test]
    fn a_click_is_forgotten_after_the_window() {
        let mut m = BandMeter::new();
        let noise = |n: usize, amp: f32| -> Vec<Complex<f32>> {
            (0..CHUNK)
                .map(|i| {
                    let s = (((n * CHUNK + i) as f32 * 12.9898).sin() * 43758.547).fract() * amp;
                    Complex::new(s, s)
                })
                .collect()
        };
        m.push(&noise(0, 1.0));
        for n in 1..MEAN_BLOCKS + 6 {
            m.push(&noise(n, 0.001));
        }
        assert!(10.0 * m.power.iter().sum::<f32>().log10() < -55.0);
    }

    #[test]
    fn a_stream_is_measured_until_it_ends_and_reports_clipping() {
        let sine = |amp: f32| -> Vec<u8> {
            (0..CHUNK * 60)
                .flat_map(|i| {
                    let s = (std::f32::consts::TAU * 1000.0 * i as f32 / SAMPLE_RATE).sin() * amp;
                    [s.min(1.0).to_le_bytes(), (s * 0.5).to_le_bytes()].concat()
                })
                .collect()
        };
        for (amp, clips) in [(0.98, false), (1.4, true)] {
            let (mut blocks, mut last) = (0, (0.0, 0.0, false));
            measure(&mut sine(amp).as_slice(), 0.9999, |_, lv| {
                blocks += 1;
                last = (lv.hold[0], lv.hold[1], Instant::now() < lv.clip_until[0]);
                true
            });
            assert_eq!(blocks, 60);
            assert!(last.0 > last.1, "links und rechts vertauscht");
            assert_eq!(last.2, clips);
        }
        let mut blocks = 0;
        measure(&mut sine(0.5).as_slice(), 1.0, |_, _| {
            blocks += 1;
            blocks < 3
        });
        assert_eq!(blocks, 3);
    }

    fn total_db(freq: f32, left: f32, right: f32) -> (f32, usize) {
        let mut m = BandMeter::new();
        let mut n = 0usize;
        for _ in 0..600 {
            let frames: Vec<_> = (0..CHUNK)
                .map(|i| {
                    let s = (std::f32::consts::TAU * freq * ((n + i) % 48000) as f32 / 48000.0).sin();
                    Complex::new(s * left, s * right)
                })
                .collect();
            n += CHUNK;
            m.push(&frames);
        }
        let total: f32 = m.power.iter().sum();
        let top = (0..NUM_BANDS).max_by(|&a, &b| m.power[a].total_cmp(&m.power[b])).unwrap();
        (10.0 * total.log10(), top)
    }

    fn band_of(f: f32) -> usize {
        ((f / F_MIN).ln() / (F_MAX / F_MIN).ln() * NUM_BANDS as f32) as usize
    }

    #[test]
    fn full_scale_sine_is_zero_db_in_its_band() {
        for f in [1000.0, 4000.0, 9000.0] {
            let (db, top) = total_db(f, 1.0, 1.0);
            assert!(db.abs() < 0.6, "{f} Hz: {db} dB");
            assert!(top.abs_diff(band_of(f)) <= 1, "{f} Hz landet in Band {top}");
        }
    }

    #[test]
    fn opposite_phase_does_not_cancel() {
        let (db, _) = total_db(1000.0, 1.0, -1.0);
        assert!(db.abs() < 0.6, "{db} dB");
    }

    #[test]
    fn one_silent_channel_is_three_db_less() {
        let (db, _) = total_db(1000.0, 1.0, 0.0);
        assert!((db + 3.0).abs() < 0.6, "{db} dB");
    }

    #[test]
    fn white_noise_keeps_its_energy() {
        let mut m = BandMeter::new();
        let mut x = 0x2545_f491u32;
        let mut noise = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as f32 / u32::MAX as f32 * 2.0 - 1.0
        };
        for _ in 0..600 {
            let f: Vec<_> = (0..CHUNK).map(|_| Complex::new(noise(), noise())).collect();
            m.push(&f);
        }
        // Gleichverteiltes Rauschen: Effektivwert^2 = 1/3, bezogen auf Sinus (1/2) = 2/3.
        // 24 Hz … 19,5 kHz enthalten davon 81 %.
        let db = 10.0 * m.power.iter().sum::<f32>().log10();
        let want = 10.0 * (2.0f32 / 3.0 * 0.8115).log10();
        assert!((db - want).abs() < 0.5, "{db} statt {want}");
    }
}
