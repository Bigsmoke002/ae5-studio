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
  /** Die App zeigt 30 Regler statt der zehn aus der Karte. */
  thirds: boolean;
  bandsOn: boolean;
  /** Stellung der 30 Regler in dB, leer = noch nie benutzt */
  bands: number[];
  /** Die Filter dazu, aus den Reglern ausgerechnet */
  bandFilters: SoftFilter[];
}

export const MAX_FILTERS = 20;
export const NO_EQ: SoftEq = { on: false, preamp: 0, filters: [], crossfeed: 0, thirds: false, bandsOn: false, bands: [], bandFilters: [] };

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

/** Rechnet PipeWire gerade irgendetwas davon? */
export const running = (e: SoftEq) => e.on || e.bandsOn;
const flat = (e: SoftEq) =>
  JSON.stringify([running(e) && e.preamp, e.on && [e.crossfeed, e.filters.map((f) => [f.kind, f.hz, f.db, f.q, f.on])], e.bandsOn && e.bands]);
/** Klingt beides gleich? Was ausgeschaltet ist, zaehlt nicht. */
export const sameEq = (a: SoftEq, b: SoftEq) => flat(a) === flat(b);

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
  // Im Tiefbass sind beide Werte winzig, darum erst teilen und dann begrenzen.
  return 10 * Math.log10(Math.max(power(b) / power(a), 1e-12));
}

const sum = (filters: SoftFilter[], hz: number, rate: number) => filters.reduce((s, f) => s + (f.on ? response(f, hz, rate) : 0), 0);

/** Alle Filter zusammen, ohne Vorverstaerkung */
export const shape = (eq: SoftEq, hz: number, rate: number) => (eq.on ? sum(eq.filters, hz, rate) : 0) + (eq.bandsOn ? sum(eq.bandFilters, hz, rate) : 0);

/** Das kommt wirklich heraus */
export const softAt = (eq: SoftEq, hz: number, rate: number) => (running(eq) ? eq.preamp + shape(eq, hz, rate) : 0);

/** Nur die 30 Regler, auch wenn sie gerade aus sind */
export const thirdsAt = (eq: SoftEq, hz: number, rate: number) => sum(eq.bandFilters, hz, rate);

// Dreissig Regler: drei je Oktave. Sie sitzen genau in der Mitte ihrer Spalte auf der Achse.
export const THIRD_HZ: readonly number[] = Array.from({ length: 30 }, (_, i) => 1000 * 2 ** ((i - 16) / 3));
export const THIRD_LABELS = [
  "25", "31", "40", "50", "63", "80", "100", "125", "160", "200", "250", "315", "400", "500", "630",
  "800", "1k", "1,25k", "1,6k", "2k", "2,5k", "3,15k", "4k", "5k", "6,3k", "8k", "10k", "12,5k", "16k", "20k",
];
export const THIRD_MAX = 15;
export const THIRD_MIN = -24;
/** So breit, dass die Kurve zwischen zwei gleich hohen Reglern nicht durchhaengt */
const THIRD_Q = 3;

/** Nahe der halben Abtastrate werden Filter schmaler. Das gleicht die Guete hier aus. */
const thirdFilter = (i: number, db: number, rate: number): SoftFilter => {
  const w = (2 * Math.PI * THIRD_HZ[i]) / rate;
  return { kind: "peak", hz: THIRD_HZ[i], db, q: Math.max(0.3, 1 / (2 * Math.sinh((Math.asinh(1 / (2 * THIRD_Q)) * w) / Math.sin(w)))), on: true };
};

function inverse(m: number[][]): number[][] {
  const n = m.length;
  const a = m.map((r, i) => [...r, ...r.map((_, j) => (i === j ? 1 : 0))]);
  for (let c = 0; c < n; c++) {
    let p = c;
    for (let r = c + 1; r < n; r++) if (Math.abs(a[r][c]) > Math.abs(a[p][c])) p = r;
    [a[c], a[p]] = [a[p], a[c]];
    const d = a[c][c];
    a[c] = a[c].map((v) => v / d);
    for (let r = 0; r < n; r++) {
      const k = a[r][c];
      if (r !== c && k) a[r] = a[r].map((v, j) => v - k * a[c][j]);
    }
  }
  return a.map((r) => r.slice(n));
}

/** Je Abtastrate einmal: wie muessen die Filter zusammenspielen, damit an einem Regler 1 dB mehr herauskommt? */
const solved = new Map<number, number[][]>();
const TRY_DB = 6;

/**
 * Benachbarte Filter ueberlappen sich. Stellt man sie einfach auf die Werte der Regler, kommt mehr
 * heraus als eingestellt. Darum werden sie so ausgerechnet, dass die Kurve genau durch jeden Regler geht.
 */
export function thirdFilters(bands: readonly number[], rate: number): SoftFilter[] {
  let back = solved.get(rate);
  if (!back) solved.set(rate, (back = inverse(THIRD_HZ.map((hz) => THIRD_HZ.map((_, j) => response(thirdFilter(j, TRY_DB, rate), hz, rate) / TRY_DB)))));
  let db = [...bands];
  for (let n = 0; n < 4; n++) {
    const now = db.map((d, j) => thirdFilter(j, d, rate));
    const miss = THIRD_HZ.map((hz, i) => bands[i] - sum(now, hz, rate));
    if (Math.max(...miss.map(Math.abs)) < 0.02) break;
    db = db.map((d, i) => clamp(d + back.at(i)!.reduce((s, b, j) => s + b * miss[j], 0), -30, 20));
  }
  return db.map((d, j) => {
    const f = thirdFilter(j, Math.round(d * 100) / 100 || 0, rate);
    return { ...f, hz: Math.round(f.hz * 100) / 100, q: Math.round(f.q * 1000) / 1000 };
  });
}

/** Auf halbe Dezibel und in den erlaubten Bereich */
export const thirdStep = (db: number) => clamp(Math.round(db * 2) / 2, THIRD_MIN, THIRD_MAX) || 0;

/** So weit muss es vorher leiser werden, damit die hoechste Anhebung nicht uebersteuert */
export function safePreamp(eq: SoftEq, rate: number): number {
  let top = 0;
  const all = running(eq) ? eq : { ...eq, on: true };
  for (let i = 0; i <= 200; i++) top = Math.max(top, shape(all, 20 * 1000 ** (i / 200), rate));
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

/** "GraphicEQ: 25 -1.2; 31.5 0; …" von AutoEq oder Equalizer APO, auf die 30 Regler umgerechnet */
export function parseGraphic(text: string): number[] | null {
  const m = text.match(/^\s*GraphicEQ\s*:\s*(.+)$/im);
  if (!m) return null;
  const p = m[1]
    .split(";")
    .map((t) => t.trim().split(/\s+/).map(Number))
    .filter((v) => v.length === 2 && v[0] > 0 && v.every(Number.isFinite))
    .sort((a, b) => a[0] - b[0]);
  if (p.length < 2) return null;
  return THIRD_HZ.map((hz) => {
    const i = p.findIndex(([f]) => f > hz);
    if (i < 1) return thirdStep(p[i ? p.length - 1 : 0][1]);
    const [f0, a] = p[i - 1];
    const [f1, b] = p[i];
    return thirdStep(a + ((b - a) * Math.log(hz / f0)) / Math.log(f1 / f0));
  });
}
export const formatGraphic = (bands: readonly number[]) => `GraphicEQ: ${bands.map((db, i) => `${Math.round(THIRD_HZ[i])} ${db.toFixed(1)}`).join("; ")}`;
