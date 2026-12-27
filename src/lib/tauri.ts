import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  Ae5FullState,
  AudioTelemetry,
  HealthState,
  ListenSettings,
  Program,
  RgbState,
  RgbZoneConfig,
  TechGroup,
  ToneSettings,
  UserProfile,
} from "../types/ae5";
import type { SoftEq } from "./softeq";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export const tauriApi = {
  getFullState: (): Promise<Ae5FullState> => invoke("get_full_state"),
  setBool: (key: string, value: boolean): Promise<Ae5FullState> =>
    invoke("set_control_bool", { key, value }),
  setInt: (key: string, values: number[]): Promise<Ae5FullState> =>
    invoke("set_control_int", { key, values }),
  setEnum: (key: string, index: number): Promise<Ae5FullState> =>
    invoke("set_control_enum", { key, index }),
  setEqBand: (band: number, db: number): Promise<Ae5FullState> =>
    invoke("set_eq_band", { band, db }),
  setAllEqBands: (bands: number[]): Promise<Ae5FullState> =>
    invoke("set_all_eq_bands", { bands }),
  syncHardwareEq: (): Promise<Ae5FullState> => invoke("sync_hardware_eq"),
  setPipeWireProfile: (cardName: string, profile: string): Promise<Ae5FullState> =>
    invoke("set_pipewire_profile", { cardName, profile }),
  setDefaultSink: (): Promise<Ae5FullState> => invoke("set_ae5_default_sink"),
  setAudioClock: (sampleRate?: number, quantum?: number): Promise<Ae5FullState> =>
    invoke("set_audio_clock", { sampleRate: sampleRate ?? null, quantum: quantum ?? null }),
  setSurroundEncoder: (
    mode: string,
    bitrateKbps: number,
    upmixStereo: boolean
  ): Promise<Ae5FullState> =>
    invoke("set_surround_encoder", { mode, bitrateKbps, upmixStereo }),
  updateRgbConfig: (
    masterEnabled: boolean,
    internal: RgbZoneConfig,
    external: RgbZoneConfig
  ): Promise<RgbState> =>
    invoke("update_rgb_config", { masterEnabled, internal, external }),
  recoverHardware: (): Promise<Ae5FullState> => invoke("recover_hardware"),
  hardenPcie: (): Promise<Ae5FullState> => invoke("harden_pcie"),
  openHeadphonePath: (): Promise<Ae5FullState> => invoke("open_headphone_path"),
  exportDiagnostics: (): Promise<string> => invoke("export_diagnostics"),
  playChannelTest: (channel: number): Promise<void> =>
    invoke("play_channel_test", { channel }),
  listProfiles: (): Promise<UserProfile[]> => invoke("list_profiles"),
  saveProfile: (profile: UserProfile): Promise<UserProfile[]> =>
    invoke("save_profile", { profile }),
  deleteProfile: (id: string): Promise<UserProfile[]> =>
    invoke("delete_profile", { id }),
  applyProfile: (profile: UserProfile): Promise<Ae5FullState> =>
    invoke("apply_profile", { profile }),

  listPrograms: (): Promise<Program[]> => invoke("list_programs"),
  setProgramVolume: (app: string, percent: number): Promise<Program[]> => invoke("set_program_volume", { app, percent }),
  setProgramMute: (app: string, muted: boolean): Promise<Program[]> => invoke("set_program_mute", { app, muted }),
  setProgramProfile: (app: string, profile: string | null): Promise<Program[]> => invoke("set_program_profile", { app, profile }),

  setListen: (listen: ListenSettings): Promise<Ae5FullState> => invoke("set_listen", { listen }),
  measureListen: (): Promise<Ae5FullState> => invoke("measure_listen"),
  setSoftEq: (eq: SoftEq): Promise<Ae5FullState> => invoke("set_soft_eq", { eq }),
  setSoftEqLogin: (on: boolean): Promise<Ae5FullState> => invoke("set_soft_eq_login", { on }),
  onlyEq: (): Promise<Ae5FullState> => invoke("only_eq_now"),
  setTone: (tone: ToneSettings | null): Promise<void> => invoke("set_tone", { tone }),
  getTech: (): Promise<TechGroup[]> => invoke("get_tech"),
  watchScope: (open: boolean): Promise<void> => invoke("watch_scope", { open }),
  resetLoudness: (): Promise<void> => invoke("reset_loudness"),

  watchLight: (open: boolean): Promise<void> => invoke("watch_light", { open }),

  onTelemetry: (cb: (t: AudioTelemetry) => void): Promise<UnlistenFn> =>
    listen<AudioTelemetry>("ae5://telemetry", (e) => cb(e.payload)),
  onStateChanged: (cb: (s: Ae5FullState) => void): Promise<UnlistenFn> =>
    listen<Ae5FullState>("ae5://state-changed", (e) => cb(e.payload)),
  onHealthChanged: (cb: (h: HealthState) => void): Promise<UnlistenFn> =>
    listen<HealthState>("ae5://health-changed", (e) => cb(e.payload)),
  onRecoverStep: (cb: (step: number) => void): Promise<UnlistenFn> =>
    listen<number>("ae5://recover-step", (e) => cb(e.payload)),
  onRgbPreview: (cb: (r: RgbState) => void): Promise<UnlistenFn> =>
    listen<RgbState>("ae5://rgb-preview", (e) => cb(e.payload)),
};

export type Ae5Api = typeof tauriApi;
