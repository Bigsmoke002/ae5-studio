import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { useDrag } from "./drag";
import { num } from "../lib/text";

const ARC = { fill: "none", pathLength: 100, transform: "rotate(135 50 50)" } as const;

interface KnobProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  unit?: string;
  text?: string;
  reset?: number;
  size?: number;
  /** Regler ist da, wirkt aber gerade nicht */
  off?: boolean;
  disabled?: boolean;
  /** Ab diesem Wert ist die Skala rot */
  redFrom?: number;
  end?: number;
  onChange: (v: number) => void;
}

export function Dial(p: KnobProps) {
  const { min, max, size = 78 } = p;
  const at = (v: number) => (Math.min(max, Math.max(min, v)) - min) / (max - min);
  const pos = at(p.value);
  const drag = useDrag({
    value: p.value, min, max, step: p.step ?? 1, travel: () => 190, onChange: p.onChange, reset: p.reset, disabled: p.disabled, end: p.end,
  });
  const w = size > 100 ? 3 : 4;
  const red = p.redFrom === undefined ? null : at(p.redFrom);
  return (
    <div
      {...drag}
      className="dial"
      data-off={p.off || p.disabled || undefined}
      aria-label={p.label}
      aria-valuetext={p.text ?? `${num(p.value)} ${p.unit ?? ""}`}
      style={{ width: size, height: size }}
    >
      <svg viewBox="0 0 100 100" aria-hidden="true">
        <circle cx="50" cy="50" r="45" {...ARC} stroke="var(--track)" strokeWidth={w} strokeDasharray="75 100" />
        {red !== null && red < 1 && (
          <circle cx="50" cy="50" r="45" {...ARC} stroke="var(--limit)" strokeOpacity=".55" strokeWidth={w} strokeDasharray={`0 ${red * 75} ${(1 - red) * 75} 100`} />
        )}
        <circle className="dial-arc" cx="50" cy="50" r="45" {...ARC} strokeWidth={w} strokeDasharray={`${pos * 75} 100`} />
        <circle cx="50" cy="51.8" r="35.5" fill="var(--deep)" />
        <circle cx="50" cy="50" r="35.5" fill="var(--knob)" />
        <circle cx="50" cy="50" r="35" fill="none" stroke="var(--knob-ring)" />
        <path className="dial-mark" d="M50 18.5v13" strokeWidth={w} transform={`rotate(${-135 + pos * 270} 50 50)`} />
      </svg>
    </div>
  );
}

/** Drehregler mit Wert und Namen, auf Wunsch mit eigenem Schalter */
export function Knob(p: KnobProps & { on?: boolean; onToggle?: (v: boolean) => void; title?: string }) {
  const { on, onToggle } = p;
  return (
    <div className="ctl" title={p.title}>
      <Dial {...p} off={p.off || on === false} />
      <div className="ctl-value" data-off={p.disabled || on === false || p.off || undefined}>
        {p.text ?? `${num(p.value)} ${p.unit ?? ""}`}
      </div>
      {onToggle ? (
        <button className="name-switch" aria-pressed={on} disabled={p.disabled} onClick={() => onToggle(!on)}>
          <i className="pill" data-small />
          {p.label}
        </button>
      ) : (
        <div className="ctl-name">{p.label}</div>
      )}
    </div>
  );
}

interface SegProps {
  label: string;
  options: string[];
  value: number;
  onPick: (i: number) => void;
  disabled?: boolean | ((i: number) => boolean);
  hideLabel?: boolean;
  title?: string;
}

export function Seg({ label, options, value, onPick, disabled, hideLabel, title }: SegProps) {
  return (
    <div className="ctl" title={title}>
      <div className="seg" role="group" aria-label={label}>
        {options.map((o, i) => (
          <button key={o} aria-pressed={i === value} disabled={typeof disabled === "function" ? disabled(i) : disabled} onClick={() => i !== value && onPick(i)}>
            {o}
          </button>
        ))}
      </div>
      {!hideLabel && <div className="ctl-name">{label}</div>}
    </div>
  );
}

interface PickProps {
  label: string;
  options: { value: string; text: string }[];
  value: string;
  onPick: (v: string) => void;
  disabled?: boolean;
  title?: string;
  width?: number;
  hideLabel?: boolean;
}

export function Pick({ label, options, value, onPick, disabled, title, hideLabel, width = 210 }: PickProps) {
  const select = (
    <select value={value} disabled={disabled} style={{ width }} aria-label={hideLabel ? label : undefined} title={title} onChange={(e) => onPick(e.target.value)}>
      {options.map((o) => (
        <option key={o.value} value={o.value}>
          {o.text}
        </option>
      ))}
    </select>
  );
  if (hideLabel) return select;
  return (
    <label className="row" title={title}>
      <span>{label}</span>
      {select}
    </label>
  );
}

export function Switch({ label, on, onFlip, disabled, title, swatch }: { label: string; on: boolean; onFlip: (v: boolean) => void; disabled?: boolean; title?: string; swatch?: string }) {
  return (
    <button className="switch" aria-pressed={on} disabled={disabled} title={title} onClick={() => onFlip(!on)}>
      <i className="pill" />
      {swatch && <i className="swatch" data-line={swatch} />}
      <span>{label}</span>
    </button>
  );
}

export function Button({ children, onClick, primary, disabled, title }: { children: ReactNode; onClick: () => void; primary?: boolean; disabled?: boolean; title?: string }) {
  return (
    <button className={primary ? "btn btn-main" : "btn"} onClick={onClick} disabled={disabled} title={title}>
      {children}
    </button>
  );
}

export function Stack({ children, title, style }: { children: ReactNode; title?: string; style?: CSSProperties }) {
  return (
    <div className="stack" style={style}>
      {title && <h3>{title}</h3>}
      {children}
    </div>
  );
}

/** Aufklappfeld unter einem Knopf */
export function Menu({ label, children, wide, className = "btn" }: { label: ReactNode; children: (close: () => void) => ReactNode; wide?: boolean; className?: string }) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const away = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key === "Escape" : !box.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("pointerdown", away);
    document.addEventListener("keydown", away);
    return () => {
      document.removeEventListener("pointerdown", away);
      document.removeEventListener("keydown", away);
    };
  }, [open]);
  return (
    <div className="menu" ref={box}>
      <button className={className} aria-expanded={open} onClick={() => setOpen(!open)}>
        {label}
      </button>
      {open && (
        <div className="menu-box" data-wide={wide || undefined}>
          {children(() => setOpen(false))}
        </div>
      )}
    </div>
  );
}

interface NumberProps {
  label: string;
  value: number;
  min: number;
  max: number;
  onSet: (n: number) => void;
  /** Anzeige, solange niemand tippt */
  text?: string;
  /** Pfeiltasten: neuer Wert nach by = ±1, mit Umschalt ±5 */
  nudge?: (v: number, by: number) => number;
}

/** Zahl zum Eintippen. Gilt erst bei Enter oder beim Verlassen, sonst wuerde jede Ziffer sofort begrenzt. */
export function NumberBox({ label, value, min, max, onSet, text, nudge }: NumberProps) {
  const [draft, setDraft] = useState<string | null>(null);
  const set = (n: number) => onSet(Math.min(max, Math.max(min, n)));
  const commit = () => {
    const n = Number((draft ?? "").replace("−", "-").replace(",", "."));
    if (draft?.trim() && Number.isFinite(n)) set(n);
    setDraft(null);
  };
  return (
    <input
      className="number"
      inputMode="decimal"
      aria-label={label}
      value={draft ?? text ?? String(value).replace(".", ",")}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === "Enter") commit();
        else if (nudge && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
          e.preventDefault();
          setDraft(null);
          set(nudge(value, (e.key === "ArrowUp" ? 1 : -1) * (e.shiftKey ? 5 : 1)));
        }
      }}
    />
  );
}

export function NumberField({ unit, title, ...p }: NumberProps & { unit: string; title?: string }) {
  return (
    <label className="row" title={title}>
      <span>{p.label}</span>
      <span>
        <NumberBox {...p} /> {unit}
      </span>
    </label>
  );
}
