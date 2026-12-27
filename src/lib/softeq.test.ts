import { expect, test } from "bun:test";
import { formatEq, formatGraphic, NO_EQ, parseEq, parseGraphic, response, safePreamp, sameEq, softAt, THIRD_HZ, thirdFilters, tidy, type SoftFilter } from "./softeq";

const f = (p: Partial<SoftFilter>): SoftFilter => ({ kind: "peak", hz: 1000, db: 6, q: 2, on: true, ...p });

test("Filter wirken wie in PipeWire gemessen", () => {
  // gemessen am 27.12.2026 mit 192 kHz Takt, siehe docs/feiner-eq.md
  expect(response(f({}), 1000, 192000)).toBeCloseTo(6, 2);
  expect(response(f({}), 1500, 192000)).toBeCloseTo(1.63, 1);
  expect(response(f({ kind: "lowShelf", hz: 105, db: 5, q: 0.7 }), 20, 192000)).toBeCloseTo(5, 1);
  expect(response(f({ kind: "highShelf", hz: 8000, db: -4, q: 0.7 }), 8071, 192000)).toBeCloseTo(-2.03, 1);
  expect(response(f({ kind: "lowCut", hz: 80, q: 0.71 }), 82, 192000)).toBeCloseTo(-2.77, 1);
  expect(response(f({ kind: "highCut", hz: 9000, q: 0.71 }), 10734, 192000)).toBeCloseTo(-4.81, 1);
  expect(response(f({ kind: "notch", hz: 3000, q: 5 }), 3000, 48000)).toBeLessThan(-60);
});

test("AutoEq-Datei kommt vollstaendig an und wieder heraus", () => {
  const text = `Preamp: -6.2 dB
Filter 1: ON LSC Fc 105 Hz Gain 5.5 dB Q 0.70
Filter 2: ON PK Fc 2934 Hz Gain -4,1 dB Q 1.93
Filter 3: OFF HSC Fc 10000 Hz Gain -1.8 dB Q 0.70
Filter 4: ON NO Fc 50 Hz Q 30
Filter 5: ON XYZ Fc 50 Hz`;
  const { eq, skipped } = parseEq(text);
  expect(skipped).toBe(1);
  expect(eq.preamp).toBe(-6.2);
  expect(eq.filters.map((x) => x.kind)).toEqual(["lowShelf", "peak", "highShelf", "notch"]);
  expect(eq.filters[1]).toEqual({ kind: "peak", hz: 2934, db: -4.1, q: 1.93, on: true });
  expect(eq.filters[2].on).toBe(false);
  expect(parseEq(formatEq(eq)).eq).toEqual(eq);
});

test("Unsinn ergibt keine Filter", () => {
  expect(parseEq("GraphicEQ: 20 0; 21 0.1").eq.filters).toEqual([]);
  expect(tidy(f({ hz: 1e9, db: -99, q: 0 }))).toEqual(f({ hz: 20000, db: -24, q: 0.1 }));
});

test("Reserve deckt die hoechste Anhebung", () => {
  const eq = { ...NO_EQ, on: true, filters: [f({}), f({ hz: 1100, db: 4 })] };
  const pre = safePreamp(eq, 48000);
  expect(pre).toBeLessThan(-8);
  for (let hz = 20; hz < 20000; hz *= 1.05) expect(softAt({ ...eq, preamp: pre }, hz, 48000)).toBeLessThan(0.06);
  expect(safePreamp({ ...eq, filters: [f({ db: -5 })] }, 48000)).toBe(0);
  expect(softAt({ ...eq, on: false }, 1000, 48000)).toBe(0);
});

test("30 Regler: die Kurve geht genau durch jeden, bei jedem Takt", () => {
  const shapes = [THIRD_HZ.map(() => 6), THIRD_HZ.map((_, i) => (i % 2 ? 6 : -6)), THIRD_HZ.map((_, i) => (i === 16 ? 15 : 0)), THIRD_HZ.map((_, i) => (i < 15 ? 6 : -12))];
  for (const rate of [44100, 48000, 96000, 192000])
    for (const bands of shapes) {
      const eq = { ...NO_EQ, bandsOn: true, bands, bandFilters: thirdFilters(bands, rate) };
      THIRD_HZ.forEach((hz, i) => expect(Math.abs(softAt(eq, hz, rate) - bands[i])).toBeLessThan(0.05));
      expect(eq.bandFilters.every((f) => Math.abs(f.db) <= 30 && f.q > 0.1)).toBe(true);
    }
});

test("30 Regler: dazwischen haengt nichts durch", () => {
  const eq = { ...NO_EQ, bandsOn: true, bands: Array(30).fill(6), bandFilters: thirdFilters(Array(30).fill(6), 48000) };
  for (let x = 0; x <= 29; x += 0.25) expect(Math.abs(softAt(eq, 1000 * 2 ** ((x - 16) / 3), 48000) - 6)).toBeLessThan(0.5);
  expect(safePreamp(eq, 48000)).toBeLessThan(-5.9);
});

test("GraphicEQ von AutoEq kommt auf die 30 Regler", () => {
  const b = parseGraphic("GraphicEQ: 20 -6.0; 100 -3; 1000 0; 10000 6; 20000 6")!;
  expect(b).toHaveLength(30);
  expect([b[16], b[26], b[29]]).toEqual([0, 6, 6]);
  expect(b[0]).toBeLessThan(-5);
  expect(parseGraphic(formatGraphic(b))).toEqual(b);
  expect(parseGraphic("Preamp: -6 dB")).toBeNull();
});

test("Ausgeschaltet klingt ausgeschaltet", () => {
  const a = { ...NO_EQ, thirds: true, bands: Array(30).fill(3), bandFilters: thirdFilters(Array(30).fill(3), 48000) };
  expect(softAt(a, 1000, 48000)).toBe(0);
  expect(sameEq(a, NO_EQ)).toBe(true);
  expect(sameEq({ ...a, bandsOn: true }, NO_EQ)).toBe(false);
});
