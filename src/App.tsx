import { memo, useCallback, useEffect, useRef, useState } from "react";
import { Card as CardPanel } from "./dock/Card";
import { Ears } from "./dock/Ears";
import { FineEq } from "./dock/FineEq";
import { Measure } from "./dock/Measure";
import { Tech } from "./dock/Tech";
import { Encoder as EncoderPanel } from "./dock/Encoder";
import { Headphones as HeadphonesPanel } from "./dock/Headphones";
import { Light as LightPanel } from "./dock/Light";
import { Mic as MicPanel } from "./dock/Mic";
import { Programs } from "./dock/Programs";
import { Sound as SoundPanel } from "./dock/Sound";
import { Speakers as SpeakersPanel } from "./dock/Speakers";
import { api } from "./lib/api";
import { useFine } from "./lib/fine";
import { useHearing } from "./lib/hearing";
import { useSliders } from "./lib/sliders";
import { StudioProvider, useStudio } from "./lib/studio";
import { useTone } from "./lib/tone";
import { useUndo } from "./lib/undo";
import { CrashOverlay } from "./ui/CrashOverlay";
import { EqGraph, type View } from "./ui/EqGraph";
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
  ["fein", "Feiner EQ"],
  ["programme", "Programme"],
  ["kopfhoerer", "Kopfhörer"],
  ["lautsprecher", "Lautsprecher"],
  ["dolby", "Dolby & DTS"],
  ["mikrofon", "Mikrofon"],
  ["licht", "Licht"],
  ["gehoer", "Gehör"],
  ["messen", "Messen"],
  ["technik", "Technik"],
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
  const { s, bool, int, notice, say, run } = useStudio();
  const [tab, openTab] = useState<Tab>("klang");
  const [view, setView] = useState<View>("eq");
  const [sel, setSel] = useState<number | null>(null);
  const hearing = useHearing(s);
  const fine = useFine(hearing);
  const sliders = useSliders(fine);
  // Kurve A und B gibt es fuer zehn und fuer 30 Regler getrennt.
  const many = sliders.thirds ? 1 : 0;
  const [slots, setSlots] = useState(() => [read("ae5.platz", 0), read("ae5.platz30", 0)]);
  const [others, setOthers] = useState<number[][]>(() => [read("ae5.andere", Array(10).fill(0)), read("ae5.andere30", Array(30).fill(0))]);
  const tone = useTone();
  useUndo();

  // Bild und Bereich des feinen EQ gehoeren zusammen.
  const setTab = (t: Tab) => {
    openTab(t);
    if (t === "fein") setView("fein");
    else if (t === "klang" && view === "fein") setView("eq");
  };
  const pickView = (v: View) => {
    setView(v);
    if (v === "fein") openTab("fein");
    else if (v === "eq" && tab === "fein") openTab("klang");
  };

  // "Automatisch leiser": erst wenn das Mittel zwei Sekunden lang ueber der Grenze liegt
  const hot = useRef(0);
  const over = hearing.settings.autoLower && hearing.applies && hearing.playing && hearing.settled ? -hearing.steady.headroom : 0;
  useEffect(() => {
    const now = performance.now();
    if (over < 0.5) hot.current = 0;
    else if (!hot.current) hot.current = now;
    else if (now - hot.current > 2000) {
      hot.current = now;
      const by = Math.ceil(over);
      int("master_volume", Math.max(0, s.output.masterVolume - by));
      say(`Es war zu laut, darum jetzt ${by} dB leiser.`);
    }
  });

  useEffect(() => slots.forEach((v, i) => localStorage.setItem(["ae5.platz", "ae5.platz30"][i], JSON.stringify(v))), [slots]);
  useEffect(() => others.forEach((v, i) => localStorage.setItem(["ae5.andere", "ae5.andere30"][i], JSON.stringify(v))), [others]);

  const put = <T,>(list: T[], v: T) => list.map((x, i) => (i === many ? v : x));
  const at = useRef({ sliders, others, many, put });
  at.current = { sliders, others, many, put };
  const swap = useCallback(() => {
    const { sliders, others, many, put } = at.current;
    sliders.set(others[many]);
    setOthers((o) => put(o, [...sliders.values]));
    setSlots((o) => put(o, 1 - o[many]));
  }, []);
  const copy = useCallback(() => setOthers((o) => at.current.put(o, [...at.current.sliders.values])), []);
  const flat = useCallback(() => at.current.sliders.set(at.current.sliders.values.map(() => 0)), []);

  const closed = s.output.outputSelect === 1 && !s.output.frontOn && s.backend === "stock_ca0132";
  const sink = s.pipewire.defaultSinkLabel.replace(/ Analoges Stereo.*| Analog Stereo.*/, "");
  const elsewhere = !s.pipewire.isDefaultSink && s.encoder.mode === "off";

  return (
    <div className="app">
      <TopBar slot={slots[many]} onSlot={swap} onCopy={copy} onFlat={flat} />
      <div className="stage">
        <EqGraph hearing={hearing} sliders={sliders} ghost={others[many]} view={view} onView={pickView} fine={fine} sel={sel} onSel={setSel} />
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
        {tone.on && (
          <div>
            <span>Der Testton läuft.</span>
            <button className="btn" onClick={() => tone.flip(false)}>
              Aus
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
        {sliders.thirds && sliders.inCard && !s.sbx.scoutMode && (
          <div>
            <span>Zu den 30 Reglern kommt gerade noch der EQ in der Karte dazu.</span>
            <button className="btn" onClick={() => bool("eq_enabled", false)}>
              Ausschalten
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
          {tab === "fein" && <FineEq hearing={hearing} fine={fine} sliders={sliders} sel={sel} onSel={setSel} />}
          {tab === "programme" && <Programs />}
          {tab === "messen" && <Measure tone={tone} />}
          {tab === "technik" && <Tech />}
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
