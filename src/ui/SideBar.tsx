import { useEffect, useRef } from "react";
import type { Hearing } from "../lib/hearing";
import { verdict } from "../lib/loudness";
import { onMeter } from "../lib/meter";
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

export function SideBar({ hearing, openHearing }: { hearing: Hearing; openHearing: () => void }) {
  const { s, int, bool, pick } = useStudio();
  const left = useRef<HTMLDivElement>(null);
  const right = useRef<HTMLDivElement>(null);
  useEffect(
    () =>
      onMeter((t) => {
        const out = t.dsp ?? t;
        for (const [el, p] of [[left, out.peakL], [right, out.peakR]] as const)
          if (el.current) el.current.style.clipPath = `inset(${((1 - height(t.active ? p : 0)) * 100).toFixed(1)}% 0 0 0)`;
      }),
    []
  );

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
        <div className="meter">
          <div ref={left} />
        </div>
        <div className="meter">
          <div ref={right} />
        </div>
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
