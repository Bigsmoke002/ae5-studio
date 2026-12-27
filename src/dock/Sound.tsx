import { api } from "../lib/api";
import { useStudio } from "../lib/studio";
import { de, hz } from "../lib/text";
import { Button, Knob, Seg, Stack, Switch } from "../ui/controls";

export function Sound() {
  const { s, bool, int, pick, run, say } = useStudio();
  const { sbx, capabilities: can, output } = s;
  const off = !sbx.enabled;
  const speakersWithSub = output.outputSelect === 0 && [1, 3, 4].includes(output.surroundConfig);
  return (
    <>
      <Stack>
        <Button onClick={() => void run(api.onlyEq).then((ok) => ok && say("Alle Effekte sind aus, nur der EQ arbeitet noch."))} title="Schaltet alle Klangeffekte, Crossfeed und die Mikrofon-Effekte aus. Der EQ bleibt.">
          Nur EQ
        </Button>
        <Switch label="Klang-DSP" on={sbx.enabled} onFlip={(v) => bool("sbx_enabled", v)} title="Hauptschalter der Karte. Ohne ihn rechnet auch der EQ nicht." />
        <Switch label="Scout Mode" on={sbx.scoutMode} onFlip={(v) => bool("scout_mode", v)} title="Schritte und leise Geräusche hervorheben. Ausschalten bringt deine Kurve zurück." />
        <Switch
          label="Virtuelles 7.1"
          on={can.headphoneVirtualization ? output.headphoneVirtualization : sbx.surroundOn && sbx.surround >= 67}
          onFlip={(v) => {
            if (can.headphoneVirtualization) return bool("hp_virt", v);
            bool("surround_on", v);
            if (v) {
              int("surround", 67);
              if (off) bool("sbx_enabled", true);
            }
          }}
          title="Räumlicher Klang im Kopfhörer: Surround auf 67 %, wie unter Windows"
        />
      </Stack>
      <Knob label="Surround" unit="%" min={0} max={100} value={sbx.surround} on={sbx.surroundOn} off={off} reset={0} onChange={(v) => int("surround", v)} onToggle={(v) => bool("surround_on", v)} />
      <Knob label="Crystalizer" unit="%" min={0} max={100} value={sbx.crystalizer} on={sbx.crystalizerOn} off={off} reset={0} onChange={(v) => int("crystalizer", v)} onToggle={(v) => bool("crystalizer_on", v)} />
      <Knob
        label="X-Bass"
        unit="%"
        min={0}
        max={100}
        value={sbx.bass}
        on={sbx.bassOn}
        off={off || speakersWithSub}
        reset={0}
        onChange={(v) => int("bass", v)}
        onToggle={(v) => bool("bass_on", v)}
        title={speakersWithSub ? "Mit Subwoofer schaltet der Treiber X-Bass ab" : undefined}
      />
      <Knob label="X-Bass bis" min={10} max={300} step={10} value={sbx.bassCrossover} text={hz(sbx.bassCrossover)} off={off || !sbx.bassOn} reset={80} onChange={(v) => int("bass_crossover", v)} />
      <Knob label="Dialog+" unit="%" min={0} max={100} value={sbx.dialogPlus} on={sbx.dialogPlusOn} off={off} reset={0} onChange={(v) => int("dialog_plus", v)} onToggle={(v) => bool("dialog_plus_on", v)} />
      <Knob
        label="Smart Volume"
        unit="%"
        min={0}
        max={100}
        value={sbx.smartVol}
        on={sbx.smartVolOn}
        off={off || sbx.smartVolMode > 0}
        reset={50}
        onChange={(v) => int("smart_vol", v)}
        onToggle={(v) => bool("smart_vol_on", v)}
        title="Gleicht laute und leise Stellen an. „Laut“ und „Nacht“ haben feste Stärken."
      />
      <Seg label="Smart-Volume-Modus" options={sbx.smartVolModes.map(de)} value={sbx.smartVolMode} onPick={(i) => pick("smart_vol_mode", i)} />
    </>
  );
}
