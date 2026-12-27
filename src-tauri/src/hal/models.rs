use crate::audio::{listen::{ListenState, Mic}, signal::SignalInfo, soft_eq::SoftEq};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DriverBackend {
    StockCa0132,
    SbAe9Drv,
    Offline,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverCapabilities {
    pub direct_mode: bool,
    pub scout_mode: bool,
    pub optical_mirror: bool,
    pub line_out_virtualization: bool,
    pub mic_monitor: bool,
    pub headphone_profiles: bool,
    pub headphone_virtualization: bool,
    pub speaker_distances: bool,
    pub eq_pregain: bool,
    pub alsa_oncard_rgb: bool,
    pub alsa_strip_rgb: bool,
    pub helper_rgb_available: bool,
    pub ac3_encoder_ready: bool,
    pub dts_encoder_ready: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JackStatus {
    pub headphone: bool,
    pub line_out_front: bool,
    pub line_out_clfe: bool,
    pub mic: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SbxState {
    pub enabled: bool,
    pub surround_on: bool,
    pub surround: i64,
    pub crystalizer_on: bool,
    pub crystalizer: i64,
    pub bass_on: bool,
    pub bass: i64,
    /// Hertz (der Kernel-Treiber zaehlt in Zehnerschritten, umgerechnet im HAL)
    pub bass_crossover: i64,
    pub smart_vol_on: bool,
    pub smart_vol: i64,
    pub smart_vol_mode: usize,
    pub smart_vol_modes: Vec<String>,
    pub dialog_plus_on: bool,
    pub dialog_plus: i64,
    pub scout_mode: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EqState {
    pub enabled: bool,
    pub preset_index: usize,
    pub presets: Vec<String>,
    /// 10 hardware EQ bands in dB (-24.0 .. +24.0)
    /// Frequencies: 31, 62, 125, 250, 500, 1k, 2k, 4k, 8k, 16k Hz
    pub bands_db: [f32; 10],
    pub pregain_db: f32,
    pub dsp_synced: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputState {
    pub master_volume: i64,
    pub master_max: i64,
    pub master_db: f32,
    pub master_muted: bool,
    pub pcm_volume: i64,
    /// Was wirklich am Wandler anliegt: Master + PCM + Front, in dB
    pub level_db: f32,
    pub output_select: usize,
    pub output_options: Vec<String>,
    pub auto_detect: bool,
    pub headphone_gain: usize,
    pub headphone_gain_options: Vec<String>,
    pub dac_filter: usize,
    pub dac_filter_options: Vec<String>,
    pub direct_mode: bool,
    pub headphone_virtualization: bool,
    pub line_out_virtualization: bool,
    pub headphone_profile: usize,
    pub headphone_profile_options: Vec<String>,
    pub surround_config: usize,
    pub surround_config_options: Vec<String>,
    pub full_range_front: bool,
    pub full_range_rear: bool,
    pub bass_redirection: bool,
    pub bass_redirection_crossover: i64,
    pub front_vol: [i64; 2],
    pub front_on: bool,
    pub surround_vol: [i64; 2],
    pub surround_on: bool,
    pub center_vol: i64,
    pub center_on: bool,
    pub lfe_vol: i64,
    pub lfe_on: bool,
    pub optical_out: bool,
    pub optical_default_pcm: bool,
    pub optical_mirror: bool,
    pub speaker_distances_cm: [i64; 6],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MicState {
    pub capture_volume: i64,
    pub capture_muted: bool,
    pub mic_boost: usize,
    pub mic_boost_options: Vec<String>,
    pub input_source: usize,
    pub input_source_options: Vec<String>,
    pub infx_enabled: bool,
    pub noise_reduction: bool,
    pub noise_reduction_level: i64,
    pub mic_svm: bool,
    pub svm_level: i64,
    pub voice_focus: bool,
    pub wedge_angle: i64,
    pub voice_fx: usize,
    pub voice_fx_options: Vec<String>,
    pub mic_monitor: bool,
    pub what_u_hear_volume: i64,
    pub what_u_hear_on: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipeWireState {
    pub card_name: String,
    pub active_profile: String,
    pub profiles: Vec<PipeWireProfile>,
    pub is_default_sink: bool,
    pub default_sink_name: String,
    pub sample_rate: u32,
    pub quantum: u32,
    /// 0 = PipeWire entscheidet selbst
    pub force_rate: u32,
    pub force_quantum: u32,
    pub default_sink_label: String,
    /// Kanaele des AE-5-Ausgangs, z. B. ["front-left", "front-right"]
    pub sink_channels: Vec<String>,
    pub active_port: String,
    /// Womit die Karte gerade wirklich abspielt, 0 = Ausgang zu
    pub card_rate: u32,
    /// Von einer WirePlumber-Regel festgelegte Rate, 0 = keine. Dann bleibt die Karte immer dabei
    pub fixed_rate: u32,
    /// Mikrofone, die nicht an der AE-5 haengen
    #[serde(skip)]
    pub mics: Vec<Mic>,
    #[serde(skip)]
    pub default_mic: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipeWireProfile {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EncoderState {
    pub mode: String, // "off" | "ac3" | "dts" | "fx"
    pub active: bool,
    pub bitrate_kbps: u32,
    pub upmix_stereo: bool,
    pub channels: u32,
    pub target_device: String,
    pub last_error: Option<String>,
    pub ac3_available: bool,
    pub dts_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgbZoneConfig {
    pub enabled: bool,
    pub motion: String, // "Solo" | "Mood" | "Cycle" | "Wave" | "Pulsate" | "Aurora" | "AudioReactive"
    pub brightness: u8, // 0..100
    pub speed_bpm: u16, // 10..240
    pub direction: String, // "left" | "right" | "bounce"
    pub colors: Vec<[u8; 3]>,
    pub led_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgbState {
    pub master_enabled: bool,
    pub transport: String, // "alsa" | "helper_mmio" | "preview_only"
    pub internal: RgbZoneConfig,
    pub external: RgbZoneConfig,
    pub preview_internal: Vec<[u8; 3]>,
    pub preview_external: Vec<[u8; 3]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PcieBridgeInfo {
    pub bdf: String,
    pub power_control: String,
    pub power_state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthState {
    pub status: String, // "healthy" | "hung" | "missing" | "warning"
    pub pci_bdf: String,
    pub pci_vendor_device: String,
    pub pci_subsystem: String,
    pub mem_enabled: bool,
    pub bus_master_enabled: bool,
    pub command_reg_hex: String,
    pub power_state: String,
    pub power_control: String,
    pub codec_power: String,
    pub codec_healthy: bool,
    pub irq_number: String,
    pub irq_count: u64,
    pub upstream_bridges: Vec<PcieBridgeInfo>,
    pub aspm_warning: bool,
    pub helper_installed: bool,
    pub sbae9_drv_installed: bool,
    pub sbae9_drv_active: bool,
    pub issues: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ae5FullState {
    pub backend: DriverBackend,
    pub card_index: i32,
    pub card_id: String,
    pub card_name: String,
    pub capabilities: DriverCapabilities,
    pub jacks: JackStatus,
    pub sbx: SbxState,
    pub eq: EqState,
    pub output: OutputState,
    pub mic: MicState,
    pub pipewire: PipeWireState,
    pub encoder: EncoderState,
    pub rgb: RgbState,
    pub health: HealthState,
    /// Kopfhoererweg offen halten, auch wenn PipeWire "Front" stummschaltet
    pub keep_front_open: bool,
    /// Die App misst hinter dem DSP mit
    pub dsp_meter: bool,
    pub listen: ListenState,
    pub soft_eq: SoftEq,
    /// Der feine EQ steckt gerade wirklich im Ausgang
    pub soft_eq_active: bool,
    /// Den feinen EQ gleich nach dem Anmelden setzen, ohne Fenster
    pub soft_eq_login: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioTelemetry {
    /// 128 Baender, 0 … 1
    pub spectrum: Vec<f32>,
    pub peak_l: f32,
    pub peak_r: f32,
    pub rms_l: f32,
    pub rms_r: f32,
    pub clip_l: bool,
    pub clip_r: bool,
    /// Leistung je Band in dBFS (Sinus mit Vollausschlag = 0), Mittel der letzten 1,5 s
    pub bands_db: Vec<f32>,
    /// true, wenn wirklich der Ausgang der AE-5 gemessen wird
    pub from_ae5: bool,
    pub source_label: String,
    pub active: bool,
    pub signal: SignalInfo,
    /// links, rechts, links, … von -127 bis 127, nur wenn der Bereich "Messen" offen ist
    pub scope: Vec<i8>,
    /// Derselbe Ton nach EQ und Effekten, falls "What U Hear" frei ist
    pub dsp: Option<DspTelemetry>,
    /// Ein anderes Programm nimmt gerade "What U Hear" auf
    pub dsp_blocked: bool,
    /// Spitze des mitgehoerten Mikrofons, None = Mithoeren ist aus
    pub listen: Option<f32>,
}

/// Gemessen hinter dem DSP: PCM-Regler, EQ und Effekte sind drin, Master und Vorn nicht.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DspTelemetry {
    pub spectrum: Vec<f32>,
    pub bands_db: Vec<f32>,
    pub peak_l: f32,
    pub peak_r: f32,
    /// Der DSP hat gerade abgeschnitten
    pub clip: bool,
    pub signal: SignalInfo,
    pub scope: Vec<i8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserProfile {
    pub id: String,
    pub name: String,
    pub category: String, // "studio" | "gaming" | "cinema" | "music" | "custom"
    pub builtin: bool,
    pub sbx_enabled: bool,
    pub surround_on: bool,
    pub surround: i64,
    pub crystalizer_on: bool,
    pub crystalizer: i64,
    pub bass_on: bool,
    pub bass: i64,
    pub smart_vol_on: bool,
    pub smart_vol: i64,
    pub smart_vol_mode: usize,
    pub dialog_plus_on: bool,
    pub dialog_plus: i64,
    pub scout_mode: bool,
    pub eq_enabled: bool,
    pub eq_bands_db: [f32; 10],
    pub dac_filter: Option<usize>,
    pub direct_mode: Option<bool>,
    /// Fehlt in Profilen aus Version 1.0, dann bleibt der feine EQ, wie er ist.
    #[serde(default)]
    pub soft_eq: Option<SoftEq>,
}

/// Ein gemerkter Mixer-Regler
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SavedControl {
    pub name: String,
    pub values: Vec<i64>,
}
