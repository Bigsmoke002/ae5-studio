import type { Ae5FullState } from "../types/ae5";

/** Wohin im Zustand gehoert welcher Regler? Fuer die sofortige Anzeige beim Ziehen. */
type Path = [keyof Ae5FullState, string?];

const PATHS = {
  master_mute: ["output", "masterMuted"],
  auto_detect: ["output", "autoDetect"],
  direct_mode: ["output", "directMode"],
  scout_mode: ["sbx", "scoutMode"],
  sbx_enabled: ["sbx", "enabled"],
  surround_on: ["sbx", "surroundOn"],
  crystalizer_on: ["sbx", "crystalizerOn"],
  bass_on: ["sbx", "bassOn"],
  smart_vol_on: ["sbx", "smartVolOn"],
  dialog_plus_on: ["sbx", "dialogPlusOn"],
  eq_enabled: ["eq", "enabled"],
  hp_virt: ["output", "headphoneVirtualization"],
  line_virt: ["output", "lineOutVirtualization"],
  full_range_front: ["output", "fullRangeFront"],
  full_range_rear: ["output", "fullRangeRear"],
  bass_redirect: ["output", "bassRedirection"],
  front_on: ["output", "frontOn"],
  surround_ch_on: ["output", "surroundOn"],
  center_on: ["output", "centerOn"],
  lfe_on: ["output", "lfeOn"],
  optical_out: ["output", "opticalOut"],
  optical_default_pcm: ["output", "opticalDefaultPcm"],
  optical_mirror: ["output", "opticalMirror"],
  capture_mute: ["mic", "captureMuted"],
  infx_enabled: ["mic", "infxEnabled"],
  noise_reduction: ["mic", "noiseReduction"],
  mic_svm: ["mic", "micSvm"],
  voice_focus: ["mic", "voiceFocus"],
  mic_monitor: ["mic", "micMonitor"],
  what_u_hear_on: ["mic", "whatUHearOn"],
  keep_front_open: ["keepFrontOpen"],
  dsp_meter: ["dspMeter"],

  master_volume: ["output", "masterVolume"],
  pcm_volume: ["output", "pcmVolume"],
  surround: ["sbx", "surround"],
  crystalizer: ["sbx", "crystalizer"],
  bass: ["sbx", "bass"],
  bass_crossover: ["sbx", "bassCrossover"],
  smart_vol: ["sbx", "smartVol"],
  dialog_plus: ["sbx", "dialogPlus"],
  eq_pregain: ["eq", "pregainDb"],
  bass_redirect_xover: ["output", "bassRedirectionCrossover"],
  front_vol: ["output", "frontVol"],
  surround_vol: ["output", "surroundVol"],
  center_vol: ["output", "centerVol"],
  lfe_vol: ["output", "lfeVol"],
  capture_vol: ["mic", "captureVolume"],
  noise_reduction_level: ["mic", "noiseReductionLevel"],
  svm_level: ["mic", "svmLevel"],
  wedge_angle: ["mic", "wedgeAngle"],
  what_u_hear_vol: ["mic", "whatUHearVolume"],

  output_select: ["output", "outputSelect"],
  hp_gain: ["output", "headphoneGain"],
  dac_filter: ["output", "dacFilter"],
  hp_profile: ["output", "headphoneProfile"],
  surround_config: ["output", "surroundConfig"],
  smart_vol_mode: ["sbx", "smartVolMode"],
  mic_boost: ["mic", "micBoost"],
  input_source: ["mic", "inputSource"],
  voice_fx: ["mic", "voiceFx"],
} as const satisfies Record<string, Path>;

export type ControlKey = keyof typeof PATHS;
export type ControlValue = boolean | number | number[];

/** Neuer Zustand mit einem geaenderten Regler; die Vorlage bleibt unberuehrt. */
export function withControl(s: Ae5FullState, key: ControlKey, value: ControlValue): Ae5FullState {
  const [part, field] = PATHS[key] as Path;
  if (!field) return { ...s, [part]: value };
  const next = { ...s, [part]: { ...(s[part] as object), [field]: value } };
  if (key === "master_volume" || key === "pcm_volume" || key === "front_vol") return withLevel(next, s);
  return next;
}

/** Master, PCM und Front ergeben zusammen den Pegel am Wandler. */
function withLevel(n: Ae5FullState, old: Ae5FullState): Ae5FullState {
  const o = n.output;
  const p = old.output;
  const masterDb = p.masterDb + (o.masterVolume - p.masterVolume);
  const levelDb =
    p.levelDb +
    (o.masterVolume - p.masterVolume) +
    (o.pcmVolume - p.pcmVolume) * 0.2 +
    (Math.max(...o.frontVol) - Math.max(...p.frontVol));
  return { ...n, output: { ...o, masterDb, levelDb } };
}

export function withBands(s: Ae5FullState, bandsDb: number[]): Ae5FullState {
  return { ...s, eq: { ...s.eq, bandsDb } };
}
