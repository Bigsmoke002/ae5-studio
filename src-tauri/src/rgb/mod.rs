//! Beleuchtung: rechnet die Bilder und schickt sie an die Karte. Bringt der Treiber LED-Regler mit,
//! gehen sie dorthin, sonst ueber den kleinen Helfer mit Root-Rechten.

use crate::audio::fft_meter::AudioEnergy;
use crate::hal::alsa_backend::AlsaHal;
use crate::hal::models::{RgbState, RgbZoneConfig};
use crate::health::{helper_bin, is_helper_installed};
use crate::settings::StoredRgb;
use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::thread;
use std::time::{Duration, Instant};

const ONCARD_LEDS: usize = 5;

/// Laufender Helfer, der je Zeile ein Bild annimmt. Schliesst sich seine Eingabe, beendet er sich.
struct HelperStream(Child);

impl HelperStream {
    fn open() -> Option<Self> {
        Command::new("pkexec")
            .args([helper_bin()?, "rgb-stream"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()
            .map(Self)
    }

    fn send(&mut self, hex: &str) -> bool {
        matches!(self.0.try_wait(), Ok(None))
            && self
                .0
                .stdin
                .as_mut()
                .is_some_and(|i| writeln!(i, "{hex}").and_then(|_| i.flush()).is_ok())
    }
}

impl Drop for HelperStream {
    fn drop(&mut self) {
        // Laeuft als root, laesst sich also nicht abbrechen: Eingabe zu, dann endet er selbst.
        drop(self.0.stdin.take());
        for _ in 0..30 {
            if !matches!(self.0.try_wait(), Ok(None)) {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Farben des Nordlichts
const AURORA_TABLE: &[[u8; 3]] = &[
    [16, 210, 150],
    [22, 165, 220],
    [85, 95, 235],
    [155, 70, 215],
    [40, 195, 190],
    [240, 100, 35],
];

pub struct RgbEngine {
    state: Arc<Mutex<RgbState>>,
    running: Arc<AtomicBool>,
    dirty: Arc<AtomicBool>,
    /// Waehrend die Karte neu startet, darf niemand auf ihre Register schreiben.
    paused: Arc<AtomicBool>,
    idle: Arc<AtomicBool>,
}

fn default_state() -> RgbState {
    let zone = |enabled, colors: Vec<[u8; 3]>, led_count| RgbZoneConfig {
        enabled,
        motion: "Solo".into(),
        brightness: 70,
        speed_bpm: 60,
        direction: "left".into(),
        colors,
        led_count,
    };
    RgbState {
        master_enabled: true,
        transport: "preview_only".into(),
        internal: zone(true, vec![[232, 120, 40]; ONCARD_LEDS], ONCARD_LEDS),
        external: zone(false, vec![[232, 120, 40], [84, 184, 232]], 10),
        preview_internal: vec![[0; 3]; ONCARD_LEDS],
        preview_external: vec![[0; 3]; 10],
    }
}

fn frame(on: bool, cfg: &RgbZoneConfig, n: usize, t: f32, e: &AudioEnergy) -> Vec<[u8; 3]> {
    if on && cfg.enabled {
        render_zone(cfg, n, t, e)
    } else {
        vec![[0; 3]; n]
    }
}

impl RgbEngine {
    /// `stored`: zuletzt gewaehlte Beleuchtung. Ohne sie bleibt die Karte, wie sie ist, bis
    /// jemand im Licht-Bereich etwas aendert.
    pub fn start(energy: Arc<Mutex<AudioEnergy>>, stored: Option<StoredRgb>) -> Self {
        let mut first = default_state();
        let armed = stored.is_some();
        if let Some(s) = stored {
            first.master_enabled = s.master_enabled;
            first.internal = s.internal;
            first.external = s.external;
        }
        let engine = Self {
            state: Arc::new(Mutex::new(first)),
            running: Arc::new(AtomicBool::new(true)),
            dirty: Arc::new(AtomicBool::new(armed)),
            paused: Arc::new(AtomicBool::new(false)),
            idle: Arc::new(AtomicBool::new(true)),
        };
        let state = Arc::clone(&engine.state);
        let running = Arc::clone(&engine.running);
        let dirty = Arc::clone(&engine.dirty);
        let paused = Arc::clone(&engine.paused);
        let idle = Arc::clone(&engine.idle);

        thread::spawn(move || {
            let t0 = Instant::now();
            let mut armed = armed;
            let mut hal = AlsaHal::open_detected();
            let mut driver_leds = hal.has_led_controls();
            let mut probed = Instant::now();
            let mut stream: Option<HelperStream> = None;
            let mut retry_at = Instant::now();
            let mut sent_internal: Vec<[u8; 3]> = Vec::new();
            let mut sent_external: Vec<[u8; 3]> = Vec::new();

            while running.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(60));
                if paused.load(Ordering::Relaxed) {
                    stream = None;
                    sent_internal.clear();
                    sent_external.clear();
                    idle.store(true, Ordering::Relaxed);
                    continue;
                }
                idle.store(false, Ordering::Relaxed);
                if probed.elapsed() > Duration::from_secs(10) {
                    probed = Instant::now();
                    hal.refresh_detection();
                    driver_leds = hal.has_led_controls();
                }
                armed |= dirty.swap(false, Ordering::Relaxed);

                let e = energy.lock().map(|e| e.clone()).unwrap_or_default();
                let (on, int_cfg, ext_cfg) = {
                    let g = state.lock().unwrap();
                    (g.master_enabled, g.internal.clone(), g.external.clone())
                };
                let t = t0.elapsed().as_secs_f32();
                let int = frame(on, &int_cfg, ONCARD_LEDS, t, &e);
                let ext = frame(on, &ext_cfg, ext_cfg.led_count.clamp(1, 100), t, &e);

                let helper = !driver_leds && is_helper_installed();
                if armed && driver_leds {
                    if int != sent_internal {
                        let _ = hal.write_bytes(
                            &["AE-5 On-Card LEDs", "LED Internal Colors"],
                            &int.concat(),
                        );
                    }
                    if ext != sent_external {
                        let mut strip = ext.concat();
                        strip.resize(300, 0);
                        let _ = hal.write_int(
                            &["AE-5 LED Strip Count", "LED External Count"],
                            &[ext.len() as i64],
                        );
                        let _ = hal.write_bytes(&["AE-5 LED Strip", "LED External Colors"], &strip);
                    }
                    sent_internal = int.clone();
                    sent_external = ext.clone();
                } else if armed && helper && int != sent_internal && Instant::now() >= retry_at {
                    let hex: String = int.concat().iter().map(|b| format!("{b:02x}")).collect();
                    if stream.is_none() {
                        stream = HelperStream::open();
                    }
                    if stream.as_mut().is_some_and(|s| s.send(&hex)) {
                        sent_internal = int.clone();
                    } else {
                        stream = None;
                        retry_at = Instant::now() + Duration::from_secs(15);
                    }
                }

                let mut g = state.lock().unwrap();
                g.preview_internal = int;
                g.preview_external = ext;
                g.transport = if driver_leds {
                    "alsa"
                } else if helper {
                    "helper_mmio"
                } else {
                    "preview_only"
                }
                .into();
            }
        });
        engine
    }

    pub fn update_config(&self, master_enabled: bool, internal: RgbZoneConfig, external: RgbZoneConfig) {
        let mut g = self.state.lock().unwrap();
        g.master_enabled = master_enabled;
        g.internal = internal;
        g.external = external;
        drop(g);
        self.dirty.store(true, Ordering::Relaxed);
    }

    /// Haelt die Beleuchtung an und wartet, bis der Helfer die Karte losgelassen hat.
    pub fn pause(&self) {
        self.idle.store(false, Ordering::Relaxed);
        self.paused.store(true, Ordering::Relaxed);
        for _ in 0..40 {
            if self.idle.load(Ordering::Relaxed) {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    pub fn resume(&self) {
        self.paused.store(false, Ordering::Relaxed);
    }

    pub fn get_state(&self) -> RgbState {
        self.state.lock().unwrap().clone()
    }
}

impl Drop for RgbEngine {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
    }
}

fn scale_brightness(rgb: [u8; 3], brightness: u8) -> [u8; 3] {
    let f = (brightness.min(100) as f32) / 100.0;
    [
        (rgb[0] as f32 * f).round() as u8,
        (rgb[1] as f32 * f).round() as u8,
        (rgb[2] as f32 * f).round() as u8,
    ]
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = ((h % 360.0) + 360.0) % 360.0;
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h as u32) / 60 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        ((r + m) * 255.0).round() as u8,
        ((g + m) * 255.0).round() as u8,
        ((b + m) * 255.0).round() as u8,
    ]
}

fn lerp_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round() as u8,
    ]
}

fn render_zone(cfg: &RgbZoneConfig, count: usize, elapsed: f32, energy: &AudioEnergy) -> Vec<[u8; 3]> {
    let base = cfg.colors.first().copied().unwrap_or([240, 100, 35]);
    let speed = (cfg.speed_bpm.max(10) as f32) / 60.0; // cycles per second
    let mut out = vec![[0u8; 3]; count];

    match cfg.motion.as_str() {
        "Solo" => {
            let c = scale_brightness(base, cfg.brightness);
            for slot in &mut out {
                *slot = c;
            }
        }
        "Mood" => {
            for (i, slot) in out.iter_mut().enumerate() {
                let idx = if cfg.colors.is_empty() {
                    0
                } else {
                    (i * cfg.colors.len()) / count.max(1)
                };
                let c = cfg.colors.get(idx).copied().unwrap_or(base);
                *slot = scale_brightness(c, cfg.brightness);
            }
        }
        "Cycle" => {
            for (i, slot) in out.iter_mut().enumerate() {
                let dir = if cfg.direction == "right" { -1.0 } else { 1.0 };
                let hue = (i as f32 / count.max(1) as f32) * 360.0 + dir * elapsed * speed * 120.0;
                *slot = scale_brightness(hsv_to_rgb(hue, 0.92, 1.0), cfg.brightness);
            }
        }
        "Wave" => {
            let palette = if cfg.colors.len() >= 2 {
                cfg.colors.clone()
            } else {
                vec![base, [84, 184, 232]]
            };
            let phase = if cfg.direction == "bounce" {
                let tri = (elapsed * speed) % 2.0;
                if tri > 1.0 { 2.0 - tri } else { tri }
            } else if cfg.direction == "right" {
                1.0 - ((elapsed * speed) % 1.0)
            } else {
                (elapsed * speed) % 1.0
            };
            for (i, slot) in out.iter_mut().enumerate() {
                let pos = ((i as f32 / count.max(1) as f32) + phase) % 1.0;
                let scaled = pos * palette.len() as f32;
                let idx0 = (scaled.floor() as usize) % palette.len();
                let idx1 = (idx0 + 1) % palette.len();
                let frac = scaled.fract();
                *slot = scale_brightness(lerp_rgb(palette[idx0], palette[idx1], frac), cfg.brightness);
            }
        }
        "Pulsate" => {
            let breath = 0.5 - 0.5 * (elapsed * speed * std::f32::consts::TAU).cos();
            let eff_b = ((cfg.brightness as f32) * (0.12 + 0.88 * breath)).round() as u8;
            for (i, slot) in out.iter_mut().enumerate() {
                let idx = i % cfg.colors.len().max(1);
                let c = cfg.colors.get(idx).copied().unwrap_or(base);
                *slot = scale_brightness(c, eff_b);
            }
        }
        "Aurora" => {
            for (i, slot) in out.iter_mut().enumerate() {
                let pos = (elapsed * speed * 0.45 + i as f32 * 0.28) % (AURORA_TABLE.len() as f32);
                let i0 = (pos.floor() as usize) % AURORA_TABLE.len();
                let i1 = (i0 + 1) % AURORA_TABLE.len();
                let c = lerp_rgb(AURORA_TABLE[i0], AURORA_TABLE[i1], pos.fract());
                *slot = scale_brightness(c, cfg.brightness);
            }
        }
        "AudioReactive" => {
            // Bass -> Warm Orange/Red, Mid -> Studio Amber, High -> Ice Cyan
            let bass_c = [245, 78, 30];
            let mid_c = [235, 168, 52];
            let high_c = [84, 184, 232];
            for (i, slot) in out.iter_mut().enumerate() {
                let norm = i as f32 / count.max(1) as f32;
                let (col, level) = if norm < 0.34 {
                    (bass_c, (energy.bass * 1.65).clamp(0.08, 1.0))
                } else if norm < 0.67 {
                    (mid_c, (energy.mid * 1.75).clamp(0.08, 1.0))
                } else {
                    (high_c, (energy.high * 1.85).clamp(0.08, 1.0))
                };
                let b = ((cfg.brightness as f32) * level).round() as u8;
                *slot = scale_brightness(col, b);
            }
        }
        _ => {
            let c = scale_brightness(base, cfg.brightness);
            for slot in &mut out {
                *slot = c;
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_motion_fills_every_led_and_respects_brightness() {
        let e = AudioEnergy { bass: 1.0, mid: 1.0, high: 1.0, peak: 1.0 };
        let mut z = default_state().internal;
        for m in ["Solo", "Mood", "Cycle", "Wave", "Pulsate", "Aurora", "AudioReactive"] {
            for dir in ["left", "right", "bounce"] {
                z.motion = m.into();
                z.direction = dir.into();
                for n in [1, 5, 100] {
                    for t in [0.0, 0.4, 123.4] {
                        z.brightness = 100;
                        assert_eq!(render_zone(&z, n, t, &e).len(), n, "{m}");
                        z.brightness = 0;
                        assert!(render_zone(&z, n, t, &e).concat().iter().all(|&b| b == 0), "{m}");
                    }
                }
            }
        }
        z.colors.clear();
        z.brightness = 50;
        assert_eq!(render_zone(&z, 5, 1.0, &e).len(), 5);
    }
}
