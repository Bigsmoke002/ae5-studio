import { useEffect, useRef } from "react";
import { hzAt, levelAt, note } from "../lib/axis";
import { latestTelemetry, onMeter } from "../lib/meter";
import { num } from "../lib/text";

/** Fadenkreuz: Frequenz, Ton und Pegel unter der Maus. Haengt sich an die Flaeche, in der es liegt. */
export function Readout() {
  const line = useRef<HTMLDivElement>(null);
  const tag = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    const area = line.current!.parentElement!;
    let x: number | null = null;
    const show = () => {
      const el = line.current;
      if (!el || !tag.current) return;
      el.style.visibility = x === null ? "hidden" : "visible";
      if (x === null) return;
      const w = area.clientWidth;
      const hz = hzAt(x);
      const t = latestTelemetry();
      const db = t?.active ? levelAt(t.dsp?.spectrum ?? t.spectrum, x) : null;
      el.style.transform = `translateX(${x * w}px)`;
      tag.current.dataset.left = x > 0.85 ? "1" : "";
      tag.current.textContent = `${hz >= 1000 ? `${num(hz / 1000, 2)} kHz` : `${num(hz)} Hz`}  ${note(hz)}${db === null ? "" : `  ${num(db)} dB`}`;
    };
    const move = (e: PointerEvent) => {
      const r = area.getBoundingClientRect();
      x = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
      show();
    };
    const leave = () => {
      x = null;
      show();
    };
    area.addEventListener("pointermove", move);
    area.addEventListener("pointerleave", leave);
    const off = onMeter(() => x !== null && show());
    return () => {
      area.removeEventListener("pointermove", move);
      area.removeEventListener("pointerleave", leave);
      off();
    };
  }, []);
  return (
    <div ref={line} className="readout" aria-hidden="true">
      <span ref={tag} />
    </div>
  );
}
