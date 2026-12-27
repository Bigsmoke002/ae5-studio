import { useState } from "react";
import { api } from "../lib/api";
import { useStudio } from "../lib/studio";
import { hz, num } from "../lib/text";
import { Knob, Seg, Stack, Switch } from "../ui/controls";
import { NeedsDriver } from "./NeedsDriver";

/** Reihenfolge wie im Raum: vorn links, Mitte, vorn rechts, dann hinten. n = Nummer der Karte */
const ROOM = [
  { n: 0, name: "Vorn links", ch: "front-left" },
  { n: 2, name: "Mitte", ch: "front-center" },
  { n: 1, name: "Vorn rechts", ch: "front-right" },
  { n: 4, name: "Hinten links", ch: "rear-left" },
  { n: 3, name: "Bass", ch: "lfe" },
  { n: 5, name: "Hinten rechts", ch: "rear-right" },
];

export function Speakers() {
  const { s, bool, int, pick, distance, say, run } = useStudio();
  const [testing, setTesting] = useState<number | null>(null);
  const { output: o, capabilities: can } = s;
  const cfg = o.surroundConfig;
  const hasRear = cfg >= 2;
  const hasSub = cfg === 1 || cfg === 3 || cfg === 4;
  const level = (v: number) => `${num(v - 90)} dB`;
  const test = (n: number) => {
    setTesting(n);
    api
      .playChannelTest(n)
      .catch((e) => say(String(e)))
      .finally(() => setTesting(null));
  };
  // Bewegt beide Seiten gemeinsam, der Unterschied zwischen links und rechts bleibt.
  const front = Math.max(...o.frontVol);
  const strip = { min: 30, max: 99, reset: 90 };
  return (
    <>
      <Stack>
        <Seg label="Aufstellung" options={o.surroundConfigOptions} value={cfg} onPick={(i) => pick("surround_config", i)} />
        <div className="room" role="group" aria-label="Kanäle testen">
          {ROOM.map((r) => (
            <button key={r.n} className="btn" disabled={testing !== null || !s.pipewire.sinkChannels.includes(r.ch)} aria-pressed={testing === r.n} onClick={() => test(r.n)} title="Leises Rauschen auf diesem Lautsprecher">
              {r.name}
            </button>
          ))}
        </div>
      </Stack>
      <Knob label="Vorn" {...strip} value={front} text={level(front)} on={o.frontOn} onChange={(v) => int("front_vol", o.frontVol.map((side) => Math.max(0, side + v - front)))} onToggle={(v) => (v && o.outputSelect === 1 ? void run(api.openHeadphonePath) : bool("front_on", v))} title="Gilt auch für den Kopfhörer, beide hängen am selben Wandler" />
      <Knob label="Hinten" {...strip} value={o.surroundVol[0]} text={level(o.surroundVol[0])} on={o.surroundOn} off={!hasRear} onChange={(v) => int("surround_vol", [v, v])} onToggle={(v) => bool("surround_ch_on", v)} />
      <Knob label="Mitte" {...strip} value={o.centerVol} text={level(o.centerVol)} on={o.centerOn} off={cfg !== 4} onChange={(v) => int("center_vol", v)} onToggle={(v) => bool("center_on", v)} />
      <Knob label="Bass" {...strip} value={o.lfeVol} text={level(o.lfeVol)} on={o.lfeOn} off={!hasSub} onChange={(v) => int("lfe_vol", v)} onToggle={(v) => bool("lfe_on", v)} />
      <Knob
        label="Bass umleiten"
        min={20}
        max={300}
        step={10}
        value={o.bassRedirectionCrossover}
        text={hz(o.bassRedirectionCrossover)}
        on={o.bassRedirection}
        reset={80}
        onChange={(v) => int("bass_redirect_xover", v)}
        onToggle={(v) => bool("bass_redirect", v)}
        title="Alles darunter geht an den Subwoofer"
      />
      <Stack>
        <Switch label="Vorn mit vollem Bass" on={o.fullRangeFront} onFlip={(v) => bool("full_range_front", v)} />
        <Switch label="Hinten mit vollem Bass" on={o.fullRangeRear} onFlip={(v) => bool("full_range_rear", v)} />
      <NeedsDriver show={!can.speakerDistances}>
        <Switch label="Räumlich über Line-Out" on={o.lineOutVirtualization} disabled={!can.lineOutVirtualization} onFlip={(v) => bool("line_virt", v)} />
        <p className="dim">Abstände in cm</p>
        <div className="room">
          {ROOM.map((r) => (
            <label key={r.n} title={`Abstand ${r.name}`}>
              <input type="number" min={0} max={200} value={o.speakerDistancesCm[r.n]} disabled={!can.speakerDistances} aria-label={`Abstand ${r.name} in Zentimetern`} onChange={(e) => distance(r.n, Math.max(0, Math.min(200, Number(e.target.value))))} />
            </label>
          ))}
        </div>
      </NeedsDriver>
      </Stack>
    </>
  );
}
