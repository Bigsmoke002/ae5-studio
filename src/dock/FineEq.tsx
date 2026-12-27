import { useState } from "react";
import { api } from "../lib/api";
import { xOf } from "../lib/axis";
import { dotColour } from "../lib/colours";
import type { Fine } from "../lib/fine";
import type { Hearing } from "../lib/hearing";
import { formatEq, hasGain, KINDS, MAX_FILTERS, type FilterKind } from "../lib/softeq";
import type { Sliders } from "../lib/sliders";
import { useStudio } from "../lib/studio";
import { num, signed } from "../lib/text";
import { Button, Knob, NumberBox, Seg, Stack, Switch } from "../ui/controls";
import { PasteCurve } from "../ui/PasteCurve";

const START = [
  { kind: "lowShelf", hz: 100, q: 0.7 },
  { kind: "peak", hz: 250, q: 1 },
  { kind: "peak", hz: 1000, q: 1 },
  { kind: "peak", hz: 3500, q: 1.4 },
  { kind: "highShelf", hz: 9000, q: 0.7 },
] as const;

export function FineEq({ hearing, fine, sliders, sel, onSel }: { hearing: Hearing; fine: Fine; sliders: Sliders; sel: number | null; onSel: (i: number | null) => void }) {
  const { s, run, say } = useStudio();
  const [paste, setPaste] = useState(false);
  const { eq } = fine;
  const { autoPreamp, theme } = hearing.settings;
  const full = eq.filters.length >= MAX_FILTERS;
  return (
    <>
      <Stack>
        <Switch label="Feiner EQ" on={eq.on} onFlip={(on) => fine.change({ on })} title="Rechnet in PipeWire, vor der Karte. Der EQ mit den Reglern bleibt davon unberührt." />
        <Switch
          label="Vorher leiser, automatisch"
          on={autoPreamp}
          onFlip={(on) => {
            hearing.set({ autoPreamp: on });
            if (on) fine.change({}, true);
          }}
          title="Senkt vor den Filtern und den 30 Reglern genau so viel, wie die höchste Anhebung ausmacht. So übersteuert nichts."
        />
        <Switch label="Nach dem Anmelden setzen" on={s.softEqLogin} onFlip={(on) => void run(() => api.setSoftEqLogin(on))} title="Setzt den feinen EQ und die 30 Regler gleich nach dem Anmelden, auch ohne die App zu öffnen" />
        <Seg label="Crossfeed für Kopfhörer" options={["Aus", "Leicht", "Mittel", "Stark"]} value={eq.crossfeed} onPick={(crossfeed) => fine.change({ crossfeed, on: crossfeed > 0 || eq.on })} title="Mischt etwas vom linken Kanal nach rechts und umgekehrt, wie bei Lautsprechern. Hilft bei alten Aufnahmen mit harter Trennung." />
      </Stack>
      <Knob label="Vorher" min={-24} max={6} step={0.1} value={eq.preamp} text={`${num(eq.preamp, 1)} dB`} reset={0} off={!eq.on && !eq.bandsOn} disabled={autoPreamp} onChange={(preamp) => fine.change({ preamp }, false)} />
      {eq.filters.length ? (
        <div className="filters" role="table" aria-label="Filter">
          <div className="filter-row filter-head" role="row">
            <span />
            <span />
            <span>Art</span>
            <span>Hz</span>
            <span>dB</span>
            <span>Güte</span>
            <span />
          </div>
          {eq.filters.map((f, i) => (
            <div key={i} className="filter-row" role="row" data-chosen={sel === i || undefined} onPointerDown={() => onSel(i)}>
              <b style={{ borderColor: dotColour(theme, xOf(f.hz)) }}>{i + 1}</b>
              <button aria-pressed={f.on} aria-label={`Filter ${i + 1} an`} onClick={() => fine.patch(i, { on: !f.on })}>
                <i className="pill" data-small />
              </button>
              <select aria-label="Art" value={f.kind} onChange={(e) => fine.patch(i, { kind: e.target.value as FilterKind })}>
                {KINDS.map((k) => (
                  <option key={k.value} value={k.value}>
                    {k.text}
                  </option>
                ))}
              </select>
              <NumberBox label="Frequenz in Hertz" min={20} max={20000} value={f.hz} nudge={(v, by) => v * 2 ** (by / 48)} onSet={(hz) => fine.patch(i, { hz })} />
              {hasGain(f.kind) ? (
                <NumberBox label="Anhebung in Dezibel" min={-24} max={18} value={f.db} text={signed(f.db)} nudge={(v, by) => v + by / 10} onSet={(db) => fine.patch(i, { db })} />
              ) : (
                <span className="dim" />
              )}
              <NumberBox label="Güte" min={0.1} max={20} value={f.q} nudge={(v, by) => v * 1.05 ** by} onSet={(q) => fine.patch(i, { q })} />
              <button
                className="remove"
                aria-label={`Filter ${i + 1} löschen`}
                title="Löschen"
                onClick={() => {
                  fine.remove(i);
                  onSel(null);
                }}
              >
                <svg width="12" height="12" viewBox="0 0 14 14" fill="none" stroke="currentColor" strokeWidth="1.6" aria-hidden="true">
                  <path d="m3 3 8 8M11 3l-8 8" />
                </svg>
              </button>
            </div>
          ))}
        </div>
      ) : (
        <div className="filters-empty">
          <p>Noch keine Filter. Doppelklick oben ins Bild setzt einen, ziehen verschiebt ihn, das Mausrad macht ihn schmaler oder breiter.</p>
          <Button onClick={() => fine.change({ on: true, filters: START.map((f) => ({ ...f, db: 0, on: true })) })}>Mit fünf Filtern anfangen</Button>
        </div>
      )}
      <Stack>
        <Button disabled={full} title={full ? `Höchstens ${MAX_FILTERS}` : undefined} onClick={() => onSel(fine.add({}))}>
          Filter dazu
        </Button>
        <Button onClick={() => setPaste(true)} title="Fertige Kurven von AutoEq oder Equalizer APO einfügen">
          Kurve einfügen
        </Button>
        <Button disabled={!eq.filters.length} onClick={() => void navigator.clipboard.writeText(formatEq(eq)).then(() => say("Kurve als Text kopiert."), () => say("Kopieren ging nicht."))}>
          Kurve kopieren
        </Button>
        <Button disabled={!eq.filters.length} onClick={() => (fine.change({ filters: [] }), onSel(null), say("Alle Filter gelöscht. Strg+Z holt sie zurück."))}>
          Alle löschen
        </Button>
      </Stack>
      {paste && (
        <PasteCurve
          into="filters"
          fine={fine}
          sliders={sliders}
          onClose={(taken) => {
            setPaste(false);
            if (taken) onSel(null);
          }}
        />
      )}
    </>
  );
}
