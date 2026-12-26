import { useEffect, useRef, type KeyboardEvent, type PointerEvent } from "react";

interface Options {
  value: number;
  min: number;
  max: number;
  step: number;
  /** Weg in Pixeln fuer den ganzen Bereich */
  travel: () => number;
  onChange: (v: number) => void;
  reset?: number;
  disabled?: boolean;
  /** Hoechster Wert, den die Taste "Ende" anspringt */
  end?: number;
}

/**
 * Ziehen, Mausrad und Tasten fuer Drehregler und EQ-Punkte. Bewusst relativ: ein Klick allein
 * aendert nichts, sonst koennte ein Fehlklick den Kopfhoerer auf volle Lautstaerke stellen.
 */
export function useDrag(o: Options) {
  const opt = useRef(o);
  opt.current = o;
  const drag = useRef<{ y: number; v: number } | null>(null);
  const el = useRef<HTMLDivElement>(null);
  const live = useRef(o.value);
  if (!drag.current) live.current = o.value;

  const set = (v: number) => {
    const { min, max, step, onChange } = opt.current;
    const digits = step < 1 ? 1 : 0;
    const n = Number(Math.min(max, Math.max(min, Math.round(v / step) * step)).toFixed(digits));
    if (n !== live.current) {
      live.current = n;
      onChange(n);
    }
  };

  // React meldet Mausrad-Ereignisse passiv an, darum hier von Hand.
  useEffect(() => {
    const node = el.current;
    if (!node) return;
    const wheel = (e: WheelEvent) => {
      if (opt.current.disabled || e.ctrlKey) return;
      e.preventDefault();
      set(live.current + (e.deltaY < 0 ? 1 : -1) * opt.current.step);
    };
    node.addEventListener("wheel", wheel, { passive: false });
    return () => node.removeEventListener("wheel", wheel);
  }, []);

  const range = o.max - o.min;
  return {
    ref: el,
    role: "slider" as const,
    tabIndex: o.disabled ? -1 : 0,
    "aria-valuemin": o.min,
    "aria-valuemax": o.max,
    "aria-valuenow": o.value,
    "aria-disabled": o.disabled || undefined,
    onPointerDown: (e: PointerEvent<HTMLDivElement>) => {
      if (o.disabled || e.button !== 0) return;
      e.currentTarget.setPointerCapture(e.pointerId);
      drag.current = { y: e.clientY, v: live.current };
    },
    onPointerMove: (e: PointerEvent<HTMLDivElement>) => {
      const d = drag.current;
      if (!d) return;
      const { min, max, travel } = opt.current;
      const fine = e.shiftKey ? 0.2 : 1;
      d.v += ((d.y - e.clientY) / travel()) * (max - min) * fine;
      d.v = Math.min(max, Math.max(min, d.v));
      d.y = e.clientY;
      set(d.v);
    },
    onPointerUp: () => (drag.current = null),
    onPointerCancel: () => (drag.current = null),
    onDoubleClick: () => !o.disabled && o.reset !== undefined && set(o.reset),
    onKeyDown: (e: KeyboardEvent) => {
      if (o.disabled) return;
      const move: Record<string, number> = {
        ArrowUp: o.step,
        ArrowRight: o.step,
        ArrowDown: -o.step,
        ArrowLeft: -o.step,
        PageUp: range / 10,
        PageDown: -range / 10,
      };
      if (e.key in move) set(live.current + move[e.key]);
      else if (e.key === "Home") set(o.min);
      else if (e.key === "End") set(o.end ?? o.max);
      else return;
      e.preventDefault();
    },
  };
}
