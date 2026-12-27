import { useEffect, useRef } from "react";
import type { Hearing } from "../lib/hearing";
import { verdict } from "../lib/loudness";
import { animate, follow } from "../lib/motion";
import { useStudio } from "../lib/studio";
import { de, num } from "../lib/text";
import { Dial } from "./controls";

/** Strich auf der Pegelskala: 0, −6, −12, −24, −48 dB gleichmaessig verteilt */
const SCALE = [0, -6, -12, -24, -48];
function height(peak: number): number {
  const db = 20 * Math.log10(Math.max(peak, 1e-5));
  if (db >= 0) return 1;
  for (let i = 1; i < SCALE.length; i++) {
    if (db >= SCALE[i]) return 1 - (i - 1 + (db - SCALE[i - 1]) / (SCALE[i] - SCALE[i - 1])) / (SCALE.length - 1);
  }
  return 0;
}

const WORD = { ok: "in Ordnung", viel: "an der Grenze", zuviel: "zu laut" } as const;

/** Ein Pegel. Verdeckt wird mit einer Klappe, die nur verschoben wird: das kostet fast nichts. */
function Meter({ side }: { side: "L" | "R" }) {
  const lid = useRef<HTMLDivElement>(null);
  const tip = useRef<HTMLElement>(null);
  useEffect(() => {
    let now = 0;
    let top = 0;
    let held = 0;
    return animate((dt, t) => {
      const out = t.dsp ?? t;
      const goal = height(t.active ? (side === "L" ? out.peakL : out.peakR) : 0);
      now = follow(now, goal, dt, 0.02, 0.14);
      held -= dt;
      if (now >= top) {
        top = now;
        held = 1.2;
      } else if (held < 0) top = Math.max(now, top - dt * 0.5);
      if (lid.current) lid.current.style.transform = `scaleY(${(1 - now).toFixed(4)})`;
      if (tip.current) tip.current.style.transform = `translateY(${((1 - top) * 100).toFixed(2)}%)`;
      return Math.abs(now - goal) > 0.001 || top - now > 0.001;
    });
  }, [side]);
  return (
    <div className="meter">
      <div ref={lid} />
      <i ref={tip} />
      <span>{side}</span>
    </div>
  );
}

/** Links und rechts einzeln leiser, direkt am Wandler der Karte. 90 am Regler "Front" sind 0 dB. */
function Trim() {
  const { s, int } = useStudio();
  const [l, r = l] = s.output.frontVol;
  const at = [l - 90, r - 90];
  return (
    <div className="trim" title="Links und rechts getrennt leiser, zum Beispiel wenn ein Ohr schlechter hört. Doppelklick stellt auf 0.">
      {["Links", "Rechts"].map((name, i) => (
        <div key={name}>
          <Dial label={`${name} leiser`} size={46} min={-30} max={0} reset={0} value={Math.max(-30, Math.min(0, at[i]))} text={`${num(at[i])} dB`} onChange={(v) => int("front_vol", at.map((a, k) => (k === i ? v : a) + 90))} />
          <b data-set={at[i] !== 0 || undefined}>{num(at[i])} dB</b>
          <span>{name}</span>
        </div>
      ))}
    </div>
  );
}

export function SideBar({ hearing, openHearing }: { hearing: Hearing; openHearing: () => void }) {
  const { s, int, bool, pick } = useStudio();
  const o = s.output;
  const db = Math.round(o.masterDb);
  const limitAt = o.masterDb + hearing.steady.headroom;
  const v = verdict(hearing.now.total, hearing.settings.limitDb);
  const text = hearing.playing || !hearing.applies ? "" : "bei Musik ";

  return (
    <aside className="side">
      <div className="meters" aria-hidden="true">
        <div className="meter-scale">
          {SCALE.map((d) => (
            <span key={d}>{num(d)}</span>
          ))}
        </div>
        <Meter side="L" />
        <Meter side="R" />
      </div>
      <Dial
        label="Lautstärke"
        size={116}
        min={-60}
        max={0}
        value={Math.max(-60, db)}
        text={`${num(db)} dB`}
        reset={-40}
        end={-20}
        off={o.masterMuted}
        redFrom={hearing.applies ? limitAt : undefined}
        onChange={(n) => int("master_volume", o.masterMax + n)}
      />
      <div className="volume">
        {num(db)} <small>dB</small>
      </div>
      <Trim />
      <button className="ear" onClick={openHearing} title="Einzelheiten im Bereich Gehör">
        {hearing.applies ? (
          <>
            <b data-state={v}>{num(hearing.now.total)} dB(A)</b>
            <span>
              {text}
              {limitAt < -60 ? "schon ganz unten zu laut" : limitAt > 0 ? WORD[v] : v === "zuviel" ? `zu laut, höchstens ${num(Math.floor(limitAt))} dB` : `${WORD[v]}, zu laut ab ${num(Math.floor(limitAt))} dB`}
            </span>
          </>
        ) : (
          <span>{o.masterMuted ? "stumm" : o.outputSelect === 1 ? "Kopfhörerweg ist zu" : "Schätzung nur für Kopfhörer"}</span>
        )}
      </button>
      <div className="side-buttons">
        {[1, 0].map((i) => (
          <button key={i} aria-pressed={o.outputSelect === i} onClick={() => pick("output_select", i)}>
            {de(o.outputOptions[i] ?? (i ? "Headphone" : "Speakers"))}
          </button>
        ))}
        <button className="mute" aria-pressed={o.masterMuted} onClick={() => bool("master_mute", !o.masterMuted)}>
          {o.masterMuted ? "Ton an" : "Stumm"}
        </button>
      </div>
    </aside>
  );
}
