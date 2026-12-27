//! Rauschunterdrueckung ohne Vorlauf. Der Ton wird in fuenf Bereiche geteilt, die zusammen genau das
//! Original ergeben. Jeder Bereich lernt sein Grundrauschen und macht nur auf, wenn deutlich mehr da
//! ist. Darueber liegt ein Tor, das auf die Stimme hoert: spricht niemand, ist es zu.

const BANDS: usize = 5;
/// Grenzen der Bereiche in Hertz
const EDGES: [f32; BANDS - 1] = [220.0, 800.0, 2400.0, 6000.0];
/// Trittschall und Brummen darunter gehoeren zu keiner Stimme.
const RUMBLE_HZ: f32 = 80.0;
/// So oft wird neu entschieden, in Werten. Die Pegel laufen Wert fuer Wert mit.
const STEP: usize = 16;
/// Das leiseste Stueck der letzten SLOTS * SLOT_S Sekunden gilt als Grundrauschen.
const SLOTS: usize = 10;
const SLOT_S: f32 = 0.8;
/// Das leiseste Stueck liegt unter dem Mittel des Rauschens, je schmaler der Bereich, desto weiter.
const BIAS_DB: [f32; BANDS] = [6.0, 4.0, 3.0, 2.5, 2.0];
const SILENCE_DB: f32 = -100.0;
/// So lange bleibt das Tor nach dem letzten Laut offen, sonst zerhackt es Woerter.
const HOLD_S: f32 = 0.16;
/// So laut spricht jemand ungefaehr, bis die App es besser weiss.
const FIRST_VOICE_DB: f32 = -34.0;

/// Was eine Stufe tut. Alle Angaben in dB
#[derive(Clone, Copy)]
struct Strength {
    /// So weit muss die Stimme aus dem Grundrauschen ragen
    above_noise: f32,
    /// Alles, was so viel leiser ist als die eigene Stimme, ist Umgebung
    below_voice: f32,
    /// Daempfung bei geschlossenem Tor
    shut: f32,
    /// Daempfung einzelner Bereiche, waehrend jemand spricht
    band: f32,
}

const STRENGTHS: [Strength; 3] = [
    Strength { above_noise: 8.0, below_voice: 28.0, shut: 14.0, band: 6.0 },
    Strength { above_noise: 11.0, below_voice: 21.0, shut: 30.0, band: 12.0 },
    Strength { above_noise: 14.0, below_voice: 15.0, shut: 60.0, band: 18.0 },
];

fn db(power: f32) -> f32 {
    10.0 * (power + 1e-10).log10()
}

fn amp(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// Biquad, transponierte Form 2
#[derive(Clone, Copy, Default)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl Biquad {
    fn new(hz: f32, rate: f32, high: bool) -> Self {
        let w = std::f32::consts::TAU * (hz / rate).min(0.45);
        let (sin, cos) = w.sin_cos();
        let alpha = sin * std::f32::consts::FRAC_1_SQRT_2;
        let a0 = 1.0 + alpha;
        let k = if high { 1.0 + cos } else { 1.0 - cos };
        let side = k / 2.0 / a0;
        Self {
            b: [side, if high { -k } else { k } / a0, side],
            a: [-2.0 * cos / a0, (1.0 - alpha) / a0],
            z: [0.0; 2],
        }
    }

    fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }

    /// Winzige Reste bremsen den Prozessor aus.
    fn tidy(&mut self) {
        self.z.iter_mut().filter(|z| z.abs() < 1e-15).for_each(|z| *z = 0.0);
    }
}

/// Mittlere Leistung, schnell nach oben, langsam nach unten
#[derive(Clone, Copy, Default)]
struct Level {
    now: f32,
    up: f32,
    down: f32,
}

impl Level {
    fn new(up_s: f32, down_s: f32, rate: f32) -> Self {
        let k = |s: f32| 1.0 - (-1.0 / (s * rate)).exp();
        Self { now: 0.0, up: k(up_s), down: k(down_s) }
    }

    fn push(&mut self, power: f32) {
        let k = if power > self.now { self.up } else { self.down };
        self.now += (power - self.now) * k;
    }
}

/// Grundrauschen: das Leiseste der letzten acht Sekunden. So lange redet kaum jemand ohne Luft zu
/// holen. Der Pegel dafuer faellt schnell genug, um auch kurze Pausen zwischen Woertern zu sehen.
#[derive(Clone)]
struct Floor {
    level: Level,
    slots: [f32; SLOTS],
    at: usize,
    left: f32,
    bias: f32,
}

impl Floor {
    fn new(bias: f32, rate: f32) -> Self {
        Self { level: Level::new(0.012, 0.012, rate), slots: [f32::MAX; SLOTS], at: 0, left: SLOT_S, bias }
    }

    /// Einmal je Schritt. Gibt das Grundrauschen in dB zurueck
    fn read(&mut self, step_s: f32) -> f32 {
        let now = self.level.now;
        self.slots[self.at] = self.slots[self.at].min(now);
        self.left -= step_s;
        if self.left <= 0.0 {
            self.left = SLOT_S;
            self.at = (self.at + 1) % SLOTS;
            self.slots[self.at] = now;
        }
        db(self.slots.iter().copied().fold(f32::MAX, f32::min)).max(SILENCE_DB) + self.bias
    }
}

pub struct Denoiser {
    rumble: Biquad,
    split: [Biquad; BANDS - 1],
    level: [Level; BANDS],
    noise: [Floor; BANDS],
    gain: [f32; BANDS],
    goal: [f32; BANDS],
    /// Pegel im Bereich der Stimme, schnell zum Oeffnen, langsam zum Lernen
    voice: Level,
    talk: Level,
    voice_noise: Floor,
    /// Zischlaute wie "s". Traege genug, dass kurzes Klackern nicht reicht
    hiss: Level,
    hiss_noise: Floor,
    voice_db: f32,
    gate: f32,
    gate_goal: f32,
    open: bool,
    hold: f32,
    /// So lange war seit dem Oeffnen wirklich etwas da. Ein Klacken haelt das Tor nur kurz auf.
    heard: f32,
    /// 0 = aus, 1 = an, dazwischen wird ueberblendet
    wet: f32,
    warm: f32,
    count: usize,
    fast: f32,
    slow: f32,
    fade: f32,
    step_s: f32,
}

impl Denoiser {
    pub fn new(rate: f32) -> Self {
        let k = |s: f32| 1.0 - (-1.0 / (s * rate)).exp();
        Self {
            rumble: Biquad::new(RUMBLE_HZ, rate, true),
            split: EDGES.map(|hz| Biquad::new(hz, rate, false)),
            level: [Level::new(0.004, 0.03, rate); BANDS],
            noise: BIAS_DB.map(|bias| Floor::new(bias, rate)),
            gain: [1.0; BANDS],
            goal: [1.0; BANDS],
            voice: Level::new(0.004, 0.025, rate),
            talk: Level::new(0.12, 0.12, rate),
            voice_noise: Floor::new(3.0, rate),
            hiss: Level::new(0.02, 0.02, rate),
            hiss_noise: Floor::new(2.0, rate),
            voice_db: FIRST_VOICE_DB,
            gate: 1.0,
            gate_goal: 1.0,
            open: false,
            hold: 0.0,
            heard: 0.0,
            wet: 0.0,
            warm: 0.3,
            count: 0,
            fast: k(0.002),
            slow: k(0.055),
            fade: k(0.02),
            step_s: STEP as f32 / rate,
        }
    }

    /// `strength` 0 = aus, 1 … 3. Aus heisst: der Ton bleibt, wie er ist, gelernt wird weiter.
    pub fn run(&mut self, input: impl Iterator<Item = f32>, mut out: impl FnMut(f32), strength: usize) {
        let wet_goal = if strength > 0 { 1.0 } else { 0.0 };
        let s = STRENGTHS[strength.clamp(1, STRENGTHS.len()) - 1];
        for x in input {
            let x = if x.is_finite() { x } else { 0.0 };
            let mut rest = self.rumble.run(x);
            let mut sum = 0.0;
            let (mut voice, mut hiss) = (0.0, 0.0);
            for b in 0..BANDS {
                let part = match self.split.get_mut(b) {
                    Some(f) => f.run(rest),
                    None => rest,
                };
                rest -= part;
                self.level[b].push(part * part);
                self.noise[b].level.push(part * part);
                if b == 1 || b == 2 {
                    voice += part;
                } else if b > 2 {
                    hiss += part;
                }
                let k = if self.goal[b] > self.gain[b] { self.fast } else { self.slow };
                self.gain[b] += (self.goal[b] - self.gain[b]) * k;
                sum += part * self.gain[b];
            }
            self.voice.push(voice * voice);
            self.voice_noise.level.push(voice * voice);
            self.talk.push(voice * voice);
            self.hiss.push(hiss * hiss);
            self.hiss_noise.level.push(hiss * hiss);
            let k = if self.gate_goal > self.gate { self.fast } else { self.slow };
            self.gate += (self.gate_goal - self.gate) * k;
            self.wet += (wet_goal - self.wet) * self.fade;
            if (self.wet - wet_goal).abs() < 1e-4 {
                self.wet = wet_goal;
            }
            out(if self.wet == 0.0 { x } else { x + (sum * self.gate - x) * self.wet });
            self.count += 1;
            if self.count == STEP {
                self.count = 0;
                self.decide(&s);
            }
        }
    }

    fn decide(&mut self, s: &Strength) {
        self.rumble.tidy();
        self.split.iter_mut().for_each(Biquad::tidy);
        // Beim Einschalten schwingen die Pegel erst ein, das waere sonst "Stille".
        if self.warm > 0.0 {
            self.warm -= self.step_s;
            return;
        }
        for b in 0..BANDS {
            let floor = self.noise[b].read(self.step_s);
            let over = db(self.level[b].now) - floor - s.above_noise;
            self.goal[b] = amp((over * 1.5).clamp(-s.band, 0.0));
        }
        let floor = self.voice_noise.read(self.step_s);
        let open_at = (floor + s.above_noise).max(self.voice_db - s.below_voice);
        let now = db(self.voice.now);
        let hiss_noise = self.hiss_noise.read(self.step_s);
        let hiss_at = (hiss_noise + s.above_noise).max(self.voice_db - s.below_voice + 3.0);
        if now > open_at || db(self.hiss.now) > hiss_at {
            self.open = true;
            self.heard += self.step_s;
            self.hold = (0.01 + self.heard * 2.0).min(HOLD_S);
        } else if now < open_at - 4.0 {
            self.hold -= self.step_s;
            self.open &= self.hold > 0.0;
        }
        if !self.open {
            self.heard = 0.0;
        }
        self.gate_goal = if self.open { 1.0 } else { amp(-s.shut) };
        // Wie laut die eigene Stimme ist. Ein lautes Lachen darf den Wert nicht hochreissen, sonst
        // gaelte normales Sprechen danach als Umgebung. Bleibt etwas Deutliches zu, sinkt er schneller.
        let talk = db(self.talk.now);
        if talk > self.voice_db {
            self.voice_db += (talk - self.voice_db).min(1.0) * 6.0 * self.step_s;
        } else if self.open && talk > floor + 12.0 {
            self.voice_db -= self.step_s;
        } else if talk > floor + 15.0 {
            self.voice_db -= 6.0 * self.step_s;
        }
        self.voice_db = self.voice_db.clamp(-60.0, -10.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48000.0;

    fn noise(n: usize, db: f32) -> Vec<f32> {
        let mut seed = 0x1234_5678u32;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed as f32 / u32::MAX as f32 * 2.0 - 1.0) * amp(db) * 3f32.sqrt()
        };
        (0..n).map(|_| next()).collect()
    }

    /// Silben: 0,2 s Ton mit Obertoenen, 0,1 s Pause
    fn speech(n: usize, db: f32, rate: f32) -> Vec<f32> {
        (0..n)
            .map(|i| {
                let t = i as f32 / rate;
                let on = (t / 0.3).fract() < 0.67;
                let v: f32 = (1..12).map(|k| (std::f32::consts::TAU * 140.0 * k as f32 * t).sin() / k as f32).sum();
                if on { v * amp(db) } else { 0.0 }
            })
            .collect()
    }

    fn filter(x: &[f32], strength: usize, rate: f32) -> Vec<f32> {
        let mut out = Vec::with_capacity(x.len());
        Denoiser::new(rate).run(x.iter().copied(), |v| out.push(v), strength);
        out
    }

    fn level(x: &[f32]) -> f32 {
        // ohne die Untergrenze von db(), hier geht es bis -140 dB
        10.0 * (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).log10()
    }

    #[test]
    fn off_changes_nothing() {
        let x = noise(48000, -20.0);
        assert_eq!(filter(&x, 0, RATE), x);
    }

    #[test]
    fn quiet_room_gets_quieter_with_every_step() {
        let x = noise(4 * 48000, -60.0);
        let rest: Vec<f32> = (1..=3).map(|s| level(&filter(&x, s, RATE)[96000..]) - level(&x)).collect();
        assert!(rest[0] < -12.0 && rest[1] < rest[0] - 12.0 && rest[2] < rest[1] - 12.0, "{rest:?}");
    }

    #[test]
    fn a_voice_passes_unchanged_at_every_rate() {
        for rate in [44100.0, 48000.0, 96000.0] {
            let n = rate as usize;
            let mut x = noise(6 * n, -62.0);
            let v = speech(4 * n, -30.0, rate);
            x[2 * n..].iter_mut().zip(&v).for_each(|(x, v)| *x += v);
            for s in 1..=3 {
                let y = filter(&x, s, rate);
                // mitten in einer Silbe
                let at = 2 * n + (2.1 * rate) as usize + (0.08 * rate) as usize;
                let part = at..at + (0.08 * rate) as usize;
                let loss = level(&y[part.clone()]) - level(&x[part]);
                assert!(loss.abs() < 0.6, "{rate} Hz, Stufe {s}: {loss} dB");
            }
        }
    }

    #[test]
    fn nothing_is_delayed() {
        let mut x = speech(2 * 48000, -24.0, RATE);
        let at = 62000;
        x[at] += 0.5;
        let y = filter(&x, 2, RATE);
        let base = filter(&speech(2 * 48000, -24.0, RATE), 2, RATE);
        let first = (0..y.len()).find(|&i| (y[i] - base[i]).abs() > 0.05).unwrap();
        assert_eq!(first, at, "der Knacks kommt im selben Wert heraus");
    }

    #[test]
    fn normal_speech_survives_a_loud_laugh() {
        let mut x = speech(9 * 48000, -30.0, RATE);
        x[3 * 48000..4 * 48000].iter_mut().for_each(|v| *v *= amp(20.0));
        x.iter_mut().zip(noise(9 * 48000, -62.0)).for_each(|(x, n)| *x += n);
        let y = filter(&x, 3, RATE);
        let loss = level(&y[6 * 48000..]) - level(&x[6 * 48000..]);
        assert!(loss > -1.0, "{loss} dB");
    }

    #[test]
    fn broken_input_does_not_stick() {
        let mut x = speech(96000, -30.0, RATE);
        x[1000] = f32::NAN;
        x[1001] = f32::INFINITY;
        assert!(filter(&x, 2, RATE).iter().all(|v| v.is_finite()));
    }
}
