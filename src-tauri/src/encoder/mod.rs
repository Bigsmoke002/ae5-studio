//! Dolby Digital Live und DTS Connect: ein virtueller 5.1-Ausgang, dessen Ton FFmpeg in Echtzeit
//! packt und als IEC 61937 durch den optischen Ausgang schickt.

use crate::audio::pipewire::{default_sink, set_default_sink, tool};
use crate::hal::models::{DriverBackend, EncoderState};
use anyhow::{anyhow, Context, Result};
use std::process::{Child, Stdio};

const SINK: &str = "ae5_studio_surround_enc";

pub struct SurroundEncoderManager {
    mode: String,
    bitrate_kbps: u32,
    upmix_stereo: bool,
    target_device: String,
    last_error: Option<String>,
    module: Option<String>,
    /// Ausgabe, die vor dem Einschalten Standard war
    previous_sink: Option<String>,
    children: Vec<Child>,
    ac3_available: bool,
    dts_available: bool,
}

/// FFmpeg-Aufruf zwischen Aufnahme und optischem Ausgang
pub fn ffmpeg_args(mode: &str, bitrate_kbps: u32, upmix: bool) -> Vec<String> {
    let mut a: Vec<String> = "-hide_banner -loglevel error -fflags nobuffer -flags low_delay \
         -f f32le -ar 48000 -ac 6 -channel_layout 5.1 -i pipe:0"
        .split_whitespace()
        .map(String::from)
        .collect();
    if upmix {
        a.extend(["-af".into(), "surround=chl_out=5.1:chl_in=stereo".into()]);
    }
    let codec: &[&str] = if mode == "ac3" {
        &["-c:a", "ac3"]
    } else {
        &["-c:a", "dca", "-strict", "experimental"]
    };
    a.extend(codec.iter().map(|s| s.to_string()));
    let rate = if mode == "ac3" {
        bitrate_kbps.clamp(192, 640)
    } else {
        // Bei vollen 1536 kbit/s fuellt ein DTS-Bild den ganzen Takt, der IEC-Kopf haette keinen
        // Platz und viele Receiver erkennen nichts. 1509 ist die uebliche Rate.
        bitrate_kbps.clamp(768, 1509)
    };
    a.extend(["-b:a".into(), format!("{rate}k")]);
    a.extend(["-f".into(), "spdif".into(), "pipe:1".into()]);
    a
}

impl SurroundEncoderManager {
    pub fn new() -> Self {
        let (ac3, dts) = probe_ffmpeg_encoders();
        unload_leftovers();
        Self {
            mode: "off".into(),
            bitrate_kbps: 640,
            upmix_stereo: false,
            target_device: String::new(),
            last_error: None,
            module: None,
            previous_sink: None,
            children: Vec::new(),
            ac3_available: ac3,
            dts_available: dts,
        }
    }

    pub fn capabilities(&self) -> (bool, bool) {
        (self.ac3_available, self.dts_available)
    }

    pub fn state(&mut self) -> EncoderState {
        // Eine der drei Stufen beendet: die Kette ist tot, also aufraeumen und sagen, warum.
        let ended = self
            .children
            .iter_mut()
            .any(|c| !matches!(c.try_wait(), Ok(None)));
        if self.mode != "off" && ended {
            let what = if self.mode == "fx" { "Die Weiterleitung" } else { "Der Encoder" };
            self.last_error = Some(format!(
                "{what} ist stehen geblieben. Meist ist der optische Ausgang belegt, zum Beispiel durch ein digitales PipeWire-Profil."
            ));
            self.shut_down();
        }
        EncoderState {
            mode: self.mode.clone(),
            active: self.mode != "off",
            bitrate_kbps: self.bitrate_kbps,
            upmix_stereo: self.upmix_stereo,
            channels: if self.mode == "fx" { 2 } else { 6 },
            target_device: self.target_device.clone(),
            last_error: self.last_error.clone(),
            ac3_available: self.ac3_available,
            dts_available: self.dts_available,
        }
    }

    pub fn stop(&mut self) {
        self.shut_down();
        self.last_error = None;
    }

    fn shut_down(&mut self) {
        for mut c in self.children.drain(..) {
            let _ = c.kill();
            let _ = c.wait();
        }
        // Erst die alte Ausgabe zurueck, dann den virtuellen Ausgang entfernen, sonst sucht
        // sich PipeWire irgendeine.
        if let Some(prev) = self.previous_sink.take() {
            if default_sink() == SINK {
                let _ = set_default_sink(&prev);
            }
        }
        if let Some(id) = self.module.take() {
            let _ = tool("pactl").args(["unload-module", &id]).status();
        }
        self.mode = "off".into();
    }

    pub fn start(
        &mut self,
        mode: &str,
        bitrate_kbps: u32,
        upmix_stereo: bool,
        backend: &DriverBackend,
        card_id: &str,
    ) -> Result<()> {
        self.stop();
        self.bitrate_kbps = bitrate_kbps;
        self.upmix_stereo = upmix_stereo;
        let res = match mode {
            "off" => return Ok(()),
            "ac3" if !self.ac3_available => Err(anyhow!("FFmpeg bringt hier keinen AC-3-Encoder mit.")),
            "dts" if !self.dts_available => Err(anyhow!("FFmpeg bringt hier keinen DTS-Encoder mit.")),
            "fx" => self.start_loop(backend, card_id),
            "ac3" | "dts" => self.start_encoder(mode, backend, card_id),
            _ => Err(anyhow!("Unbekannter Modus: {mode}")),
        };
        match res {
            Ok(()) => {
                self.mode = mode.to_string();
                Ok(())
            }
            Err(e) => {
                self.shut_down();
                self.last_error = Some(e.to_string());
                Err(e)
            }
        }
    }

    /// Fertig bearbeiteter Ton (What U Hear) als PCM auf den optischen Ausgang
    fn start_loop(&mut self, backend: &DriverBackend, card_id: &str) -> Result<()> {
        if *backend == DriverBackend::SbAe9Drv {
            return Err(anyhow!("Dieser Treiber hat dafür den Schalter „Optisch spiegeln“."));
        }
        let out = format!("iec958:CARD={card_id}");
        let format = ["-q", "-t", "raw", "-f", "S16_LE", "-c", "2", "-r", "48000"];
        let mut rec = tool("arecord")
            .args(["-D", &format!("plughw:CARD={card_id},DEV=2")])
            .args(format)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("arecord startet nicht")?;
        let pipe = rec.stdout.take();
        self.children.push(rec);
        let play = tool("aplay")
            .args(["-D", &out])
            .args(format)
            .stdin(pipe.map(Stdio::from).unwrap_or_else(Stdio::null))
            .stderr(Stdio::null())
            .spawn()
            .context("aplay startet nicht")?;
        self.children.push(play);
        self.target_device = out;
        Ok(())
    }

    fn start_encoder(&mut self, mode: &str, backend: &DriverBackend, card_id: &str) -> Result<()> {
        // AES0=0x06: "kein PCM", daran erkennt der Receiver den gepackten Strom
        let dev = if *backend == DriverBackend::SbAe9Drv { ",DEV=4" } else { "" };
        let out = format!("iec958:CARD={card_id}{dev},AES0=0x06,AES1=0x82,AES2=0x00,AES3=0x02");
        let label = if mode == "ac3" { "Dolby_Digital_Live" } else { "DTS_Connect" };

        let loaded = tool("pactl")
            .args([
                "load-module",
                "module-null-sink",
                &format!("sink_name={SINK}"),
                "channels=6",
                "channel_map=front-left,front-right,front-center,lfe,rear-left,rear-right",
                "rate=48000",
                &format!("sink_properties=device.description=AE-5_{label}"),
            ])
            .output()?;
        if !loaded.status.success() {
            return Err(anyhow!(
                "PipeWire legt den 5.1-Ausgang nicht an. {}",
                String::from_utf8_lossy(&loaded.stderr).trim()
            ));
        }
        self.module = Some(String::from_utf8_lossy(&loaded.stdout).trim().to_string());

        let mut rec = tool("parecord")
            .args(["--raw", "--format=float32le", "--rate=48000", "--channels=6"])
            .args(["--channel-map=front-left,front-right,front-center,lfe,rear-left,rear-right"])
            .args(["--latency-msec=25", "-d", &format!("{SINK}.monitor")])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("parecord startet nicht")?;
        let rec_out = rec.stdout.take();
        self.children.push(rec);

        let mut ff = tool("ffmpeg")
            .args(ffmpeg_args(mode, self.bitrate_kbps, self.upmix_stereo))
            .stdin(rec_out.map(Stdio::from).unwrap_or_else(Stdio::null))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("ffmpeg startet nicht")?;
        let ff_out = ff.stdout.take();
        self.children.push(ff);

        let play = tool("aplay")
            .args(["-q", "-D", &out, "-t", "raw", "-f", "S16_LE", "-c", "2", "-r", "48000"])
            .arg("--buffer-time=40000")
            .stdin(ff_out.map(Stdio::from).unwrap_or_else(Stdio::null))
            .stderr(Stdio::null())
            .spawn()
            .context("aplay startet nicht")?;
        self.children.push(play);

        let before = default_sink();
        set_default_sink(SINK)?;
        self.previous_sink = Some(before).filter(|s| !s.is_empty() && s != SINK);
        self.target_device = out;
        Ok(())
    }
}

impl Default for SurroundEncoderManager {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for SurroundEncoderManager {
    fn drop(&mut self) {
        self.shut_down();
    }
}

/// Virtuelle Ausgaenge, die ein abgestuerzter frueherer Lauf dieser App hinterlassen hat
fn unload_leftovers() {
    let Ok(out) = tool("pactl").args(["list", "short", "modules"]).output() else { return };
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if line.contains(&format!("sink_name={SINK}")) {
            if let Some(id) = line.split_whitespace().next() {
                let _ = tool("pactl").args(["unload-module", id]).status();
            }
        }
    }
}

pub fn probe_ffmpeg_encoders() -> (bool, bool) {
    let Ok(out) = tool("ffmpeg").args(["-hide_banner", "-encoders"]).output() else {
        return (false, false);
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let has = |name: &str| {
        text.lines().any(|l| {
            let mut p = l.split_whitespace();
            p.next().is_some_and(|f| f.starts_with('A')) && p.next() == Some(name)
        })
    };
    (has("ac3"), has("dca"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Laesst FFmpeg wirklich packen (nur im Speicher, ohne Tonausgabe) und prueft den Kopf
    /// des IEC-61937-Stroms: Sync-Worte und Datentyp 1 = AC-3, 11 … 13 = DTS.
    fn packed(mode: &str, rate: u32, upmix: bool) -> (u16, usize, usize) {
        let mut c = tool("ffmpeg")
            .args(ffmpeg_args(mode, rate, upmix))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = c.stdin.take().unwrap();
        let samples = 48000 * 2;
        std::thread::spawn(move || {
            let mut buf = Vec::with_capacity(samples * 24);
            for n in 0..samples {
                let s = (n as f32 * 0.05).sin() * 0.2;
                for _ in 0..6 {
                    buf.extend_from_slice(&s.to_le_bytes());
                }
            }
            let _ = stdin.write_all(&buf);
        });
        let out = c.wait_with_output().unwrap();
        assert!(out.status.success(), "{mode} {rate}: ffmpeg meldet einen Fehler");
        let at = out
            .stdout
            .windows(4)
            .position(|w| w == [0x72, 0xf8, 0x1f, 0x4e])
            .expect("kein IEC-61937-Sync");
        let kind = u16::from_le_bytes([out.stdout[at + 4], out.stdout[at + 5]]) & 0x1f;
        (kind, out.stdout.len(), samples * 4)
    }

    #[test]
    fn dolby_and_dts_streams_are_valid_and_realtime_sized() {
        for (mode, rate, upmix, kinds) in [
            ("ac3", 448, false, 1..=1),
            ("ac3", 640, true, 1..=1),
            ("dts", 768, false, 11..=13),
            ("dts", 1509, false, 11..=13),
            ("dts", 1536, false, 11..=13),
        ] {
            let (kind, len, want) = packed(mode, rate, upmix);
            assert!(kinds.contains(&kind), "{mode} {rate}: Datentyp {kind}");
            // Gleich viele Bytes wie 16-Bit-Stereo, sonst laeuft der Ton weg.
            let ratio = len as f32 / want as f32;
            assert!((0.93..1.07).contains(&ratio), "{mode} {rate}: {ratio}");
        }
    }
}
