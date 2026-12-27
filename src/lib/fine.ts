import { useEffect, useRef } from "react";
import { MAX_FILTERS, safePreamp, thirdFilters, tidy, type SoftEq, type SoftFilter } from "./softeq";
import type { Hearing } from "./hearing";
import { useStudio } from "./studio";

/** Alles, was am feinen EQ geaendert werden kann, fuer Graph und Liste gleich */
export function useFine(hearing: Hearing) {
  const { s, softEq } = useStudio();
  const auto = hearing.settings.autoPreamp;
  const rate = s.pipewire.sampleRate || 48000;
  // Mehrere Mausbewegungen koennen kommen, bevor React neu zeichnet.
  const eq = useRef(s.softEq);
  eq.current = s.softEq;
  const change = (p: Partial<SoftEq>, withAuto = auto) => {
    const next = { ...eq.current, ...p };
    if (p.bands) next.bandFilters = thirdFilters(p.bands, rate);
    if (withAuto) next.preamp = safePreamp(next, rate);
    eq.current = next;
    softEq(next);
    return next;
  };
  // Die Filter der 30 Regler haengen vom Takt ab: wechselt er, neu ausrechnen.
  useEffect(() => {
    const e = eq.current;
    if (!e.bandsOn || !e.bands.length) return;
    const fresh = thirdFilters(e.bands, rate);
    if (fresh.some((f, i) => Math.abs(f.q - (e.bandFilters[i]?.q ?? 0)) > 0.02)) change({ bands: e.bands });
  }, [rate]);
  return {
    eq: s.softEq,
    rate,
    change,
    /** Einer der 30 Regler */
    band: (i: number, db: number) => change({ bands: eq.current.bands.map((b, k) => (k === i ? db : b)) }),
    patch: (i: number, p: Partial<SoftFilter>) => change({ filters: eq.current.filters.map((f, k) => (k === i ? tidy({ ...f, ...p }) : f)) }),
    /** Nummer des neuen Filters oder null, wenn die Liste voll ist */
    add: (f: Partial<SoftFilter>) => {
      const { filters } = eq.current;
      if (filters.length >= MAX_FILTERS) return null;
      change({ on: true, filters: [...filters, tidy({ kind: "peak", hz: 1000, db: 0, q: 1.4, on: true, ...f })] });
      return filters.length;
    },
    remove: (i: number) => change({ filters: eq.current.filters.filter((_, k) => k !== i) }),
  };
}
export type Fine = ReturnType<typeof useFine>;
