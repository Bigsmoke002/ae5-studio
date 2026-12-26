import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { useStudio } from "../lib/studio";
import type { RgbZoneConfig } from "../types/ae5";
import { Knob, Pick, Seg, Stack, Switch } from "../ui/controls";
import { HelperHint } from "./HelperHint";

const MOTIONS = ["Solo", "Mood", "Cycle", "Wave", "Pulsate", "Aurora", "AudioReactive"];
const NAMES = ["Fest", "Stimmung", "Zyklus", "Welle", "Puls", "Aurora", "Musik"];
type Rgb = [number, number, number];
const hex = (c: Rgb) => `#${c.map((v) => v.toString(16).padStart(2, "0")).join("")}`;
const rgb = (h: string): Rgb => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)) as Rgb;

export function Light() {
  const { s, rgb: send } = useStudio();
  const [strip, setStrip] = useState(false);
  const r = s.rgb;
  useEffect(() => {
    void api.watchLight(true);
    return () => void api.watchLight(false);
  }, []);
  const zone = strip ? r.external : r.internal;
  const change = (p: Partial<RgbZoneConfig>, master = r.masterEnabled) =>
    strip ? send(master, r.internal, { ...r.external, ...p }) : send(master, { ...r.internal, ...p }, r.external);
  const moving = !["Solo", "Mood"].includes(zone.motion);
  const slots = zone.motion === "Solo" ? 1 : zone.motion === "Mood" ? 5 : zone.motion === "Pulsate" ? 3 : 2;
  const coloured = ["Solo", "Mood", "Wave", "Pulsate"].includes(zone.motion);
  const colours = Array.from({ length: slots }, (_, i): Rgb => zone.colors[i] ?? zone.colors[0] ?? [232, 120, 40]);
  const preview = strip ? r.previewExternal : r.previewInternal;
  const blocked = r.transport === "preview_only" || (strip && r.transport !== "alsa");
  return (
    <>
      <Stack>
        <Seg label="Bereich" hideLabel options={["LEDs auf der Karte", "Streifen"]} value={strip ? 1 : 0} onPick={(i) => setStrip(i === 1)} />
        <div className="leds" aria-label="Vorschau">
          {preview.slice(0, 20).map((c, i) => (
            <i key={i} style={{ background: `rgb(${c.join()})`, boxShadow: `0 0 10px rgb(${c.join()} / .6)` }} />
          ))}
        </div>
        <Switch label="Beleuchtung an" on={r.masterEnabled && zone.enabled} onFlip={(v) => change({ enabled: v }, v || r.masterEnabled)} />
      </Stack>
      <Stack>
        <Seg label="Effekt" options={NAMES} value={Math.max(0, MOTIONS.indexOf(zone.motion))} onPick={(i) => change({ motion: MOTIONS[i], colors: zone.colors })} />
        <div className="colours">
          {coloured ? (
            colours.map((c, i) => (
              <input key={i} type="color" value={hex(c)} aria-label={`Farbe ${i + 1}`} onChange={(e) => change({ colors: colours.map((x, k) => (k === i ? rgb(e.target.value) : x)) })} />
            ))
          ) : (
            <span className="dim">{zone.motion === "AudioReactive" ? "Links Bass, in der Mitte Stimmen, rechts Höhen" : "Eigene Farben hat dieser Effekt nicht"}</span>
          )}
        </div>
      </Stack>
      <Knob label="Helligkeit" unit="%" min={0} max={100} value={zone.brightness} reset={70} onChange={(v) => change({ brightness: v })} />
      <Knob label="Tempo" min={10} max={240} step={5} value={zone.speedBpm} text={`${zone.speedBpm} pro min`} off={!moving || zone.motion === "AudioReactive"} reset={60} onChange={(v) => change({ speedBpm: v })} />
      {strip && <Knob label="Anzahl LEDs" min={1} max={100} value={zone.ledCount} text={String(zone.ledCount)} reset={10} onChange={(v) => change({ ledCount: v })} />}
      <Pick
        label="Richtung"
        width={130}
        value={zone.direction}
        disabled={!["Cycle", "Wave"].includes(zone.motion)}
        options={[
          { value: "left", text: "Nach links" },
          { value: "right", text: "Nach rechts" },
          { value: "bounce", text: "Hin und her" },
        ]}
        onPick={(v) => change({ direction: v })}
      />
      {blocked &&
        (strip ? (
          <p className="dim note">Den Streifen steuert nur ein Treiber mit LED-Unterstützung. Dieser Kernel hat sie noch nicht, die Vorschau zeigt den Effekt trotzdem.</p>
        ) : (
          <HelperHint what="Die LEDs auf der Karte brauchen den Helfer." />
        ))}
    </>
  );
}
