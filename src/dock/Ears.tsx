import type { Hearing } from "../lib/hearing";
import { hoursText, verdict, weekShare } from "../lib/loudness";
import { useStudio } from "../lib/studio";
import { num } from "../lib/text";
import { NumberField, Seg, Stack, Switch } from "../ui/controls";

const NAMES = ["31 Hz", "62 Hz", "125 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "4 kHz", "8 kHz", "16 kHz"];
const PHONES = ["supermix5", "dt700prox", "eigener"] as const;
const WORD = { ok: "In Ordnung", viel: "An der Grenze", zuviel: "Zu laut" } as const;

export function Ears({ hearing: h }: { hearing: Hearing }) {
  const { s } = useStudio();
  const { settings, now, steady, phone } = h;
  const at = s.output.masterDb + steady.headroom;
  const v = verdict(now.total, settings.limitDb);
  const share = weekShare(h.weekH80, settings.limitDb);
  const fx = s.sbx.enabled && (s.sbx.bassOn || s.sbx.crystalizerOn || s.sbx.surroundOn || s.sbx.smartVolOn || s.sbx.dialogPlusOn);
  return (
    <>
      <Stack>
        <Seg label="Kopfhörer" hideLabel options={["SuperMix 5", "DT 700 PRO X", "Anderer"]} value={PHONES.indexOf(settings.phone)} onPick={(i) => h.set({ phone: PHONES[i] })} />
        {settings.phone === "eigener" ? (
          <>
            <NumberField label="Empfindlichkeit" unit="dB/V" min={70} max={140} value={settings.customDbPerVolt} onSet={(n) => h.set({ customDbPerVolt: n })} />
            <NumberField label="Impedanz" unit="Ω" min={4} max={600} value={settings.customOhm} onSet={(n) => h.set({ customOhm: n })} />
          </>
        ) : (
          <dl>
            <dt>Empfindlichkeit</dt>
            <dd>{num(phone.dbPerVolt, phone.dbPerVolt % 1 ? 1 : 0)} dB bei 1 V</dd>
            <dt>Impedanz</dt>
            <dd>{phone.ohm} Ω</dd>
            <dt>Leistung jetzt</dt>
            <dd>
              {!h.applies ? "0" : now.milliwatt < 0.1 ? "unter 0,1" : num(now.milliwatt, 1)} mW{phone.maxContinuousMw ? ` von ${phone.maxContinuousMw} mW` : ""}
            </dd>
          </dl>
        )}
        <NumberField label="Abgleich" unit="dB" min={-12} max={12} value={settings.offsetDb} onSet={(n) => h.set({ offsetDb: n })} title="Falls du nachgemessen hast und die Schätzung daneben liegt" />
      </Stack>
      <div className="loud">
        <div className="loud-now" data-state={h.applies ? v : undefined}>
          {h.applies ? num(now.total) : "–"} <small>dB(A)</small>
        </div>
        <p>
          <b>{!h.applies ? "Kopfhörer sind gerade aus" : `${WORD[v]}${h.playing ? "" : ", bei typischer Musik"}`}</b>
        </p>
        <p className="dim">{h.applies ? `So laut geht ${hoursText(now.weeklyHours)}` : `Mit Musik wären es bei ${num(s.output.masterDb)} dB rund ${num(now.total)} dB(A)`}</p>
      </div>
      <Stack>
        <dl>
          <dt>Zu laut ab</dt>
          <dd>{at > 0 ? "bei keinem Reglerstand" : at < -99 ? "immer" : `${num(Math.floor(at))} dB am Regler`}</dd>
          <dt>Am lautesten bei</dt>
          <dd>
            {NAMES[steady.loudest]}, {num(steady.octaves[steady.loudest])} dB(A)
          </dd>
          <dt>Letzte 7 Tage</dt>
          <dd>
            {num(share * 100)} % der Menge in {num(h.weekHours, 1)} h
          </dd>
        </dl>
        <div className="bar" data-over={share > 1 || undefined} role="img" aria-label={`${num(share * 100)} Prozent der Wochenmenge`}>
          <i style={{ width: `${Math.min(100, share * 100)}%` }} />
        </div>
        <button className="link" onClick={h.resetWeek}>
          Zähler zurücksetzen
        </button>
      </Stack>
      <Stack>
        <Seg label="Grenze bei 40 h pro Woche" options={["80 dB(A)", "85 dB(A)"]} title="80 empfiehlt die WHO, 85 ist der Wert aus dem Arbeitsschutz" value={settings.limitDb === 85 ? 1 : 0} onPick={(i) => h.set({ limitDb: i ? 85 : 80 })} />
        <Switch label="Automatisch leiser" on={settings.autoLower} onFlip={(autoLower) => h.set({ autoLower })} title="Senkt die Lautstärke von selbst, wenn es länger über der Grenze liegt" />
        <Switch label="Grenze im EQ zeigen" on={settings.showLine} onFlip={(showLine) => h.set({ showLine })} />
        <p className="dim" style={{ maxWidth: 200, fontSize: 13 }}>
          Etwa ±5 dB genau. {h.measured ? "Live nach EQ und Effekten gemessen." : fx ? "X-Bass, Crystalizer und die anderen Effekte zählen gerade nicht mit." : ""}
        </p>
      </Stack>
    </>
  );
}
