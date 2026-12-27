//! Feiner EQ: beliebige Filter, die PipeWire direkt im Ausgang der AE-5 rechnet, noch vor der
//! Karte. Er gilt fuer alles, was dort laeuft, und braucht kein zusaetzliches Ausgabegeraet.
//! PipeWire vergisst ihn, sobald der Ausgang neu angelegt wird; `ApplySoftEq::hold` setzt ihn
//! dann wieder ein.
//!
//! Dazu kommen auf Wunsch 30 feste Regler. Ihre Filter rechnet die Oberflaeche aus
//! (`thirdFilters` in softeq.ts), hier haengen sie einfach hinten an der Kette.

use crate::audio::pipewire::{ae5_node, tool};
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::process::{Child, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

const GRAPH: &str = "audioconvert.filter-graph.0";
/// Glaettet das Ueberblenden. Tiefer waere weicher, aber bei 192 kHz rechnet der Filter dann ungenau.
const SMOOTH_HZ: f32 = 400.0;
/// Ein Schritt gilt erst mit dem naechsten Block, dann schwingt der Tiefpass noch aus.
const FADED: Duration = Duration::from_millis(25);
pub const MAX_FILTERS: usize = 20;
/// Drei Regler je Oktave, 25 Hz bis 20 kHz
pub const THIRDS: usize = 30;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum FilterKind {
    Peak,
    LowShelf,
    HighShelf,
    LowCut,
    HighCut,
    Notch,
}

impl FilterKind {
    fn label(self) -> &'static str {
        match self {
            Self::Peak => "bq_peaking",
            Self::LowShelf => "bq_lowshelf",
            Self::HighShelf => "bq_highshelf",
            Self::LowCut => "bq_highpass",
            Self::HighCut => "bq_lowpass",
            Self::Notch => "bq_notch",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SoftFilter {
    pub kind: FilterKind,
    pub hz: f32,
    pub db: f32,
    pub q: f32,
    pub on: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SoftEq {
    pub on: bool,
    /// Vorverstaerkung in dB, damit Anhebungen nicht uebersteuern
    pub preamp: f32,
    pub filters: Vec<SoftFilter>,
    /// 0 = aus, 1 … 3 = wie viel vom anderen Kanal dazukommt
    pub crossfeed: u8,
    /// Die Oberflaeche zeigt 30 Regler statt der zehn aus der Karte
    pub thirds: bool,
    pub bands_on: bool,
    /// Stellung der 30 Regler in dB, leer = noch nie benutzt
    pub bands: Vec<f32>,
    /// Die Filter dazu
    pub band_filters: Vec<SoftFilter>,
}

fn tidy_filter(f: &mut SoftFilter) {
    let ok = |v: f32, lo: f32, hi: f32, or: f32| if v.is_finite() { v.clamp(lo, hi) } else { or };
    f.hz = ok(f.hz, 10.0, 21000.0, 1000.0);
    f.db = ok(f.db, -30.0, 20.0, 0.0);
    f.q = ok(f.q, 0.1, 30.0, 1.0);
}

impl SoftEq {
    /// Alles in sinnvolle Grenzen holen, bevor es an PipeWire geht
    pub fn tidy(mut self) -> Self {
        let ok = |v: f32, lo: f32, hi: f32, or: f32| if v.is_finite() { v.clamp(lo, hi) } else { or };
        self.preamp = ok(self.preamp, -30.0, 12.0, 0.0);
        self.crossfeed = self.crossfeed.min(3);
        self.filters.truncate(MAX_FILTERS);
        self.filters.iter_mut().for_each(tidy_filter);
        for b in &mut self.bands {
            *b = ok(*b, -24.0, 15.0, 0.0);
        }
        for f in &mut self.band_filters {
            tidy_filter(f);
            (f.kind, f.on) = (FilterKind::Peak, true);
        }
        if self.bands.len() != THIRDS || self.band_filters.len() != THIRDS {
            self.bands_on = false;
            self.bands.clear();
            self.band_filters.clear();
        }
        self
    }

    /// Rechnet PipeWire irgendetwas davon?
    pub fn running(&self) -> bool {
        self.on || self.bands_on
    }

    /// Nur noch der EQ in der Karte
    pub fn all_off(self) -> Self {
        Self { on: false, thirds: false, bands_on: false, ..self }
    }

    fn active(&self) -> impl Iterator<Item = &SoftFilter> {
        let own = self.filters.iter().filter(|f| self.on && f.on);
        // Immer alle 30, auch die auf 0 dB: so bleibt der Aufbau gleich, wenn man an einem zieht.
        own.chain(self.band_filters.iter().filter(|_| self.bands_on))
    }

    /// Nur fuer Stereo: bei Mehrkanal gaebe es kein "anderes Ohr".
    fn crossfeed_for(&self, channels: usize) -> u8 {
        if self.on && channels == 2 {
            self.crossfeed
        } else {
            0
        }
    }

    fn has_filters(&self) -> bool {
        self.running() && (self.preamp != 0.0 || self.active().next().is_some())
    }

    fn pre(&self) -> f32 {
        10f32.powf(self.preamp / 20.0)
    }

    /// Werte einer der beiden Ketten
    fn values(&self, chain: char) -> Vec<(String, f32)> {
        let mut v = vec![(format!("{chain}vor:Mult"), self.pre())];
        for (i, f) in self.active().enumerate() {
            v.push((format!("{chain}{i}:Freq"), f.hz));
            v.push((format!("{chain}{i}:Q"), f.q));
            v.push((format!("{chain}{i}:Gain"), f.db));
        }
        v
    }

    /// Filterkette fuer PipeWire, leer = keine.
    ///
    /// Aendert sich ein Wert, setzt PipeWire den Filter auf null zurueck, das knackt. Darum gibt
    /// es alles zweimal (a und b): verstellt wird immer die Kette, die gerade nicht zu hoeren ist,
    /// danach wird uebergeblendet. Der Durchgang d traegt den Ton, solange keine von beiden dran
    /// ist: heraus kommt d + ga * (a - d) + gb * (b - d). Die Tiefpaesse as und bs glaetten ga, gb.
    fn graph(&self, through: f32) -> String {
        if !self.has_filters() {
            return String::new();
        }
        let node = |name: &str, label: &str, control: String| format!(" {{ type = builtin name = {name} label = {label} control = {{ {control} }} }}");
        let link = |from: &str, to: &str| format!(" {{ output = \"{from}:Out\" input = \"{to}\" }}");
        let mut nodes = node("ein", "copy", String::new())
            + &node("d", "linear", format!("Mult = {through:.6} Add = 0.0"))
            + &node("weg", "linear", format!("Mult = {:.6} Add = 0.0", -through))
            + &node("aus", "mixer", String::new());
        let mut links = link("ein", "d:In") + &link("ein", "weg:In") + &link("d", "aus:In 1");
        for (c, port) in [('a', 2), ('b', 3)] {
            nodes += &node(&format!("{c}vor"), "linear", format!("Mult = {:.6} Add = 0.0", self.pre()));
            links += &link("ein", &format!("{c}vor:In"));
            let mut last = format!("{c}vor");
            for (i, f) in self.active().enumerate() {
                let me = format!("{c}{i}");
                nodes += &node(&me, f.kind.label(), format!("Freq = {:.2} Q = {:.4} Gain = {:.3}", f.hz, f.q, f.db));
                links += &link(&last, &format!("{me}:In"));
                last = me;
            }
            nodes += &node(&format!("{c}g"), "linear", "Mult = 0.0 Add = 0.0".into());
            nodes += &node(&format!("{c}s"), "bq_lowpass", format!("Freq = {SMOOTH_HZ:.1} Q = 0.5"));
            nodes += &node(&format!("{c}diff"), "mixer", String::new());
            nodes += &node(&format!("{c}m"), "mult", String::new());
            links += &link("ein", &format!("{c}g:In"));
            links += &link(&format!("{c}g"), &format!("{c}s:In"));
            links += &link(&last, &format!("{c}diff:In 1"));
            links += &link("weg", &format!("{c}diff:In 2"));
            links += &link(&format!("{c}diff"), &format!("{c}m:In 1"));
            links += &link(&format!("{c}s"), &format!("{c}m:In 2"));
            links += &link(&format!("{c}m"), &format!("aus:In {port}"));
        }
        format!("{{ nodes = [{nodes} ] links = [{links} ] inputs = [ \"ein:In\" ] outputs = [ \"aus:Out\" ] }}")
    }

    /// Aufbau der Kette ohne die Werte: bleibt er gleich, reicht es, die Werte zu aendern.
    fn shape(&self) -> String {
        if !self.has_filters() {
            return String::new();
        }
        self.active().map(|f| f.kind.label()).collect::<Vec<_>>().join(",") + ";"
    }

    /// So lange braucht eine frisch gesetzte Kette, bis sie eingeschwungen ist. Es zaehlt nur, was
    /// sich gegenueber `before` geaendert hat: der Rest laeuft ungestoert weiter, auch ungehoert.
    fn settle(&self, before: &[(String, f32)], now: &[(String, f32)]) -> Duration {
        let slowest = self
            .active()
            .enumerate()
            .filter(|(i, f)| {
                let part = 1 + i * 3..4 + i * 3;
                let quiet = f.db == 0.0 && matches!(f.kind, FilterKind::Peak | FilterKind::LowShelf | FilterKind::HighShelf);
                !quiet && before.get(part.clone()) != now.get(part)
            })
            .map(|(_, f)| 3.0 * f.q / (std::f32::consts::PI * f.hz))
            .fold(0.0, f32::max);
        Duration::from_millis(25 + (slowest * 1000.0).min(150.0) as u64)
    }

    /// Tiefen und Mitten leicht aufs andere Ohr, wie bei Lautsprechern. Was drueben dazukommt,
    /// geht hier ab: gleicher Ton auf beiden Seiten bleibt damit exakt unveraendert. Der
    /// Tiefpass bringt die passende Verzoegerung von rund 0,3 ms gleich mit.
    fn crossfeed_graph(&self) -> String {
        let Some(part) = [0.25f32, 0.33, 0.4].get((self.crossfeed as usize).wrapping_sub(1)) else {
            return String::new();
        };
        let mut nodes = String::new();
        let mut links = String::new();
        for (me, other) in [("l", "r"), ("r", "l")] {
            nodes += &format!(
                " {{ type = builtin name = {me}ein label = copy }}\
                 {{ type = builtin name = {me}tief label = bq_lowpass control = {{ Freq = 1000.0 Q = 0.5 }} }}\
                 {{ type = builtin name = {me}weg label = linear control = {{ Mult = -{part} Add = 0.0 }} }}\
                 {{ type = builtin name = {me}hin label = linear control = {{ Mult = {part} Add = 0.0 }} }}\
                 {{ type = builtin name = {me}mix label = mixer }}"
            );
            links += &format!(
                " {{ output = \"{me}ein:Out\" input = \"{me}mix:In 1\" }}\
                 {{ output = \"{me}ein:Out\" input = \"{me}tief:In\" }}\
                 {{ output = \"{me}tief:Out\" input = \"{me}weg:In\" }}\
                 {{ output = \"{me}tief:Out\" input = \"{me}hin:In\" }}\
                 {{ output = \"{me}weg:Out\" input = \"{me}mix:In 2\" }}\
                 {{ output = \"{me}hin:Out\" input = \"{other}mix:In 3\" }}"
            );
        }
        format!("{{ nodes = [{nodes} ] links = [{links} ] inputs = [ \"lein:In\" \"rein:In\" ] outputs = [ \"lmix:Out\" \"rmix:Out\" ] }}")
    }
}

/// Was gerade in PipeWire steckt
#[derive(Default)]
struct Applied {
    node: u32,
    serial: String,
    shape: String,
    /// Kette, die gerade zu hoeren ist; None = Durchgang
    chain: Option<char>,
    /// zuletzt gesetzte Werte der Ketten a und b
    values: [Vec<(String, f32)>; 2],
    /// Vorverstaerkung, bei der gerade umgebaut wird
    pre: f32,
    crossfeed: u8,
    /// ab dann ist die andere Kette wirklich nicht mehr zu hoeren
    faded: Option<Instant>,
}

impl Applied {
    /// Steckt genau dieser EQ schon im Ausgang?
    fn has(&self, eq: &SoftEq, channels: usize) -> bool {
        self.shape == eq.shape()
            && self.crossfeed == eq.crossfeed_for(channels)
            && (self.shape.is_empty() || self.chain.is_some_and(|c| self.values[at(c)] == eq.values(c)))
    }
}

#[derive(Default)]
pub struct ApplySoftEq {
    now: Mutex<Applied>,
}

fn set_params(node: u32, params: &[(String, String)]) -> Result<()> {
    let list: Vec<String> = params.iter().map(|(k, v)| format!("\"{k}\" {v}")).collect();
    let props = format!("{{ params = [ {} ] }}", list.join(" "));
    let mut err = String::new();
    // pw-cli stolpert manchmal ueber fremde Eintraege, die gerade verschwinden. Dann hilft ein
    // neuer Versuch; dieselben Werte doppelt zu setzen schadet nicht.
    for _ in 0..4 {
        let out = tool("pw-cli").args(["s", &node.to_string(), "Props", &props]).output()?;
        err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if out.status.success() && !err.contains("rror") {
            return Ok(());
        }
    }
    Err(anyhow!("PipeWire nimmt den feinen EQ nicht an. {err}"))
}

fn set_values(node: u32, values: &[(String, f32)]) -> Result<()> {
    let v: Vec<_> = values.iter().map(|(k, v)| (k.clone(), format!("{v:.6}"))).collect();
    set_params(node, &v)
}

const fn at(chain: char) -> usize {
    (chain == 'b') as usize
}

const fn other(chain: char) -> char {
    if chain == 'a' {
        'b'
    } else {
        'a'
    }
}

/// Blendet in drei Schritten ueber, None = Durchgang. Ganz fertig ist es erst nach `FADED`.
fn fade(node: u32, from: Option<char>, to: Option<char>) -> Result<()> {
    for step in 1..=3 {
        let g = step as f32 / 3.0;
        let v: Vec<_> = [(from, 1.0 - g), (to, g)].iter().filter_map(|(c, g)| Some((format!("{}g:Add", (*c)?), *g))).collect();
        if v.is_empty() {
            break;
        }
        set_values(node, &v)?;
        thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Haelt den Ausgang mit Stille wach. Schlaeft er, nimmt PipeWire zwar den Aufbau an, aber keine
/// Werte: nach dem Aufwachen liefe der Ton dann am EQ vorbei. Einmal gesetzt, uebersteht er den Schlaf.
struct Awake(Child);

impl Awake {
    fn new(pci_bdf: &str, sink: &str) -> Result<Self> {
        let silence = tool("pacat")
            .args(["--playback", "--raw", "--format=s16le", "--rate=48000", "--channels=2", "--latency-msec=40"])
            .args(["--client-name=AE5 Studio", "--stream-name=Stille", "-d", sink, "/dev/zero"])
            .stderr(Stdio::null())
            .spawn()?;
        let awake = Self(silence);
        for _ in 0..40 {
            if ae5_node(pci_bdf).is_some_and(|n| n.running) {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        Ok(awake)
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        // Erst fertig ueberblenden lassen.
        thread::sleep(FADED);
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl ApplySoftEq {
    /// Setzt den EQ in den Ausgang der AE-5. false = der Ausgang ist gerade nicht da.
    pub fn apply(&self, eq: &SoftEq, pci_bdf: &str) -> Result<bool> {
        let Some(sink) = ae5_node(pci_bdf) else {
            self.now.lock().unwrap().node = 0;
            return Ok(false);
        };
        let settled = {
            let mut now = self.now.lock().unwrap();
            if now.serial != sink.serial {
                now.node = 0;
                now.serial = sink.serial;
            }
            now.node == sink.id && now.has(eq, sink.channels)
        };
        let _awake = if sink.running || settled { None } else { Some(Awake::new(pci_bdf, &sink.name)?) };
        self.apply_to(eq, sink.id, sink.channels).map(|_| true)
    }

    pub fn apply_to(&self, eq: &SoftEq, node: u32, channels: usize) -> Result<()> {
        let mut now = self.now.lock().unwrap();
        if now.node != node {
            *now = Applied { node, serial: std::mem::take(&mut now.serial), pre: 1.0, ..Default::default() };
            // Vielleicht steckt noch ein EQ vom letzten Mal im Ausgang.
            let (filters, crossfeed) = leftovers(node)?;
            if filters {
                now.shape = "vom letzten Mal".into();
                // Beim Umbau soll es nicht kurz lauter werden.
                now.pre = eq.pre().min(1.0);
            }
            if crossfeed {
                now.crossfeed = u8::MAX;
            }
        }
        let shape = eq.shape();
        if shape != now.shape {
            // Erst auf den Durchgang, dann umbauen: beides ist dann nicht zu hoeren.
            if !now.shape.is_empty() {
                let through = if shape.is_empty() { 1.0 } else { now.pre };
                set_values(node, &[("d:Mult".into(), through), ("weg:Mult".into(), -through)])?;
                if now.chain.is_some() {
                    fade(node, now.chain, None)?;
                } else {
                    // Welche Kette vom letzten Mal zu hoeren ist, weiss hier niemand.
                    set_values(node, &[("ag:Add".into(), 0.0), ("bg:Add".into(), 0.0)])?;
                }
                thread::sleep(FADED);
                now.chain = None;
                now.pre = through;
            }
            set_params(node, &[(GRAPH.into(), quoted(&eq.graph(now.pre)))])?;
            now.shape.clone_from(&shape);
            now.values = Default::default();
            // Grosse Ketten brauchen einen Moment, bis PipeWire sie meldet.
            let arrived = || {
                (0..15).any(|n| {
                    thread::sleep(Duration::from_millis(if n == 0 { 0 } else { 30 }));
                    has_graph(node)
                })
            };
            if !shape.is_empty() && !arrived() {
                now.node = 0;
                return Err(anyhow!("PipeWire hat den feinen EQ nicht übernommen. Er braucht PipeWire 1.4 oder neuer."));
            }
        }
        if !shape.is_empty() {
            let same = now.chain.filter(|&c| now.values[at(c)] == eq.values(c));
            if let Some(c) = same {
                // Nur bestaetigen. Gleiche Werte noch einmal zu setzen ist nicht zu hoeren.
                let mut v = now.values[at(c)].clone();
                v.extend([(format!("{c}g:Add"), 1.0), (format!("{}g:Add", other(c)), 0.0)]);
                set_values(node, &v)?;
            } else {
                let next = now.chain.map_or('a', other);
                let values = eq.values(next);
                if let Some(t) = now.faded {
                    thread::sleep(t.saturating_duration_since(Instant::now()));
                }
                set_values(node, &values)?;
                thread::sleep(eq.settle(&now.values[at(next)], &values));
                fade(node, now.chain, Some(next))?;
                now.chain = Some(next);
                now.faded = Some(Instant::now() + FADED);
                now.values[at(next)] = values;
                now.pre = eq.pre();
            }
        }
        let crossfeed = eq.crossfeed_for(channels);
        if crossfeed != now.crossfeed {
            let g = if crossfeed == 0 { String::new() } else { eq.crossfeed_graph() };
            set_params(node, &[("audioconvert.filter-graph.1".into(), quoted(&g))])?;
            now.crossfeed = crossfeed;
        }
        Ok(())
    }

    /// Ist der Ausgang neu angelegt worden, den EQ wieder einsetzen. Sonst nur die Werte
    /// nachreichen: solange der Ausgang noch anlaeuft, rechnet PipeWire sonst ohne sie.
    pub fn hold(&self, eq: &SoftEq, pci_bdf: &str) {
        if eq.running() {
            if let Err(e) = self.apply(eq, pci_bdf) {
                log::warn!("{e}");
            }
        }
    }

    pub fn is_applied(&self) -> bool {
        let now = self.now.lock().unwrap();
        now.node != 0 && (!now.shape.is_empty() || now.crossfeed > 0)
    }
}

fn props(node: u32) -> String {
    tool("pw-cli").args(["e", &node.to_string(), "Props"]).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

fn has_graph(node: u32) -> bool {
    props(node).contains("\"avor:Mult\"")
}

/// Stecken im Ausgang schon Filter, steckt schon Crossfeed drin?
///
/// Hat der Ausgang einmal geschlafen, rechnen die Filter weiter, PipeWire nennt ihre Werte aber
/// erst wieder, nachdem man einen gesetzt hat. Diese beiden stehen immer genau so.
fn leftovers(node: u32) -> Result<(bool, bool)> {
    set_values(node, &[("d:Add".into(), 0.0), ("ltief:Q".into(), 0.5)])?;
    thread::sleep(Duration::from_millis(50));
    let p = props(node);
    Ok((p.contains("\"avor:Mult\""), p.contains("\"ltief:Freq\"")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter(kind: FilterKind, on: bool) -> SoftFilter {
        SoftFilter { kind, hz: 1000.0, db: 3.0, q: 1.0, on }
    }

    #[test]
    fn off_means_no_graph_at_all() {
        let mut eq = SoftEq { filters: vec![filter(FilterKind::Peak, true)], ..Default::default() };
        assert_eq!(eq.graph(1.0), "");
        assert_eq!(eq.shape(), "");
        eq.on = true;
        assert!(eq.graph(1.0).contains("bq_peaking"));
        eq.filters[0].on = false;
        assert_eq!(eq.graph(1.0), "");
    }

    #[test]
    fn values_follow_the_filters_in_the_graph() {
        let eq = SoftEq {
            on: true,
            filters: vec![filter(FilterKind::LowCut, true), filter(FilterKind::Notch, false), filter(FilterKind::HighShelf, true)],
            ..Default::default()
        };
        let g = eq.graph(1.0);
        assert!(!g.contains("bq_notch") && g.contains("output = \"a0:Out\" input = \"a1:In\""));
        for (k, _) in eq.values('a').into_iter().chain(eq.values('b')) {
            assert!(g.contains(&format!("name = {}", k.split(':').next().unwrap())), "{k}");
        }
        assert_eq!(g.matches('{').count(), g.matches('}').count());
        assert_eq!(g.matches('[').count(), g.matches(']').count());
    }

    /// Setzt nacheinander jede Zeile aus AE5_TEST_EQ (JSON) in den Knoten AE5_TEST_NODE und wartet
    /// jeweils auf eine Zeile von der Eingabe, damit ein Messprogramm dazwischen messen kann.
    #[test]
    #[ignore = "braucht PipeWire und ein Messprogramm"]
    fn apply_from_env() {
        let node = std::env::var("AE5_TEST_NODE").unwrap().parse().unwrap();
        let engine = ApplySoftEq::default();
        for line in std::env::var("AE5_TEST_EQ").unwrap().lines() {
            let eq: SoftEq = serde_json::from_str(line).unwrap();
            engine.apply_to(&eq.tidy(), node, 2).unwrap();
            eprintln!("GESETZT");
            std::io::stdin().read_line(&mut String::new()).unwrap();
        }
    }

    #[test]
    fn a_sleeping_output_is_only_woken_for_something_new() {
        let eq = thirty(3.0);
        let mut now = Applied { shape: eq.shape(), chain: Some('b'), ..Default::default() };
        now.values[1] = eq.values('b');
        assert!(now.has(&eq, 2));
        assert!(!now.has(&thirty(4.0), 2));
        assert!(!now.has(&eq.clone().all_off(), 2));
        assert!(Applied::default().has(&eq.all_off(), 2));
        let crossfeed = SoftEq { on: true, crossfeed: 2, ..Default::default() };
        assert!(!Applied::default().has(&crossfeed, 2));
        assert!(Applied::default().has(&crossfeed, 6));
        // Reste vom letzten Mal sind nie das, was jetzt gelten soll.
        assert!(!Applied { shape: "vom letzten Mal".into(), ..Default::default() }.has(&SoftEq::default(), 2));
    }

    fn thirty(db: f32) -> SoftEq {
        let band_filters = (0..30).map(|i| SoftFilter { hz: 25.0 * 2f32.powf(i as f32 / 3.0), db: if i == 16 { db } else { 0.0 }, ..filter(FilterKind::Peak, true) }).collect();
        SoftEq { bands_on: true, bands: vec![0.0; 30], band_filters, ..Default::default() }
    }

    #[test]
    fn moving_a_slider_never_rebuilds_the_chain() {
        let (a, b) = (thirty(0.0).tidy(), thirty(-6.0).tidy());
        assert!(a.bands_on && a.shape() == b.shape());
        assert_eq!(a.graph(1.0).matches("bq_peaking").count(), 60);
        // nur 1 kHz hat sich geaendert, also muss niemand auf den Tiefbass warten
        assert_eq!(b.settle(&a.values('a'), &b.values('a')), Duration::from_millis(25));
        assert_eq!(a.settle(&[], &a.values('a')), Duration::from_millis(25));
        let mut low = a.clone();
        low.band_filters[0].db = 3.0;
        assert!(low.settle(&a.values('b'), &low.values('b')) > Duration::from_millis(60));
    }

    #[test]
    fn half_a_set_of_sliders_is_no_set() {
        let mut eq = thirty(3.0);
        eq.band_filters.pop();
        assert!(!eq.tidy().running());
        assert!(!serde_json::from_str::<SoftEq>(r#"{"on":false,"preamp":-3,"filters":[],"crossfeed":0}"#).unwrap().running());
    }

    #[test]
    fn wild_values_are_tamed() {
        let mut f = filter(FilterKind::Peak, true);
        (f.hz, f.db, f.q) = (f32::NAN, 99.0, 0.0);
        let eq = SoftEq { preamp: f32::INFINITY, filters: vec![f; 40], crossfeed: 9, ..Default::default() }.tidy();
        assert_eq!((eq.preamp, eq.crossfeed, eq.filters.len()), (0.0, 3, MAX_FILTERS));
        assert_eq!((eq.filters[0].hz, eq.filters[0].db, eq.filters[0].q), (1000.0, 20.0, 0.1));
    }
}
