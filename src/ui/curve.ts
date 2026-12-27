import { hzAt, xOf } from "../lib/axis";
import { BAND_HZ } from "../lib/measurements";

/** Zeichenflaeche des EQ: 1000 x 500, die Regler teilen sie in gleich breite Spalten. */
export const W = 1000;
export const H = 500;

export const yOf = (db: number, range: number) => H / 2 - (db / range) * (H / 2);

export function points(values: readonly number[], range: number): [number, number][] {
  const p = values.map((g, i): [number, number] => [((i + 0.5) * W) / values.length, yOf(g, range)]);
  return [[0, p[0][1]], ...p, [W, p[p.length - 1][1]]];
}

/** Weiche Kurve durch alle Punkte (Catmull-Rom als Bezier) */
export function smooth(p: [number, number][], start = "M"): string {
  const f = (n: number) => n.toFixed(1);
  let d = `${start}${f(p[0][0])} ${f(p[0][1])}`;
  for (let i = 0; i < p.length - 1; i++) {
    const a = p[i - 1] ?? p[i];
    const b = p[i];
    const c = p[i + 1];
    const e = p[i + 2] ?? c;
    d += ` C${f(b[0] + (c[0] - a[0]) / 6)} ${f(b[1] + (c[1] - a[1]) / 6)} ${f(c[0] - (e[0] - b[0]) / 6)} ${f(c[1] - (e[1] - b[1]) / 6)} ${f(c[0])} ${f(c[1])}`;
  }
  return d;
}

/** Weiche Kurve, die zwischen zwei Punkten nie darueber hinausschwingt (monoton nach Fritsch-Carlson) */
export function calm(p: [number, number][], start = "M"): string {
  const f = (n: number) => n.toFixed(1);
  const slope = p.slice(1).map(([x, y], i) => (y - p[i][1]) / (x - p[i][0]));
  const m = p.map((_, i) => {
    const a = slope[i - 1];
    const b = slope[i];
    if (a === undefined || b === undefined) return a ?? b;
    return a * b <= 0 ? 0 : (2 * a * b) / (a + b);
  });
  let d = `${start}${f(p[0][0])} ${f(p[0][1])}`;
  for (let i = 0; i < p.length - 1; i++) {
    const [x, y] = p[i];
    const [u, v] = p[i + 1];
    const h = (u - x) / 3;
    d += ` C${f(x + h)} ${f(y + m[i] * h)} ${f(u - h)} ${f(v - m[i + 1] * h)} ${f(u)} ${f(v)}`;
  }
  return d;
}

const BAND_X = BAND_HZ.map((hz) => xOf(hz) * W);

/** Gemessene Wirkung je Band; Luecken, wo zu wenig Ton da ist */
export function effectPath(values: readonly (number | null)[], range: number): string {
  let d = "";
  let pen = false;
  values.forEach((v, i) => {
    const near = [values[i - 1], v, values[i + 1]].filter((n): n is number => typeof n === "number");
    if (v === null) {
      pen = false;
      return;
    }
    const y = Math.max(-20, Math.min(H + 20, yOf(near.reduce((a, b) => a + b, 0) / near.length, range)));
    d += `${pen ? "L" : "M"}${BAND_X[i].toFixed(1)} ${y.toFixed(1)}`;
    pen = true;
  });
  return d;
}

const N = 320;
const XS = Array.from({ length: N + 1 }, (_, i) => i / N);
export const CURVE_HZ = XS.map(hzAt);
/** Ausgerechneter Verlauf, ein Wert je Stelle aus CURVE_HZ */
export const path = (dbs: number[], range: number) =>
  dbs.map((d, i) => `${i ? "L" : "M"}${(XS[i] * W).toFixed(1)} ${Math.max(-20, Math.min(H + 20, yOf(d, range))).toFixed(1)}`).join("");
