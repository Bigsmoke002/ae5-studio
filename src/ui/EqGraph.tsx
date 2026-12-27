import { useEffect, useState } from "react";
import { THEMES, ZONES, type Theme } from "../lib/colours";
import type { Fine } from "../lib/fine";
import type { Hearing } from "../lib/hearing";
import { eqAt } from "../lib/loudness";
import { levelled, smoothed, spread, TEN_LABELS, TEN_NAMES, type Sliders } from "../lib/sliders";
import { formatGraphic, running, shape, type SoftEq } from "../lib/softeq";
import { CREATIVE_PRESETS, DRIVER_PRESETS, type EqPreset } from "../lib/presets";
import { useStudio } from "../lib/studio";
import { num, signed } from "../lib/text";
import { Menu, Pick, Seg, Switch } from "./controls";
import { EAR_LOW, EAR_TOP, EarView } from "./EarView";
import { FineView } from "./FineView";
import { History } from "./History";
import { PasteCurve } from "./PasteCurve";
import { Readout } from "./Readout";
import { SliderView } from "./SliderView";
import { Spectrum } from "./Spectrum";

export type View = "eq" | "fein" | "ohr" | "verlauf";
const VIEWS: View[] = ["eq", "fein", "ohr", "verlauf"];
const CHECK_HZ = Array.from({ length: 60 }, (_, i) => 25 * 800 ** (i / 59));

/** Wie die Bereiche beim Mischen heissen */
const Zones = () => (
  <div className="zones" aria-hidden="true">
    {ZONES.map(([name, end], i) => (
      <span key={name} style={{ width: `${(end - (ZONES[i - 1]?.[1] ?? 0)) * 100}%` }}>
        {name}
      </span>
    ))}
  </div>
);

interface Props {
  hearing: Hearing;
  sliders: Sliders;
  ghost: readonly number[];
  view: View;
  onView: (v: View) => void;
  fine: Fine;
  sel: number | null;
  onSel: (i: number | null) => void;
}

const boosts = (eq: SoftEq, rate: number) => CHECK_HZ.map((f) => shape(eq, f, rate));

export function EqGraph({ hearing, sliders, ghost, view, onView, fine, sel, onSel }: Props) {
  const { s, int, say } = useStudio();
  const ear = view === "ohr";
  const inFine = view === "fein";
  const [wide, setWide] = useState(false);
  const [hover, setHover] = useState<number | null>(null);
  const [drawing, setDrawing] = useState(false);
  const [paste, setPaste] = useState(false);
  const range = wide ? 24 : 12;
  const { values: eq, works, thirds, names } = sliders;

  const { settings } = hearing;
  const colour = s.output.directMode && !thirds ? "#6fbfe0" : works ? "#f0a94e" : "#7a7c80";
  const top = Math.max(...eq);

  // Grenze nur zeigen, wo sie im Bild liegt; sonst waere sie ein Strich am Rand.
  const { steady } = hearing;
  const base = hearing.bands;
  const line = thirds ? sliders.hz.map((hz, i) => (works ? eq[i] : 0) + eqAt(steady.line.map((v, k) => v - (base?.[k] ?? 0)), hz)) : steady.line;
  /** Welcher der zehn Bereiche gehoert zu diesem Regler? */
  const part = (i: number) => (thirds ? Math.floor(i / 3) : i);
  const tooLoud = steady.headroom <= 0;
  const showLimit = hearing.applies && settings.showLine && (tooLoud || line.some((v) => v < range));
  const over = tooLoud ? eq.map((v, i) => v - line[i]) : [];
  const worst = over.length ? over.indexOf(Math.max(...over)) : -1;

  // Gemessen ist besser als gerechnet: hinter dem DSP sieht man, ob wirklich abgeschnitten wird.
  const soft = s.softEqActive && running(s.softEq) ? s.softEq.preamp + Math.max(0, ...boosts(s.softEq, fine.rate)) : 0;
  const guess = (sliders.inCard || soft > 0) && hearing.peakDb + (s.output.pcmVolume - 255) * 0.2 + (sliders.inCard ? Math.max(0, ...s.eq.bandsDb) : 0) + soft > 0.5;
  const clip = hearing.measured ? hearing.clipped : guess;
  // Die 30 Regler werden vorher schon gesenkt. Uebersteuert es trotzdem, liegt es nicht an ihnen.
  const byCurve = works && top > 0 && !(thirds && settings.autoPreamp);
  const lower = () => {
    if (byCurve) {
      sliders.set(eq.map((b) => b - top));
      say(`Ganze Kurve um ${num(top, top % 1 ? 1 : 0)} dB gesenkt. Der Klang bleibt gleich, es wird leiser.`);
    } else {
      int("pcm_volume", Math.max(0, s.output.pcmVolume - 15));
      say("Ton vor der Karte um 3 dB gesenkt.");
    }
  };
  const setPreset = (p: EqPreset, close: () => void) => {
    sliders.take(p.bands);
    close();
  };

  const measured = hearing.phone.id !== "eigener";
  useEffect(() => {
    if (!drawing) return;
    const press = (e: KeyboardEvent) => e.key === "Escape" && setDrawing(false);
    document.addEventListener("keydown", press);
    return () => document.removeEventListener("keydown", press);
  }, [drawing]);

  let info = "";
  if (ear) {
    const c = hearing.now;
    if (!hearing.applies) info = "";
    else if (hover !== null)
      info = `${TEN_NAMES[hover]}: ${num(c.octaves[hover])} dB(A), Grenze ${num(steady.caps[hover])}. ${hearing.phone.name}: ${signed(Math.round(hearing.tone[hover]))} dB gegenüber neutral.`;
    else info = `Zusammen ${num(c.total)} dB(A), ${!hearing.playing ? "bei typischer Musik" : hearing.measured ? "gemessen nach den Effekten" : "ohne die Effekte gerechnet"}. Rot gestrichelt: Grenze`;
  } else if (hover !== null && hearing.applies) {
    const room = line[hover] - eq[hover];
    const loud = `${num(steady.octaves[part(hover)])} dB(A)`;
    info = `${names[hover]}: ${thirds ? `${signed(eq[hover])} dB. Bereich um ${TEN_NAMES[part(hover)]}: ${loud}` : loud}. ${
      tooLoud ? (over[hover] >= 0.5 ? `Hier ${num(over[hover])} dB weniger.` : "Hier passt es.") : room > 24 ? "Viel Luft nach oben." : `Darf noch ${num(room)} dB höher.`
    }`;
  } else if (hover !== null && thirds) info = `${names[hover]}: ${signed(eq[hover])} dB`;
  else if (drawing && view === "eq") info = "Mit gedrückter Maustaste über das Bild ziehen. Strg+Z nimmt den Strich zurück.";
  else if (showLimit) info = tooLoud ? `Zu laut, am meisten bei ${names[worst]}` : `Rote Linie: ab hier zu laut (${settings.limitDb} dB(A))`;

  if (view === "fein") {
    const f = sel === null ? null : fine.eq.filters[sel];
    info = f
      ? "Ziehen: Frequenz und Stärke. Mausrad: Breite. Entf löscht."
      : tooLoud && hearing.applies
        ? `Zu laut, am meisten bei ${names[worst]}`
        : "Doppelklick ins Bild setzt einen Filter.";
  } else if (view === "verlauf") info = "Oben ist jetzt, unten vor zehn Sekunden";

  return (
    <main className="graph">
      {ear && <EarView hearing={hearing} onHover={setHover} />}
      {view === "verlauf" && (
        <div className="graph-area">
          <History theme={settings.theme} />
          <Readout />
        </div>
      )}
      {(view === "eq" || inFine) && (
        <div className="graph-area">
          <Spectrum theme={settings.theme} before={settings.showBefore} peaks={settings.showPeaks} />
          <Zones />
          {inFine ? (
            <FineView hearing={hearing} fine={fine} sel={sel} onSel={onSel} range={range} />
          ) : (
            <SliderView hearing={hearing} fine={fine} sliders={sliders} ghost={ghost} range={range} colour={colour} drawing={drawing} limit={showLimit ? line : null} tooLoud={tooLoud} onHover={setHover} />
          )}
          <Readout />
        </div>
      )}

      <div className="graph-top">
        <div className="graph-tools">
          <Seg label="Ansicht" hideLabel options={["EQ", "Feiner EQ", "Am Ohr", "Verlauf"]} value={VIEWS.indexOf(view)} onPick={(i) => (setHover(null), onView(VIEWS[i]))} />
          {inFine && (
            <button className="switch" aria-pressed={fine.eq.on} onClick={() => fine.change({ on: !fine.eq.on })}>
              <i className="pill" />
              <span>Feiner EQ an</span>
            </button>
          )}
          {view === "eq" && (
            <button className="switch" aria-pressed={works} onClick={() => sliders.turn(!works)} disabled={s.output.directMode && !thirds}>
              <i className="pill" />
              <span>EQ an</span>
            </button>
          )}
          {view === "eq" && (
            <Seg label="Anzahl der Regler" hideLabel options={["10", "30"]} value={thirds ? 1 : 0} onPick={(i) => sliders.mode(i === 1)} title="10 Regler rechnet die Karte selbst. 30 Regler, drei je Oktave, rechnet PipeWire davor. Jede Seite merkt sich ihre Kurve." />
          )}
          {(view === "eq" || inFine) && (
            <button className="btn" onClick={() => setWide(!wide)} title="Bereich der Skala">
              ±{range} dB
            </button>
          )}
          {view === "eq" && (
            <Menu label="Voreinstellungen" wide>
              {(close) => (
                <div className="menu-cols">
                  {[
                    { head: "Sound Blaster Command", list: CREATIVE_PRESETS },
                    { head: "Linux-Treiber", list: DRIVER_PRESETS },
                  ].map((g) => (
                    <div key={g.head}>
                      <h3>{g.head}</h3>
                      {g.list.map((p) => (
                        <button key={p.name} className="item" onClick={() => setPreset(p, close)}>
                          {p.name}
                        </button>
                      ))}
                    </div>
                  ))}
                </div>
              )}
            </Menu>
          )}
          {view === "eq" && (
            <Menu label="Kurve">
              {(close) => {
                const pick = (text: string, title: string | undefined, act: () => void) => (
                  <button className="item" title={title} onClick={() => (act(), close())}>
                    {text}
                  </button>
                );
                return (
                  <div className="menu-list">
                    {pick("Glätten", "Gleicht jeden Regler etwas an seine Nachbarn an", () => sliders.set(smoothed(eq)))}
                    {pick("Halb so stark", undefined, () => sliders.set(eq.map((v) => v / 2)))}
                    {pick("Umkehren", "Aus Anheben wird Absenken und umgekehrt", () => sliders.set(eq.map((v) => -v)))}
                    {thirds && (
                      <>
                        {pick("Kurve der zehn Regler nehmen", undefined, () => sliders.take30(spread(s.eq.bandsDb)))}
                        {measured && (
                          <>
                            <h3>{hearing.phone.name} ausgleichen</h3>
                            {pick("Neutral", "Aus drei veröffentlichten Messungen gerechnet. Den Kopfhörer wählst du unter „Gehör“.", () => sliders.take30(levelled(hearing.phone, 0)))}
                            {pick("Neutral mit mehr Bass", "Wie „Neutral“, dazu bis zu 5 dB mehr unter 100 Hz", () => sliders.take30(levelled(hearing.phone, 5)))}
                          </>
                        )}
                        <h3>Als Text</h3>
                        {pick("Einfügen …", "Kurven von AutoEq oder Equalizer APO", () => setPaste(true))}
                        {pick("Kopieren", undefined, () => void navigator.clipboard.writeText(formatGraphic(eq)).then(() => say("Kurve als Text kopiert."), () => say("Kopieren ging nicht.")))}
                      </>
                    )}
                  </div>
                );
              }}
            </Menu>
          )}
          {view === "eq" && (
            <button className="btn" aria-pressed={drawing} onClick={() => setDrawing(!drawing)} title="Die Kurve mit der Maus malen, statt jeden Regler einzeln zu ziehen">
              Zeichnen
            </button>
          )}
          {!ear && (
            <Menu label="Anzeige">
              {() => (
                <div className="lines">
                  <Pick label="Farben" width={150} options={THEMES} value={settings.theme} onPick={(theme) => hearing.set({ theme: theme as Theme })} />
                  {view !== "verlauf" && (
                    <>
                      <Switch label="Höchste Werte halten" swatch="peaks" on={settings.showPeaks} onFlip={(showPeaks) => hearing.set({ showPeaks })} />
                      <Switch label="Ton vor der Karte" swatch="before" on={settings.showBefore} onFlip={(showBefore) => hearing.set({ showBefore })} />
                      <Switch label="Gemessene Wirkung" swatch="effect" on={settings.showEffect} onFlip={(showEffect) => hearing.set({ showEffect })} />
                      {!inFine && <Switch label="Ab hier zu laut" swatch="limit" on={settings.showLine} onFlip={(showLine) => hearing.set({ showLine })} />}
                      <p>
                        <i className="swatch" data-line={inFine ? "fine" : "curve"} /> {inFine ? "alle Filter zusammen" : "EQ, eingestellt"}
                      </p>
                      <p>
                        <i className="swatch" data-line="ghost" /> {inFine ? "der EQ mit den Reglern" : "die andere Kurve"}
                      </p>
                    </>
                  )}
                </div>
              )}
            </Menu>
          )}
        </div>
        {clip && (
          <button className="btn btn-warn graph-clip" onClick={lower}>
            Übersteuert{hearing.measured ? "" : " wohl"}, {byCurve ? `EQ um ${num(top, top % 1 ? 1 : 0)} dB senken` : "3 dB leiser machen"}
          </button>
        )}
        <div className="graph-info">{info}</div>
      </div>

      <div className="graph-hz" data-many={(view === "eq" && thirds) || undefined} style={{ gridTemplateColumns: `repeat(${view === "eq" ? eq.length : 10}, minmax(0, 1fr))` }}>
        {(view === "eq" ? sliders.labels : TEN_LABELS).map((f) => (
          <span key={f}>{f}</span>
        ))}
      </div>
      <div className="graph-db" aria-hidden="true">
        {view === "verlauf" ? (
          <>
            <span style={{ top: 10 }}>jetzt</span>
            <span style={{ top: "calc(50% - 8px)" }}>5 s</span>
            <span style={{ bottom: 2 }}>10 s</span>
          </>
        ) : ear ? (
          [100, 80, 60, 40, 20].map((d) => (
            <span key={d} style={{ top: `calc(${((EAR_TOP - d) / (EAR_TOP - EAR_LOW)) * 100}% - 8px)` }}>
              {d}
            </span>
          ))
        ) : (
          <>
            <span style={{ top: 10 }}>+{range}</span>
            <span style={{ top: "calc(25% - 8px)" }}>+{range / 2}</span>
            <span style={{ top: "calc(50% - 8px)" }}>0</span>
            <span style={{ top: "calc(75% - 8px)" }}>−{range / 2}</span>
            <span style={{ bottom: 2 }}>−{range}</span>
          </>
        )}
      </div>
      {paste && <PasteCurve into="sliders" fine={fine} sliders={sliders} onClose={() => setPaste(false)} />}
    </main>
  );
}
