export type DriverBackend = "stock_ca0132" | "sb_ae9_drv" | "offline";

export interface DriverCapabilities {
  directMode: boolean;
  scoutMode: boolean;
  opticalMirror: boolean;
  lineOutVirtualization: boolean;
  micMonitor: boolean;
  headphoneProfiles: boolean;
  headphoneVirtualization: boolean;
  speakerDistances: boolean;
  eqPregain: boolean;
  alsaOncardRgb: boolean;
  alsaStripRgb: boolean;
  helperRgbAvailable: boolean;
  ac3EncoderReady: boolean;
  dtsEncoderReady: boolean;
}

export interface JackStatus {
  headphone: boolean;
  lineOutFront: boolean;
  lineOutClfe: boolean;
  mic: boolean;
}

export interface SbxState {
  enabled: boolean;
  surroundOn: boolean;
  surround: number;
  crystalizerOn: boolean;
  crystalizer: number;
  bassOn: boolean;
  bass: number;
  /** Hertz */
  bassCrossover: number;
  smartVolOn: boolean;
  smartVol: number;
  smartVolMode: number;
  smartVolModes: string[];
  dialogPlusOn: boolean;
  dialogPlus: number;
  scoutMode: boolean;
}

export interface EqState {
  enabled: boolean;
  presetIndex: number;
  presets: string[];
  bandsDb: number[]; // 10 bands (-24 .. +24)
  pregainDb: number;
  dspSynced: boolean;
}

export interface OutputState {
  masterVolume: number;
  masterMax: number;
  masterDb: number;
  masterMuted: boolean;
  pcmVolume: number;
  /** Master + PCM + Front in dB */
  levelDb: number;
  outputSelect: number;
  outputOptions: string[];
  autoDetect: boolean;
  headphoneGain: number;
  headphoneGainOptions: string[];
  dacFilter: number;
  dacFilterOptions: string[];
  directMode: boolean;
  headphoneVirtualization: boolean;
  lineOutVirtualization: boolean;
  headphoneProfile: number;
  headphoneProfileOptions: string[];
  surroundConfig: number;
  surroundConfigOptions: string[];
  fullRangeFront: boolean;
  fullRangeRear: boolean;
  bassRedirection: boolean;
  bassRedirectionCrossover: number;
  frontVol: [number, number];
  frontOn: boolean;
  surroundVol: [number, number];
  surroundOn: boolean;
  centerVol: number;
  centerOn: boolean;
  lfeVol: number;
  lfeOn: boolean;
  opticalOut: boolean;
  opticalDefaultPcm: boolean;
  opticalMirror: boolean;
  speakerDistancesCm: number[];
}

export interface MicState {
  captureVolume: number;
  captureMuted: boolean;
  micBoost: number;
  micBoostOptions: string[];
  inputSource: number;
  inputSourceOptions: string[];
  infxEnabled: boolean;
  noiseReduction: boolean;
  noiseReductionLevel: number;
  micSvm: boolean;
  svmLevel: number;
  voiceFocus: boolean;
  wedgeAngle: number;
  voiceFx: number;
  voiceFxOptions: string[];
  micMonitor: boolean;
  whatUHearVolume: number;
  whatUHearOn: boolean;
}

export interface PipeWireProfile {
  name: string;
  description: string;
}

export interface PipeWireState {
  cardName: string;
  activeProfile: string;
  profiles: PipeWireProfile[];
  isDefaultSink: boolean;
  defaultSinkName: string;
  sampleRate: number;
  quantum: number;
  forceRate: number;
  forceQuantum: number;
  defaultSinkLabel: string;
  sinkChannels: string[];
  activePort: string;
}

export interface EncoderState {
  mode: "off" | "ac3" | "dts" | "fx" | string;
  active: boolean;
  bitrateKbps: number;
  upmixStereo: boolean;
  channels: number;
  targetDevice: string;
  lastError: string | null;
  ac3Available: boolean;
  dtsAvailable: boolean;
}

export interface RgbZoneConfig {
  enabled: boolean;
  motion: string;
  brightness: number;
  speedBpm: number;
  direction: string;
  colors: [number, number, number][];
  ledCount: number;
}

export interface RgbState {
  masterEnabled: boolean;
  transport: "alsa" | "helper_mmio" | "preview_only" | string;
  internal: RgbZoneConfig;
  external: RgbZoneConfig;
  previewInternal: [number, number, number][];
  previewExternal: [number, number, number][];
}

export interface PcieBridgeInfo {
  bdf: string;
  powerControl: string;
  powerState: string;
}

export interface HealthState {
  status: "healthy" | "hung" | "missing" | "warning" | string;
  pciBdf: string;
  pciVendorDevice: string;
  pciSubsystem: string;
  memEnabled: boolean;
  busMasterEnabled: boolean;
  commandRegHex: string;
  powerState: string;
  powerControl: string;
  codecPower: string;
  codecHealthy: boolean;
  irqNumber: string;
  irqCount: number;
  upstreamBridges: PcieBridgeInfo[];
  aspmWarning: boolean;
  helperInstalled: boolean;
  sbae9DrvInstalled: boolean;
  sbae9DrvActive: boolean;
  issues: string[];
}

export interface Ae5FullState {
  backend: DriverBackend;
  cardIndex: number;
  cardId: string;
  cardName: string;
  capabilities: DriverCapabilities;
  jacks: JackStatus;
  sbx: SbxState;
  eq: EqState;
  output: OutputState;
  mic: MicState;
  pipewire: PipeWireState;
  encoder: EncoderState;
  rgb: RgbState;
  health: HealthState;
  keepFrontOpen: boolean;
  /** Die App misst hinter dem DSP mit */
  dspMeter: boolean;
}

export interface AudioTelemetry {
  spectrum: number[];
  peakL: number;
  peakR: number;
  rmsL: number;
  rmsR: number;
  clipL: boolean;
  clipR: boolean;
  /** Leistung je Band in dBFS */
  bandsDb: number[];
  fromAe5: boolean;
  sourceLabel: string;
  active: boolean;
  /** Derselbe Ton nach EQ und Effekten, vor dem Lautstaerkeregler */
  dsp: DspTelemetry | null;
  /** Ein anderes Programm nimmt gerade "What U Hear" auf */
  dspBlocked: boolean;
}

export interface DspTelemetry {
  spectrum: number[];
  bandsDb: number[];
  peakL: number;
  peakR: number;
  clip: boolean;
}

export interface UserProfile {
  id: string;
  name: string;
  category: string;
  builtin: boolean;
  sbxEnabled: boolean;
  surroundOn: boolean;
  surround: number;
  crystalizerOn: boolean;
  crystalizer: number;
  bassOn: boolean;
  bass: number;
  smartVolOn: boolean;
  smartVol: number;
  smartVolMode: number;
  dialogPlusOn: boolean;
  dialogPlus: number;
  scoutMode: boolean;
  eqEnabled: boolean;
  eqBandsDb: number[];
  dacFilter: number | null;
  directMode: boolean | null;
}

export const EQ_LABELS = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"] as const;
