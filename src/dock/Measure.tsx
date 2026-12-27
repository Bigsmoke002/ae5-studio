import { useEffect, useRef } from "react";
import { api } from "../lib/api";
import { latestTelemetry, onMeter } from "../lib/meter";
import { num } from "../lib/text";
import type { Tone } from "../lib/tone";
import { Button, Knob, Seg, Stack } from "../ui/controls";

const KINDS = ["sinus", "durchlauf", "rauschen"] as const;
const SIDES = ["beide", "links", "rechts", "gegen"] as const;
const ROWS = [
  ["momentary", "Lautheit jetzt", "LUFS"],
  ["shortTerm", "über 3 Sekunden", "LUFS"],
  ["integrated", "gesamt", "LUFS"],
  ["truePeak", "Höchste Spitze", "dBTP"],
  ["crest", "Dynamik", "dB"],
  ["rmsL", "Links", "dBFS"],
  ["rmsR", "Rechts", "dBFS"],
] as const;

/** Stereobild: senkrecht = in der Mitte, waagerecht = gegenphasig */
function Scope() {
  const canvas = useRef<HTMLCanvasElement>(null);
  const mark = useRef<HTMLElement>(null);
  const text = useRef<HTMLElement>(null);
  useEffect(() => {
    void api.watchScope(true);
    const ctx = canvas.current!.getContext("2d")!;
    const S = 320;
    const m = S / 2;
    let shown = 0;
    const off = onMeter((t) => {
      const v = t.dsp?.scope ?? t.scope;
      const { correlation: c, momentary } = t.dsp?.signal ?? t.signal;
      ctx.fillStyle = "rgba(11,12,13,.34)";
      ctx.fillRect(0, 0, S, S);
      ctx.strokeStyle = "rgba(255,255,255,.09)";
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.moveTo(m, 8);
      ctx.lineTo(m, S - 8);
      ctx.moveTo(8, m);
      ctx.lineTo(S - 8, m);
      ctx.moveTo(m * 0.35, m * 0.35);
      ctx.lineTo(m * 1.65, m * 1.65);
      ctx.moveTo(m * 1.65, m * 0.35);
      ctx.lineTo(m * 0.35, m * 1.65);
      ctx.stroke();
      ctx.fillStyle = "rgba(94,205,190,.85)";
      for (let i = 0; i + 1 < v.length; i += 2) {
        const x = m + ((v[i + 1] - v[i]) / 254) * m * 0.92;
        const y = m - ((v[i] + v[i + 1]) / 254) * m * 0.92;
        ctx.fillRect(x - 1.4, y - 1.4, 2.8, 2.8);
      }
      const quiet = momentary < -80;
      shown += ((quiet ? 0 : c) - shown) * 0.25;
      if (mark.current) {
        mark.current.style.transform = `translateX(${(shown + 1) * 80 - 2}px)`;
        mark.current.dataset.bad = shown < -0.1 ? "1" : "";
      }
      if (text.current) text.current.textContent = quiet ? "–" : num(c, 2);
    });
    return () => {
      off();
      void api.watchScope(false);
    };
  }, []);
  return (
    <div className="scope">
      <canvas ref={canvas} width={320} height={320} role="img" aria-label="Stereobild" />
      <div className="phase" title="+1: beide Seiten gleich. 0: nichts gemeinsam. Unter 0: Teile löschen sich an einem Mono-Lautsprecher aus.">
        <div>
          <i ref={mark} />
        </div>
        <p>
          <span>−1</span>
          <span>
            Phase <b ref={text}>–</b>
          </span>
          <span>+1</span>
        </p>
      </div>
    </div>
  );
}

export function Measure({ tone }: { tone: Tone }) {
  const cells = useRef<(HTMLElement | null)[]>([]);
  useEffect(() => {
    let last = 0;
    return onMeter((t) => {
      const now = performance.now();
      if (now - last < 120) return;
      last = now;
      const sig = t.dsp?.signal ?? t.signal;
      ROWS.forEach(([key], i) => {
        const v = sig[key];
        const el = cells.current[i];
        if (el) el.textContent = v <= -100 || (key === "crest" && sig.momentary < -80) ? "–" : num(v, 1);
      });
    });
  }, []);
  const { settings: t } = tone;
  const oct = Math.log2(t.hz / 20);
  return (
    <>
      <Scope />
      <Stack>
        <dl className="figures">
          {ROWS.map(([key, name, unit], i) => (
            <div key={key} className="pair">
              <dt>{name}</dt>
              <dd>
                <b
                  ref={(el) => {
                    cells.current[i] = el;
                  }}
                >
                  –
                </b>{" "}
                {unit}
              </dd>
            </div>
          ))}
        </dl>
        <button className="link" onClick={() => void api.resetLoudness()}>
          Gesamt und Spitze neu beginnen
        </button>
        <p className="dim small">{latestTelemetry()?.dsp ? "Gemessen nach EQ und Effekten, vor dem Lautstärkeregler" : "Gemessen vor der Karte"}</p>
      </Stack>
      <Stack title="Testton">
        <Seg label="Art" hideLabel options={["Sinus", "Durchlauf", "Rauschen"]} value={KINDS.indexOf(t.kind)} onPick={(i) => tone.set({ kind: KINDS[i] })} />
        <Seg label="Seite" hideLabel options={["Beide", "Links", "Rechts", "Gegenphase"]} value={SIDES.indexOf(t.side)} onPick={(i) => tone.set({ side: SIDES[i] })} title="Bei Gegenphase darf der Ton keine Richtung haben. Klingt er mittig, ist ein Kanal vertauscht gepolt." />
        <Button primary={!tone.on} onClick={() => tone.flip(!tone.on)}>
          {tone.on ? "Testton aus" : "Testton an"}
        </Button>
      </Stack>
      <Knob
        label="Frequenz"
        min={0}
        max={Math.log2(1000)}
        step={0.1}
        value={Number(oct.toFixed(1))}
        text={t.hz >= 1000 ? `${num(t.hz / 1000, 2)} kHz` : `${num(t.hz)} Hz`}
        off={t.kind !== "sinus"}
        reset={5.6}
        onChange={(v) => tone.set({ hz: Math.round(20 * 2 ** v) })}
      />
      <Knob label="Pegel" min={-70} max={-20} value={t.db} text={`${num(t.db)} dBFS`} reset={-40} onChange={(db) => tone.set({ db })} />
    </>
  );
}
