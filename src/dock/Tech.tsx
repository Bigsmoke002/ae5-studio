import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { frameRate } from "../lib/motion";
import { latestTelemetry, meterRate } from "../lib/meter";
import type { TechGroup } from "../types/ae5";
import { useStudio } from "../lib/studio";
import { num } from "../lib/text";

/** Was Kernel, Karte und App gerade verraten. Einmal pro Sekunde gelesen, nichts wird veraendert. */
export function Tech() {
  const { s } = useStudio();
  const [groups, setGroups] = useState<TechGroup[]>([]);
  useEffect(() => {
    let open = true;
    const load = () => void api.getTech().then((g) => open && setGroups(g), () => {});
    load();
    const t = setInterval(load, 1000);
    return () => {
      open = false;
      clearInterval(t);
    };
  }, []);
  const p = s.pipewire;
  const app: TechGroup = {
    title: "App und PipeWire",
    rows: [
      ["Bilder je Sekunde", num(frameRate())],
      ["Messwerte je Sekunde", num(meterRate())],
      ["Messpunkt", latestTelemetry()?.dsp ? "nach dem DSP" : "vor der Karte"],
      ["Analyse", "4096 / 8192"],
      ["Feiner EQ", s.softEqActive && s.softEq.on ? `${s.softEq.filters.filter((f) => f.on).length} Filter` : "aus"],
      ["EQ mit 30 Reglern", s.softEqActive && s.softEq.bandsOn ? `an, vorher ${num(s.softEq.preamp, 1)} dB` : "aus"],
      ["Rechnet mit", `${num(p.sampleRate / 1000, p.sampleRate % 1000 ? 1 : 0)} kHz`],
      ["Kanäle", String(p.sinkChannels.length)],
      ["Vorgabe", p.forceRate || p.forceQuantum ? [p.forceRate && `${p.forceRate} Hz`, p.forceQuantum && `${p.forceQuantum} Werte`].filter(Boolean).join(", ") : "keine"],
    ],
  };
  return (
    <>
      {[...groups, app].map((g) => (
        <div key={g.title} className="tech">
          <h3>{g.title}</h3>
          <dl>
            {g.rows.map(([k, v], i) => (
              <div key={i} className="pair">
                <dt>{k}</dt>
                <dd>{v}</dd>
              </div>
            ))}
          </dl>
        </div>
      ))}
    </>
  );
}
