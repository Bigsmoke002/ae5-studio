import { useState } from "react";
import { useStudio } from "../lib/studio";
import { de, num } from "../lib/text";
import { Listen, ListenSwitch } from "./Listen";
import { Knob, Pick, Seg, Stack, Switch } from "../ui/controls";

/** Oben die Wahl, dahinter die Regler: beides zusammen passt nicht in den Bereich. */
export function Mic() {
  const [view, setView] = useState(0);
  return (
    <>
      <Stack>
        <Seg hideLabel label="Ansicht" options={["Mithören", "AE-5-Eingang"]} value={view} onPick={setView} />
        {view === 0 ? <ListenSwitch /> : <Meter />}
      </Stack>
      {view === 0 ? <Listen /> : <CardInput />}
    </>
  );
}

function Meter() {
  const { s, bool } = useStudio();
  return (
    <Switch
      label="App misst mit"
      on={s.dspMeter}
      onFlip={(v) => bool("dsp_meter", v)}
      title="Über „What U Hear“ sieht die App, was EQ und Effekte wirklich tun. Zum Aufnehmen mit OBS oder arecord ausschalten, es kann immer nur ein Programm zugreifen."
    />
  );
}

function CardInput() {
  const { s, bool, int, pick } = useStudio();
  const { mic: m } = s;
  const level = (v: number) => `${num(v - 90)} dB`;
  const off = !m.infxEnabled;
  const line = m.inputSource === 1;
  return (
    <>
      <Knob label="Mikrofon" min={50} max={99} value={m.captureVolume} text={level(m.captureVolume)} on={!m.captureMuted} reset={90} onChange={(v) => int("capture_vol", v)} onToggle={(v) => bool("capture_mute", !v)} />
      <Stack>
        <Seg label="Eingang" options={m.inputSourceOptions.map(de)} value={m.inputSource} onPick={(i) => pick("input_source", i)} />
        <Seg label="Vorverstärkung" options={m.micBoostOptions.map((t) => t.replace(/^\+/, "").replace(/(\d)dB/, "$1 dB"))} value={m.micBoost} onPick={(i) => pick("mic_boost", i)} />
      </Stack>
      <Stack>
        <Switch label="Stimmeffekte" on={m.infxEnabled} disabled={line} onFlip={(v) => bool("infx_enabled", v)} title={line ? "Am Line-Eingang schaltet die Karte alle Effekte ab" : "Hauptschalter für alles rechts davon"} />
        <Switch label="Rauschen filtern" on={m.noiseReduction} disabled={off || line} onFlip={(v) => bool("noise_reduction", v)} />
        <Pick label="Stimme" width={130} value={String(m.voiceFx)} disabled={off || line} options={m.voiceFxOptions.map((t, i) => ({ value: String(i), text: de(t) }))} onPick={(v) => pick("voice_fx", Number(v))} />
      </Stack>
      <Knob label="Voice Focus" min={20} max={180} step={5} value={m.wedgeAngle} text={`${m.wedgeAngle}°`} on={m.voiceFocus} off={off || line} reset={90} onChange={(v) => int("wedge_angle", v)} onToggle={(v) => bool("voice_focus", v)} title="Nur Schall aus diesem Winkel aufnehmen. Wirkt mit zwei Mikrofonkapseln." />
      <Knob label="Pegel ausgleichen" unit="%" min={0} max={100} value={m.svmLevel} on={m.micSvm} off={off || line} reset={74} onChange={(v) => int("svm_level", v)} onToggle={(v) => bool("mic_svm", v)} />
      {s.backend === "sb_ae9_drv" && <Knob label="Rauschfilter" unit="%" min={0} max={100} value={m.noiseReductionLevel} onChange={(v) => int("noise_reduction_level", v)} />}
    </>
  );
}
