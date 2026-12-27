// Feiner EQ: Rechnen, Einlesen und Ausgeben. PipeWire rechnet dieselben Filter, siehe soft_eq.rs.

export type FilterKind = "peak" | "lowShelf" | "highShelf" | "lowCut" | "highCut" | "notch";

export interface SoftFilter {
  kind: FilterKind;
  hz: number;
  db: number;
  q: number;
  on: boolean;
}

export interface SoftEq {
  on: boolean;
  preamp: number;
  filters: SoftFilter[];
  /** 0 = aus, 1 … 3 */
  crossfeed: number;
}

export const MAX_FILTERS = 20;
export const NO_EQ: SoftEq = { on: false, preamp: 0, filters: [], crossfeed: 0 };

export const KINDS: { value: FilterKind; text: string }[] = [
  { value: "peak", text: "Glocke" },
  { value: "lowShelf", text: "Tiefen" },
  { value: "highShelf", text: "Höhen" },
  { value: "lowCut", text: "Tiefen weg" },
  { value: "highCut", text: "Höhen weg" },
  { value: "notch", text: "Kerbe" },
];

/** Hat dieser Filter eine Anhebung? Schnitte und Kerben kennen nur Frequenz und Güte. */
export const hasGain = (k: FilterKind) => k === "peak" || k === "lowShelf" || k === "highShelf";

const flat = (e: SoftEq) => JSON.stringify([e.on, e.preamp, e.crossfeed, e.filters.map((f) => [f.kind, f.hz, f.db, f.q, f.on])]);
/** Klingt beides gleich? Zwei ausgeschaltete gelten als gleich. */
export const sameEq = (a: SoftEq, b: SoftEq) => (!a.on && !b.on) || flat(a) === flat(b);

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
export const tidy = (f: SoftFilter): SoftFilter => ({
  ...f,
  hz: Number(clamp(f.hz, 20, 20000).toPrecision(4)),
  db: Number(clamp(f.db, -24, 18).toFixed(1)),
  q: Number(clamp(f.q, 0.1, 20).toFixed(2)),
});

/** Wirkung eines Filters in dB, Formeln aus dem "Audio EQ Cookbook" */
export function response(f: SoftFilter, hz: number, rate: number): number {
  const A = 10 ** (f.db / 40);
  const w = (2 * Math.PI * Math.min(f.hz, rate * 0.49)) / rate;
  const c = Math.cos(w);
  const al = Math.sin(w) / (2 * f.q);
  let b: number[];
  let a: number[];
  switch (f.kind) {
    case "peak":
      b = [1 + al * A, -2 * c, 1 - al * A];
      a = [1 + al / A, -2 * c, 1 - al / A];
      break;
    case "notch":
      b = [1, -2 * c, 1];
      a = [1 + al, -2 * c, 1 - al];
      break;
    case "lowCut":
      b = [(1 + c) / 2, -(1 + c), (1 + c) / 2];
      a = [1 + al, -2 * c, 1 - al];
      break;
    case "highCut":
      b = [(1 - c) / 2, 1 - c, (1 - c) / 2];
      a = [1 + al, -2 * c, 1 - al];
      break;
    default: {
      const s = f.kind === "lowShelf" ? 1 : -1;
      const r = 2 * Math.sqrt(A) * al;
      b = [A * (A + 1 - s * (A - 1) * c + r), s * 2 * A * (A - 1 - s * (A + 1) * c), A * (A + 1 - s * (A - 1) * c - r)];
      a = [A + 1 + s * (A - 1) * c + r, -s * 2 * (A - 1 + s * (A + 1) * c), A + 1 + s * (A - 1) * c - r];
    }
  }
  const v = (2 * Math.PI * Math.min(hz, rate / 2)) / rate;
  const power = ([x, y, z]: number[]) => {
    const re = x + y * Math.cos(v) + z * Math.cos(2 * v);
    const im = y * Math.sin(v) + z * Math.sin(2 * v);
    return re * re + im * im;
  };
  return 10 * Math.log10(Math.max(power(b), 1e-12) / Math.max(power(a), 1e-12));
}

/** Alle Filter zusammen, ohne Vorverstaerkung */
export const shape = (eq: SoftEq, hz: number, rate: number) =>
  eq.on ? eq.filters.reduce((s, f) => s + (f.on ? response(f, hz, rate) : 0), 0) : 0;

/** Das kommt wirklich heraus */
export const softAt = (eq: SoftEq, hz: number, rate: number) => (eq.on ? eq.preamp + shape(eq, hz, rate) : 0);

/** So weit muss es vorher leiser werden, damit die hoechste Anhebung nicht uebersteuert */
export function safePreamp(eq: SoftEq, rate: number): number {
  let top = 0;
  for (let i = 0; i <= 200; i++) top = Math.max(top, shape({ ...eq, on: true }, 20 * 1000 ** (i / 200), rate));
  return -Math.ceil(top * 10) / 10 || 0;
}

const CODES: Record<string, FilterKind> = {
  PK: "peak", PEQ: "peak", MODAL: "peak",
  LS: "lowShelf", LSC: "lowShelf", LSQ: "lowShelf",
  HS: "highShelf", HSC: "highShelf", HSQ: "highShelf",
  HP: "lowCut", HPQ: "lowCut",
  LP: "highCut", LPQ: "highCut",
  NO: "notch",
};
const number = (line: string, key: string) => {
  const m = line.match(new RegExp(`\\b${key}\\s*:?\\s*([-+−]?\\d+(?:[.,]\\d+)?)`, "i"));
  return m ? Number(m[1].replace("−", "-").replace(",", ".")) : null;
};

/** Liest das Format von Equalizer APO, in dem auch AutoEq seine Kopfhoerer-Kurven ausgibt. */
export function parseEq(text: string): { eq: SoftEq; skipped: number } {
  const eq: SoftEq = { ...NO_EQ, on: true, filters: [] };
  let skipped = 0;
  for (const line of text.split(/\r?\n/)) {
    const pre = line.match(/^\s*preamp\s*:/i) && number(line, "preamp");
    if (typeof pre === "number") {
      eq.preamp = clamp(pre, -30, 12);
      continue;
    }
    const m = line.match(/^\s*filter\s*\d*\s*:\s*(on|off)\s+([a-z]+)/i);
    if (!m) continue;
    const kind = CODES[m[2].toUpperCase()];
    const hz = number(line, "fc");
    if (!kind || !hz || eq.filters.length >= MAX_FILTERS) {
      skipped++;
      continue;
    }
    eq.filters.push(tidy({ kind, hz, db: number(line, "gain") ?? 0, q: number(line, "q") ?? 0.71, on: m[1].toLowerCase() === "on" }));
  }
  return { eq, skipped };
}

const CODE_OF: Record<FilterKind, string> = { peak: "PK", lowShelf: "LSC", highShelf: "HSC", lowCut: "HPQ", highCut: "LPQ", notch: "NO" };
export const formatEq = (eq: SoftEq) =>
  [
    `Preamp: ${eq.preamp.toFixed(1)} dB`,
    ...eq.filters.map(
      (f, i) => `Filter ${i + 1}: ${f.on ? "ON" : "OFF"} ${CODE_OF[f.kind]} Fc ${f.hz} Hz${hasGain(f.kind) ? ` Gain ${f.db.toFixed(1)} dB` : ""} Q ${f.q.toFixed(2)}`
    ),
  ].join("\n");
