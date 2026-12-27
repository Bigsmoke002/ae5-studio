//! Mikrofon mithoeren: der DSP der Karte mischt es ohne Umweg ueber den Rechner auf den Ausgang.
//! Dafuer muss eine Aufnahme laufen, sonst bekommt der DSP keinen Ton vom Mikrofon. Den Befehl an den
//! DSP schickt der Helfer. Er schaltet wieder ab, sobald sich seine Eingabe schliesst, also auch dann,
//! wenn die App abstuerzt.

use super::{loopback::peaks, pipewire};
use crate::health::helper_bin;
use anyhow::{anyhow, bail, Context, Result};
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const COMMAND: &str = "mic-monitor";

struct Running {
    card: i32,
    recording: Child,
    helper: Child,
    level: Arc<AtomicU32>,
}

#[derive(Default)]
pub struct MicMonitor(Mutex<Option<Running>>);

/// Aeltere Helfer kennen den Befehl noch nicht.
pub fn helper_knows() -> bool {
    helper_bin().and_then(|p| std::fs::read_to_string(p).ok()).is_some_and(|t| t.contains(COMMAND))
}

fn recording_runs(card: i32) -> bool {
    std::fs::read_to_string(format!("/proc/asound/card{card}/pcm0c/sub0/status"))
        .is_ok_and(|s| s.contains("RUNNING"))
}

fn ended(c: &mut Child) -> bool {
    !matches!(c.try_wait(), Ok(None))
}

fn end(c: &mut Child) {
    let _ = c.kill();
    let _ = c.wait();
}

impl MicMonitor {
    pub fn is_on(&self) -> bool {
        self.0.lock().unwrap().is_some()
    }

    pub fn start(&self, card: i32, bdf: &str) -> Result<()> {
        let mut slot = self.0.lock().unwrap();
        if slot.is_some() {
            return Ok(());
        }
        let helper = helper_bin().filter(|_| helper_knows()).context("Dafür fehlt der Helfer aus dem Paket.")?;
        let source = pipewire::find_ae5_source(bdf).ok_or_else(|| {
            anyhow!("PipeWire zeigt den Eingang der AE-5 nicht an. Unter „Kopfhörer“ ein Profil mit Eingang wählen.")
        })?;
        let mut recording = pipewire::tool("parecord")
            .args(["--raw", "--format=float32le", "--rate=48000", "--channels=1", "--latency-msec=40", "-d", &source])
            .args(["--client-name=AE5 Studio", "--stream-name=Mithören"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("parecord startet nicht")?;
        let level = Arc::new(AtomicU32::new(0));
        if let Some(out) = recording.stdout.take() {
            let l = Arc::clone(&level);
            thread::spawn(move || peaks(out, |p| {
                l.fetch_max(p.to_bits(), Relaxed);
            }));
        }
        let runs = (0..60).any(|_| {
            thread::sleep(Duration::from_millis(50));
            recording_runs(card)
        });
        if !runs {
            end(&mut recording);
            bail!("Der Eingang der Karte läuft nicht an.");
        }
        // Erst einschwingen lassen, sonst kracht es beim Einschalten.
        thread::sleep(Duration::from_millis(100));
        match switch_on(helper) {
            Ok(helper) => {
                *slot = Some(Running { card, recording, helper, level });
                Ok(())
            }
            Err(e) => {
                end(&mut recording);
                Err(e)
            }
        }
    }

    pub fn stop(&self) {
        let Some(mut r) = self.0.lock().unwrap().take() else { return };
        // Der Helfer laeuft als root und laesst sich nicht abbrechen: Eingabe zu, dann schaltet er ab.
        // Erst danach darf die Aufnahme enden.
        drop(r.helper.stdin.take());
        for _ in 0..60 {
            if ended(&mut r.helper) {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        end(&mut r.recording);
    }

    /// Spitze am Eingang der Karte seit der letzten Abfrage, None = aus
    pub fn level(&self) -> Option<f32> {
        let slot = self.0.try_lock().ok()?;
        Some(f32::from_bits(slot.as_ref()?.level.swap(0, Relaxed)))
    }

    /// Ist der Helfer weg oder steht die Aufnahme, hoert man nichts mehr: dann auch so anzeigen.
    pub fn check(&self) {
        let broken = self.0.lock().unwrap().as_mut().is_some_and(|r| {
            ended(&mut r.helper) || ended(&mut r.recording) || !recording_runs(r.card)
        });
        if broken {
            self.stop();
        }
    }
}

fn switch_on(helper: &str) -> Result<Child> {
    let mut child = Command::new("pkexec")
        .args([helper, COMMAND])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("pkexec startet nicht")?;
    let mut line = String::new();
    if let Some(out) = child.stdout.take() {
        let _ = BufReader::new(out).read_line(&mut line);
    }
    if line.trim() == "an" {
        return Ok(child);
    }
    drop(child.stdin.take());
    let mut why = String::new();
    if let Some(mut e) = child.stderr.take() {
        let _ = e.read_to_string(&mut why);
    }
    let _ = child.wait();
    let why = why.lines().last().unwrap_or_default().trim();
    bail!("Mithören geht gerade nicht. {why}")
}
