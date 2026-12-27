import { useMemo, useRef, type PointerEvent } from "react";
import { dotColour } from "../lib/colours";
import type { Fine } from "../lib/fine";
import type { Hearing } from "../lib/hearing";
import type { Sliders } from "../lib/sliders";
import { thirdsAt } from "../lib/softeq";
import { signed } from "../lib/text";
import { calm, CURVE_HZ, effectPath, H, path, points, smooth, W, yOf } from "./curve";
import { useDrag } from "./drag";

function Slider({ i, sliders, range, colour, height, onHover }: { i: number; sliders: Sliders; range: number; colour: string; height: () => number; onHover: (i: number | null) => void }) {
  const { min, max, step, one, names, values, thirds } = sliders;
  const db = values[i];
  const drag = useDrag({ value: db, min: Math.max(-range, min), max: Math.min(range, max), step, travel: () => (height() * (Math.min(range, max) - Math.max(-range, min))) / (2 * range), onChange: (v) => one(i, v), reset: 0 });
  const y = `${50 - (Math.max(-range, Math.min(range, db)) / range) * 50}%`;
  return (
    <div {...drag} className="band" aria-label={`EQ ${names[i]}`} aria-valuetext={`${signed(db)} dB`} onPointerEnter={() => onHover(i)} onPointerLeave={() => onHover(null)} onFocus={() => onHover(i)} onBlur={() => onHover(null)}>
      <span className="band-dot" style={{ top: y, borderColor: colour }} />
      {(!thirds || db !== 0) && (
        <span className="band-text" data-under={db < 0 || undefined} style={{ top: y }}>
          {signed(db)}
        </span>
      )}
    </div>
  );
}

/** Kurve mit der Maus malen. Erst eine Bewegung zaehlt, ein Klick allein aendert nichts. */
function Draw({ sliders, range, onHover }: { sliders: Sliders; range: number; onHover: (i: number | null) => void }) {
  const last = useRef<{ x: number; y: number; moved: boolean } | null>(null);
  const now = useRef<number[]>([]);
  const n = sliders.values.length;
  const at = (e: PointerEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    return { x: Math.max(0, Math.min(0.9999, (e.clientX - r.left) / r.width)) * n, y: (0.5 - (e.clientY - r.top) / r.height) * 2 * range };
  };
  return (
    <div
      className="draw"
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        last.current = { ...at(e), moved: false };
        now.current = [...sliders.values];
      }}
      onPointerMove={(e) => {
        const p = at(e);
        onHover(Math.floor(p.x));
        const from = last.current;
        if (!from) return;
        if (!from.moved && Math.hypot((p.x - from.x) * 3, ((p.y - from.y) / range) * 40) < 1) return;
        const [a, b] = from.x < p.x ? [from, p] : [p, from];
        const lo = Math.max(-range, sliders.min);
        const hi = Math.min(range, sliders.max);
        const next = now.current.map((v, i) => {
          const mid = i + 0.5;
          const on = i === Math.floor(p.x) ? p.y : mid > a.x && mid < b.x ? a.y + ((b.y - a.y) * (mid - a.x)) / (b.x - a.x) : null;
          return on === null ? v : Math.max(lo, Math.min(hi, Math.round(on / sliders.step) * sliders.step)) || 0;
        });
        last.current = { ...p, moved: true };
        if (next.some((v, i) => v !== now.current[i])) {
          now.current = next;
          sliders.set(next);
        }
      }}
      onPointerUp={() => (last.current = null)}
      onPointerCancel={() => (last.current = null)}
      onPointerLeave={() => onHover(null)}
    />
  );
}

interface Props {
  hearing: Hearing;
  fine: Fine;
  sliders: Sliders;
  ghost: readonly number[];
  range: number;
  colour: string;
  drawing: boolean;
  /** Grenze je Regler, null = nicht zeigen */
  limit: readonly number[] | null;
  tooLoud: boolean;
  onHover: (i: number | null) => void;
}

/** Der EQ mit Reglern: zehn aus der Karte oder 30 aus PipeWire */
export function SliderView({ hearing, fine, sliders, ghost, range, colour, drawing, limit, tooLoud, onHover }: Props) {
  const bands = useRef<HTMLDivElement>(null);
  const { values, thirds, works } = sliders;
  const { settings } = hearing;
  const n = values.length;
  const own = (i: number) => (works ? dotColour(settings.theme, (i + 0.5) / n) : colour);
  const { eq, rate } = fine;
  // Mit 30 Reglern ist bekannt, was genau herauskommt; die Karte verraet das nicht.
  const curve = useMemo(() => (thirds ? path(CURVE_HZ.map((hz) => thirdsAt(eq, hz, rate)), range) : smooth(points(values, range))), [thirds, eq, rate, range, values]);
  const line = limit && points(limit.map((v) => Math.max(-range * 1.2, Math.min(range * 1.2, v))), range);
  const effect = settings.showEffect && hearing.effect ? effectPath(hearing.effect, range) : "";
  return (
    <>
      <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden="true">
        <path className="grid" d="M50 0V500M150 0V500M250 0V500M350 0V500M450 0V500M550 0V500M650 0V500M750 0V500M850 0V500M950 0V500M0 62H1000M0 125H1000M0 187H1000M0 312H1000M0 375H1000M0 437H1000" />
        <path className="zero" d="M0 250H1000" />
        {thirds && values.map((db, i) => (db ? <path key={i} className="stem" d={`M${((i + 0.5) * W) / n} ${H / 2}V${yOf(db, range).toFixed(1)}`} stroke={own(i)} /> : null))}
        <path className="ghost" d={smooth(points(ghost, range))} />
        {line && tooLoud && <path className="over" d={`${curve} ${calm([...line].reverse(), "L")}Z`} />}
        <path d={curve} className="curve" stroke={colour} />
        {effect && <path className="effect" d={effect} />}
        {line && <path className="limit" d={calm(line)} />}
      </svg>
      <div className="bands" data-many={thirds || undefined} ref={bands} style={{ gridTemplateColumns: `repeat(${n}, minmax(0, 1fr))` }}>
        {values.map((_, i) => (
          <Slider key={`${n}-${i}`} i={i} sliders={sliders} range={range} colour={own(i)} height={() => bands.current?.clientHeight ?? 400} onHover={onHover} />
        ))}
      </div>
      {drawing && <Draw sliders={sliders} range={range} onHover={onHover} />}
    </>
  );
}
