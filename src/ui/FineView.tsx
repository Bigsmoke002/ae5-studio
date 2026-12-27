import { useEffect, useMemo, useRef, type KeyboardEvent, type PointerEvent } from "react";
import { hzAt, xOf } from "../lib/axis";
import { dotColour } from "../lib/colours";
import type { Fine } from "../lib/fine";
import type { Hearing } from "../lib/hearing";
import { hasGain, KINDS, response, softAt, type SoftFilter } from "../lib/softeq";
import { signed } from "../lib/text";
import { effectPath, H, points, smooth, W, yOf } from "./curve";

const N = 320;
const XS = Array.from({ length: N + 1 }, (_, i) => i / N);
const HZ = XS.map(hzAt);
const path = (dbs: number[], range: number) =>
  dbs.map((d, i) => `${i ? "L" : "M"}${(XS[i] * W).toFixed(1)} ${Math.max(-20, Math.min(H + 20, yOf(d, range))).toFixed(1)}`).join("");

/** Feines Raster wie auf Messpapier: 20, 30, 40 … 100, 200 … */
const RASTER = [10, 100, 1000, 10000]
  .flatMap((d) => [1, 2, 3, 4, 5, 6, 7, 8, 9].map((n) => n * d))
  .filter((f) => f >= 23 && f <= 22000)
  .map((f) => `M${(xOf(f) * W).toFixed(1)} 0V${H}`)
  .join("");

const label = (f: SoftFilter) => KINDS.find((k) => k.value === f.kind)!.text;

function Dot({ f, i, on, chosen, range, colour, area, fine, onSel }: {
  f: SoftFilter; i: number; on: boolean; chosen: boolean; range: number; colour: string; area: () => DOMRect; fine: Fine; onSel: (i: number | null) => void;
}) {
  const el = useRef<HTMLDivElement>(null);
  const drag = useRef<{ x: number; y: number; oct: number; db: number; q: number } | null>(null);
  const live = useRef({ f, fine });
  live.current = { f, fine };
  const gain = hasGain(f.kind);
  const widen = (by: number) => live.current.fine.patch(i, { q: live.current.f.q * by });

  useEffect(() => {
    const node = el.current!;
    const wheel = (e: WheelEvent) => {
      if (e.ctrlKey) return;
      e.preventDefault();
      widen(e.deltaY < 0 ? 1.12 : 1 / 1.12);
    };
    node.addEventListener("wheel", wheel, { passive: false });
    return () => node.removeEventListener("wheel", wheel);
  }, [i]);

  return (
    <div
      ref={el}
      className="fine-dot"
      role="slider"
      tabIndex={0}
      aria-label={`Filter ${i + 1}, ${label(f)}`}
      aria-valuemin={-24}
      aria-valuemax={18}
      aria-valuenow={gain ? f.db : 0}
      aria-valuetext={`${Math.round(f.hz)} Hz${gain ? `, ${signed(f.db)} dB` : ""}, Güte ${f.q}`}
      data-on={(on && f.on) || undefined}
      data-chosen={chosen || undefined}
      style={{ left: `${xOf(f.hz) * 100}%`, top: `${(Math.max(8, Math.min(H - 8, yOf(gain ? f.db : 0, range))) / H) * 100}%`, borderColor: on && f.on ? colour : undefined }}
      onFocus={() => onSel(i)}
      onPointerDown={(e: PointerEvent<HTMLDivElement>) => {
        if (e.button !== 0) return;
        e.stopPropagation();
        onSel(i);
        e.currentTarget.setPointerCapture(e.pointerId);
        drag.current = { x: e.clientX, y: e.clientY, oct: Math.log2(f.hz), db: f.db, q: Math.log2(f.q) };
      }}
      onPointerMove={(e) => {
        const d = drag.current;
        if (!d) return;
        const box = area();
        const slow = e.shiftKey ? 0.15 : 1;
        const up = ((d.y - e.clientY) / box.height) * slow;
        d.oct = Math.min(Math.log2(20000), Math.max(Math.log2(20), d.oct + ((e.clientX - d.x) / box.width) * 10 * slow));
        d.db = Math.min(18, Math.max(-24, d.db + up * 2 * range));
        d.q = Math.min(4.3, Math.max(-3.3, d.q + up * 8));
        d.x = e.clientX;
        d.y = e.clientY;
        const hz = Number((2 ** d.oct).toPrecision(3));
        const next = gain ? { hz, db: Math.round(d.db * 10) / 10 } : { hz, q: 2 ** d.q };
        if (hz !== live.current.f.hz || !gain || next.db !== live.current.f.db) fine.patch(i, next);
      }}
      onPointerUp={() => (drag.current = null)}
      onPointerCancel={() => (drag.current = null)}
      onDoubleClick={(e) => {
        e.stopPropagation();
        if (gain) fine.patch(i, { db: 0 });
      }}
      onKeyDown={(e: KeyboardEvent) => {
        const far = e.shiftKey ? 5 : 1;
        if (e.key === "Delete" || e.key === "Backspace") {
          fine.remove(i);
          onSel(null);
        } else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
          const by = e.key === "ArrowUp" ? 1 : -1;
          if (gain) fine.patch(i, { db: f.db + by * 0.1 * far });
          else widen(1.05 ** (by * far));
        } else if (e.key === "ArrowLeft" || e.key === "ArrowRight") fine.patch(i, { hz: f.hz * 2 ** (((e.key === "ArrowRight" ? 1 : -1) * far) / 48) });
        else if (e.key === "+" || e.key === "-") widen(e.key === "+" ? 1.1 : 1 / 1.1);
        else return;
        e.preventDefault();
      }}
    >
      {i + 1}
    </div>
  );
}

/** Der feine EQ: jeder Filter ein Punkt, frei nach links, rechts, oben und unten */
export function FineView({ hearing, fine, sel, onSel, range }: { hearing: Hearing; fine: Fine; sel: number | null; onSel: (i: number | null) => void; range: number }) {
  const area = useRef<HTMLDivElement>(null);
  const { eq, rate } = fine;
  const { settings } = hearing;
  const colour = (f: SoftFilter) => dotColour(settings.theme, xOf(f.hz));
  const parts = useMemo(() => eq.filters.map((f) => (f.on ? path(HZ.map((hz) => response(f, hz, rate)), range) : "")), [eq.filters, rate, range]);
  const total = useMemo(() => path(HZ.map((hz) => softAt({ ...eq, on: true }, hz, rate)), range), [eq, rate, range]);
  const effect = settings.showEffect && hearing.effect ? effectPath(hearing.effect, range) : "";
  const { bands } = hearing;

  return (
    <>
      <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden="true">
        <path className="grid" d={`${RASTER}M0 62H1000M0 125H1000M0 187H1000M0 312H1000M0 375H1000M0 437H1000`} />
        <path className="zero" d="M0 250H1000" />
        {parts.map((d, i) =>
          d ? (
            <g key={i}>
              <path d={`${d}L${W} 250L0 250Z`} fill={colour(eq.filters[i])} fillOpacity={!eq.on ? 0.05 : sel === i ? 0.34 : 0.15} />
              {sel === i && <path d={d} fill="none" stroke={colour(eq.filters[i])} strokeWidth={1.5} />}
            </g>
          ) : null
        )}
        {bands && <path className="ghost" d={smooth(points(bands, range))} />}
        {effect && <path className="effect" d={effect} />}
        <path d={total} className="curve" stroke={eq.on ? "#f3f1ec" : "#7a7c80"} />
      </svg>
      <div
        ref={area}
        className="fine-area"
        onPointerDown={(e) => e.target === e.currentTarget && onSel(null)}
        onDoubleClick={(e) => {
          if (e.target !== e.currentTarget) return;
          const r = e.currentTarget.getBoundingClientRect();
          const db = (0.5 - (e.clientY - r.top) / r.height) * 2 * range;
          // Anheben nur massvoll: ein Doppelklick soll niemanden erschrecken.
          onSel(fine.add({ hz: Number(hzAt((e.clientX - r.left) / r.width).toPrecision(3)), db: Math.min(6, db) }));
        }}
      >
        {eq.filters.map((f, i) => (
          <Dot key={i} f={f} i={i} on={eq.on} chosen={sel === i} range={range} colour={colour(f)} area={() => area.current!.getBoundingClientRect()} fine={fine} onSel={onSel} />
        ))}
      </div>
    </>
  );
}
