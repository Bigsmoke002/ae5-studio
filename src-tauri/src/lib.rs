pub mod actions;
pub mod audio;
pub mod encoder;
pub mod hal;
pub mod health;
pub mod profiles;
pub mod programs;
pub mod rgb;
pub mod settings;

use actions::Action;
use alsa::PollDescriptors;
use audio::fft_meter::{FftMeterHandle, SCOPE_OPEN};
use audio::listen::{pick_mic, ListenSettings, ListenState, Listening, Way};
use audio::monitor;
use audio::pipewire;
use audio::soft_eq::{ApplySoftEq, SoftEq};
use audio::tone::{TonePlayer, ToneSettings};
use encoder::SurroundEncoderManager;
use hal::alsa_backend::AlsaHal;
use hal::models::*;
use health::tech::{tech_info, TechGroup};
use health::{harden_pcie_chain, inspect_health, is_helper_installed, known_bdf, recover_pcie_card};
use programs::{Program, ProgramRule};
use rgb::RgbEngine;
use settings::{ScoutMemory, SettingsStore, StoredRgb};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

pub struct AppState {
    pub hal: Mutex<AlsaHal>,
    pub encoder: Mutex<SurroundEncoderManager>,
    pub fft: FftMeterHandle,
    pub rgb: RgbEngine,
    pub dsp_synced: AtomicBool,
    pub cached_pw: Mutex<(std::time::Instant, PipeWireState)>,
    pub cached_health: Mutex<(std::time::Instant, HealthState)>,
    pub settings: SettingsStore,
    /// Ein Neustart der Karte laeuft
    pub recovering: AtomicBool,
    /// Der Bereich "Licht" ist offen und zeigt die Vorschau
    pub light_open: AtomicBool,
    pub soft_eq: ApplySoftEq,
    pub tone: TonePlayer,
    pub listen: Listening,
}

impl AppState {
    fn core(&self) -> Core<'_> {
        Core { hal: &self.hal, settings: &self.settings, soft_eq: &self.soft_eq }
    }

    /// Merkt sich den feinen EQ und setzt ihn in den Ausgang.
    fn use_soft_eq(&self, eq: SoftEq) -> Result<(), String> {
        self.settings.update(|s| s.soft_eq = eq.clone());
        self.soft_eq.apply(&eq, &known_bdf()).map(|_| ()).map_err(|e| e.to_string())
    }

    fn build_full_state(&self) -> Ae5FullState {
        self.build_state_inner(true)
    }

    fn build_fast_state(&self) -> Ae5FullState {
        self.build_state_inner(false)
    }

    fn build_state_inner(&self, force_refresh: bool) -> Ae5FullState {
        let mut hal = self.hal.lock().unwrap();
        if force_refresh {
            hal.refresh_detection();
        }
        let card = hal.card.clone();

        let (ac3_ok, dts_ok, enc_state) = {
            let mut enc = self.encoder.lock().unwrap();
            let (a, d) = enc.capabilities();
            (a, d, enc.state())
        };

        let helper_ok = is_helper_installed();
        let synced = self.dsp_synced.load(Ordering::Relaxed);
        let (mut caps, jacks, mut sbx, eq, output, mut mic) =
            hal.read_hardware_state(synced, helper_ok, ac3_ok, dts_ok);
        drop(hal);
        let stored = self.settings.get();
        if card.backend == DriverBackend::StockCa0132 {
            // Der Kernel-Treiber kennt keinen Scout Mode, die App baut ihn nach.
            caps.scout_mode = true;
            sbx.scout_mode = stored.scout.is_some();
            // Mithoeren kann der DSP, der Kernel-Treiber bietet es nur nicht an.
            caps.mic_monitor = helper_ok && monitor::helper_knows();
            mic.mic_monitor = self.listen.is_on();
        }

        let health_state = {
            let mut ch = self.cached_health.lock().unwrap();
            if force_refresh || ch.0.elapsed() > Duration::from_secs(3) {
                ch.1 = inspect_health(card.index);
                ch.0 = std::time::Instant::now();
            }
            ch.1.clone()
        };

        let mut pw_state = {
            let mut cp = self.cached_pw.lock().unwrap();
            if force_refresh || cp.0.elapsed() > Duration::from_secs(3) {
                cp.1 = pipewire::query_pipewire_state(&health_state.pci_bdf);
                cp.0 = std::time::Instant::now();
            }
            cp.1.clone()
        };
        pw_state.card_rate = pipewire::card_rate(card.index);
        let listen = ListenState {
            on: self.listen.is_on() || mic.mic_monitor,
            way: chosen_way(&stored.listen, !pw_state.mics.is_empty()),
            source: pick_mic(&pw_state.mics, &stored.listen.source, &pw_state.default_mic).map(|m| m.name.clone()).unwrap_or_default(),
            mics: pw_state.mics.clone(),
            db: stored.listen.db,
            buffer: stored.listen.buffer,
            denoise: stored.listen.denoise,
            strength: stored.listen.strength,
            has_filter: self.listen.has_filter(),
            delay_ms: self.listen.delay_ms(),
            measured_ms: self.listen.measured_ms(),
        };

        let rgb_state = self.rgb.get_state();

        Ae5FullState {
            backend: card.backend,
            card_index: card.index,
            card_id: card.id,
            card_name: card.name,
            capabilities: caps,
            jacks,
            sbx,
            eq,
            output,
            mic,
            pipewire: pw_state,
            encoder: enc_state,
            rgb: rgb_state,
            health: health_state,
            keep_front_open: stored.keep_front_open,
            dsp_meter: !stored.dsp_meter_off,
            listen,
            soft_eq: stored.soft_eq,
            soft_eq_active: self.soft_eq.is_applied(),
            soft_eq_login: login_file().is_some_and(|p| p.exists()),
        }
    }

    /// Reglerstand merken, solange die Karte gesund ist. Er wird nach einem Absturz
    /// zurueckgeschrieben.
    fn remember_controls(&self) {
        if self.recovering.load(Ordering::Relaxed) {
            return;
        }
        let hal = self.hal.lock().unwrap();
        let h = inspect_health(hal.card.index);
        if hal.card.index < 0 || h.status == "hung" || h.status == "missing" {
            return;
        }
        if let Ok(mut now) = hal.snapshot() {
            drop(hal);
            // Beim Mithoeren ueber das Kabel steht der Eingang nur vorlaeufig auf Line.
            if let Some(old) = self.settings.get().input_before {
                if let Some(c) = now.iter_mut().find(|c| c.name == INPUT[0]) {
                    c.values = vec![old as i64];
                }
            }
            if !now.is_empty() && now != self.settings.get().last_good {
                self.settings.update(|s| s.last_good = now);
            }
        }
    }

    /// Mithoeren beenden, wenn es nicht mehr laeuft oder der Ton jetzt aus den Lautsprechern kommt
    fn hold_monitor(&self) {
        if !self.listen.is_on() {
            return;
        }
        let (_, _, _, _, out, mic) = self.hal.lock().unwrap().read_hardware_state(true, false, false, false);
        let unplugged = self.settings.get().input_before.is_some() && Some(mic.input_source) != line_input(&mic.input_source_options);
        if out.output_select != HEADPHONES || unplugged {
            stop_listening(self);
            return;
        }
        if self.listen.check() {
            actions::show("dialog-warning", "Mithören aus, es hat gepfiffen");
        }
        if !self.listen.is_on() {
            stop_listening(self);
        }
    }

    /// PipeWires Kopfhoerer-Anschluss schaltet "Front" stumm. Auf dieser Karte haengt der
    /// Kopfhoerer am selben Wandler, also wieder aufmachen, wenn das so gewuenscht ist.
    fn hold_front_open(&self) -> bool {
        if !self.settings.get().keep_front_open || self.recovering.load(Ordering::Relaxed) {
            return false;
        }
        let hal = self.hal.lock().unwrap();
        if hal.card.backend != DriverBackend::StockCa0132 {
            return false;
        }
        let (_, _, _, _, out, _) = hal.read_hardware_state(true, false, false, false);
        out.output_select == HEADPHONES
            && !out.front_on
            && hal.write_bool(&["Front Playback Switch"], true).is_ok()
    }
}

/// Eintrag "Headphone" in "Output Select"
const HEADPHONES: usize = 1;

/// Meldungen der Karte abholen. `ctl` muss nicht-blockierend offen sein, sonst wartet schon
/// der zweite Aufruf auf die naechste Meldung und die Ueberwachung steht still.
fn drain_events(ctl: &alsa::ctl::Ctl) -> bool {
    let mut any = false;
    while let Ok(Some(_)) = ctl.read() {
        any = true;
    }
    any
}

/// So leise ist der Kopfhoererweg, wenn er zum ersten Mal wieder aufgeht.
const SAFE_LEVEL_DB: f32 = -40.0;
/// Creatives Scout Mode, aus dem Windows-Treiber mitgeschnitten
const SCOUT_EQ: [f32; 10] = [2.0, 3.0, 3.0, -2.0, -2.0, 0.0, 3.0, 4.0, 3.0, 2.0];
const SCOUT_SMART_VOLUME: i64 = 90;

fn set_software_scout(state: &AppState, on: bool) -> anyhow::Result<()> {
    let hal = state.hal.lock().unwrap();
    let old = state.settings.get().scout;
    let write = |m: &ScoutMemory| -> anyhow::Result<()> {
        hal.write_bool(&["Enable OutFX Playback Switch"], m.sbx_enabled)?;
        hal.write_enum(&["FX: Smart Volume Setting"], m.smart_vol_mode as u32)?;
        hal.write_int(&["FX: Smart Volume Playback Volume"], &[m.smart_vol])?;
        hal.write_bool(&["FX: Smart Volume Playback Switch"], m.smart_vol_on)?;
        for (i, &db) in m.eq_bands_db.iter().enumerate() {
            hal.set_eq_band(i, db)?;
        }
        hal.write_bool(&["FX: Equalizer Playback Switch"], m.eq_enabled)
    };
    match (on, old) {
        (true, None) => {
            let (_, _, sbx, eq, _, _) = hal.read_hardware_state(true, false, false, false);
            let before = ScoutMemory {
                sbx_enabled: sbx.enabled,
                smart_vol_on: sbx.smart_vol_on,
                smart_vol: sbx.smart_vol,
                smart_vol_mode: sbx.smart_vol_mode,
                eq_enabled: eq.enabled,
                eq_bands_db: eq.bands_db,
            };
            write(&ScoutMemory {
                sbx_enabled: true,
                smart_vol_on: true,
                smart_vol: SCOUT_SMART_VOLUME,
                smart_vol_mode: 0,
                eq_enabled: true,
                eq_bands_db: SCOUT_EQ,
            })?;
            state.settings.update(|s| s.scout = Some(before));
        }
        (false, Some(before)) => {
            write(&before)?;
            state.settings.update(|s| s.scout = None);
        }
        _ => {}
    }
    Ok(())
}

#[tauri::command(async)]
fn get_full_state(state: State<'_, Arc<AppState>>) -> Ae5FullState {
    state.build_full_state()
}

/// Regler fuer den Eingang, je nach Treiber
const INPUT: [&str; 2] = ["Input Source", "Multipurpose Input Select"];
const CARD_MONITOR: &str = "Mic Monitor Playback Switch";

fn line_input(options: &[String]) -> Option<usize> {
    options.iter().position(|o| o.to_lowercase().contains("line"))
}

fn chosen_way(l: &ListenSettings, usb_there: bool) -> Way {
    l.way.unwrap_or(if usb_there { Way::Usb } else { Way::Karte })
}

/// Mithoeren beenden und den Eingang der Karte wieder so stellen wie vorher
fn stop_listening(state: &AppState) {
    state.listen.stop();
    let hal = state.hal.lock().unwrap();
    if hal.card.backend != DriverBackend::StockCa0132 {
        let _ = hal.write_bool(&[CARD_MONITOR], false);
    }
    put_input_back(&hal, &state.settings);
}

fn put_input_back(hal: &AlsaHal, settings: &SettingsStore) {
    let Some(old) = settings.get().input_before else { return };
    let mic = hal.read_hardware_state(true, false, false, false).5;
    // Hat inzwischen jemand anderes umgestellt, gilt das.
    if Some(mic.input_source) == line_input(&mic.input_source_options) {
        if let Err(e) = hal.write_enum(&INPUT, old as u32) {
            log::warn!("Eingang nicht zurückgestellt: {e}");
            return;
        }
    }
    settings.update(|s| s.input_before = None);
}

/// Mithoeren nur auf dem Kopfhoerer: aus Lautsprechern kaeme der Ton zurueck ins Mikrofon und pfeift.
fn start_listening(state: &AppState) -> anyhow::Result<()> {
    if state.recovering.load(Ordering::Relaxed) {
        anyhow::bail!("Die Karte startet gerade neu.");
    }
    stop_listening(state);
    let want = state.settings.get().listen;
    let usb_there = !state.cached_pw.lock().unwrap().1.mics.is_empty();
    let way = chosen_way(&want, usb_there);
    let bdf = known_bdf();
    let (card, stock) = {
        let hal = state.hal.lock().unwrap();
        let (_, _, _, _, out, mic) = hal.read_hardware_state(true, false, false, false);
        if out.output_select != HEADPHONES {
            anyhow::bail!("Mithören geht nur mit Kopfhörern, aus Lautsprechern pfeift es.");
        }
        if way == Way::Kabel {
            let line = line_input(&mic.input_source_options).ok_or_else(|| anyhow::anyhow!("Diese Karte hat keinen Line-Eingang."))?;
            if mic.input_source != line {
                // Erst merken, dann umstellen: so ueberlebt der alte Eingang auch einen Absturz.
                state.settings.update(|s| s.input_before = Some(mic.input_source));
                if let Err(e) = hal.write_enum(&INPUT, line as u32) {
                    state.settings.update(|s| s.input_before = None);
                    return Err(e);
                }
            }
        }
        (hal.card.index, hal.card.backend == DriverBackend::StockCa0132)
    };
    let started = match way {
        Way::Usb => state.listen.start_usb(&want, card, &bdf),
        _ if stock => state.listen.start_dsp(card, &bdf),
        _ => state.hal.lock().unwrap().write_bool(&[CARD_MONITOR], true),
    };
    if started.is_err() {
        stop_listening(state);
    }
    started
}

fn switch_listening(state: &AppState, on: bool) -> anyhow::Result<()> {
    if on {
        return start_listening(state);
    }
    stop_listening(state);
    Ok(())
}

/// Weg, Mikrofon, Lautstaerke, Puffer und Rauschunterdrueckung. Ein neuer Weg schaltet ab, denn dafuer muss man umstecken.
#[tauri::command(async)]
fn set_listen(state: State<'_, Arc<AppState>>, listen: ListenSettings) -> Result<Ae5FullState, String> {
    let new = listen.tidy();
    let old = state.settings.get().listen;
    state.settings.update(|s| s.listen = new.clone());
    state.listen.adjust(&new);
    let (old_way, old_source) = {
        let pw = &state.cached_pw.lock().unwrap().1;
        let mic = pick_mic(&pw.mics, &old.source, &pw.default_mic).map(|m| m.name.clone());
        (Some(chosen_way(&old, !pw.mics.is_empty())), mic.unwrap_or_default())
    };
    if (&new.source, new.buffer, new.way) != (&old_source, old.buffer, old_way) {
        state.listen.forget_measurement();
        if state.listen.is_on() {
            if new.way == old_way {
                start_listening(&state).map_err(|e| e.to_string())?;
            } else {
                stop_listening(&state);
            }
        }
    }
    Ok(state.build_fast_state())
}

#[tauri::command(async)]
fn measure_listen(state: State<'_, Arc<AppState>>) -> Result<Ae5FullState, String> {
    state.listen.measure(&known_bdf()).map_err(|e| e.to_string())?;
    Ok(state.build_fast_state())
}

#[tauri::command(async)]
fn set_control_bool(
    state: State<'_, Arc<AppState>>,
    key: String,
    value: bool,
) -> Result<Ae5FullState, String> {
    let stock = state.hal.lock().unwrap().card.backend == DriverBackend::StockCa0132;
    if key == "scout_mode" && stock {
        set_software_scout(&state, value).map_err(|e| e.to_string())?;
        return Ok(state.build_fast_state());
    }
    if key == "dsp_meter" {
        state.settings.update(|s| s.dsp_meter_off = !value);
        state.fft.want_dsp(value);
        return Ok(state.build_fast_state());
    }
    if key == "keep_front_open" {
        state.settings.update(|s| s.keep_front_open = value);
        state.hold_front_open();
        return Ok(state.build_fast_state());
    }
    if key == "mic_monitor" {
        switch_listening(&state, value).map_err(|e| e.to_string())?;
        return Ok(state.build_fast_state());
    }
    let hal = state.hal.lock().unwrap();
    let res = match key.as_str() {
        "master_mute" => hal.write_bool(&["Master Playback Switch"], !value),
        "auto_detect" => hal.write_bool(
            &["HP/Speaker Auto Detect Playback Switch", "Head Unit Auto Switch"],
            value,
        ),
        "direct_mode" => hal.write_bool(&["Direct Mode Switch"], value),
        "scout_mode" => hal.write_bool(&["Scout Mode Switch"], value),
        "sbx_enabled" => hal.write_bool(&["Enable OutFX Playback Switch", "SBX Switch"], value),
        "surround_on" => hal.write_bool(&["FX: Surround Playback Switch", "FX Surround Switch"], value),
        "crystalizer_on" => {
            hal.write_bool(&["FX: Crystalizer Playback Switch", "FX Crystalizer Switch"], value)
        }
        "bass_on" => hal.write_bool(&["FX: X-Bass Playback Switch", "FX Bass Switch"], value),
        "smart_vol_on" => {
            hal.write_bool(&["FX: Smart Volume Playback Switch", "FX Smart Volume Switch"], value)
        }
        "dialog_plus_on" => {
            hal.write_bool(&["FX: Dialog Plus Playback Switch", "FX Dialog Plus Switch"], value)
        }
        "eq_enabled" => hal.write_bool(&["FX: Equalizer Playback Switch", "EQ Switch"], value),
        "hp_virt" => hal.write_bool(&["Headphone Virtualization Switch"], value),
        "line_virt" => hal.write_bool(&["Line Out Virtualization Switch"], value),
        "full_range_front" => hal.write_bool(&["Full-Range Front Speakers"], value),
        "full_range_rear" => hal.write_bool(&["Full-Range Rear Speakers"], value),
        "bass_redirect" => {
            let (_, _, _, _, out, _) = hal.read_hardware_state(true, false, false, false);
            hal.write_bool(&["Bass Redirection", "Bass Redirect Switch"], value)
                .and_then(|_| {
                    // Beim Einschalten nimmt der Kernel-Treiber die X-Bass-Grenze: richtigstellen.
                    if value && stock {
                        hal.write_redirect_hz(out.bass_redirection_crossover)
                    } else {
                        Ok(())
                    }
                })
        }
        "front_on" => hal.write_bool(&["Front Playback Switch"], value),
        "surround_ch_on" => hal.write_bool(&["Surround Playback Switch"], value),
        "center_on" => hal.write_bool(&["Center Playback Switch"], value),
        "lfe_on" => hal.write_bool(&["LFE Playback Switch"], value),
        "optical_out" => {
            hal.write_bool(&["IEC958 Playback Switch", "Optical Out Playback Switch"], value)
        }
        "optical_default_pcm" => hal.write_bool(&["IEC958 Default PCM Playback Switch"], value),
        "optical_mirror" => hal.write_bool(&["Optical Out Mirror Switch"], value),
        "capture_mute" => hal.write_bool(&["Capture Switch"], !value),
        "infx_enabled" => {
            hal.write_bool(&["Enable InFX Capture Switch", "Voice Clarity Capture Switch"], value)
        }
        "noise_reduction" => hal.write_bool(
            &["FX: Noise Reduction Capture Switch", "Noise Reduction Capture Switch"],
            value,
        ),
        "mic_svm" => {
            hal.write_bool(&["FX: Mic SVM Capture Switch", "Mic Smart Volume Capture Switch"], value)
        }
        "voice_focus" => {
            hal.write_bool(&["FX: Voice Focus Capture Switch", "Voice Focus Capture Switch"], value)
        }
        "what_u_hear_on" => hal.write_bool(&["What U Hear Capture Switch"], value),
        _ => Err(anyhow::anyhow!("Unbekannter Schalter: {}", key)),
    };
    drop(hal);
    res.map_err(|e| e.to_string())?;
    Ok(state.build_fast_state())
}

#[tauri::command(async)]
fn set_control_int(
    state: State<'_, Arc<AppState>>,
    key: String,
    values: Vec<i64>,
) -> Result<Ae5FullState, String> {
    if values.is_empty() {
        return Err("Leere Werteliste".into());
    }
    let hal = state.hal.lock().unwrap();
    let res = match key.as_str() {
        "master_volume" => hal.write_int(&["Master Playback Volume"], &values),
        "pcm_volume" => hal.write_int(&["PCM Playback Volume"], &values),
        "surround" => hal.write_int(&["FX: Surround Playback Volume", "FX Surround Volume"], &values),
        "crystalizer" => {
            hal.write_int(&["FX: Crystalizer Playback Volume", "FX Crystalizer Volume"], &values)
        }
        "bass" => hal.write_int(&["FX: X-Bass Playback Volume", "FX Bass Volume"], &values),
        "bass_crossover" => hal.write_xbass_hz(values[0]),
        "smart_vol" => {
            hal.write_int(&["FX: Smart Volume Playback Volume", "FX Smart Volume Volume"], &values)
        }
        "dialog_plus" => {
            hal.write_int(&["FX: Dialog Plus Playback Volume", "FX Dialog Plus Volume"], &values)
        }
        "eq_pregain" => hal.write_int(&["EQ Pre-gain Volume"], &values),
        "bass_redirect_xover" => hal.write_redirect_hz(values[0]),
        "front_vol" => hal.write_int(&["Front Playback Volume"], &values),
        "surround_vol" => hal.write_int(&["Surround Playback Volume"], &values),
        "center_vol" => hal.write_int(&["Center Playback Volume"], &values),
        "lfe_vol" => hal.write_int(&["LFE Playback Volume"], &values),
        "capture_vol" => hal.write_int(&["Capture Volume"], &values),
        "noise_reduction_level" => hal.write_int(&["Noise Reduction Capture Volume"], &values),
        "svm_level" => hal.write_int(&["SVM Level Capture Volume"], &values),
        "wedge_angle" => hal.write_int(&["Wedge Angle Capture Volume"], &values),
        "what_u_hear_vol" => hal.write_int(&["What U Hear Capture Volume"], &values),
        "speaker_dist_0" => hal.write_int(&["Front Left Speaker Distance"], &values),
        "speaker_dist_1" => hal.write_int(&["Front Right Speaker Distance"], &values),
        "speaker_dist_2" => hal.write_int(&["Center Speaker Distance"], &values),
        "speaker_dist_3" => hal.write_int(&["Subwoofer Speaker Distance"], &values),
        "speaker_dist_4" => hal.write_int(&["Rear Left Speaker Distance"], &values),
        "speaker_dist_5" => hal.write_int(&["Rear Right Speaker Distance"], &values),
        _ => Err(anyhow::anyhow!("Unbekannter Regler: {}", key)),
    };
    drop(hal);
    res.map_err(|e| e.to_string())?;
    Ok(state.build_fast_state())
}

#[tauri::command(async)]
fn set_control_enum(
    state: State<'_, Arc<AppState>>,
    key: String,
    index: u32,
) -> Result<Ae5FullState, String> {
    if key == "input_source" || key == "output_select" && index as usize != HEADPHONES {
        stop_listening(&state);
    }
    let hal = state.hal.lock().unwrap();
    let res = match key.as_str() {
        "output_select" => hal.write_enum(&["Output Select", "Head Unit Output"], index),
        "hp_gain" => hal.write_enum(&["AE-5: Headphone Gain", "Headphone Gain"], index),
        "dac_filter" => hal.write_enum(&["AE-5: Sound Filter", "DAC Filter"], index),
        "hp_profile" => hal.write_enum(&["Headphone Profile"], index),
        "surround_config" => hal.write_enum(&["Surround Channel Config", "Speaker Config"], index),
        "smart_vol_mode" => {
            hal.write_enum(&["FX: Smart Volume Setting", "FX Smart Volume Mode"], index)
        }
        "eq_preset" => hal.write_enum(&["FX: Equalizer Preset Switch", "EQ Preset"], index),
        "mic_boost" => hal
            .write_enum(&["Mic Boost Capture Switch"], index)
            .or_else(|_| hal.write_int(&["Mic Gain Capture Volume"], &[index as i64])),
        "input_source" => hal.write_enum(&INPUT, index),
        "voice_fx" => hal.write_enum(&["VoiceFX Capture Switch", "Voice Morphing Capture Enum"], index),
        _ => Err(anyhow::anyhow!("Unbekannte Auswahl: {}", key)),
    };
    drop(hal);
    res.map_err(|e| e.to_string())?;
    Ok(state.build_fast_state())
}

#[tauri::command(async)]
fn set_eq_band(
    state: State<'_, Arc<AppState>>,
    band: usize,
    db: f32,
) -> Result<Ae5FullState, String> {
    {
        let hal = state.hal.lock().unwrap();
        hal.set_eq_band(band, db).map_err(|e| e.to_string())?;
    }
    state.dsp_synced.store(true, Ordering::Relaxed);
    Ok(state.build_fast_state())
}

#[tauri::command(async)]
fn set_all_eq_bands(
    state: State<'_, Arc<AppState>>,
    bands: Vec<f32>,
) -> Result<Ae5FullState, String> {
    if bands.len() != 10 {
        return Err("Genau 10 EQ-Bänder erwartet".into());
    }
    {
        let hal = state.hal.lock().unwrap();
        for (idx, &db) in bands.iter().enumerate() {
            hal.set_eq_band(idx, db).map_err(|e| e.to_string())?;
        }
    }
    state.dsp_synced.store(true, Ordering::Relaxed);
    Ok(state.build_fast_state())
}

#[tauri::command(async)]
fn sync_hardware_eq(state: State<'_, Arc<AppState>>) -> Result<Ae5FullState, String> {
    {
        let hal = state.hal.lock().unwrap();
        hal.sync_hardware_eq_nudge().map_err(|e| e.to_string())?;
    }
    state.dsp_synced.store(true, Ordering::Relaxed);
    Ok(state.build_full_state())
}

#[tauri::command(async)]
fn set_pipewire_profile(
    state: State<'_, Arc<AppState>>,
    card_name: String,
    profile: String,
) -> Result<Ae5FullState, String> {
    pipewire::set_card_profile(&card_name, &profile).map_err(|e| e.to_string())?;
    thread::sleep(Duration::from_millis(120));
    Ok(state.build_full_state())
}

#[tauri::command(async)]
fn set_ae5_default_sink(state: State<'_, Arc<AppState>>) -> Result<Ae5FullState, String> {
    pipewire::set_ae5_as_default_sink(&known_bdf()).map_err(|e| e.to_string())?;
    thread::sleep(Duration::from_millis(100));
    Ok(state.build_full_state())
}

/// Die LED-Vorschau kostet Rechenzeit, darum nur, solange sie jemand sieht.
#[tauri::command(async)]
fn watch_light(state: State<'_, Arc<AppState>>, open: bool) {
    state.light_open.store(open, Ordering::Relaxed);
}

#[tauri::command(async)]
fn watch_scope(open: bool) {
    SCOPE_OPEN.store(open, Ordering::Relaxed);
}

/// Lautheit "gesamt" und hoechste Spitze neu beginnen
#[tauri::command(async)]
fn reset_loudness() {
    audio::signal::RESTART.fetch_add(1, Ordering::Relaxed);
}

#[tauri::command(async)]
fn set_soft_eq(state: State<'_, Arc<AppState>>, eq: SoftEq) -> Result<Ae5FullState, String> {
    state.use_soft_eq(eq.tidy())?;
    Ok(state.build_fast_state())
}

/// Eintrag im Autostart, der nur den feinen EQ setzt und sich gleich wieder beendet
fn login_file() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("autostart").join("ae5-studio-eq.desktop"))
}

#[tauri::command(async)]
fn set_soft_eq_login(state: State<'_, Arc<AppState>>, on: bool) -> Result<Ae5FullState, String> {
    let file = login_file().ok_or("Kein Ordner für Einstellungen gefunden.")?;
    let write = || -> std::io::Result<()> {
        if !on {
            return if file.exists() { std::fs::remove_file(&file) } else { Ok(()) };
        }
        std::fs::create_dir_all(file.parent().unwrap())?;
        let exe = std::env::current_exe()?;
        std::fs::write(
            &file,
            format!(
                "[Desktop Entry]\nType=Application\nName=AE5 Studio, feiner EQ\nComment=Setzt nach dem Anmelden den feinen EQ und beendet sich\nExec=\"{}\" {SET_EQ}\nIcon=ae5-studio\nNoDisplay=true\nTerminal=false\n",
                exe.display()
            ),
        )
    };
    write().map_err(|e| format!("Autostart nicht geändert: {e}"))?;
    Ok(state.build_fast_state())
}

/// Aufruf ohne Fenster, siehe `login_file`
pub const SET_EQ: &str = "--eq-setzen";

/// Wartet nach dem Anmelden auf den Ausgang der AE-5 und setzt den gespeicherten feinen EQ.
pub fn set_stored_soft_eq() -> Result<(), String> {
    let eq = SettingsStore::open().get().soft_eq;
    if !eq.running() {
        return Ok(());
    }
    let engine = ApplySoftEq::default();
    for _ in 0..60 {
        if engine.apply(&eq, &known_bdf()).map_err(|e| e.to_string())? {
            return Ok(());
        }
        thread::sleep(Duration::from_secs(1));
    }
    Err("Der Ausgang der AE-5 ist nach einer Minute nicht da.".into())
}

#[tauri::command(async)]
fn set_tone(state: State<'_, Arc<AppState>>, tone: Option<ToneSettings>) -> Result<(), String> {
    state.tone.set(tone, &known_bdf()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn get_tech(state: State<'_, Arc<AppState>>) -> Vec<TechGroup> {
    let card = state.hal.lock().unwrap().card.index;
    let pw = state.cached_pw.lock().unwrap().1.clone();
    tech_info(card, &known_bdf(), &pw)
}

/// Alles aus, was den Ton veraendert, ausser dem EQ. Die Reglerstellungen der Effekte bleiben.
fn only_eq(state: &AppState) -> anyhow::Result<()> {
    // Mit 30 Reglern rechnet PipeWire den EQ, der in der Karte bleibt dann aus.
    let in_card = !state.settings.get().soft_eq.thirds;
    state.settings.update(|s| s.scout = None);
    stop_listening(state);
    let hal = state.hal.lock().unwrap();
    for names in [
        &["FX: Surround Playback Switch", "FX Surround Switch"][..],
        &["FX: Crystalizer Playback Switch", "FX Crystalizer Switch"],
        &["FX: X-Bass Playback Switch", "FX Bass Switch"],
        &["FX: Smart Volume Playback Switch", "FX Smart Volume Switch"],
        &["FX: Dialog Plus Playback Switch", "FX Dialog Plus Switch"],
        &["Scout Mode Switch"],
        &["Headphone Virtualization Switch"],
        &["Line Out Virtualization Switch"],
        &["Enable InFX Capture Switch", "Voice Clarity Capture Switch"],
        &["FX: Noise Reduction Capture Switch", "Noise Reduction Capture Switch"],
        &["FX: Mic SVM Capture Switch", "Mic Smart Volume Capture Switch"],
        &["FX: Voice Focus Capture Switch", "Voice Focus Capture Switch"],
        &[CARD_MONITOR],
    ] {
        // Nicht jeder Treiber kennt jeden Schalter.
        let _ = hal.write_bool(names, false);
    }
    let _ = hal.write_enum(&["VoiceFX Capture Switch", "Voice Morphing Capture Enum"], 0);
    // Ohne den Hauptschalter der Effekte rechnet der DSP auch keinen EQ.
    hal.write_bool(&["Enable OutFX Playback Switch", "SBX Switch"], true)?;
    hal.write_bool(&["FX: Equalizer Playback Switch", "EQ Switch"], in_card)
}

#[tauri::command(async)]
fn only_eq_now(state: State<'_, Arc<AppState>>) -> Result<Ae5FullState, String> {
    only_eq(&state).map_err(|e| e.to_string())?;
    let eq = state.settings.get().soft_eq;
    state.use_soft_eq(SoftEq { crossfeed: 0, bands_on: eq.thirds, ..eq }.tidy())?;
    Ok(state.build_fast_state())
}

#[tauri::command(async)]
fn set_audio_clock(
    state: State<'_, Arc<AppState>>,
    sample_rate: Option<u32>,
    quantum: Option<u32>,
) -> Result<Ae5FullState, String> {
    if let Some(r) = sample_rate {
        let direct = state.hal.lock().unwrap().card.backend == DriverBackend::SbAe9Drv;
        pipewire::set_sample_rate(r, direct).map_err(|e| e.to_string())?;
    }
    if let Some(q) = quantum {
        pipewire::set_quantum(q).map_err(|e| e.to_string())?;
    }
    Ok(state.build_full_state())
}

#[tauri::command(async)]
fn set_surround_encoder(
    state: State<'_, Arc<AppState>>,
    mode: String,
    bitrate_kbps: u32,
    upmix_stereo: bool,
) -> Result<Ae5FullState, String> {
    let (backend, card_id) = {
        let hal = state.hal.lock().unwrap();
        (hal.card.backend.clone(), hal.card.id.clone())
    };
    if mode != "off" {
        let hal = state.hal.lock().unwrap();
        hal.write_bool(&["IEC958 Playback Switch", "Optical Out Playback Switch"], true)
            .map_err(|e| e.to_string())?;
        if mode == "fx" {
            hal.write_bool(&["What U Hear Capture Switch"], true)
                .map_err(|e| e.to_string())?;
        }
    }
    {
        let mut enc = state.encoder.lock().unwrap();
        // "What U Hear" laesst sich nur einmal oeffnen: die Messung macht Platz.
        if mode == "fx" {
            state.fft.pause_dsp();
        }
        let started = enc.start(&mode, bitrate_kbps, upmix_stereo, &backend, &card_id);
        if mode != "fx" || started.is_err() {
            state.fft.resume_dsp();
        }
        started.map_err(|e| e.to_string())?;
    }
    // Ein belegter Ausgang beendet die Kette nach einem Augenblick: gleich melden.
    thread::sleep(Duration::from_millis(400));
    Ok(state.build_full_state())
}

#[tauri::command(async)]
fn update_rgb_config(
    state: State<'_, Arc<AppState>>,
    master_enabled: bool,
    internal: RgbZoneConfig,
    external: RgbZoneConfig,
) -> RgbState {
    state.rgb.update_config(master_enabled, internal.clone(), external.clone());
    state
        .settings
        .update(|s| s.rgb = Some(StoredRgb { master_enabled, internal, external }));
    state.rgb.get_state()
}

#[tauri::command(async)]
fn recover_hardware(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<Ae5FullState, String> {
    if state.recovering.swap(true, Ordering::SeqCst) {
        return Err("Der Neustart läuft schon.".into());
    }
    let res = recover_inner(&app, &state);
    state.recovering.store(false, Ordering::SeqCst);
    state.fft.resume_dsp();
    state.rgb.resume();
    let _ = app.emit("ae5://recover-step", 0u32);
    res.map_err(|e| e.to_string())?;
    state.remember_controls();
    Ok(state.build_full_state())
}

fn recover_inner(app: &AppHandle, state: &AppState) -> anyhow::Result<()> {
    let step = |n: u32| {
        let _ = app.emit("ae5://recover-step", n);
    };
    let (was_default, profile, card) = {
        let c = state.cached_pw.lock().unwrap();
        (c.1.is_default_sink, c.1.active_profile.clone(), c.1.card_name.clone())
    };
    let mut saved = state.settings.get().last_good;
    if saved.is_empty() {
        saved = state.hal.lock().unwrap().snapshot().unwrap_or_default();
    }
    state.encoder.lock().unwrap().stop();
    stop_listening(state);
    state.rgb.pause();
    state.fft.pause_dsp();
    recover_pcie_card(step)?;

    // Der Treiber laedt den DSP neu. Erst wenn die Karte ihre Regler zeigt, geht es weiter.
    step(3);
    let ready = (0..75).any(|_| {
        thread::sleep(Duration::from_millis(200));
        let mut hal = state.hal.lock().unwrap();
        hal.refresh_detection();
        hal.card.index >= 0 && hal.snapshot().is_ok_and(|c| c.len() > 10)
    });
    if !ready {
        anyhow::bail!("Die Karte ist nach 15 Sekunden nicht zurück. Rechner ganz ausschalten, 30 Sekunden warten, wieder einschalten.");
    }

    // PipeWire setzt beim Wiedererkennen eigene Werte, darum erst danach zurueckschreiben.
    let bdf = known_bdf();
    for _ in 0..25 {
        if pipewire::find_ae5_sink(&bdf).is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(200));
    }
    if !profile.is_empty() {
        let _ = pipewire::set_card_profile(&card, &profile);
    }
    thread::sleep(Duration::from_millis(600));
    step(4);
    {
        let hal = state.hal.lock().unwrap();
        hal.restore(&saved)?;
        hal.sync_hardware_eq_nudge()?;
    }
    state.dsp_synced.store(true, Ordering::Relaxed);
    step(5);
    if was_default {
        let _ = pipewire::set_ae5_as_default_sink(&bdf);
    }
    Ok(())
}

#[tauri::command(async)]
fn harden_pcie(state: State<'_, Arc<AppState>>) -> Result<Ae5FullState, String> {
    harden_pcie_chain().map_err(|e| e.to_string())?;
    Ok(state.build_full_state())
}

/// Kopfhoererweg oeffnen, den PipeWire stummgeschaltet hat. Vorher wird leise gestellt, denn
/// bis eben hat niemand gehoert, wie laut der Regler steht.
#[tauri::command(async)]
fn open_headphone_path(state: State<'_, Arc<AppState>>) -> Result<Ae5FullState, String> {
    {
        let hal = state.hal.lock().unwrap();
        let (_, _, _, _, out, _) = hal.read_hardware_state(true, false, false, false);
        if out.level_db > SAFE_LEVEL_DB {
            let v = out.master_volume - (out.level_db - SAFE_LEVEL_DB).ceil() as i64;
            hal.write_int(&["Master Playback Volume"], &[v.max(0)])
                .map_err(|e| e.to_string())?;
        }
        hal.write_bool(&["Front Playback Switch"], true)
            .map_err(|e| e.to_string())?;
    }
    state.settings.update(|s| s.keep_front_open = true);
    Ok(state.build_fast_state())
}

#[tauri::command(async)]
fn export_diagnostics(state: State<'_, Arc<AppState>>) -> String {
    let full = state.build_full_state();
    let controls = {
        let hal = state.hal.lock().unwrap();
        hal.dump_all_controls_text()
    };
    let lspci = Command::new("lspci")
        .args(["-vvv", "-s", &full.health.pci_bdf])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();
    format!(
        "AE5 Studio, Bericht\nTreiber: {:?}, Karte: {} (hw:{})\nZustand: {}, Befehlsregister {} (Speicher {}, Busmaster {}), Codec {}\nPipeWire: {}, Profil {}, {} Hz, Puffer {}, Karte {} Hz\n\nlspci\n{}\nRegler\n{}",
        full.backend,
        full.card_name,
        full.card_index,
        full.health.status,
        full.health.command_reg_hex,
        full.health.mem_enabled,
        full.health.bus_master_enabled,
        full.health.codec_power,
        full.pipewire.card_name,
        full.pipewire.active_profile,
        full.pipewire.sample_rate,
        full.pipewire.quantum,
        full.pipewire.card_rate,
        lspci,
        controls
    )
}

/// Kanaltest in der Reihenfolge der App: vorn links, vorn rechts, Mitte, Bass, hinten links,
/// hinten rechts
const TEST_CHANNELS: [&str; 6] =
    ["front-left", "front-right", "front-center", "lfe", "rear-left", "rear-right"];
const TEST_LEVEL_DB: f32 = -30.0;
const TEST_SECONDS: f32 = 1.4;

/// Rosa Rauschen mit weichem Ein- und Ausklang, fuer den Bass tiefpassgefiltert
fn test_noise(low: bool) -> Vec<f32> {
    let n = (48000.0 * TEST_SECONDS) as usize;
    let mut x = 0x9e37_79b9u32;
    let (mut b0, mut b1, mut b2) = (0.0f32, 0.0f32, 0.0f32);
    let (mut lp1, mut lp2) = (0.0f32, 0.0f32);
    let mut v: Vec<f32> = (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            let w = x as f32 / u32::MAX as f32 * 2.0 - 1.0;
            b0 = 0.99765 * b0 + w * 0.0990460;
            b1 = 0.96300 * b1 + w * 0.2965164;
            b2 = 0.57000 * b2 + w * 1.0526913;
            let p = b0 + b1 + b2 + w * 0.1848;
            if low {
                lp1 += (p - lp1) * 0.0105; // rund 80 Hz
                lp2 += (lp1 - lp2) * 0.0105;
                lp2
            } else {
                p
            }
        })
        .collect();
    let rms = (v.iter().map(|s| s * s).sum::<f32>() / n as f32).sqrt();
    let gain = 10f32.powf(TEST_LEVEL_DB / 20.0) / rms;
    let fade = 4800.0;
    for (i, s) in v.iter_mut().enumerate() {
        let edge = (i.min(n - 1 - i) as f32 / fade).min(1.0);
        *s = (*s * gain * edge).clamp(-0.5, 0.5);
    }
    v
}

#[tauri::command(async)]
fn play_channel_test(channel: usize) -> Result<(), String> {
    let name = *TEST_CHANNELS.get(channel).ok_or("Diesen Kanal gibt es nicht.")?;
    let (sink, channels) = pipewire::find_ae5_sink(&known_bdf())
        .ok_or("PipeWire hat gerade keinen Ausgang für die AE-5.")?;
    let at = channels
        .iter()
        .position(|c| c == name)
        .ok_or("Dieser Kanal fehlt im PipeWire-Profil. Unter „Ausgang“ ein Surround-Profil wählen.")?;
    let mono = test_noise(name == "lfe");
    let mut bytes = Vec::with_capacity(mono.len() * channels.len() * 4);
    for s in mono {
        for c in 0..channels.len() {
            bytes.extend_from_slice(&(if c == at { s } else { 0.0 }).to_le_bytes());
        }
    }
    let mut child = pipewire::tool("pacat")
        .args(["--playback", "--raw", "--format=float32le", "--rate=48000", "-d", &sink])
        .arg(format!("--channels={}", channels.len()))
        .arg(format!("--channel-map={}", channels.join(",")))
        .args(["--client-name=AE5 Studio", "--stream-name=Kanaltest"])
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("pacat startet nicht: {e}"))?;
    if let Some(mut i) = child.stdin.take() {
        i.write_all(&bytes).map_err(|e| e.to_string())?;
    }
    child.wait().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command(async)]
fn list_profiles() -> Vec<UserProfile> {
    profiles::load_all_profiles()
}

#[tauri::command(async)]
fn save_profile(profile: UserProfile) -> Result<Vec<UserProfile>, String> {
    profiles::save_custom_profile(profile).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn delete_profile(id: String) -> Result<Vec<UserProfile>, String> {
    profiles::delete_custom_profile(&id).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn apply_profile(
    state: State<'_, Arc<AppState>>,
    profile: UserProfile,
) -> Result<Ae5FullState, String> {
    put_profile(state.core(), profile).map_err(|e| e.to_string())?;
    state.dsp_synced.store(true, Ordering::Relaxed);
    Ok(state.build_full_state())
}

/// Was man braucht, um den Klang zu verstellen, mit oder ohne Fenster
#[derive(Clone, Copy)]
pub struct Core<'a> {
    pub hal: &'a Mutex<AlsaHal>,
    pub settings: &'a SettingsStore,
    pub soft_eq: &'a ApplySoftEq,
}

pub fn put_profile(core: Core, profile: UserProfile) -> anyhow::Result<()> {
    // Ein Profil ersetzt den nachgebauten Scout Mode.
    core.settings.update(|s| s.scout = None);
    {
        let hal = core.hal.lock().unwrap();
        if let Some(dm) = profile.direct_mode {
            let _ = hal.write_bool(&["Direct Mode Switch"], dm);
        }
        let _ = hal.write_bool(&["Enable OutFX Playback Switch", "SBX Switch"], profile.sbx_enabled);
        let _ = hal.write_bool(
            &["FX: Surround Playback Switch", "FX Surround Switch"],
            profile.surround_on,
        );
        let _ = hal.write_int(
            &["FX: Surround Playback Volume", "FX Surround Volume"],
            &[profile.surround],
        );
        let _ = hal.write_bool(
            &["FX: Crystalizer Playback Switch", "FX Crystalizer Switch"],
            profile.crystalizer_on,
        );
        let _ = hal.write_int(
            &["FX: Crystalizer Playback Volume", "FX Crystalizer Volume"],
            &[profile.crystalizer],
        );
        let _ = hal.write_bool(&["FX: X-Bass Playback Switch", "FX Bass Switch"], profile.bass_on);
        let _ = hal.write_int(&["FX: X-Bass Playback Volume", "FX Bass Volume"], &[profile.bass]);
        let _ = hal.write_bool(
            &["FX: Smart Volume Playback Switch", "FX Smart Volume Switch"],
            profile.smart_vol_on,
        );
        let _ = hal.write_int(
            &["FX: Smart Volume Playback Volume", "FX Smart Volume Volume"],
            &[profile.smart_vol],
        );
        let _ = hal.write_enum(
            &["FX: Smart Volume Setting", "FX Smart Volume Mode"],
            profile.smart_vol_mode as u32,
        );
        let _ = hal.write_bool(
            &["FX: Dialog Plus Playback Switch", "FX Dialog Plus Switch"],
            profile.dialog_plus_on,
        );
        let _ = hal.write_int(
            &["FX: Dialog Plus Playback Volume", "FX Dialog Plus Volume"],
            &[profile.dialog_plus],
        );
        let _ = hal.write_bool(&["Scout Mode Switch"], profile.scout_mode);
        let _ = hal.write_bool(&["FX: Equalizer Playback Switch", "EQ Switch"], profile.eq_enabled);
        for (i, &db) in profile.eq_bands_db.iter().enumerate() {
            let _ = hal.set_eq_band(i, db);
        }
        if let Some(f) = profile.dac_filter {
            let _ = hal.write_enum(&["AE-5: Sound Filter", "DAC Filter"], f as u32);
        }
    }
    // Mitgelieferte Profile sind ohne den feinen EQ gedacht. Die Filter selbst bleiben erhalten.
    let fine = match profile.soft_eq {
        Some(eq) => Some(eq.tidy()),
        None if profile.builtin => Some(core.settings.get().soft_eq.all_off()),
        // Aeltere eigene Profile stellen nur den EQ in der Karte, die 30 Regler sollen dann nicht dazukommen.
        None if profile.eq_enabled => Some(SoftEq { thirds: false, bands_on: false, ..core.settings.get().soft_eq }),
        None => None,
    };
    if let Some(eq) = fine {
        actions::use_soft_eq(core, eq)?;
    }
    Ok(())
}

#[tauri::command(async)]
fn list_programs(state: State<'_, Arc<AppState>>) -> Vec<Program> {
    programs::list(&state)
}

#[tauri::command(async)]
fn set_program_volume(state: State<'_, Arc<AppState>>, app: String, percent: u32) -> Result<Vec<Program>, String> {
    programs::set_volume(&app, percent).map_err(|e| e.to_string())?;
    Ok(programs::list(&state))
}

#[tauri::command(async)]
fn set_program_mute(state: State<'_, Arc<AppState>>, app: String, muted: bool) -> Result<Vec<Program>, String> {
    programs::set_mute(&app, muted).map_err(|e| e.to_string())?;
    Ok(programs::list(&state))
}

/// Profil, das kommt, sobald das Programm Ton ausgibt. None = Regel loeschen
#[tauri::command(async)]
fn set_program_profile(state: State<'_, Arc<AppState>>, app: String, profile: Option<String>) -> Vec<Program> {
    state.settings.update(|s| {
        s.programs.retain(|r| r.app != app);
        if let Some(profile) = profile {
            s.programs.push(ProgramRule { app, profile });
        }
    });
    programs::list(&state)
}

fn spawn_background_services(app: AppHandle, state: Arc<AppState>) {
    // 1. Pegel und LED-Vorschau, 30-mal pro Sekunde. Die Oberflaeche gleitet dazwischen selbst weiter
    {
        let app_t = app.clone();
        let st_t = Arc::clone(&state);
        thread::spawn(move || {
            let mut shown = (Vec::new(), Vec::new(), String::new());
            let mut quiet = 0u32;
            loop {
                // Bei Stille reicht zweimal pro Sekunde
                let mut tel = st_t.fft.telemetry();
                tel.listen = st_t.listen.level();
                let sound = tel.listen.is_some() || tel.active && tel.peak_l.max(tel.peak_r) > 1e-5;
                quiet = if sound { 0 } else { quiet + 1 };
                if quiet % 15 <= 1 {
                    let _ = app_t.emit("ae5://telemetry", tel);
                }
                if st_t.light_open.load(Ordering::Relaxed) {
                    let rgb = st_t.rgb.get_state();
                    let now = (
                        rgb.preview_internal.clone(),
                        rgb.preview_external.clone(),
                        rgb.transport.clone(),
                    );
                    if now != shown {
                        shown = now;
                        let _ = app_t.emit("ae5://rgb-preview", rgb);
                    }
                }
                thread::sleep(Duration::from_millis(33));
            }
        });
    }

    // 2. Aenderungen von aussen (KDE, PipeWire, alsamixer) sofort uebernehmen
    {
        let app_a = app.clone();
        let st_a = Arc::clone(&state);
        thread::spawn(move || loop {
            let card_idx = {
                let mut h = st_a.hal.lock().unwrap();
                h.refresh_detection();
                h.card.index
            };
            if card_idx < 0 {
                thread::sleep(Duration::from_secs(2));
                continue;
            }
            let Ok(ctl) = alsa::ctl::Ctl::new(&format!("hw:{}", card_idx), true) else {
                thread::sleep(Duration::from_secs(2));
                continue;
            };
            if ctl.subscribe_events(true).is_err() {
                thread::sleep(Duration::from_secs(2));
                continue;
            }
            st_a.hold_front_open();
            let mut dirty = true;
            loop {
                let Ok(mut fds) = ctl.get() else {
                    break;
                };
                if fds.is_empty() {
                    thread::sleep(Duration::from_millis(500));
                    continue;
                }
                let rc = unsafe {
                    libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, 1500)
                };
                if rc < 0 {
                    break;
                }
                if rc == 0 && std::mem::take(&mut dirty) {
                    st_a.remember_controls();
                }
                if rc == 0 && !Path::new(&format!("/proc/asound/card{card_idx}")).exists() {
                    break;
                }
                if rc > 0 {
                    let changed = drain_events(&ctl);
                    let gone = libc::POLLERR | libc::POLLHUP | libc::POLLNVAL;
                    if !changed && fds.iter().any(|f| f.revents & gone != 0) {
                        break;
                    }
                    if changed && !st_a.recovering.load(Ordering::Relaxed) {
                        // Ein Reglerzug loest viele Meldungen aus: kurz sammeln.
                        thread::sleep(Duration::from_millis(40));
                        drain_events(&ctl);
                        st_a.hold_front_open();
                        st_a.hold_monitor();
                        let _ = app_a.emit("ae5://state-changed", st_a.build_fast_state());
                        dirty = true;
                    }
                }
            }
            thread::sleep(Duration::from_secs(1));
        });
    }

    // 3. Gesundheit der Karte, alle 3 Sekunden, dazu PipeWire und die Effektregler:
    //    deren Aenderungen meldet der Kernel-Treiber nicht.
    {
        let app_w = app.clone();
        let st_w = Arc::clone(&state);
        thread::spawn(move || {
            let mut last_health = String::new();
            let mut last_seen = String::new();
            let mut gone = 0;
            loop {
                thread::sleep(Duration::from_secs(3));
                if st_w.recovering.load(Ordering::Relaxed) {
                    continue;
                }
                {
                    // Ist die optische Effekt-Ausgabe von selbst zu Ende, wieder mitmessen
                    let mut enc = st_w.encoder.lock().unwrap();
                    if enc.state().mode != "fx" {
                        st_w.fft.resume_dsp();
                    }
                }
                st_w.hold_monitor();
                st_w.soft_eq.hold(&st_w.settings.get().soft_eq, &known_bdf());
                programs::follow(&st_w, &mut gone);
                let card_idx = st_w.hal.lock().unwrap().card.index;
                let h = inspect_health(card_idx);
                if h.status != last_health {
                    last_health = h.status.clone();
                    let _ = app_w.emit("ae5://health-changed", h);
                }
                let full = st_w.build_fast_state();
                let seen = serde_json::to_string(&(
                    &full.pipewire, &full.encoder, &full.sbx, &full.eq, &full.output, &full.mic,
                    &full.jacks, &full.rgb.transport, &full.soft_eq_active, &full.soft_eq,
                ))
                .unwrap_or_default();
                if seen != last_seen {
                    last_seen = seen;
                    st_w.remember_controls();
                    let _ = app_w.emit("ae5://state-changed", full);
                }
            }
        });
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    env_logger::init();

    let hal = AlsaHal::open_detected();
    // Nach einem Treiberstart stimmen EQ-Regler und DSP nicht ueberein: jedes Band neu schreiben.
    let synced = hal.sync_hardware_eq_nudge().is_ok();
    let init_health = inspect_health(hal.card.index);
    let init_pw = pipewire::query_pipewire_state(&init_health.pci_bdf);

    let settings = SettingsStore::open();
    // Nach einem Absturz beim Mithoeren ueber das Kabel steht der Eingang noch auf Line.
    put_input_back(&hal, &settings);
    let fft = FftMeterHandle::start(!settings.get().dsp_meter_off);
    let rgb_engine = RgbEngine::start(Arc::clone(&fft.energy), settings.get().rgb);
    let encoder = SurroundEncoderManager::new();

    let app_state = Arc::new(AppState {
        hal: Mutex::new(hal),
        encoder: Mutex::new(encoder),
        fft,
        rgb: rgb_engine,
        dsp_synced: AtomicBool::new(synced),
        cached_pw: Mutex::new((std::time::Instant::now(), init_pw)),
        cached_health: Mutex::new((std::time::Instant::now(), init_health)),
        settings,
        recovering: AtomicBool::new(false),
        light_open: AtomicBool::new(false),
        soft_eq: ApplySoftEq::default(),
        tone: TonePlayer::default(),
        listen: Listening::default(),
    });
    let at_exit = Arc::clone(&app_state);

    tauri::Builder::default()
        // Ein zweiter Start holt das offene Fenster nach vorn oder bringt einen Befehl mit.
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if let Some(Ok(action)) = args.get(1..).and_then(Action::parse) {
                let app = app.clone();
                thread::spawn(move || {
                    let state = app.state::<Arc<AppState>>().inner().clone();
                    if matches!(action, Action::Output(o) if o as usize != HEADPHONES) {
                        stop_listening(&state);
                    }
                    let done = if action == Action::Listen {
                        let on = !state.build_fast_state().listen.on;
                        switch_listening(&state, on).map(|_| match on {
                            true => ("audio-input-microphone", "Du hörst dich selbst".to_string()),
                            false => ("microphone-sensitivity-muted", "Mithören aus".to_string()),
                        })
                    } else {
                        action.run(state.core())
                    };
                    match done {
                        Ok((icon, text)) => actions::show(icon, &text),
                        Err(e) => actions::show("dialog-error", &e.to_string()),
                    }
                    let _ = app.emit("ae5://state-changed", state.build_fast_state());
                });
                return;
            }
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .manage(Arc::clone(&app_state))
        .setup(move |app| {
            let handle = app.handle().clone();
            let st = app.state::<Arc<AppState>>().inner().clone();
            let first = !st.settings.get().only_eq_done;
            if first && st.hal.lock().unwrap().card.backend != DriverBackend::Offline {
                match only_eq(&st) {
                    Ok(()) => st.settings.update(|s| s.only_eq_done = true),
                    Err(e) => log::warn!("Grundzustand nicht gesetzt: {e}"),
                }
            }
            spawn_background_services(handle, st);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_full_state,
            set_control_bool,
            set_control_int,
            set_control_enum,
            set_eq_band,
            set_all_eq_bands,
            sync_hardware_eq,
            set_pipewire_profile,
            set_ae5_default_sink,
            set_audio_clock,
            watch_light,
            watch_scope,
            reset_loudness,
            set_soft_eq,
            set_soft_eq_login,
            set_tone,
            get_tech,
            only_eq_now,
            set_surround_encoder,
            update_rgb_config,
            recover_hardware,
            harden_pcie,
            open_headphone_path,
            export_diagnostics,
            play_channel_test,
            list_profiles,
            save_profile,
            delete_profile,
            apply_profile,
            list_programs,
            set_program_volume,
            set_program_mute,
            set_program_profile,
            set_listen,
            measure_listen,
        ])
        .build(tauri::generate_context!())
        .expect("AE5 Studio startet nicht")
        .run(move |_, event| {
            if let tauri::RunEvent::Exit = event {
                // Virtuellen Ausgang abbauen und die alte Ausgabe zurueckholen
                at_exit.encoder.lock().unwrap().stop();
                at_exit.rgb.pause();
                let _ = at_exit.tone.set(None, "");
                stop_listening(&at_exit);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_noise_is_quiet_and_fades() {
        for low in [false, true] {
            let v = test_noise(low);
            let rms = (v.iter().map(|s| s * s).sum::<f32>() / v.len() as f32).sqrt();
            assert!((20.0 * rms.log10() - TEST_LEVEL_DB).abs() < 1.0);
            assert!(v.iter().all(|s| s.abs() < 0.25));
            assert!(v[0].abs() < 1e-3 && v[v.len() - 1].abs() < 1e-3);
        }
    }

    #[test]
    #[ignore = "braucht eine AE-5"]
    fn waiting_for_card_events_never_blocks() {
        let hal = AlsaHal::open_detected();
        let ctl = alsa::ctl::Ctl::new(&format!("hw:{}", hal.card.index), true).unwrap();
        ctl.subscribe_events(true).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            drain_events(&ctl);
            tx.send(()).unwrap();
        });
        assert!(rx.recv_timeout(Duration::from_secs(2)).is_ok());
    }

    #[test]
    #[ignore = "braucht eine AE-5"]
    fn live_readonly_ae5_hardware_probe() {
        let hal = AlsaHal::open_detected();
        println!("Detected Card: {:?}", hal.card);
        assert_ne!(hal.card.backend, DriverBackend::Offline, "AE-5 Plus should be detected");

        let (ac3, dts) = encoder::probe_ffmpeg_encoders();
        println!("FFmpeg Encoders: AC-3={}, DTS={}", ac3, dts);
        assert!(ac3 && dts, "FFmpeg ac3 & dca encoders should be available");

        let (caps, jacks, sbx, eq, out, mic) = hal.read_hardware_state(true, false, ac3, dts);
        println!("Output Select: {:?} (idx={})", out.output_options, out.output_select);
        println!("Master: {}/{} ({:.1} dB, muted={})", out.master_volume, out.master_max, out.master_db, out.master_muted);
        println!("HP Gain: {:?} (idx={}) | DAC Filter: {:?} (idx={})", out.headphone_gain_options, out.headphone_gain, out.dac_filter_options, out.dac_filter);
        println!("EQ Enabled={} | Bands={:?}", eq.enabled, eq.bands_db);
        println!("SBX Enabled={} | Surround={} | Crystalizer={} | Bass={}", sbx.enabled, sbx.surround, sbx.crystalizer, sbx.bass);
        println!("Jacks: {:?} | VoiceFX count={}", jacks, mic.voice_fx_options.len());
        println!("Capabilities: {:?}", caps);

        let health = inspect_health(hal.card.index);
        println!("Health: status={} pci={} cmd={} codec={}", health.status, health.pci_bdf, health.command_reg_hex, health.codec_power);
        assert!(health.mem_enabled && health.bus_master_enabled, "PCI Mem+ and BusMaster+ must be active");
        assert!(health.codec_healthy, "Codec must be healthy D0");

        let pw = pipewire::query_pipewire_state(&health.pci_bdf);
        println!("PipeWire Card: {} | Profile: {} | Profiles: {}", pw.card_name, pw.active_profile, pw.profiles.len());
        assert!(!pw.profiles.is_empty(), "PipeWire profiles should be parsed");
    }
}
