import { useEffect, useMemo, useReducer, useRef, useState } from "react";
import type { Ae5FullState } from "../types/ae5";
import {
  analyse, customHeadphone, DT_700_PRO_X, eqAt, hoursAt80, measuredEffect, phoneTone, SUPERMIX_5, sumDb, TYPICAL_MUSIC_DB,
  type Headphone, type Loudness,
} from "./loudness";
import { BAND_HZ } from "./measurements";
import type { Theme } from "./colours";
import { onMeter } from "./meter";
import { running, softAt } from "./softeq";

export interface HearingSettings {
  phone: "supermix5" | "dt700prox" | "eigener";
  customDbPerVolt: number;
  customOhm: number;
  offsetDb: number;
  limitDb: 80 | 85;
  showLine: boolean;
  /** gemessene Wirkung der Karte im EQ */
  showEffect: boolean;
  /** Spektrum vor der Karte zum Vergleich */
  showBefore: boolean;
  /** Farben im Hintergrund des EQ */
  theme: Theme;
  /** hoechste Stelle der letzten Sekunden als feine Linie */
  showPeaks: boolean;
  /** Vorverstaerkung des feinen EQ folgt der hoechsten Anhebung */
  autoPreamp: boolean;
  /** Master senken, wenn es laenger ueber der Grenze liegt */
  autoLower: boolean;
}

const DEFAULTS: HearingSettings = {
  phone: "supermix5",
  customDbPerVolt: 110,
  customOhm: 32,
  offsetDb: 0,
  limitDb: 80,
  showLine: true,
  showEffect: true,
  showBefore: true,
  theme: "frequenz",
  showPeaks: true,
  autoPreamp: true,
  autoLower: false,
};

/** Tag → verbrauchte Stunden bei 80 dB(A) und gehoerte Stunden */
type Dose = Record<string, { h80: number; h: number }>;

function load<T>(key: string, fallback: T): T {
  try {
    return { ...fallback, ...JSON.parse(localStorage.getItem(key) ?? "{}") };
  } catch {
    return fallback;
  }
}
const save = (key: string, v: unknown) => localStorage.setItem(key, JSON.stringify(v));

const day = (d: Date) =>
  `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;

/** Nur die letzten sieben Tage zaehlen */
export function lastWeek(dose: Dose, now = new Date()): Dose {
  const from = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 6);
  return Object.fromEntries(Object.entries(dose).filter(([d]) => d >= day(from) && d <= day(now)));
}

export interface Hearing {
  settings: HearingSettings;
  set: (p: Partial<HearingSettings>) => void;
  phone: Headphone;
  /** Der Kopfhoererweg der AE-5 ist offen, die Schaetzung passt also. */
  applies: boolean;
  /** Es laeuft gerade Ton durch die AE-5. */
  playing: boolean;
  now: Loudness;
  /** ueber rund 20 Sekunden, damit Grenze und Marke ruhig stehen */
  steady: Loudness;
  /** steady beruht auf gehoerter Musik, nicht auf der Annahme fuer typische */
  settled: boolean;
  weekH80: number;
  weekHours: number;
  resetWeek: () => void;
  /** lauteste Spitze der letzten Sekunden in dBFS, vor der Karte */
  peakDb: number;
  /** hinter EQ und Effekten gemessen, nicht nur gerechnet */
  measured: boolean;
  /** der DSP hat in den letzten Sekunden abgeschnitten */
  clipped: boolean;
  /** gemessene Wirkung der Karte je Band in dB, null wo zu wenig Ton da ist */
  effect: (number | null)[] | null;
  /** der EQ in der Karte, null wenn er nicht wirkt */
  bands: readonly number[] | null;
  /** Abstimmung des Kopfhoerers je EQ-Regler, gegenueber neutral */
  tone: number[];
}

const QUIET_DB = -70;
/** So lange braucht die Messung, bis sie eine neue EQ-Kurve ganz zeigt */
const EQ_SETTLES_MS = 3000;

interface Live {
  bands: readonly number[];
  measured: boolean;
}

export function useHearing(s: Ae5FullState): Hearing {
  const [settings, setSettings] = useState(() => load("ae5.gehoer", DEFAULTS));
  const [dose, setDose] = useState<Dose>(() => lastWeek(load<Dose>("ae5.dosis", {})));
  const [tick, bump] = useReducer((n: number) => n + 1, 0);
  const fast = useRef<Live | null>(null);
  const effect = useRef<(number | null)[] | null>(null);
  /** Wirkung der Effekte ohne den EQ, der wird immer frisch dazugerechnet */
  const extra = useRef<number[] | null>(null);
  const eqMoved = useRef(0);
  const clipAt = useRef(-1e9);
  /** seit wann hinter dem DSP mitgemessen wird; die Mittelung braucht einen Anlauf */
  const since = useRef<number | null>(null);
  const slow = useRef<{ power: number[]; seconds: number } | null>(null);
  const peak = useRef({ db: -99, at: 0 });

  const phone =
    settings.phone === "eigener"
      ? customHeadphone(settings.customDbPerVolt, settings.customOhm)
      : settings.phone === "dt700prox"
        ? DT_700_PRO_X
        : SUPERMIX_5;
  const o = s.output;
  const applies = o.outputSelect === 1 && !o.masterMuted && o.frontOn && s.health.memEnabled;
  const eqOn = s.eq.enabled && (s.sbx.enabled || s.backend !== "stock_ca0132") && !o.directMode;

  const soft = s.softEqActive && running(s.softEq) ? s.softEq : null;
  const rate = s.pipewire.sampleRate || 48000;
  const softDb = useMemo(() => soft && BAND_HZ.map((f) => softAt(soft, f, rate)), [soft, rate]);
  const input = { softDb, levelDb: o.levelDb, gain: o.headphoneGain, phone, offsetDb: settings.offsetDb, limitDb: settings.limitDb, eqDb: eqOn ? s.eq.bandsDb : null };
  // Hinter dem DSP steckt der PCM-Regler schon im Signal.
  const pcmDb = (o.pcmVolume - 255) * 0.2;
  const ref = useRef({ input, applies, pcmDb, direct: o.directMode });
  ref.current = { input, applies, pcmDb, direct: o.directMode };
  const eqKey = `${input.eqDb?.join() ?? ""}|${softDb?.map((d) => d.toFixed(1)).join() ?? ""}`;
  useEffect(() => {
    eqMoved.current = performance.now();
  }, [eqKey]);

  useEffect(() => {
    let last = 0;
    let saved = 0;
    return onMeter((t) => {
      const now = performance.now();
      const p = 20 * Math.log10(Math.max(t.peakL, t.peakR, 1e-5));
      if (p >= peak.current.db || now - peak.current.at > 8000) peak.current = { db: t.fromAe5 ? p : -99, at: now };
      const { input, applies, pcmDb, direct } = ref.current;
      const after = direct ? null : t.dsp;
      if (after?.clip) clipAt.current = now;
      since.current = after ? (since.current ?? now) : null;
      if (now - last < 250) return;
      const dt = Math.min(1, last ? (now - last) / 1000 : 0);
      last = now;
      const loud = t.active && t.fromAe5 && t.bandsDb.length > 0 && sumDb(t.bandsDb) > QUIET_DB;
      const age = now - (since.current ?? now);
      const measured = loud && after !== null && age > 1700 && sumDb(after.bandsDb) > QUIET_DB - 20;
      fast.current = loud ? { bands: measured ? after.bandsDb : t.bandsDb, measured } : null;
      if (measured && age > 2200) {
        const fresh = measuredEffect(t.bandsDb, after.bandsDb, pcmDb);
        const k = 1 - Math.exp(-dt / 0.4);
        const old = effect.current;
        effect.current = fresh.map((v, i) => (v === null ? null : (old?.[i] ?? v) + (v - (old?.[i] ?? v)) * k));
        if (now - eqMoved.current > EQ_SETTLES_MS)
          extra.current = effect.current.map((v, i) => (v === null ? 0 : v - (input.eqDb ? eqAt(input.eqDb, BAND_HZ[i]) : 0) - (input.softDb?.[i] ?? 0)));
      } else {
        effect.current = null;
        extra.current = null;
      }
      if (loud) {
        const w = slow.current ?? { power: t.bandsDb.map((d) => 10 ** (d / 10)), seconds: 0 };
        const k = 1 - Math.exp(-dt / 20);
        slow.current = { power: w.power.map((v, i) => v + (10 ** (t.bandsDb[i] / 10) - v) * k), seconds: w.seconds + dt };
        if (applies && dt > 0) {
          const total = analyse(measured ? { ...input, bandsDb: after.bandsDb, levelDb: input.levelDb - pcmDb, eqMeasured: true } : { ...input, bandsDb: t.bandsDb }).total;
          setDose((old) => {
            const key = day(new Date());
            const e = old[key] ?? { h80: 0, h: 0 };
            const next = { ...old, [key]: { h80: e.h80 + hoursAt80(total, dt / 3600), h: e.h + dt / 3600 } };
            if (now - saved > 10000) {
              saved = now;
              save("ae5.dosis", lastWeek(next));
            }
            return next;
          });
        }
      }
      bump();
    });
  }, []);

  const [now, steady] = useMemo(() => {
    const w = slow.current;
    const calm = w && w.seconds > 3 ? w.power.map((p) => 10 * Math.log10(p + 1e-20)) : TYPICAL_MUSIC_DB;
    const x = extra.current;
    const f = fast.current;
    return [
      analyse(f?.measured ? { ...input, bandsDb: f.bands, levelDb: input.levelDb - pcmDb, eqMeasured: true } : { ...input, bandsDb: f?.bands ?? TYPICAL_MUSIC_DB }),
      analyse({ ...input, bandsDb: x ? calm.map((d, i) => d + x[i]) : calm }),
    ];
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tick, eqKey, input.levelDb, pcmDb, input.gain, phone.id, phone.ohm, phone.dbPerVolt, input.offsetDb, input.limitDb]);

  const tone = useMemo(() => phoneTone(phone), [phone]);
  const week = Object.values(lastWeek(dose));
  return {
    settings,
    set: (p) =>
      setSettings((old) => {
        const next = { ...old, ...p };
        save("ae5.gehoer", next);
        return next;
      }),
    phone,
    applies,
    playing: fast.current !== null,
    now,
    steady,
    settled: (slow.current?.seconds ?? 0) > 8,
    weekH80: week.reduce((a, d) => a + d.h80, 0),
    weekHours: week.reduce((a, d) => a + d.h, 0),
    resetWeek: () => {
      setDose({});
      save("ae5.dosis", {});
    },
    peakDb: peak.current.db,
    measured: fast.current?.measured ?? false,
    clipped: performance.now() - clipAt.current < 4000,
    effect: effect.current,
    bands: input.eqDb,
    tone,
  };
}
