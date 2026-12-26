import type { Hearing } from "../lib/hearing";
import { num } from "../lib/text";

export const EAR_TOP = 110;
export const EAR_LOW = 10;
const at = (db: number) => Math.max(0, Math.min(100, ((db - EAR_LOW) / (EAR_TOP - EAR_LOW)) * 100));

/** Wie laut jeder Bereich am Ohr ankommt, mit der Messkurve des Kopfhoerers gerechnet */
export function EarView({ hearing, onHover }: { hearing: Hearing; onHover: (i: number | null) => void }) {
  const { now, steady, applies, playing } = hearing;
  if (!applies) return <div className="graph-area ear-off">Der Kopfhörer an der AE-5 ist gerade aus, darum gibt es hier nichts zu messen.</div>;
  return (
    <div className="graph-area ears" data-typical={!playing || undefined}>
      {[100, 80, 60, 40, 20].map((d) => (
        <i key={d} className="ear-grid" style={{ bottom: `${at(d)}%` }} />
      ))}
      {now.octaves.map((db, i) => {
        const cap = steady.caps[i];
        const over = db > cap;
        return (
          <div key={i} className="ear-col" onPointerEnter={() => onHover(i)} onPointerLeave={() => onHover(null)}>
            <div className="ear-bar" style={{ height: `${at(Math.min(db, cap))}%` }} />
            {over && <div className="ear-bar ear-over" style={{ bottom: `calc(${at(cap)}% + 2px)`, height: `calc(${at(db) - at(cap)}% - 2px)` }} />}
            <div className="ear-cap" style={{ bottom: `${at(cap)}%` }} />
            <span style={{ bottom: `calc(${at(db)}% + 5px)` }}>{db < EAR_LOW ? "" : num(db)}</span>
          </div>
        );
      })}
    </div>
  );
}
