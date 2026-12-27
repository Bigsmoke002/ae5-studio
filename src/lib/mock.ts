// Nachgestellte Karte fuer den Browser. Zustaende ueber die Adresse, zum Beispiel
// ?haengt, ?fremd (Ton laeuft woanders), ?stumm (Front zu), ?stille, ?sbae9, ?helfer, ?ohnedsp, ?uebersteuert, ?ohneton (kein Programm spielt),
// ?effekte (Klangeffekte an), ?fein (feiner EQ mit Filtern), ?zuhoch (PipeWire schneller als die Karte), ?festerate (Regel hält die Karte auf 48 kHz)
import type { Ae5FullState, AudioTelemetry, Program, SignalInfo, UserProfile } from "../types/ae5";
import { withBands, withControl, type ControlKey } from "./controls";
import { eqAt, TYPICAL_MUSIC_DB } from "./loudness";
import { BAND_HZ } from "./measurements";
import { NO_EQ, running, softAt, type SoftEq } from "./softeq";
import { bandX } from "./axis";
import type { Ae5Api } from "./tauri";

const q = new URLSearchParams(location.search);
const on = (k: string) => q.has(k);
const other = on("sbae9");

let s: Ae5FullState = {
  backend: other ? "sb_ae9_drv" : "stock_ca0132",
  cardIndex: 2,
  cardId: "Creative",
  cardName: "Sound BlasterX AE-5 Plus",
  capabilities: {
    directMode: other, scoutMode: true, opticalMirror: other, lineOutVirtualization: other, micMonitor: other || on("helfer"),
    headphoneProfiles: other, headphoneVirtualization: other, speakerDistances: other, eqPregain: other,
    alsaOncardRgb: other, alsaStripRgb: other, helperRgbAvailable: on("helfer"), ac3EncoderReady: true, dtsEncoderReady: true,
  },
  jacks: { headphone: true, lineOutFront: false, lineOutClfe: false, mic: true },
  sbx: {
    enabled: true, surroundOn: on("effekte"), surround: 35, crystalizerOn: on("effekte"), crystalizer: 20, bassOn: on("effekte"), bass: 45,
    bassCrossover: 80, smartVolOn: false, smartVol: 50, smartVolMode: 0, smartVolModes: ["Normal", "Loud", "Night"],
    dialogPlusOn: false, dialogPlus: 30, scoutMode: false,
  },
  eq: { enabled: true, presetIndex: 0, presets: ["Flat"], bandsDb: [4, 3, 2, 0, -1, -2, -1, 0, 1, 1], pregainDb: 0, dspSynced: true },
  output: {
    masterVolume: 69, masterMax: 99, masterDb: -30, masterMuted: false, pcmVolume: 255, levelDb: -30, outputSelect: 1,
    outputOptions: ["Speakers", "Headphone"], autoDetect: true, headphoneGain: 0,
    headphoneGainOptions: ["Low (16-31 Ohms)", "Medium (32-149 Ohms)", "High (150-600 Ohms)"], dacFilter: 1,
    dacFilterOptions: ["Slow Roll Off", "Minimum Phase", "Fast Roll Off"], directMode: false, headphoneVirtualization: false,
    lineOutVirtualization: false, headphoneProfile: 0, headphoneProfileOptions: ["Off"], surroundConfig: 0,
    surroundConfigOptions: ["2.0", "2.1", "4.0", "4.1", "5.1"], fullRangeFront: true, fullRangeRear: false,
    bassRedirection: false, bassRedirectionCrossover: 80, frontVol: [90, 90], frontOn: !on("stumm"), surroundVol: [90, 90],
    surroundOn: true, centerVol: 90, centerOn: true, lfeVol: 90, lfeOn: true, opticalOut: false, opticalDefaultPcm: false,
    opticalMirror: false, speakerDistancesCm: [100, 100, 100, 100, 100, 100],
  },
  mic: {
    captureVolume: 90, captureMuted: false, micBoost: 1, micBoostOptions: ["0dB", "10dB", "20dB", "30dB"], inputSource: 0,
    inputSourceOptions: ["Microphone", "Line In", "Front Microphone"], infxEnabled: on("effekte"), noiseReduction: on("effekte"),
    noiseReductionLevel: 50, micSvm: false, svmLevel: 74, voiceFocus: on("effekte"), wedgeAngle: 90, voiceFx: 0,
    voiceFxOptions: ["Neutral", "Female2Male", "Male2Female", "ScrappyKid", "Elderly", "Orc", "Elf", "Dwarf", "AlienBrute", "Robot", "Marine", "Emo", "DeepVoice", "Munchkin"],
    micMonitor: false, whatUHearVolume: 90, whatUHearOn: true,
  },
  listen: {
    on: false, way: "usb", source: on("ohnemic") ? "" : "fox", db: 0, buffer: 128, denoise: false, strength: 2, hasFilter: !on("ohnefilter"), delayMs: null, measuredMs: null,
    mics: on("ohnemic") ? [] : [{ name: "fox", text: "FOX", muted: on("micstumm") }, { name: "c920", text: "HD Pro Webcam C920", muted: false }],
  },
  pipewire: {
    cardName: "alsa_card.pci-0000_09_00.0", activeProfile: "output:analog-stereo+input:analog-stereo",
    profiles: [
      { name: "off", description: "Aus" },
      { name: "output:analog-stereo+input:analog-stereo", description: "Analoges Stereo Duplex" },
      { name: "output:analog-surround-51+input:analog-stereo", description: "Analog Surround 5.1-Ausgabe + Analoges Stereo-Eingang" },
    ],
    isDefaultSink: !on("fremd"), defaultSinkName: "x", sampleRate: 48000, quantum: 1024, forceRate: on("zuhoch") ? 192000 : on("festerate") ? 96000 : 0, forceQuantum: 0,
    defaultSinkLabel: on("fremd") ? "Sound Blaster X1 Analoges Stereo" : "AE-5", sinkChannels: ["front-left", "front-right"],
    activePort: "analog-output-headphones;output-headphones", cardRate: on("stille") ? 0 : 48000, fixedRate: on("festerate") ? 48000 : 0,
  },
  encoder: { mode: "off", active: false, bitrateKbps: 640, upmixStereo: false, channels: 6, targetDevice: "", lastError: null, ac3Available: true, dtsAvailable: true },
  rgb: {
    masterEnabled: true, transport: other ? "alsa" : on("helfer") ? "helper_mmio" : "preview_only",
    internal: { enabled: true, motion: "Mood", brightness: 70, speedBpm: 60, direction: "left", ledCount: 5, colors: [[232, 120, 40], [240, 100, 35], [232, 154, 60], [240, 100, 35], [232, 120, 40]] },
    external: { enabled: false, motion: "Wave", brightness: 70, speedBpm: 60, direction: "left", ledCount: 10, colors: [[232, 120, 40], [84, 184, 232]] },
    previewInternal: [[162, 84, 28], [168, 70, 24], [162, 108, 42], [168, 70, 24], [162, 84, 28]],
    previewExternal: Array.from({ length: 10 }, () => [0, 0, 0] as [number, number, number]),
  },
  health: {
    status: on("haengt") ? "hung" : "warning", pciBdf: "0000:09:00.0", pciVendorDevice: "1102:0012", pciSubsystem: "1102:0191",
    memEnabled: !on("haengt"), busMasterEnabled: !on("haengt"), commandRegHex: on("haengt") ? "0x0000" : "0x0006", powerState: "D0", powerControl: "on",
    codecPower: on("haengt") ? "setting=UNKNOWN" : "setting=D0, actual=D0", codecHealthy: !on("haengt"), irqNumber: "78", irqCount: 120934,
    upstreamBridges: ["0000:00:01.2", "0000:02:00.0", "0000:03:05.0"].map((bdf) => ({ bdf, powerControl: "auto", powerState: "D0" })),
    aspmWarning: true, helperInstalled: on("helfer"), sbae9DrvInstalled: other, sbae9DrvActive: other,
    issues: ["Der Weg zur Karte darf Strom sparen (0000:00:01.2, 0000:02:00.0, 0000:03:05.0). Das kann Abstürze begünstigen."],
  },
  keepFrontOpen: false, dspMeter: true,
  softEq: on("fein")
    ? {
        ...NO_EQ, on: true, preamp: -4.6,
        filters: [
          { kind: "lowCut", hz: 25, db: 0, q: 0.71, on: true },
          { kind: "lowShelf", hz: 105, db: 4.5, q: 0.7, on: true },
          { kind: "peak", hz: 240, db: -2.3, q: 1.2, on: true },
          { kind: "peak", hz: 1450, db: 1.8, q: 1.6, on: true },
          { kind: "peak", hz: 3120, db: -4.4, q: 2.6, on: true },
          { kind: "notch", hz: 5800, db: 0, q: 6, on: true },
          { kind: "highShelf", hz: 9500, db: 2.5, q: 0.7, on: true },
        ],
      }
    : NO_EQ,
  softEqActive: on("fein"), softEqLogin: false,
};

const signal = (l: number, r: number, t: number): SignalInfo => ({
  momentary: l ? -18.4 + Math.sin(t * 3) * 1.6 : -120, shortTerm: l ? -18.9 + Math.sin(t) * 0.5 : -120, integrated: l ? -19.2 : -120,
  truePeak: l ? -3.1 : -120, rmsL: l ? 20 * Math.log10(l) - 14 : -120, rmsR: r ? 20 * Math.log10(r) - 14 : -120, crest: l ? 13.6 : 0,
  correlation: l ? 0.62 + Math.sin(t * 0.7) * 0.15 : 0,
});
const scope = (t: number) =>
  Array.from({ length: 256 }, (_, i) => {
    const p = t * 90 + i * 0.13;
    const mid = Math.sin(p) * 70 + Math.sin(p * 2.7) * 28;
    const side = Math.sin(p * 1.31 + 1) * 24;
    return [mid + side, mid - side];
  }).flat();

const base: Omit<UserProfile, "id" | "name" | "eqBandsDb"> = {
  category: "studio", builtin: true, sbxEnabled: true, surroundOn: false, surround: 0, crystalizerOn: false, crystalizer: 0,
  bassOn: false, bass: 0, smartVolOn: false, smartVol: 0, smartVolMode: 0, dialogPlusOn: false, dialogPlus: 0,
  scoutMode: false, eqEnabled: true, dacFilter: null, directMode: false,
};
let profiles: UserProfile[] = [
  { ...base, id: "a", name: "Unverändert", sbxEnabled: false, eqEnabled: false, eqBandsDb: Array(10).fill(0) },
  { ...base, id: "b", name: "Warm", eqBandsDb: [3, 3, 2, 0, -1, -1, 0, 1, 2, 2] },
  { ...base, id: "c", name: "SuperMix 5, neutraler", category: "headphone", eqBandsDb: [0, -1, -2, -3, -3, -2, -1, 0, 0, -4] },
  { ...base, id: "d", name: "Abends am Schreibtisch", category: "custom", builtin: false, eqBandsDb: [2, 1, 0, 0, 0, 0, 0, 0, -1, -2] },
];

let programs: Program[] = on("ohneton")
  ? []
  : [
      { app: "Chromium", name: "Chromium", volume: 64, muted: false, playing: true, profile: null, active: false },
      { app: "Discord", name: "Discord", volume: 100, muted: false, playing: true, profile: null, active: false },
      { app: "VRChat.exe", name: "VRChat", volume: 82, muted: false, playing: true, profile: "d", active: true },
      { app: "Strawberry", name: "Strawberry", volume: 100, muted: false, playing: false, profile: "b", active: false },
    ];
const program = async (app: string, p: Partial<Program>) => (programs = programs.map((x) => (x.app === app ? { ...x, ...p } : x)));

const withSoft = (softEq: SoftEq) => ({ softEq, softEqActive: running(softEq) });
const done = async (n: Ae5FullState) => (s = n);
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
let stepCb: (n: number) => void = () => {};
const none = async () => () => {};

export const mockApi: Ae5Api = {
  getFullState: async () => s,
  setBool: (k, v) => done(k === "scout_mode" && v ? withBands(withControl(s, k, v), [2, 3, 3, -2, -2, 0, 3, 4, 3, 2]) : withControl(s, k as ControlKey, v)),
  setInt: (k, v) => done(k.startsWith("speaker_dist") ? s : withControl(s, k as ControlKey, v.length > 1 ? v : v[0])),
  setEnum: (k, i) => {
    const next = withControl(s, k as ControlKey, i);
    // wie in der App: Lautsprecher beenden das Mithoeren
    return done(k === "output_select" && i !== 1 ? withControl(next, "mic_monitor", false) : next);
  },
  setEqBand: (i, db) => done(withBands(s, s.eq.bandsDb.map((b, k) => (k === i ? db : b)))),
  setAllEqBands: (b) => done(withBands(s, b)),
  syncHardwareEq: async () => s,
  setPipeWireProfile: (_c, activeProfile) =>
    done({ ...s, pipewire: { ...s.pipewire, activeProfile, sinkChannels: activeProfile.includes("51") ? ["front-left", "front-right", "rear-left", "rear-right", "front-center", "lfe"] : ["front-left", "front-right"] } }),
  setDefaultSink: () => done({ ...s, pipewire: { ...s.pipewire, isDefaultSink: true } }),
  setAudioClock: (r, n) => done({ ...s, pipewire: { ...s.pipewire, forceRate: r ?? s.pipewire.forceRate, forceQuantum: n ?? s.pipewire.forceQuantum } }),
  setSurroundEncoder: (mode, bitrateKbps, upmixStereo) => done({ ...s, encoder: { ...s.encoder, mode, bitrateKbps, upmixStereo, active: mode !== "off" } }),
  updateRgbConfig: async (masterEnabled, internal, external) => (s = { ...s, rgb: { ...s.rgb, masterEnabled, internal, external } }).rgb,
  recoverHardware: async () => {
    for (let n = 1; n <= 5; n++) {
      stepCb(n);
      await wait(500);
    }
    return done({ ...s, health: { ...s.health, status: "healthy", memEnabled: true, busMasterEnabled: true, codecHealthy: true } });
  },
  hardenPcie: () => done({ ...s, health: { ...s.health, aspmWarning: false, issues: [], upstreamBridges: s.health.upstreamBridges.map((b) => ({ ...b, powerControl: "on" })) } }),
  openHeadphonePath: () => done({ ...withControl(withControl(s, "front_on", true), "master_volume", 59), keepFrontOpen: true }),
  exportDiagnostics: async () => "AE5 Studio, Bericht\nTreiber: Vorschau im Browser",
  playChannelTest: () => wait(400) as Promise<void>,
  listProfiles: async () => profiles,
  saveProfile: async (p) => (profiles = [...profiles.filter((x) => x.id !== p.id), { ...p, builtin: false }]),
  deleteProfile: async (id) => (profiles = profiles.filter((p) => p.id !== id)),
  applyProfile: (p) =>
    done({ ...s, ...withSoft(p.softEq ?? (p.builtin ? { ...s.softEq, on: false, thirds: false, bandsOn: false } : s.softEq)), eq: { ...s.eq, enabled: p.eqEnabled, bandsDb: p.eqBandsDb }, sbx: { ...s.sbx, enabled: p.sbxEnabled, surroundOn: p.surroundOn, surround: p.surround, crystalizerOn: p.crystalizerOn, crystalizer: p.crystalizer, bassOn: p.bassOn, bass: p.bass, smartVolOn: p.smartVolOn, smartVol: p.smartVol, smartVolMode: p.smartVolMode, dialogPlusOn: p.dialogPlusOn, dialogPlus: p.dialogPlus, scoutMode: false } }),
  listPrograms: async () => programs,
  setProgramVolume: (app, volume) => program(app, { volume }),
  setProgramMute: (app, muted) => program(app, { muted }),
  setProgramProfile: (app, profile) => program(app, { profile, active: false }),
  setListen: (l) => done({ ...s, listen: { ...s.listen, ...l, on: s.listen.on && l.way === s.listen.way, delayMs: s.listen.on && l.way === "usb" ? l.buffer / 24 + 1.5 : null, measuredMs: null } }),
  measureListen: async () => {
    await wait(300);
    if (!s.listen.on) throw "Zum Messen muss das USB-Mikrofon mitlaufen.";
    return done({ ...s, listen: { ...s.listen, measuredMs: 8.94 } });
  },
  setSoftEq: (eq) => done({ ...s, ...withSoft(eq) }),
  setSoftEqLogin: (softEqLogin) => done({ ...s, softEqLogin }),
  onlyEq: () =>
    done({
      ...s,
      sbx: { ...s.sbx, enabled: true, surroundOn: false, crystalizerOn: false, bassOn: false, smartVolOn: false, dialogPlusOn: false, scoutMode: false },
      eq: { ...s.eq, enabled: !s.softEq.thirds },
      mic: { ...s.mic, infxEnabled: false, noiseReduction: false, micSvm: false, voiceFocus: false, voiceFx: 0 },
      ...withSoft({ ...s.softEq, crossfeed: 0, bandsOn: s.softEq.thirds }),
    }),
  setTone: async () => {},
  getTech: async () => [
    { title: "Wiedergabe", rows: [["Zustand", "läuft"], ["Format", "S32"], ["Abtastrate", "48000 Hz"], ["Kanäle", "2"], ["Periode", "256 Werte, 5,3 ms"], ["Puffer", "32768 Werte, 682,7 ms"], ["Davon voll", `${900 + Math.round(Math.random() * 200)} Werte, 20,1 ms`], ["PipeWire-Takt", "512 Werte, 2,7 ms"]] },
    { title: "Steckplatz", rows: [["Verbindung", "2,5 GT/s, 1 Leitung"], ["Stromzustand", "wach"], ["Stromsparen", "default"], ["Behobene Fehler", "0"], ["Schwere Fehler", "0"], ["Interrupts", "120934 (IRQ 78)"], ["Speicher", "BAR0 0xfc704000, 16 KB"], ["Speicher", "BAR2 0xfc700000, 16 KB"]] },
    { title: "Chip und Treiber", rows: [["Codec", "CA0132"], ["Kennung", "0x11020011"], ["Untersystem", "0x11020191"], ["Revision", "0x100918"], ["Wandler links", "−10 dB (0x50)"], ["Wandler rechts", "−10 dB (0x50)"], ["Kernel", "6.18.68-1-cachyos-lts"], ["ALSA", "k6.18.68-1-cachyos-lts"]] },
  ],
  watchScope: async () => {},
  resetLoudness: async () => {},
  onTelemetry: async (cb) => {
    const id = setInterval(() => {
      const t = performance.now() / 1000;
      const beat = Math.max(0, Math.sin(t * 6.6)) ** 6;
      const quiet = on("stille") || on("haengt");
      const level = quiet ? 0 : 0.6 + 0.12 * Math.sin(t * 4.1) + beat * 0.12;
      const tel: AudioTelemetry = {
        spectrum: Array.from({ length: 128 }, (_, i) => {
          const x = i / 127;
          const rough = 0.05 * Math.sin(i * 0.45 + t * 2.3) + 0.05 * Math.sin(i * 0.85 - t * 3.7) + 0.02 * Math.sin(i * 2.1 + t * 7);
          return quiet ? 0 : Math.min(1, Math.max(0, 0.82 - 0.45 * x ** 1.5 + rough + (x < 0.25 ? beat * 0.12 : 0)));
        }),
        peakL: level, peakR: level * 0.96, rmsL: level * 0.4, rmsR: level * 0.4, clipL: false, clipR: false,
        bandsDb: TYPICAL_MUSIC_DB.map((d) => (quiet ? -120 : d + Math.sin(t) * 0.8)),
        fromAe5: !on("fremd"), sourceLabel: "AE-5", active: !on("haengt"),
        dsp: null, dspBlocked: on("ohnedsp"), listen: s.listen.on ? (on("zulaut") ? 0.5 : 0.08 + 0.06 * Math.sin(t * 5)) : null, signal: signal(level, level * 0.96, t), scope: quiet ? [] : scope(t),
      };
      if (s.dspMeter && !on("ohnedsp") && !on("haengt")) {
        // ungefaehr das, was an der echten Karte gemessen wurde
        const change = (f: number, i: number) => {
          const x = s.sbx.enabled ? 1 : 0;
          const bass = s.sbx.bassOn ? s.sbx.bass * 0.33 * Math.exp(-(Math.log2(f / 62) ** 2) * 1.4) : 0;
          const crystal = s.sbx.crystalizerOn ? s.sbx.crystalizer * (0.02 + (f > 1500 ? 0.05 : 0) + (f < 50 ? 0.04 : 0)) : 0;
          return x * (bass + crystal + (s.eq.enabled ? eqAt(s.eq.bandsDb, f) : 0) + 0.3 * Math.sin(i + t)) + softAt(s.softEq, f, 48000) + (s.output.pcmVolume - 255) * 0.2;
        };
        const add = BAND_HZ.map(change);
        tel.dsp = {
          spectrum: tel.spectrum.map((v, i) => (quiet ? 0 : Math.max(0, Math.min(1, v + change(1000 * 2 ** (bandX(i, 128) * 10 - 5.5), i / 2) / 80)))),
          bandsDb: tel.bandsDb.map((d, i) => d + add[i]),
          peakL: Math.min(1, level * 1.12), peakR: Math.min(1, level * 1.08), clip: on("uebersteuert"),
          signal: tel.signal, scope: tel.scope,
        };
      }
      cb(tel);
    }, 33);
    return () => clearInterval(id);
  },
  watchLight: async () => {},
  onStateChanged: none,
  onHealthChanged: none,
  onRecoverStep: async (cb) => {
    stepCb = cb;
    return () => {};
  },
  onRgbPreview: none,
};
