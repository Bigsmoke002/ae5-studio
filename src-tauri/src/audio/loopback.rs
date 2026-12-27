//! Ein USB-Mikrofon ueber den Rechner mithoeren: PipeWire reicht es am kurzen Weg auf den Ausgang der
//! AE-5, vorbei an EasyEffects und anderen Filtern. Die Kette lebt in `pw-cli`. Endet die App, auch
//! durch einen Absturz, schliesst sich dessen Eingabe und das Mithoeren ist vorbei.

use super::listen::ListenSettings;
use super::pipewire::{list, text, tool};
use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

const IN: &str = "ae5-mithoeren-ein";
pub const OUT: &str = "ae5-mithoeren-aus";
pub const QUIETEST_DB: f32 = -40.0;
pub const LOUDEST_DB: f32 = 24.0;
/// Hoeher kommt nichts durch, egal wie laut es am Mikrofon wird: halber Vollausschlag, -6 dBFS
pub const CEILING: f32 = 0.5;
/// So viele Bloecke zu 10 ms ohne Pause am Begrenzer: das ist keine Stimme, das pfeift.
const HOWL: u32 = 100;
/// Rauschunterdrueckung aus `src-tauri/filter`
const FILTER: &str = "libae5_rauschfilter.so";
const FILTER_DIRS: [&str; 2] = ["/usr/lib/ae5-studio", "/usr/local/lib/ae5-studio"];
const TICK: Duration = Duration::from_millis(20);
/// Lauter wird es nur langsam, leiser sofort.
const RISE_DB: f32 = 0.5;

/// Was sich der Nutzer und die Threads teilen
struct Shared {
    run: AtomicBool,
    want_db: AtomicU32,
    /// Staerke der Rauschunterdrueckung, 0 = aus
    want_noise: AtomicU32,
    /// Beim Messen leise halten, damit Kopfhoerer und Mikrofon nicht pfeifen
    quiet: AtomicBool,
    /// Es pfeift: sofort leise, die App schaltet dann ganz ab
    howl: AtomicBool,
    level: AtomicU32,
    delay_ms: AtomicU32,
}

pub struct Loopback {
    child: Child,
    meter: Child,
    shared: Arc<Shared>,
    gain: Option<JoinHandle<()>>,
    /// Karte und Geraet des Mikrofons
    mic: Option<(i32, u32)>,
    pub has_filter: bool,
}

fn load(v: &AtomicU32) -> f32 {
    f32::from_bits(v.load(Relaxed))
}

/// Neben dem Programm, wenn es selbst gebaut ist, sonst dort, wo das Paket ihn ablegt
pub fn filter_path() -> Option<PathBuf> {
    let own = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join(FILTER)));
    own.into_iter().chain(FILTER_DIRS.map(|d| Path::new(d).join(FILTER))).find(|p| p.exists())
}

/// Die Kette als eine Zeile fuer `pw-cli`
fn module(source: &str, sink: &str, buffer: u32, filter: Option<&Path>) -> String {
    let (node, link, first) = match filter {
        Some(p) => (
            format!(r#"{{ type = ladspa name = rausch plugin = {} label = rauschfilter control = {{ Staerke = 0 }} }} "#, Value::from(p.to_string_lossy())),
            r#"{ output = "rausch:Out" input = "laut:In" } "#,
            "rausch",
        ),
        None => (String::new(), "", "laut"),
    };
    let (source, sink) = (Value::from(source), Value::from(sink));
    let both = r#"node.dont-move = true node.dont-fallback = true node.dont-reconnect = true state.restore-props = false state.restore-target = false application.name = "AE5 Studio""#;
    format!(
        r#"load-module libpipewire-module-filter-chain {{ media.name = "Mithören" node.description = "Mithören" filter.graph = {{ nodes = [ {node}{{ type = builtin name = laut label = linear control = {{ Mult = 0.0 Add = 0.0 }} }} {{ type = builtin name = grenze label = clamp control = {{ Min = -{CEILING:.2} Max = {CEILING:.2} }} }} {{ type = builtin name = l label = copy }} {{ type = builtin name = r label = copy }} ] links = [ {link}{{ output = "laut:Out" input = "grenze:In" }} {{ output = "grenze:Out" input = "l:In" }} {{ output = "grenze:Out" input = "r:In" }} ] inputs = [ "{first}:In" ] outputs = [ "l:Out" "r:Out" ] }} capture.props = {{ node.name = "{IN}" audio.position = [ MONO ] target.object = {source} node.latency = {buffer}/48000 {both} }} playback.props = {{ node.name = "{OUT}" audio.position = [ FL FR ] target.object = {sink} node.latency = {buffer}/48000 {both} }} }}"#
    )
}

/// Eintrag aus `pactl`, der zu diesem Knoten gehoert
fn stream(kind: &str, node: &str) -> Option<Value> {
    list(kind).into_iter().find(|s| s["properties"]["node.name"] == node)
}

fn proc_file(card: i32, pcm: &str, file: &str) -> String {
    std::fs::read_to_string(format!("/proc/asound/card{card}/{pcm}/sub0/{file}")).unwrap_or_default()
}

fn number(text: &str, key: &str) -> Option<f32> {
    let line = text.lines().find(|l| l.split(':').next().is_some_and(|k| k.trim() == key))?;
    line.split(':').nth(1)?.split_whitespace().next()?.parse().ok()
}

/// Wie viel Ton gerade in der Karte wartet, in Millisekunden
fn waiting_ms(card: i32, pcm: &str) -> Option<f32> {
    let status = proc_file(card, pcm, "status");
    status.contains("RUNNING").then_some(())?;
    Some(number(&status, "delay")? / number(&proc_file(card, pcm, "hw_params"), "rate")? * 1000.0)
}

/// USB-Geraete legen ihren Puffer beim Oeffnen fest. Hat ein anderes Programm das Mikrofon schon mit
/// grossem Puffer offen, bleibt es traege. Einmal zu und wieder auf, dann passt er.
fn reopen_if_slow(source: &str, (card, dev): (i32, u32), buffer: u32) {
    let hw = proc_file(card, &format!("pcm{dev}c"), "hw_params");
    let (Some(period), Some(rate)) = (number(&hw, "period_size"), number(&hw, "rate")) else { return };
    log::info!("Mithören: Mikrofonpuffer {period} bei {rate} Hz, gewünscht höchstens {buffer} bei 48000 Hz");
    if period / rate > buffer as f32 / 48000.0 * 1.05 {
        for state in ["1", "0"] {
            let _ = tool("pactl").args(["suspend-source", source, state]).status();
            thread::sleep(Duration::from_millis(60));
        }
    }
}

impl Loopback {
    /// `card` ist die AE-5, `mic` Karte und Geraet des Mikrofons (nur fuer die Anzeige der Verzoegerung)
    /// Ohne `filter` oder wenn PipeWire ihn nicht laden kann, laeuft das Mithoeren ohne Rauschunterdrueckung.
    pub fn start(source: &str, sink: &str, card: i32, mic: Option<(i32, u32)>, want: &ListenSettings, filter: Option<&Path>) -> Result<Self> {
        match Self::open(source, sink, card, mic, want, filter) {
            Err(e) if filter.is_some() => {
                log::warn!("Mithören mit Rauschunterdrückung startet nicht: {e}");
                Self::open(source, sink, card, mic, want, None)
            }
            done => done,
        }
    }

    fn open(source: &str, sink: &str, card: i32, mic: Option<(i32, u32)>, want: &ListenSettings, filter: Option<&Path>) -> Result<Self> {
        let mut child = tool("sh")
            .args(["-c", "{ cat; echo quit; } | pw-cli >/dev/null 2>&1"])
            .stdin(Stdio::piped())
            .spawn()
            .context("pw-cli startet nicht")?;
        let mut input = child.stdin.take().context("pw-cli nimmt nichts an")?;
        writeln!(input, "{}", module(source, sink, want.buffer, filter))?;
        let found = (0..60).find_map(|_| {
            thread::sleep(Duration::from_millis(50));
            let node: u32 = text(&stream("source-outputs", IN)?["properties"], "object.id").parse().ok()?;
            Some((node, stream("sink-inputs", OUT)?["index"].as_u64()?))
        });
        let Some((node, index)) = found else {
            drop(input);
            let _ = child.wait();
            bail!("Das Mikrofon lässt sich nicht mithören. Steckt es noch?");
        };
        if let Some(mic) = mic {
            reopen_if_slow(source, mic, want.buffer);
        }
        let shared = Arc::new(Shared {
            run: AtomicBool::new(true),
            want_db: AtomicU32::new(want.db.to_bits()),
            want_noise: AtomicU32::new(want.noise()),
            quiet: AtomicBool::new(false),
            howl: AtomicBool::new(false),
            level: AtomicU32::new(0),
            delay_ms: AtomicU32::new(0),
        });
        let meter = match meter(index, &shared) {
            Ok(m) => m,
            Err(e) => {
                drop(input);
                let _ = child.wait();
                return Err(e);
            }
        };
        let s = Arc::clone(&shared);
        let has_filter = filter.is_some();
        let gain = thread::spawn(move || follow(&s, input, node, card, mic, has_filter));
        Ok(Self { child, meter, shared, gain: Some(gain), mic, has_filter: filter.is_some() })
    }

    pub fn set_db(&self, db: f32) {
        self.shared.want_db.store(db.clamp(QUIETEST_DB, LOUDEST_DB).to_bits(), Relaxed);
    }

    /// 0 = aus, sonst die Staerke
    pub fn set_noise(&self, strength: u32) {
        self.shared.want_noise.store(strength, Relaxed);
    }

    /// Spitze seit der letzten Abfrage, hinter Lautstaerke und Begrenzer
    pub fn level(&self) -> f32 {
        f32::from_bits(self.shared.level.swap(0, Relaxed))
    }

    /// Was in den Puffern steckt. Wandler und USB kommen noch dazu.
    pub fn delay_ms(&self) -> Option<f32> {
        Some(load(&self.shared.delay_ms)).filter(|&d| d > 0.0)
    }

    /// Leise, solange der Rueckgabewert lebt
    pub fn quiet(&self) -> Quiet {
        self.shared.quiet.store(true, Relaxed);
        Quiet(Arc::clone(&self.shared))
    }

    pub fn howled(&self) -> bool {
        self.shared.howl.load(Relaxed)
    }

    pub fn broken(&mut self) -> bool {
        let gone = |c: &mut Child| !matches!(c.try_wait(), Ok(None));
        let mic_off = self.mic.is_some_and(|(c, d)| !proc_file(c, &format!("pcm{d}c"), "status").contains("RUNNING"));
        gone(&mut self.child) || gone(&mut self.meter) || mic_off || stream("sink-inputs", OUT).is_none()
    }
}

pub struct Quiet(Arc<Shared>);

impl Drop for Quiet {
    fn drop(&mut self) {
        self.0.quiet.store(false, Relaxed);
    }
}

impl Drop for Loopback {
    fn drop(&mut self) {
        self.shared.run.store(false, Relaxed);
        if let Some(g) = self.gain.take() {
            let _ = g.join();
        }
        let _ = self.meter.kill();
        let _ = self.meter.wait();
        let _ = self.child.wait();
    }
}

/// Fuehrt Lautstaerke und Rauschunterdrueckung nach und schaut einmal pro Sekunde auf die Puffer. Am Ende blendet sie aus
/// und schliesst die Eingabe von pw-cli.
fn follow(s: &Shared, mut input: ChildStdin, node: u32, card: i32, mic: Option<(i32, u32)>, has_filter: bool) {
    let mut now = QUIETEST_DB;
    let mut sent = f32::NAN;
    let mut noise = 0;
    let mut delays = Vec::new();
    loop {
        let run = s.run.load(Relaxed);
        let want = if run && !s.quiet.load(Relaxed) && !s.howl.load(Relaxed) { load(&s.want_db) } else { QUIETEST_DB };
        now = next_db(now, want);
        if now != sent {
            let mult = if now <= QUIETEST_DB && !s.quiet.load(Relaxed) { 0.0 } else { 10f32.powf(now / 20.0) };
            if writeln!(input, r#"set-param {node} Props {{ params = [ "laut:Mult" {mult:.6} ] }}"#).is_err() {
                return;
            }
            sent = now;
        }
        // Die Klicks der Messung sind fuer den Filter auch nur Rauschen.
        let want = if s.quiet.load(Relaxed) { 0 } else { s.want_noise.load(Relaxed) };
        if has_filter && want != noise {
            if writeln!(input, r#"set-param {node} Props {{ params = [ "rausch:Staerke" {want}.0 ] }}"#).is_err() {
                return;
            }
            noise = want;
        }
        if !run && now <= QUIETEST_DB {
            // Der letzte Wert soll noch ankommen, sonst knackt es.
            thread::sleep(TICK);
            return;
        }
        if let Some((c, d)) = mic {
            if let (Some(a), Some(b)) = (waiting_ms(c, &format!("pcm{d}c")), waiting_ms(card, "pcm0p")) {
                delays.push(a + b);
            }
            if delays.len() >= 50 {
                let mean = delays.iter().sum::<f32>() / delays.len() as f32;
                // Auf halbe Millisekunden, sonst zappelt die Anzeige.
                s.delay_ms.store(((mean * 2.0).round() / 2.0).to_bits(), Relaxed);
                delays.clear();
            }
        }
        thread::sleep(TICK);
    }
}

fn next_db(now: f32, want: f32) -> f32 {
    if want > now { (now + RISE_DB).min(want) } else { (now - 6.0).max(want) }
}

/// Hoert auf den eigenen Strom, also genau das, was im Kopfhoerer ankommt
fn meter(index: u64, shared: &Arc<Shared>) -> Result<Child> {
    let mut child = tool("parecord")
        .args(["--raw", "--format=float32le", "--rate=48000", "--channels=1", "--latency-msec=20"])
        .args(["--client-name=AE5 Studio", "--stream-name=Mithörpegel", &format!("--monitor-stream={index}")])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("parecord startet nicht")?;
    let out = child.stdout.take().context("parecord liefert nichts")?;
    let s = Arc::clone(shared);
    thread::spawn(move || {
        let mut full = 0;
        peaks(out, |p| {
            s.level.fetch_max(p.to_bits(), Relaxed);
            full = if p >= CEILING * 0.99 { full + 1 } else { 0 };
            if full >= HOWL {
                s.howl.store(true, Relaxed);
            }
        });
    });
    Ok(child)
}

/// Spitzenwerte aus einem Strom von float32, bis er endet. Positive f32 sortieren sich als Bits richtig.
pub fn peaks(mut out: impl Read, mut each: impl FnMut(f32)) {
    let mut buf = [0u8; 1920];
    while out.read_exact(&mut buf).is_ok() {
        each(buf.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]).abs()).fold(0.0, f32::max));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gets_loud_slowly_and_quiet_at_once() {
        let mut db = QUIETEST_DB;
        let ticks = (1..).find(|_| { db = next_db(db, 0.0); db == 0.0 }).unwrap();
        assert_eq!(ticks, 80, "1,6 s von ganz leise auf 0 dB");
        assert_eq!(next_db(0.0, -3.0), -3.0);
        assert_eq!(next_db(0.0, QUIETEST_DB), -6.0);
        assert_eq!(next_db(5.0, 5.0), 5.0);
    }

    #[test]
    fn the_chain_is_one_line_and_starts_silent() {
        let m = module("alsa_input.\"quer\"", "ziel", 128, None);
        assert!(!m.contains('\n') && m.len() < 4000);
        assert!(m.contains(r#"target.object = "alsa_input.\"quer\"""#) && m.contains("node.latency = 128/48000"));
        assert!(m.contains("Mult = 0.0") && m.contains("Min = -0.50 Max = 0.50"));
        assert_eq!(m.matches('{').count(), m.matches('}').count());
        assert!(m.contains(r#"inputs = [ "laut:In" ]"#) && !m.contains("ladspa"));
    }

    #[test]
    fn the_filter_sits_in_front_and_starts_switched_off() {
        let m = module("fox", "ziel", 32, Some(Path::new("/opt/mein ordner/x.so")));
        assert!(m.contains(r#"plugin = "/opt/mein ordner/x.so" label = rauschfilter control = { Staerke = 0 }"#));
        assert!(m.contains(r#"{ output = "rausch:Out" input = "laut:In" }"#) && m.contains(r#"inputs = [ "rausch:In" ]"#));
        assert!(!m.contains('\n') && m.len() < 4000);
        assert_eq!(m.matches('{').count(), m.matches('}').count());
    }

    #[test]
    fn reads_the_waiting_sound_from_the_kernel() {
        let status = "state: RUNNING\nowner_pid   : 7\ndelay       : 192\navail       : 192\n";
        assert_eq!(number(status, "delay"), Some(192.0));
        assert_eq!(number("access: MMAP\nrate: 48000 (48000/1)\nperiod_size: 64\n", "rate"), Some(48000.0));
        assert_eq!(number(status, "rate"), None);
    }

    /// Von aussen gesteuert, Zeile fuer Zeile: "rausch 2", "leise 1", am Ende die Eingabe schliessen
    #[test]
    #[ignore = "braucht ein PipeWire zum Testen"]
    fn steered_from_env() {
        let env = |k: &str| std::env::var(k).unwrap();
        let want = ListenSettings { buffer: env("PUFFER").parse().unwrap(), ..Default::default() };
        let l = Loopback::start(&env("MIKROFON"), &env("AUSGANG"), -1, None, &want, Some(Path::new(&env("FILTER")))).unwrap();
        println!("BEREIT {}", l.has_filter);
        let mut quiet = None;
        for line in std::io::stdin().lines().map_while(Result::ok) {
            match line.split_once(' ') {
                Some(("rausch", n)) => l.set_noise(n.parse().unwrap()),
                Some(("leise", n)) => quiet = (n == "1").then(|| l.quiet()),
                _ => panic!("{line}"),
            }
        }
        drop(quiet);
    }

    /// Der ganze Weg an stummen Geraeten eines eigenen PipeWire
    #[test]
    #[ignore = "braucht ein PipeWire zum Testen"]
    fn whole_way_from_env() {
        let env = |k: &str| std::env::var(k).unwrap();
        let (mic, sink) = (env("MIKROFON"), env("AUSGANG"));
        let filter = std::env::var("FILTER").ok().map(PathBuf::from);
        let want = ListenSettings { denoise: filter.is_some(), ..Default::default() };
        let mut l = Loopback::start(&mic, &sink, -1, None, &want, filter.as_deref()).unwrap();
        println!("FILTER {}", l.has_filter);
        let rise: Vec<f32> = (0..24).map(|_| { thread::sleep(Duration::from_millis(100)); l.level() }).collect();
        println!("EIN {rise:.3?}");
        assert!(!l.broken());
        println!("PFEIFT {}", l.howled());
        thread::sleep(Duration::from_millis(300));
        l.level();
        thread::sleep(Duration::from_millis(100));
        println!("DANN {:.4}", l.level());
        l.shared.howl.store(false, Relaxed);
        l.set_db(-12.0);
        thread::sleep(Duration::from_millis(300));
        l.level();
        thread::sleep(Duration::from_millis(200));
        println!("LEISE {:.3}", l.level());
        println!("BEREIT");
        let _ = std::io::stdin().read_line(&mut String::new());
        for _ in 0..3 {
            let q = l.quiet();
            println!("MESSUNG {:?}", crate::audio::delay::measure(&sink));
            drop(q);
            let _ = std::io::stdin().read_line(&mut String::new());
        }
        let t = std::time::Instant::now();
        drop(l);
        println!("AUS {:.2}", t.elapsed().as_secs_f32());
    }
}
