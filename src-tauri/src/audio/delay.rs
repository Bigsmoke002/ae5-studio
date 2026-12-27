//! Misst, wie lange der Ton vom Mikrofon bis in den Kopfhoerer braucht. Die App spielt leise Klicks auf
//! den Kopfhoerer, der ans Mikrofon gehalten wird, und schaut, wann sie im Mithoerweg wieder auftauchen.
//! Der Abstand enthaelt alles genau einmal: Wandler, Kabel, USB, Puffer. Gespeichert wird kein Ton.

use super::loopback::OUT;
use super::pipewire::tool;
use anyhow::{bail, Context, Result};
use rustfft::{num_complex::Complex, FftPlanner};
use std::io::{Read, Write};
use std::process::{Child, Stdio};
use std::thread;
use std::time::Duration;

const RATE: usize = 48000;
/// Beginn der Klicks in Millisekunden, ungleichmaessig, damit sich keiner mit dem naechsten verwechselt
const CLICKS: [usize; 8] = [100, 310, 490, 730, 890, 1110, 1370, 1520];
const LENGTH: usize = RATE * 16 / 10;
/// Bis der erste Klick kommt, vergeht nach dem Start noch etwas Zeit.
const AHEAD: usize = RATE;
/// Spitze -20 dBFS, so laut wie der leiseste Testton hoechstens wird
const PEAK: f32 = 0.1;
const LONGEST: usize = RATE / 5;
/// So weit muss der Treffer aus dem Rauschen ragen
const CLEAR: f32 = 8.0;
const PLAYER: &str = "ae5-messung-aus";
const RECORDER: &str = "ae5-messung-ein";

fn clicks() -> Vec<f32> {
    let mut t = vec![0.0; LENGTH];
    let mut seed = 0x9e37_79b9u32;
    let n = RATE / 100;
    for start in CLICKS {
        for (i, v) in t[start * RATE / 1000..][..n].iter_mut().enumerate() {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let w = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
            *v = w * PEAK * (std::f32::consts::PI * i as f32 / n as f32).sin().powi(2);
        }
    }
    t
}

/// Wo das Muster in der Aufnahme beginnt. None, wenn es nicht eindeutig ist
fn find(pattern: &[f32], heard: &[f32], places: std::ops::Range<usize>) -> Option<usize> {
    let n = (pattern.len() + heard.len()).next_power_of_two();
    let mut plan = FftPlanner::new();
    let spectrum = |x: &[f32], plan: &mut FftPlanner<f32>| {
        let mut b: Vec<Complex<f32>> = x.iter().map(|&v| Complex::new(v, 0.0)).collect();
        b.resize(n, Complex::default());
        plan.plan_fft_forward(n).process(&mut b);
        b
    };
    let a = spectrum(pattern, &mut plan);
    let mut c = spectrum(heard, &mut plan);
    c.iter_mut().zip(&a).for_each(|(c, a)| *c *= a.conj());
    plan.plan_fft_inverse(n).process(&mut c);
    let c: Vec<f32> = c[places.clone()].iter().map(|v| v.re.abs()).collect();
    let best = (0..c.len()).max_by(|&x, &y| c[x].total_cmp(&c[y]))?;
    let far: Vec<f32> = c.iter().enumerate().filter(|(i, _)| i.abs_diff(best) > RATE / 500).map(|(_, v)| v * v).collect();
    let noise = (far.iter().sum::<f32>() / far.len() as f32).sqrt();
    (c[best] > noise * CLEAR && c[best] > 0.0).then_some(places.start + best)
}

#[derive(Debug, PartialEq)]
enum Miss {
    /// Die Klicks kamen gar nicht erst heraus
    Out,
    /// Das Mikrofon hat sie nicht gehoert
    Back,
}

/// Um wie viele Werte die Klicks im Mithoerweg hinter denen am Ausgang liegen
fn gap(out: &[f32], back: &[f32]) -> Result<usize, Miss> {
    let c = clicks();
    let start = find(&c, out, 0..out.len() - LENGTH).ok_or(Miss::Out)?;
    find(&c, back, start..start + LONGEST).map(|b| b - start).ok_or(Miss::Back)
}

fn cat(args: &[&str], props: String) -> Result<Child> {
    tool("pw-cat")
        .args(args)
        .args(["--raw", "--format=f32", "--rate=48000", "--channels=2", "-P", &props, "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("pw-cat startet nicht")
}

fn ports(way: &str, node: &str) -> Vec<String> {
    let out = tool("pw-link").arg(way).output().map(|o| o.stdout).unwrap_or_default();
    let mine = format!("{node}:");
    String::from_utf8_lossy(&out).lines().map(|l| l.trim().to_string()).filter(|l| l.starts_with(&mine)).collect()
}

fn connect(from: &str, to: &str) -> Result<()> {
    for _ in 0..40 {
        if let Some(p) = ports("-o", from).first() {
            if tool("pw-link").args([p, to]).stderr(Stdio::null()).status().is_ok_and(|s| s.success()) {
                return Ok(());
            }
        }
        thread::sleep(Duration::from_millis(15));
    }
    bail!("Die Messung kommt nicht an den Ton.")
}

struct Ends(Child);
impl Drop for Ends {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Dauert knapp drei Sekunden. Der Mithoerweg muss laufen und leise stehen.
pub fn measure(sink: &str) -> Result<f32> {
    let mut rec = Ends(cat(&["-r"], format!("{{ node.name = {RECORDER} node.autoconnect = false application.name = \"AE5 Studio\" }}"))?);
    let inputs = (0..60)
        .find_map(|_| {
            thread::sleep(Duration::from_millis(25));
            Some(ports("-i", RECORDER)).filter(|p| p.len() == 2)
        })
        .context("Die Messung startet nicht.")?;
    // Am Ausgang abgreifen, nicht beim Abspieler: der ist PipeWire einen Durchlauf voraus.
    connect(sink, &inputs[0])?;
    connect(OUT, &inputs[1])?;

    let mut play = Ends(cat(
        &["-p", "--target", sink],
        format!("{{ node.name = {PLAYER} media.name = Messung application.name = \"AE5 Studio\" state.restore-props = false state.restore-target = false }}"),
    )?);
    let mut pipe = play.0.stdin.take().context("pw-cat nimmt keinen Ton an")?;
    let feeder = thread::spawn(move || {
        let bytes: Vec<u8> = clicks().iter().flat_map(|v| [v.to_le_bytes(); 2]).flatten().collect();
        let _ = pipe.write_all(&bytes);
    });

    let mut out = rec.0.stdout.take().context("pw-cat liefert nichts")?;
    let mut raw = vec![0u8; (AHEAD + LENGTH + LONGEST) * 8];
    out.read_exact(&mut raw).context("Die Messung ist abgebrochen.")?;
    drop(play);
    let _ = feeder.join();
    let side = |k: usize| -> Vec<f32> {
        raw.chunks_exact(8).map(|f| f32::from_le_bytes(f[k * 4..][..4].try_into().unwrap())).collect()
    };
    match gap(&side(0), &side(1)) {
        Ok(n) => Ok(n as f32 * 1000.0 / RATE as f32),
        Err(Miss::Out) => bail!("Die Klicks kamen nicht sauber heraus. Musik anhalten und noch einmal messen."),
        Err(Miss::Back) => bail!("Das Mikrofon hört die Klicks nicht. Die Ohrmuschel direkt davor halten und noch einmal messen."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Klicks ab `at`, dazu Rauschen
    fn heard(at: usize, gain: f32, noise: f32) -> Vec<f32> {
        let c = clicks();
        let mut seed = 77u32 + at as u32;
        (0..AHEAD + LENGTH + LONGEST)
            .map(|i| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let w = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
                let click = i.checked_sub(at).and_then(|k| c.get(k)).unwrap_or(&0.0);
                click * gain + w * noise
            })
            .collect()
    }

    #[test]
    fn finds_the_gap_quiet_noisy_and_upside_down() {
        for (by, gain, noise) in [(430, 0.01, 0.0), (430, 0.01, 0.0005), (77, -0.02, 0.0005), (2048, 0.3, 0.01)] {
            assert_eq!(gap(&heard(9000, 1.0, 0.02), &heard(9000 + by, gain, noise)), Ok(by));
        }
    }

    #[test]
    fn noise_and_silence_are_no_answer() {
        assert_eq!(gap(&heard(9000, 1.0, 0.0), &heard(9400, 0.0, 0.01)), Err(Miss::Back));
        assert_eq!(gap(&heard(9000, 1.0, 0.0), &vec![0.0; AHEAD + LENGTH + LONGEST]), Err(Miss::Back));
        assert_eq!(gap(&heard(9000, 0.0, 0.01), &heard(9400, 1.0, 0.0)), Err(Miss::Out));
    }

    #[test]
    fn clicks_stay_quiet() {
        assert!(clicks().iter().all(|v| v.abs() <= PEAK));
    }
}
