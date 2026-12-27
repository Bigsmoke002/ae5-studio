import { useMemo, useRef } from "react";
import type { Fine } from "./fine";
import { DIFFUSE_FIELD_DB, BAND_HZ } from "./measurements";
import { eqAt, type Headphone } from "./loudness";
import { THIRD_HZ, THIRD_LABELS, THIRD_MAX, THIRD_MIN, thirdStep } from "./softeq";
import { useStudio } from "./studio";
import { num } from "./text";

const TEN_HZ = Array.from({ length: 10 }, (_, i) => 1000 * 2 ** (i - 5));
export const TEN_LABELS = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];
const name = (label: string) => (label.endsWith("k") ? `${label.slice(0, -1)} kHz` : `${label} Hz`);
export const TEN_NAMES = TEN_LABELS.map(name);
const THIRD_NAMES = THIRD_LABELS.map(name);

/** Zehn Werte (Karte, Voreinstellungen) auf die 30 Regler uebertragen */
export const spread = (ten: readonly number[]) => THIRD_HZ.map((hz) => thirdStep(eqAt(ten, hz)));

/**
 * Der EQ mit Reglern, egal ob die zehn aus der Karte oder die 30 aus PipeWire. Alles, was ihn
 * zeigt oder verstellt, geht hierueber und muss den Unterschied nicht kennen.
 */
export function useSliders(fine: Fine) {
  const { s, bool, band, bands, say } = useStudio();
  const stock = s.backend === "stock_ca0132";
  const inCard = s.eq.enabled && (s.sbx.enabled || !stock) && !s.output.directMode;
  const thirds = s.softEq.thirds;
  const live = useRef({ s, fine, inCard });
  live.current = { s, fine, inCard };

  const act = useMemo(() => {
    const cardOn = (on: boolean) => {
      const { s } = live.current;
      if (s.eq.enabled !== on) bool("eq_enabled", on);
      if (on && s.backend === "stock_ca0132" && !s.sbx.enabled) bool("sbx_enabled", true);
    };
    const set = (db: readonly number[]) => {
      const { s, fine } = live.current;
      if (s.softEq.thirds) fine.change({ bands: db.map(thirdStep) });
      else bands(db.map((v) => Math.max(-24, Math.min(24, Math.round(v))) || 0));
    };
    const turn = (on: boolean) => {
      const { s, fine } = live.current;
      if (s.softEq.thirds) fine.change({ bandsOn: on });
      else cardOn(on);
    };
    return {
      set,
      turn,
      one: (i: number, db: number) => (live.current.s.softEq.thirds ? live.current.fine.band(i, db) : band(i, db)),
      /** Kurve aus zehn Werten, zum Beispiel eine Voreinstellung */
      take: (ten: readonly number[]) => {
        set(live.current.s.softEq.thirds ? spread(ten) : ten);
        turn(true);
      },
      /** Eine fertige Kurve fuer die 30 Regler nehmen, auch wenn gerade die zehn zu sehen sind */
      take30: (db: readonly number[]) => {
        live.current.fine.change({ thirds: true, bandsOn: true, bands: db.map(thirdStep) });
        cardOn(false);
      },
      /** Zwischen 10 und 30 wechseln. Jede Seite behaelt ihre Kurve, beim ersten Mal wird sie uebernommen. */
      mode: (thirds: boolean) => {
        const { s, fine, inCard } = live.current;
        const { softEq } = s;
        if (thirds === softEq.thirds) return;
        // Erst der neue, dann der alte: die 30 Regler heben nie ueber 0 dB, so wird es nie lauter.
        if (thirds) {
          const next = fine.change({ thirds: true, bandsOn: inCard, bands: softEq.bands.length ? softEq.bands : spread(s.eq.bandsDb) });
          if (s.eq.enabled) bool("eq_enabled", false);
          if (inCard && next.preamp < -0.4) say(`Die 30 Regler rechnet PipeWire. Vorher wird um ${num(-next.preamp, 1)} dB gesenkt, damit nichts übersteuert, darum ist es etwas leiser.`);
        } else {
          if (softEq.bandsOn) cardOn(true);
          fine.change({ thirds: false, bandsOn: false });
        }
      },
    };
  }, [bool, band, bands, say]);

  return {
    ...act,
    thirds,
    values: thirds ? s.softEq.bands : s.eq.bandsDb,
    hz: thirds ? THIRD_HZ : TEN_HZ,
    labels: thirds ? THIRD_LABELS : TEN_LABELS,
    names: thirds ? THIRD_NAMES : TEN_NAMES,
    step: thirds ? 0.5 : 1,
    min: THIRD_MIN,
    max: thirds ? THIRD_MAX : 24,
    /** Der EQ mit den Reglern ist gerade zu hoeren. */
    works: thirds ? s.softEq.bandsOn : inCard,
    /** Der EQ in der Karte arbeitet, auch wenn die 30 Regler zu sehen sind. */
    inCard,
  };
}
export type Sliders = ReturnType<typeof useSliders>;

/** Nachbarn angleichen */
export const smoothed = (db: readonly number[]) => db.map((v, i) => ((db[i - 1] ?? v) + 2 * v + (db[i + 1] ?? v)) / 4);

/**
 * Zieht einen gemessenen Kopfhoerer Richtung neutral (Diffusfeld), auf Wunsch mit etwas mehr Bass.
 * Ueber 8 kHz haengt die Messung stark vom Sitz ab, dort wirkt der Ausgleich nur zur Haelfte.
 */
export function levelled(phone: Headphone, bassDb: number): number[] {
  const miss = BAND_HZ.map((_, b) => DIFFUSE_FIELD_DB[b] - phone.responseDb[b]);
  const raw = THIRD_HZ.map((hz) => {
    let sum = 0;
    let n = 0;
    BAND_HZ.forEach((f, b) => {
      const w = Math.max(0, 1 - Math.abs(Math.log2(f / hz)) * 2.5);
      sum += w * miss[b];
      n += w;
    });
    return n ? sum / n : miss[miss.length - 1];
  });
  const mids = raw.filter((_, i) => THIRD_HZ[i] > 300 && THIRD_HZ[i] < 3000);
  const mid = mids.reduce((a, b) => a + b, 0) / mids.length;
  return raw.map((v, i) => {
    const hz = THIRD_HZ[i];
    const part = 1 - 0.5 * Math.max(0, Math.min(1, Math.log2(hz / 8000) * 2));
    return thirdStep(Math.max(-12, Math.min(8, (v - mid) * part + bassDb / (1 + (hz / 105) ** 2))));
  });
}
