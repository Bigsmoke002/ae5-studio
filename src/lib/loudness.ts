// Schaetzt, wie laut die AE-5 im Kopfhoerer wird, und ab wann es zu viel ist.
// Herleitung, Quellen und Fehlergrenzen: docs/lautheit.md

import {
  A_WEIGHT_DB,
  BAND_COUNT,
  BAND_HZ,
  DIFFUSE_FIELD_DB,
  DT700PROX_DB,
  SUPERMIX5_DB,
} from "./measurements";

export const EQ_BANDS = 10;

export interface Headphone {
  id: string;
  name: string;
  ohm: number;
  /** Schalldruck bei 1 V, an der Frequenz, auf die responseDb bezogen ist */
  dbPerVolt: number;
  /** Pegel am Trommelfell je Band */
  responseDb: readonly number[];
  /** Belastbarkeit laut Hersteller, falls bekannt */
  maxContinuousMw?: number;
}

export const SUPERMIX_5: Headphone = {
  id: "supermix5",
  name: "SuperMix 5",
  ohm: 19,
  dbPerVolt: 120,
  responseDb: SUPERMIX5_DB,
};

export const DT_700_PRO_X: Headphone = {
  id: "dt700prox",
  name: "DT 700 PRO X",
  ohm: 48,
  // 100 dB bei 1 mW an 48 Ohm: 100 + 10 * log10(1000 / 48)
  dbPerVolt: 113.2,
  responseDb: DT700PROX_DB,
  maxContinuousMw: 30,
};

/** Anderer Kopfhoerer: ohne Messung gilt er als neutral abgestimmt. */
export function customHeadphone(dbPerVolt: number, ohm: number): Headphone {
  return { id: "eigener", name: "Anderer", ohm, dbPerVolt, responseDb: DIFFUSE_FIELD_DB };
}

/** Vollausschlag am Kopfhoererausgang in Volt, je Verstaerkungsstufe */
export const FULL_SCALE_VOLT = [2.11, 3.16, 5.3] as const;

const WEEK_HOURS = 40;
const toPower = (db: number) => 10 ** (db / 10);
const toDb = (p: number) => 10 * Math.log10(Math.max(p, 1e-30));
export const sumDb = (dbs: readonly number[]) => toDb(dbs.reduce((s, d) => s + toPower(d), 0));

/** Welcher EQ-Regler ist fuer dieses Band zustaendig? */
export const SLIDER_OF_BAND: readonly number[] = BAND_HZ.map((f) =>
  Math.max(0, Math.min(EQ_BANDS - 1, Math.round(Math.log2(f / 1000) + 5)))
);

/** EQ-Kurve an einer beliebigen Frequenz, zwischen den Reglern geradlinig. */
export function eqAt(eqDb: readonly number[], hz: number): number {
  const x = Math.max(0, Math.min(EQ_BANDS - 1, Math.log2(hz / 1000) + 5));
  const i = Math.min(EQ_BANDS - 2, Math.floor(x));
  return eqDb[i] + (eqDb[i + 1] - eqDb[i]) * (x - i);
}

// Mittleres Spektrum lauter Popmusik. Vollausschlag = 0 dB, zusammen -12 dB.
const MUSIC_POINTS: [number, number][] = [
  [25, -14], [31, -8], [62, 0], [125, -1], [250, -3], [500, -5],
  [1000, -8], [2000, -11], [4000, -14.5], [8000, -19], [16000, -28], [20000, -34],
];
export const TYPICAL_MUSIC_DB: readonly number[] = (() => {
  const raw = BAND_HZ.map((f) => {
    let i = 0;
    while (i < MUSIC_POINTS.length - 2 && f > MUSIC_POINTS[i + 1][0]) i++;
    const [f0, d0] = MUSIC_POINTS[i];
    const [f1, d1] = MUSIC_POINTS[i + 1];
    const t = Math.max(0, Math.min(1, Math.log(f / f0) / Math.log(f1 / f0)));
    return d0 + (d1 - d0) * t;
  });
  const shift = -12 - sumDb(raw);
  return raw.map((d) => d + shift);
})();

export interface LoudnessInput {
  /** Leistung je Band in dBFS, vor den Reglern der Karte */
  bandsDb: readonly number[];
  /** null, wenn der EQ gerade nicht wirkt */
  eqDb: readonly number[] | null;
  /** bandsDb ist hinter dem DSP gemessen, der EQ steckt also schon darin */
  eqMeasured?: boolean;
  /** feiner EQ je Band in dB, ebenfalls hinter dem Messpunkt vor der Karte */
  softDb?: readonly number[] | null;
  /** Master + PCM + Front in dB */
  levelDb: number;
  gain: number;
  phone: Headphone;
  /** eigener Abgleich */
  offsetDb: number;
  /** so laut darf es 40 Stunden pro Woche sein, in dB(A) */
  limitDb: number;
}

export interface Loudness {
  /** wie laut es sich anhoert, umgerechnet auf ein Schallfeld, in dB(A) */
  total: number;
  /** Anteil jedes EQ-Reglers in dB(A) */
  octaves: number[];
  /** so laut duerfte jeder Bereich hoechstens sein, in dB(A) */
  caps: number[];
  /** Regler mit dem groessten Anteil */
  loudest: number;
  /** so viel fehlt bis zur Grenze, negativ = schon darueber */
  headroom: number;
  /** Grenze je Regler auf der Skala des EQ */
  line: number[];
  /** Stunden pro Woche bei diesem Pegel */
  weeklyHours: number;
  /** elektrische Leistung je Ohr */
  milliwatt: number;
}

export function analyse(i: LoudnessInput): Loudness {
  const volts = FULL_SCALE_VOLT[i.gain] ?? FULL_SCALE_VOLT[2];
  const base = 20 * Math.log10(volts) + i.levelDb + i.offsetDb;
  const power = new Array<number>(EQ_BANDS).fill(0);
  let electric = 0;
  for (let b = 0; b < BAND_COUNT; b++) {
    const signal = i.bandsDb[b] + (i.eqMeasured ? 0 : (i.eqDb ? eqAt(i.eqDb, BAND_HZ[b]) : 0) + (i.softDb?.[b] ?? 0));
    electric += toPower(signal);
    const ear = signal + base + i.phone.dbPerVolt + i.phone.responseDb[b];
    // Grenzwerte gelten fuer ein Schallfeld, nicht fuer das Trommelfell.
    power[SLIDER_OF_BAND[b]] += toPower(ear - DIFFUSE_FIELD_DB[b] + A_WEIGHT_DB[b]);
  }
  const sum = power.reduce((a, b) => a + b, 0);
  const total = toDb(sum);
  const rms = volts * 10 ** ((i.levelDb + toDb(electric)) / 20);
  const eq = i.eqDb ?? new Array(EQ_BANDS).fill(0);
  const octaves = power.map(toDb);
  const line = limitLine(power, eq, toPower(i.limitDb));
  return {
    total,
    octaves,
    caps: octaves.map((o, k) => o + line[k] - eq[k]),
    loudest: power.indexOf(Math.max(...power)),
    headroom: i.limitDb - total,
    line,
    weeklyHours: WEEK_HOURS * 2 ** ((i.limitDb - total) / 3),
    milliwatt: ((rms * rms) / i.phone.ohm) * 1000,
  };
}

/**
 * Unter der Grenze: wie weit darf jedes Band allein noch hoch, bis es zu laut wird?
 * Darueber: gemeinsamer Deckel fuer alle Baender, so dass die Summe genau die Grenze trifft.
 * Was ueber dem Deckel liegt, ist das, was man senken muss.
 */
export function limitLine(power: number[], eqDb: readonly number[], limit: number): number[] {
  const sum = power.reduce((a, b) => a + b, 0);
  if (sum < limit) {
    return power.map((p, k) => eqDb[k] + toDb((limit - sum + p) / Math.max(p, 1e-30)));
  }
  let lo = 0;
  let hi = Math.max(...power);
  for (let n = 0; n < 60; n++) {
    const cap = (lo + hi) / 2;
    if (power.reduce((a, p) => a + Math.min(p, cap), 0) > limit) hi = cap;
    else lo = cap;
  }
  return power.map((p, k) => eqDb[k] + toDb(Math.min(p, hi) / Math.max(p, 1e-30)));
}

/** So leise ist ein Band, dass ein Vergleich davor/danach nichts mehr sagt */
const TOO_QUIET_DB = -95;

/**
 * Was die Karte mit dem Ton macht: gemessen danach minus davor, je Band in dB, ohne den
 * PCM-Regler. null, wo zu wenig Ton da ist.
 */
export function measuredEffect(before: readonly number[], after: readonly number[], pcmDb: number): (number | null)[] {
  return before.map((b, i) => (b > TOO_QUIET_DB && after[i] > -115 ? Math.max(-30, Math.min(30, after[i] - b - pcmDb)) : null));
}

/** Wie der Kopfhoerer selbst in jedem Bereich abstimmt, gegenueber einem neutralen, in dB */
export function phoneTone(phone: Headphone): number[] {
  const sum = new Array<number>(EQ_BANDS).fill(0);
  const n = new Array<number>(EQ_BANDS).fill(0);
  phone.responseDb.forEach((r, b) => {
    sum[SLIDER_OF_BAND[b]] += r - DIFFUSE_FIELD_DB[b];
    n[SLIDER_OF_BAND[b]]++;
  });
  const tone = sum.map((v, k) => v / n[k]);
  const mid = (tone[4] + tone[5]) / 2;
  return tone.map((v) => v - mid);
}

/** Verbrauch in Stunden bei 80 dB(A). 40 davon sind die Wochenmenge der WHO. */
export const hoursAt80 = (db: number, hours: number) => hours * toPower(db - 80);

/** Anteil der Wochenmenge fuer die gewaehlte Grenze */
export const weekShare = (h80: number, limitDb: number) => h80 / WEEK_HOURS / toPower(limitDb - 80);

export type Verdict = "ok" | "viel" | "zuviel";
export function verdict(total: number, limitDb: number): Verdict {
  if (total <= limitDb - 5) return "ok";
  return total <= limitDb ? "viel" : "zuviel";
}

export function hoursText(h: number): string {
  if (h >= 100) return "den ganzen Tag";
  if (h >= 10) return `${Math.round(h)} Stunden pro Woche`;
  if (h >= 1) return `${h.toFixed(1).replace(".", ",")} Stunden pro Woche`;
  if (h >= 1 / 60) return `${Math.round(h * 60)} Minuten pro Woche`;
  return "nur Sekunden";
}
