import { memo, useCallback, useEffect, useRef, useState } from "react";
import { Card as CardPanel } from "./dock/Card";
import { Ears } from "./dock/Ears";
import { Encoder as EncoderPanel } from "./dock/Encoder";
import { Headphones as HeadphonesPanel } from "./dock/Headphones";
import { Light as LightPanel } from "./dock/Light";
import { Mic as MicPanel } from "./dock/Mic";
import { Sound as SoundPanel } from "./dock/Sound";
import { Speakers as SpeakersPanel } from "./dock/Speakers";
import { api } from "./lib/api";
import { useHearing } from "./lib/hearing";
import { StudioProvider, useStudio } from "./lib/studio";
import { CrashOverlay } from "./ui/CrashOverlay";
import { EqGraph } from "./ui/EqGraph";
import { SideBar } from "./ui/SideBar";
import { TopBar as TopBarView } from "./ui/TopBar";

// Die Pegel erneuern Graph, Lautstaerke und Gehoer mehrmals pro Sekunde. Der Rest haengt nur
// an den Reglern und braucht dann nicht neu gerechnet zu werden.
const TopBar = memo(TopBarView);
const Card = memo(CardPanel);
const Encoder = memo(EncoderPanel);
const Headphones = memo(HeadphonesPanel);
const Light = memo(LightPanel);
const Mic = memo(MicPanel);
const Sound = memo(SoundPanel);
const Speakers = memo(SpeakersPanel);

const TABS = [
  ["klang", "Klang"],
  ["kopfhoerer", "Kopfhörer"],
  ["lautsprecher", "Lautsprecher"],
  ["dolby", "Dolby & DTS"],
  ["mikrofon", "Mikrofon"],
  ["licht", "Licht"],
  ["gehoer", "Gehör"],
  ["karte", "Karte"],
] as const;
type Tab = (typeof TABS)[number][0];

const read = <T,>(key: string, fallback: T): T => {
  try {
    return (JSON.parse(localStorage.getItem(key) ?? "null") as T) ?? fallback;
  } catch {
    return fallback;
  }
};

function Studio() {
  const { s, bands, notice, say, run } = useStudio();
  const [tab, setTab] = useState<Tab>("klang");
  const [slot, setSlot] = useState(() => read("ae5.platz", 0));
  const [other, setOther] = useState<number[]>(() => read("ae5.andere", Array(10).fill(0)));
  const hearing = useHearing(s);

  useEffect(() => localStorage.setItem("ae5.platz", JSON.stringify(slot)), [slot]);
  useEffect(() => localStorage.setItem("ae5.andere", JSON.stringify(other)), [other]);

  const at = useRef({ mine: s.eq.bandsDb, other, slot });
  at.current = { mine: s.eq.bandsDb, other, slot };
  const swap = useCallback(() => {
    const { mine, other, slot } = at.current;
    bands(other);
    setOther(mine);
    setSlot(1 - slot);
  }, [bands]);
  const copy = useCallback(() => setOther(at.current.mine), []);

  const closed = s.output.outputSelect === 1 && !s.output.frontOn && s.backend === "stock_ca0132";
  const sink = s.pipewire.defaultSinkLabel.replace(/ Analoges Stereo.*| Analog Stereo.*/, "");
  const elsewhere = !s.pipewire.isDefaultSink && s.encoder.mode === "off";

  return (
    <div className="app">
      <TopBar slot={slot} onSlot={swap} onCopy={copy} />
      <div className="stage">
        <EqGraph hearing={hearing} ghost={other} />
        <CrashOverlay />
      </div>
      <SideBar hearing={hearing} openHearing={() => setTab("gehoer")} />
      <div className="hints" aria-live="polite">
        {notice && (
          <div>
            <span>{notice}</span>
            <button className="btn" onClick={() => say(null)}>
              Gut
            </button>
          </div>
        )}
        {closed && (
          <div>
            <span>PipeWire hat den Kopfhörer der AE-5 stummgeschaltet.</span>
            <button className="btn" onClick={() => void run(api.openHeadphonePath)} title="Stellt vorher auf höchstens −40 dB">
              Leise aufmachen
            </button>
          </div>
        )}
        {elsewhere && (
          <div>
            <span>Der Ton läuft gerade über {sink || "ein anderes Gerät"}.</span>
            <button className="btn" onClick={() => void run(api.setDefaultSink)}>
              AE-5 nehmen
            </button>
          </div>
        )}
      </div>
      <section className="dock">
        <nav aria-label="Bereiche">
          {TABS.map(([id, name]) => (
            <button key={id} aria-pressed={tab === id} onClick={() => setTab(id)}>
              {name}
            </button>
          ))}
        </nav>
        <div className="dock-body" data-tab={tab}>
          {tab === "klang" && <Sound />}
          {tab === "kopfhoerer" && <Headphones />}
          {tab === "lautsprecher" && <Speakers />}
          {tab === "dolby" && <Encoder />}
          {tab === "mikrofon" && <Mic />}
          {tab === "licht" && <Light />}
          {tab === "gehoer" && <Ears hearing={hearing} />}
          {tab === "karte" && <Card />}
        </div>
      </section>
    </div>
  );
}

export function App() {
  return (
    <StudioProvider loading={<div className="loading">Karte wird gelesen …</div>}>
      <Studio />
    </StudioProvider>
  );
}
