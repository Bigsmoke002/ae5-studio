import { api } from "../lib/api";
import { useStudio } from "../lib/studio";
import { de, num } from "../lib/text";
import { Button, Knob, Pick, Seg, Stack, Switch } from "../ui/controls";
import { NeedsDriver } from "./NeedsDriver";

const RATES = [0, 44100, 48000, 88200, 96000, 192000];
const SIZES = [0, 64, 128, 256, 512, 1024, 2048];

export function Headphones() {
  const { s, bool, int, pick, run } = useStudio();
  const { output: o, pipewire: pw, capabilities: can, jacks } = s;
  const rates = can.directMode ? [...RATES, 384000] : RATES;
  return (
    <>
      <Stack>
        <Seg label="Kopfhörer-Verstärkung" options={o.headphoneGainOptions.map(de)} value={o.headphoneGain} onPick={(i) => pick("hp_gain", i)} title="Mittel ist 3,5 dB lauter als niedrig, hoch 8 dB" />
        <Seg label="DAC-Filter" options={o.dacFilterOptions.map(de)} value={o.dacFilter} onPick={(i) => pick("dac_filter", i)} />
      </Stack>
      <Stack>
        <Switch label="Kopfhörer automatisch erkennen" on={o.autoDetect} onFlip={(v) => bool("auto_detect", v)} title="Beim Einstecken auf Kopfhörer umschalten" />
        <Switch
          label="Kopfhörerweg offen halten"
          on={s.keepFrontOpen}
          disabled={s.backend !== "stock_ca0132"}
          onFlip={(v) => (v && !o.frontOn ? void run(api.openHeadphonePath) : bool("keep_front_open", v))}
          title="PipeWire schaltet auf dieser Karte den Wandler des Kopfhörers stumm. Die App macht ihn dann wieder auf."
        />
        <p className="dim" style={{ maxWidth: 250 }}>
          Kopfhörer {jacks.headphone ? "steckt" : "nicht gesteckt"}, Lautsprecher {jacks.lineOutFront ? "stecken" : "nicht gesteckt"}
        </p>
        <NeedsDriver show={!can.directMode}>
          <Switch label="Direct Mode" on={o.directMode} disabled={!can.directMode} onFlip={(v) => bool("direct_mode", v)} title="Ohne DSP direkt zum Wandler, bis 384 kHz" />
          <Pick label="Kopfhörer-Profil" width={130} value={String(o.headphoneProfile)} disabled={!can.headphoneProfiles} options={o.headphoneProfileOptions.map((t, i) => ({ value: String(i), text: de(t) }))} onPick={(v) => pick("hp_profile", Number(v))} />
        </NeedsDriver>
      </Stack>
      <Stack>
        <Pick
          label="Profil"
          width={220}
          value={pw.activeProfile}
          options={pw.profiles.map((p) => ({ value: p.name, text: p.description }))}
          disabled={!pw.cardName}
          onPick={(v) => void run(() => api.setPipeWireProfile(pw.cardName, v))}
        />
        <Pick
          label="Abtastrate"
          width={220}
          value={String(pw.forceRate)}
          options={rates.map((r) => ({ value: String(r), text: r ? `${num(r / 1000, r % 1000 ? 1 : 0)} kHz` : `Automatisch (${num(pw.sampleRate / 1000, pw.sampleRate % 1000 ? 1 : 0)} kHz)` }))}
          onPick={(v) => void run(() => api.setAudioClock(Number(v), undefined))}
        />
        <Pick
          label="Puffer"
          width={220}
          value={String(pw.forceQuantum)}
          options={SIZES.map((n) => ({ value: String(n), text: n ? `${n} (${num((n / pw.sampleRate) * 1000, 1)} ms)` : `Automatisch (${pw.quantum})` }))}
          onPick={(v) => void run(() => api.setAudioClock(undefined, Number(v)))}
        />
        <Button disabled={pw.isDefaultSink} onClick={() => void run(api.setDefaultSink)}>
          {pw.isDefaultSink ? "AE-5 ist Standard" : "Als Standard nehmen"}
        </Button>
      </Stack>
      <Knob label="PCM vor der Karte" min={0} max={255} step={5} value={o.pcmVolume} text={`${num((o.pcmVolume - 255) * 0.2, 1)} dB`} reset={255} onChange={(v) => int("pcm_volume", v)} title="Software-Regler vor dem DSP. Weniger schafft Platz für EQ-Anhebungen." />
    </>
  );
}
