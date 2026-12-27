import { useRef, useState } from "react";
import { dotColour, THEMES, ZONES, type Theme } from "../lib/colours";
import type { Fine } from "../lib/fine";
import type { Hearing } from "../lib/hearing";
import { shape, type SoftEq } from "../lib/softeq";
import { CREATIVE_PRESETS, DRIVER_PRESETS, type EqPreset } from "../lib/presets";
import { useStudio } from "../lib/studio";
import { num, signed } from "../lib/text";
import { EQ_LABELS } from "../types/ae5";
import { Menu, Pick, Seg, Switch } from "./controls";
import { calm, effectPath, H, points, smooth, W } from "./curve";
import { useDrag } from "./drag";
import { EAR_LOW, EAR_TOP, EarView } from "./EarView";
import { FineView } from "./FineView";
import { History } from "./History";
import { Readout } from "./Readout";
import { Spectrum } from "./Spectrum";

export type View = "eq" | "fein" | "ohr" | "verlauf";
const VIEWS: View[] = ["eq", "fein", "ohr", "verlauf"];
/** Mitten der zehn Regler auf der Achse */
const CHECK_HZ = Array.from({ length: 60 }, (_, i) => 25 * 800 ** (i / 59));
const CENTRE = Array.from({ length: 10 }, (_, i) => (i + 0.5) / 10);

export const NAMES = ["31 Hz", "62 Hz", "125 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "4 kHz", "8 kHz", "16 kHz"];

function Band({ i, db, range, colour, height, onHover }: { i: number; db: number; range: number; colour: string; height: () => number; onHover: (i: number | null) => void }) {
  const { band } = useStudio();
  const drag = useDrag({ value: db, min: -range, max: range, step: 1, travel: height, onChange: (v) => band(i, v), reset: 0 });
  const y = `${50 - (Math.max(-range, Math.min(range, db)) / range) * 50}%`;
  return (
    <div {...drag} className="band" aria-label={`EQ ${NAMES[i]}`} aria-valuetext={`${signed(db)} dB`} onPointerEnter={() => onHover(i)} onPointerLeave={() => onHover(null)} onFocus={() => onHover(i)} onBlur={() => onHover(null)}>
      <span className="band-dot" style={{ top: y, borderColor: colour }} />
      <span className="band-text" data-under={db < 0 || undefined} style={{ top: y }}>
        {signed(db)}
      </span>
    </div>
  );
}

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
  ghost: number[];
  view: View;
  onView: (v: View) => void;
  fine: Fine;
  sel: number | null;
  onSel: (i: number | null) => void;
}

const boosts = (eq: SoftEq, rate: number) => CHECK_HZ.map((f) => shape(eq, f, rate));

export function EqGraph({ hearing, ghost, view, onView, fine, sel, onSel }: Props) {
  const { s, bool, int, bands, say } = useStudio();
  const ear = view === "ohr";
  const inFine = view === "fein";
  const [wide, setWide] = useState(false);
  const [hover, setHover] = useState<number | null>(null);
  const area = useRef<HTMLDivElement>(null);
  const range = wide ? 24 : 12;
  const eq = s.eq.bandsDb;
  const stock = s.backend === "stock_ca0132";
  const works = s.eq.enabled && (s.sbx.enabled || !stock) && !s.output.directMode;

  const { settings } = hearing;
  const colour = s.output.directMode ? "#6fbfe0" : works ? "#f0a94e" : "#7a7c80";
  const curve = points(eq, range);
  const top = Math.max(...eq);

  // Grenze nur zeigen, wo sie im Bild liegt; sonst waere sie ein Strich am Rand.
  const { steady } = hearing;
  const cut = steady.line.map((v) => Math.max(-range * 1.2, Math.min(range * 1.2, v)));
  const tooLoud = steady.headroom <= 0;
  const showLimit = hearing.applies && settings.showLine && (tooLoud || steady.line.some((v) => v < range));
  const limit = points(cut, range);
  const over = tooLoud ? eq.map((v, i) => v - steady.line[i]) : [];
  const worst = over.length ? over.indexOf(Math.max(...over)) : -1;

  // Gemessen ist besser als gerechnet: hinter dem DSP sieht man, ob wirklich abgeschnitten wird.
  const soft = s.softEqActive && s.softEq.on ? s.softEq.preamp + Math.max(0, ...boosts(s.softEq, fine.rate)) : 0;
  const guess = (works || soft > 0) && hearing.peakDb + (s.output.pcmVolume - 255) * 0.2 + (works ? Math.max(0, top) : 0) + soft > 0.5;
  const clip = hearing.measured ? hearing.clipped : guess;
  const lower = () => {
    if (works && top > 0) {
      bands(eq.map((b) => Math.max(-24, b - top)));
      say(`Ganze Kurve um ${top} dB gesenkt. Der Klang bleibt gleich, es wird leiser.`);
    } else {
      int("pcm_volume", Math.max(0, s.output.pcmVolume - 15));
      say("Ton vor der Karte um 3 dB gesenkt.");
    }
  };
  const effect = settings.showEffect && hearing.effect ? effectPath(hearing.effect, range) : "";
  const setPreset = (p: EqPreset, close: () => void) => {
    bands(p.bands.map((b) => Math.round(b)));
    if (!s.eq.enabled) bool("eq_enabled", true);
    if (stock && !s.sbx.enabled) bool("sbx_enabled", true);
    close();
  };

  let info = "";
  if (ear) {
    const c = hearing.now;
    if (!hearing.applies) info = "";
    else if (hover !== null)
      info = `${NAMES[hover]}: ${num(c.octaves[hover])} dB(A), Grenze ${num(steady.caps[hover])}. ${hearing.phone.name}: ${signed(Math.round(hearing.tone[hover]))} dB gegenüber neutral.`;
    else info = `Zusammen ${num(c.total)} dB(A), ${!hearing.playing ? "bei typischer Musik" : hearing.measured ? "gemessen nach den Effekten" : "ohne die Effekte gerechnet"}. Rot gestrichelt: Grenze`;
  } else if (hover !== null && hearing.applies) {
    const room = steady.line[hover] - eq[hover];
    info = `${NAMES[hover]}: ${num(steady.octaves[hover])} dB(A). ${
      tooLoud ? (over[hover] >= 0.5 ? `Hier ${num(over[hover])} dB weniger.` : "Hier passt es.") : room > 24 ? "Viel Luft nach oben." : `Darf noch ${num(room)} dB höher.`
    }`;
  } else if (showLimit) info = tooLoud ? `Zu laut, am meisten bei ${NAMES[worst]}` : `Rote Linie: ab hier zu laut (${settings.limitDb} dB(A))`;

  if (view === "fein") {
    const f = sel === null ? null : fine.eq.filters[sel];
    info = f
      ? "Ziehen: Frequenz und Stärke. Mausrad: Breite. Entf löscht."
      : tooLoud && hearing.applies
        ? `Zu laut, am meisten bei ${NAMES[worst]}`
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
        <div className="graph-area" ref={area}>
          <Spectrum theme={settings.theme} before={settings.showBefore} peaks={settings.showPeaks} />
          <Zones />
          {inFine ? (
            <FineView hearing={hearing} fine={fine} sel={sel} onSel={onSel} range={range} />
          ) : (
            <>
              <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden="true">
                <path className="grid" d="M50 0V500M150 0V500M250 0V500M350 0V500M450 0V500M550 0V500M650 0V500M750 0V500M850 0V500M950 0V500M0 62H1000M0 125H1000M0 187H1000M0 312H1000M0 375H1000M0 437H1000" />
                <path className="zero" d="M0 250H1000" />
                <path className="ghost" d={smooth(points(ghost, range))} />
                {showLimit && tooLoud && <path className="over" d={`${smooth(curve)} ${calm([...limit].reverse(), "L")}Z`} />}
                <path d={smooth(curve)} className="curve" stroke={colour} />
                {effect && <path className="effect" d={effect} />}
                {showLimit && <path className="limit" d={calm(limit)} />}
              </svg>
              <div className="bands">
                {eq.map((db, i) => (
                  <Band key={i} i={i} db={db} range={range} colour={works ? dotColour(settings.theme, CENTRE[i]) : colour} height={() => area.current?.clientHeight ?? 400} onHover={setHover} />
                ))}
              </div>
            </>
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
            <button className="switch" aria-pressed={works} onClick={() => (works ? bool("eq_enabled", false) : (bool("eq_enabled", true), stock && bool("sbx_enabled", true)))} disabled={s.output.directMode}>
              <i className="pill" />
              <span>EQ an</span>
            </button>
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
                        <i className="swatch" data-line="ghost" /> {inFine ? "der EQ in der Karte" : "die andere Kurve"}
                      </p>
                    </>
                  )}
                </div>
              )}
            </Menu>
          )}
          {clip && (
            <button className="btn btn-warn" onClick={lower}>
              Übersteuert{hearing.measured ? "" : " wohl"}, {works && top > 0 ? `EQ um ${top} dB senken` : "3 dB leiser machen"}
            </button>
          )}
        </div>
        <div className="graph-info">{info}</div>
      </div>

      <div className="graph-hz">
        {EQ_LABELS.map((f) => (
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
    </main>
  );
}
