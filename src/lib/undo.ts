import { useEffect, useRef } from "react";
import type { SoftEq } from "./softeq";
import { useStudio } from "./studio";

interface Step {
  bands: number[];
  /** EQ in der Karte an: wechselt mit, wenn man zwischen 10 und 30 Reglern springt */
  on: boolean;
  fine: SoftEq;
}

/** Strg+Z und Strg+Umschalt+Z fuer beide EQs. Ein Zug zaehlt als ein Schritt. */
export function useUndo() {
  const { s, bool, bands, softEq } = useStudio();
  const past = useRef<Step[]>([]);
  const at = useRef(-1);
  const now: Step = { bands: s.eq.bandsDb, on: s.eq.enabled, fine: s.softEq };
  const ref = useRef(now);
  ref.current = now;
  const key = JSON.stringify(now);

  const keep = () => {
    if (at.current >= 0 && JSON.stringify(past.current[at.current]) === JSON.stringify(ref.current)) return;
    past.current = [...past.current.slice(Math.max(0, at.current - 60), at.current + 1), ref.current];
    at.current = past.current.length - 1;
  };
  useEffect(() => {
    const t = setTimeout(keep, 500);
    return () => clearTimeout(t);
  }, [key]);

  useEffect(() => {
    const press = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || (e.target as Element).closest?.("input, textarea")) return;
      const k = e.key.toLowerCase();
      const by = k === "y" || (k === "z" && e.shiftKey) ? 1 : k === "z" ? -1 : 0;
      if (!by) return;
      e.preventDefault();
      keep();
      const step = past.current[at.current + by];
      if (!step) return;
      at.current += by;
      if (step.bands.join() !== ref.current.bands.join()) bands(step.bands);
      if (JSON.stringify(step.fine) !== JSON.stringify(ref.current.fine)) softEq(step.fine);
      if (step.on !== ref.current.on) bool("eq_enabled", step.on);
    };
    // Beginnt gleich der naechste Zug, soll der Stand davor nicht verloren gehen.
    const down = () => keep();
    document.addEventListener("keydown", press);
    document.addEventListener("pointerdown", down, true);
    return () => {
      document.removeEventListener("keydown", press);
      document.removeEventListener("pointerdown", down, true);
    };
  }, [bool, bands, softEq]);
}
