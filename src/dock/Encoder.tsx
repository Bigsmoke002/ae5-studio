import { api } from "../lib/api";
import { useStudio } from "../lib/studio";
import { Seg, Stack, Switch } from "../ui/controls";
import { NeedsDriver } from "./NeedsDriver";

const MODES = ["off", "ac3", "dts", "fx"];
const RATE = { ac3: [448, 640], dts: [768, 1509] };

export function Encoder() {
  const { s, bool, run } = useStudio();
  const { encoder: e, output: o, capabilities: can } = s;
  const start = (mode: string, rate: number, upmix: boolean) => void run(() => api.setSurroundEncoder(mode, rate, upmix));
  const rates = e.mode === "dts" ? RATE.dts : RATE.ac3;
  const packed = e.mode === "ac3" || e.mode === "dts";
  const text = {
    off: "Packt den Ton in Echtzeit für einen Receiver am optischen Ausgang. Solange es läuft, ist der 5.1-Ausgang der App die Standardausgabe.",
    ac3: "Der Receiver sollte jetzt „Dolby Digital“ anzeigen. Beim Ausschalten kommt die vorige Ausgabe zurück.",
    dts: "Der Receiver sollte jetzt „DTS“ anzeigen. Beim Ausschalten kommt die vorige Ausgabe zurück.",
    fx: "Der fertig bearbeitete Ton der Karte, mit EQ und Effekten, geht zusätzlich in Stereo auf den optischen Ausgang.",
  }[e.mode as "off"];
  return (
    <>
      <Stack>
        <Seg
          label="Optischer Ausgang sendet"
          options={["Normal", "Dolby Digital Live", "DTS Connect", "Effekte in Stereo"]}
          value={Math.max(0, MODES.indexOf(e.mode))}
          disabled={(i) => (i === 1 && !e.ac3Available) || (i === 2 && !e.dtsAvailable) || (i === 3 && s.backend !== "stock_ca0132")}
          onPick={(i) => {
            const mode = MODES[i];
            const list = mode === "dts" ? RATE.dts : RATE.ac3;
            start(mode, list.includes(e.bitrateKbps) ? e.bitrateKbps : list[1], e.upmixStereo);
          }}
        />
        <p className={e.lastError ? "bad" : "dim"} style={{ maxWidth: 520 }}>
          {e.lastError ?? text}
        </p>
      </Stack>
      <Seg label="Bitrate" options={rates.map((r) => `${r} kbit/s`)} value={Math.max(0, rates.indexOf(e.bitrateKbps))} disabled={!packed} onPick={(i) => start(e.mode, rates[i], e.upmixStereo)} />
      <Stack>
        <Switch label="Stereo auf 5.1 verteilen" on={e.upmixStereo} disabled={!packed} onFlip={(v) => start(e.mode, e.bitrateKbps, v)} title="Macht aus Musik in Stereo einen Raumklang" />
        <Switch label="Optischer Ausgang" on={o.opticalOut} disabled={packed || e.mode === "fx"} onFlip={(v) => bool("optical_out", v)} />
        <Switch label="Immer als PCM melden" on={o.opticalDefaultPcm} onFlip={(v) => bool("optical_default_pcm", v)} title="Für Receiver, die sonst stumm bleiben" />
      </Stack>
      <NeedsDriver show={!can.opticalMirror}>
        <Switch label="Optisch spiegeln" on={o.opticalMirror} disabled={!can.opticalMirror} onFlip={(v) => bool("optical_mirror", v)} title="Derselbe Ton gleichzeitig analog und optisch" />
      </NeedsDriver>
    </>
  );
}
