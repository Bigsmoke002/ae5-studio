import { describe, expect, test } from "bun:test";
import {
  analyse, customHeadphone, DT_700_PRO_X, eqAt, hoursAt80, limitLine, measuredEffect, phoneTone, SLIDER_OF_BAND, sumDb,
  SUPERMIX_5, TYPICAL_MUSIC_DB, verdict, weekShare, type LoudnessInput,
} from "./loudness";
import { A_WEIGHT_DB, BAND_COUNT, BAND_HZ, DIFFUSE_FIELD_DB, DT700PROX_DB, SUPERMIX5_DB } from "./measurements";

const flat = new Array(10).fill(0);
const tone = (hz: number) => {
  const at = BAND_HZ.reduce((best, f, i) => (Math.abs(Math.log(f / hz)) < Math.abs(Math.log(BAND_HZ[best] / hz)) ? i : best), 0);
  return BAND_HZ.map((_, i) => (i === at ? 0 : -200));
};
const base: LoudnessInput = {
  bandsDb: TYPICAL_MUSIC_DB, eqDb: flat, levelDb: -30, gain: 0, phone: SUPERMIX_5, offsetDb: 0, limitDb: 80,
};

test("Feiner EQ zaehlt mit, aber nur wenn er nicht schon gemessen ist", () => {
  const soft = BAND_HZ.map(() => -6);
  const plain = analyse(base).total;
  expect(analyse({ ...base, softDb: soft }).total).toBeCloseTo(plain - 6, 5);
  expect(analyse({ ...base, softDb: soft, eqMeasured: true }).total).toBeCloseTo(plain, 5);
});

describe("Messdaten", () => {
  test("alle Tabellen sind vollstaendig und normiert", () => {
    for (const t of [BAND_HZ, SUPERMIX5_DB, DT700PROX_DB, DIFFUSE_FIELD_DB, A_WEIGHT_DB]) expect(t.length).toBe(BAND_COUNT);
    const at = (t: readonly number[], hz: number) => t[tone(hz).indexOf(0)];
    expect(Math.abs(at(SUPERMIX5_DB, 1000))).toBeLessThan(0.5);
    expect(Math.abs(at(DT700PROX_DB, 500))).toBeLessThan(0.5);
    expect(Math.abs(at(A_WEIGHT_DB, 1000))).toBeLessThan(0.3);
    expect(at(A_WEIGHT_DB, 100)).toBeCloseTo(-19.1, 0);
  });
  test("jeder Regler bekommt Baender", () => {
    for (let i = 0; i < 10; i++) expect(SLIDER_OF_BAND.filter((s) => s === i).length).toBeGreaterThan(3);
  });
});

describe("Pegel", () => {
  test("SuperMix 5: 1 kHz mit Vollausschlag, Niedrig, 0 dB = 120 dB/V + 6,5 dB", () => {
    const l = analyse({ ...base, bandsDb: tone(1000), levelDb: 0 });
    expect(l.total).toBeGreaterThan(125.5);
    expect(l.total).toBeLessThan(127.5);
    // 2,11 V an 19 Ohm
    expect(l.milliwatt).toBeCloseTo(234, 0);
  });
  test("DT 700 PRO X: 1 mW bei 500 Hz sind 100 dB am Ohr", () => {
    const volt = Math.sqrt(0.001 * 48);
    const l = analyse({ ...base, phone: DT_700_PRO_X, bandsDb: tone(500), levelDb: 20 * Math.log10(volt / 2.11) });
    const b = tone(500).indexOf(0);
    expect(l.milliwatt).toBeCloseTo(1, 2);
    expect(l.total + DIFFUSE_FIELD_DB[b] - A_WEIGHT_DB[b]).toBeCloseTo(100, 0);
  });
  test("Regler, Verstaerkung, EQ und Abgleich wirken in dB", () => {
    const t = analyse(base).total;
    expect(analyse({ ...base, levelDb: -20 }).total).toBeCloseTo(t + 10, 6);
    expect(analyse({ ...base, gain: 2 }).total).toBeCloseTo(t + 8, 1);
    expect(analyse({ ...base, eqDb: new Array(10).fill(-6) }).total).toBeCloseTo(t - 6, 6);
    expect(analyse({ ...base, offsetDb: 3 }).total).toBeCloseTo(t + 3, 6);
    expect(analyse({ ...base, eqDb: null }).total).toBeCloseTo(t, 6);
  });
  test("neutraler Kopfhoerer hebt das Diffusfeld genau auf", () => {
    const l = analyse({ ...base, phone: customHeadphone(110, 32), bandsDb: tone(4000), levelDb: 0 });
    expect(l.total).toBeCloseTo(110 + 20 * Math.log10(2.11) + A_WEIGHT_DB[tone(4000).indexOf(0)], 5);
  });
  test("typische Musik liegt zusammen bei -12 dB und ist bei -30 dB im SuperMix 5 plausibel laut", () => {
    expect(sumDb(TYPICAL_MUSIC_DB)).toBeCloseTo(-12, 6);
    const l = analyse(base);
    expect(l.total).toBeGreaterThan(74);
    expect(l.total).toBeLessThan(86);
    expect(analyse({ ...base, phone: DT_700_PRO_X }).total).toBeLessThan(l.total);
  });
});

describe("Grenze", () => {
  test("genau an der Grenze: 40 Stunden, 3 dB mehr halbieren sie", () => {
    const h = analyse(base).headroom;
    const at = analyse({ ...base, levelDb: base.levelDb + h });
    expect(at.total).toBeCloseTo(80, 6);
    expect(at.weeklyHours).toBeCloseTo(40, 4);
    expect(analyse({ ...base, levelDb: base.levelDb + h + 3 }).weeklyHours).toBeCloseTo(20, 4);
  });
  test("darunter: ein Band bis zur Linie angehoben trifft die Grenze", () => {
    const p = [1, 2, 3, 4, 5, 4, 3, 2, 1, 0.5];
    const line = limitLine(p, flat, 40);
    line.forEach((db, k) => {
      expect(db).toBeGreaterThan(0);
      const sum = p.reduce((a, v, j) => a + (j === k ? v * 10 ** (db / 10) : v), 0);
      expect(sum).toBeCloseTo(40, 6);
    });
  });
  test("darueber: alle Baender auf die Linie gesenkt treffen die Grenze, leise bleiben unberuehrt", () => {
    const p = [0.1, 0.1, 2, 9, 30, 20, 8, 1, 0.2, 0.1];
    const eq = [0, 1, 2, 3, 4, 5, 4, 3, 2, 1];
    const line = limitLine(p, eq, 30);
    const sum = p.reduce((a, v, k) => a + v * 10 ** ((line[k] - eq[k]) / 10), 0);
    expect(sum).toBeCloseTo(30, 5);
    line.forEach((db, k) => expect(db).toBeLessThanOrEqual(eq[k] + 1e-9));
    expect(line[0]).toBeCloseTo(eq[0], 9);
    expect(line[4]).toBeLessThan(eq[4] - 1);
  });
  test("Wochenmenge: 40 h bei 80 dB(A) = 100 %, bei 90 dB(A) zehnmal so schnell", () => {
    expect(weekShare(hoursAt80(80, 40), 80)).toBeCloseTo(1, 9);
    expect(weekShare(hoursAt80(90, 4), 80)).toBeCloseTo(1, 9);
    expect(weekShare(hoursAt80(85, 40), 85)).toBeCloseTo(1, 9);
    expect([verdict(70, 80), verdict(78, 80), verdict(81, 80)]).toEqual(["ok", "viel", "zuviel"]);
  });
});

test("EQ zwischen den Reglern", () => {
  const eq = [0, 0, 0, 0, 0, 6, 0, 0, 0, 0];
  expect(eqAt(eq, 1000)).toBeCloseTo(6);
  expect(eqAt(eq, 1000 * Math.SQRT2)).toBeCloseTo(3);
  expect(eqAt([5, 0, 0, 0, 0, 0, 0, 0, 0, -3], 20)).toBe(5);
  expect(eqAt([5, 0, 0, 0, 0, 0, 0, 0, 0, -3], 20000)).toBe(-3);
});

describe("Messung hinter dem DSP", () => {
  const eq = [4, 3, 2, 0, -1, -2, -1, 0, 1, 1];
  const after = TYPICAL_MUSIC_DB.map((d, i) => d + eqAt(eq, BAND_HZ[i]));

  test("gemessener und gerechneter EQ ergeben denselben Pegel", () => {
    const a = analyse({ ...base, eqDb: eq });
    const b = analyse({ ...base, eqDb: eq, bandsDb: after, eqMeasured: true });
    expect(b.total).toBeCloseTo(a.total, 6);
    b.line.forEach((v, i) => expect(v).toBeCloseTo(a.line[i], 6));
  });
  test("X-Bass macht es lauter, sobald er gemessen wird", () => {
    const bass = after.map((d, i) => d + (BAND_HZ[i] < 180 ? 15 : 0));
    expect(analyse({ ...base, eqDb: eq, bandsDb: bass, eqMeasured: true }).total).toBeGreaterThan(analyse({ ...base, eqDb: eq }).total + 1);
  });
  test("Wirkung ist danach minus davor, ohne PCM-Regler und ohne stille Baender", () => {
    const quiet = TYPICAL_MUSIC_DB.map((d, i) => (i === 63 ? -110 : d));
    const e = measuredEffect(quiet, after.map((d) => d - 10), -10);
    expect(e[63]).toBeNull();
    for (let i = 0; i < 63; i++) expect(e[i]!).toBeCloseTo(eqAt(eq, BAND_HZ[i]), 6);
  });
  test("Deckel und Linie sagen dasselbe", () => {
    const a = analyse({ ...base, eqDb: eq, levelDb: -10 });
    a.caps.forEach((c, k) => expect(a.octaves[k] - c).toBeCloseTo(eq[k] - a.line[k], 6));
    expect(sumDb(a.caps)).toBeCloseTo(80, 1);
  });
  test("Abstimmung der Kopfhoerer ist auf die Mitten bezogen", () => {
    for (const p of [SUPERMIX_5, DT_700_PRO_X]) {
      const t = phoneTone(p);
      expect(t[4] + t[5]).toBeCloseTo(0, 6);
      expect(t.every((v) => Math.abs(v) < 25)).toBe(true);
    }
    expect(phoneTone(customHeadphone(110, 32)).every((v) => Math.abs(v) < 1e-9)).toBe(true);
  });
});
