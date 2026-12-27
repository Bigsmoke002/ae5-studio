import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { onMeter } from "../lib/meter";
import { useStudio } from "../lib/studio";
import { num } from "../lib/text";
import type { ListenWay } from "../types/ae5";
import { Button, Knob, Pick, Seg, Stack, Switch } from "../ui/controls";

const WAYS: [ListenWay, string][] = [
  ["usb", "USB-Mikrofon"],
  ["kabel", "Mit Kabel"],
  ["karte", "An der AE-5"],
];
const BUFFERS = [32, 64, 128, 256];
const STRENGTHS = ["leicht", "mittel", "stark"];
const ms = (v: number) => `${num(v, 1)} ms`;

/** Was gerade ankommt. Rot heisst: der Begrenzer schneidet ab. */
function Level({ limited }: { limited: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let shown = 0;
    return onMeter((t) => {
      const db = t.listen ? Math.max(0, 1 + Math.log10(t.listen) / 3) : 0;
      shown = Math.max(db, shown - 0.03);
      const bar = box.current;
      if (!bar) return;
      (bar.firstElementChild as HTMLElement).style.width = `${Math.min(1, shown) * 100}%`;
      bar.toggleAttribute("data-over", limited && (t.listen ?? 0) >= 0.499);
    });
  }, [limited]);
  return (
    <div className="bar" ref={box} role="img" aria-label="Pegel des Mikrofons">
      <i />
    </div>
  );
}

const fine = "Endet von selbst, wenn die App zugeht oder die Lautsprecher angehen.";

export function ListenSwitch() {
  const { s, bool } = useStudio();
  const { listen: l, health } = s;
  const helper = health.helperInstalled ? "Dafür ist der installierte Helfer zu alt, bitte das neue Paket einspielen." : "Dafür braucht es den Helfer aus dem Paket.";
  const why =
    s.output.outputSelect !== 1
      ? "Nur mit Kopfhörern. Aus Lautsprechern käme der Ton zurück ins Mikrofon und pfeift."
      : l.way === "usb"
        ? !l.mics.length && "Es ist kein USB-Mikrofon angeschlossen."
        : !s.capabilities.micMonitor && helper;
  return <Switch label="Mich selbst hören" on={l.on} disabled={!l.on && !!why} onFlip={(v) => bool("mic_monitor", v)} title={why || fine} />;
}

/** Sich selbst hoeren: ueber den Rechner, mit einem Kabel oder am Mikrofoneingang der Karte */
export function Listen() {
  const { s, listen, run, say } = useStudio();
  const [busy, setBusy] = useState(false);
  const { listen: l, pipewire: pw } = s;
  const usb = l.way === "usb";
  const mic = l.mics.find((m) => m.name === l.source);
  const change = (n: Partial<typeof l>) => listen({ way: l.way, source: l.source, db: l.db, buffer: l.buffer, denoise: l.denoise, strength: l.strength, ...n });

  const measure = () => {
    setBusy(true);
    say("Jetzt eine Ohrmuschel direkt ans Mikrofon halten. Gleich klickt es acht Mal leise.");
    void run(api.measureListen).then((ok) => {
      setBusy(false);
      if (ok) say("Fertig, der Kopfhörer kann wieder auf. In ein paar Sekunden hörst du dich wieder.");
    });
  };

  return (
    <>
      <Stack style={{ width: 314, gap: 14 }}>
        <Seg hideLabel label="Weg" options={WAYS.map((w) => w[1])} value={WAYS.findIndex((w) => w[0] === l.way)} onPick={(i) => change({ way: WAYS[i][0] })} />
        <Level limited={usb} />
        {usb && (
          <div className="row">
            <Switch
              label="Rauschunterdrückung"
              on={l.denoise && l.hasFilter}
              disabled={!l.hasFilter}
              onFlip={(denoise) => change({ denoise })}
              title={l.hasFilter ? "Dämpft Lüfter, Tastatur und Stimmen im Raum, solange du nicht sprichst. Gilt nur für dich im Kopfhörer, nicht für Discord oder Aufnahmen." : "Der Filter fehlt oder lässt sich nicht laden. Bitte das Paket neu installieren."}
            />
            <Pick
              hideLabel
              label="Stärke der Rauschunterdrückung"
              width={92}
              value={String(l.strength)}
              disabled={!l.denoise || !l.hasFilter}
              options={STRENGTHS.map((text, i) => ({ value: String(i + 1), text }))}
              onPick={(v) => change({ strength: Number(v) })}
              title="Stark blendet am meisten aus, kann aber leise Wortanfänge verschlucken."
            />
          </div>
        )}
      </Stack>
      {usb ? (
        <>
          <Knob
            label="Ich im Kopfhörer"
            min={-30}
            max={24}
            value={l.db}
            text={`${l.db > 0 ? "+" : ""}${num(l.db)} dB`}
            off={!l.on}
            reset={0}
            onChange={(db) => change({ db })}
            title="Wird beim Einschalten langsam lauter. Ein Begrenzer hält laute Spitzen bei −6 dB fest."
          />
          <Stack style={{ width: 262 }}>
            <Pick label="Mikrofon" width={165} value={l.source} disabled={!mic} options={l.mics.map((m) => ({ value: m.name, text: m.text }))} onPick={(source) => change({ source })} />
            <Pick
              label="Puffer"
              width={165}
              value={pw.forceQuantum ? "0" : String(l.buffer)}
              disabled={!!pw.forceQuantum}
              options={pw.forceQuantum ? [{ value: "0", text: `${pw.forceQuantum}, fest eingestellt` }] : BUFFERS.map((b) => ({ value: String(b), text: `${b} (${ms(b / 48)})` }))}
              onPick={(b) => change({ buffer: Number(b) })}
              title={pw.forceQuantum ? "Im Bereich Kopfhörer ist ein Puffer für alle Programme festgelegt. Mit „Automatisch“ gilt hier wieder der eigene." : "Kleiner ist schneller. Knackt es, eine Stufe größer nehmen. Gilt nur, solange du dich hörst."}
            />
            <div className="row">
              <span>{l.measuredMs ? "Gemessen" : "Verzögerung"}</span>
              <span style={{ whiteSpace: "nowrap" }} title={l.measuredMs ? "Vom Mikrofon bis zum Kopfhörer, mit Klicks gemessen" : "Aus den Puffern gerechnet. Wandler und USB kommen noch dazu, das zeigt erst die Messung."}>
                {l.measuredMs ? ms(l.measuredMs) : l.delayMs ? `ab ${ms(l.delayMs)}` : "–"}
              </span>
              <Button disabled={!l.on || busy} onClick={measure} title="Spielt acht leise Klicks auf den Kopfhörer und wartet, bis das Mikrofon sie hört">
                Messen
              </Button>
            </div>
            {mic?.muted && <p className="dim">Das Mikrofon ist im System stumm.</p>}
          </Stack>
        </>
      ) : (
        <p className="dim" style={{ width: 440 }}>
          {l.way === "kabel"
            ? "Klinkenkabel vom Kopfhörerausgang des Mikrofons in den Eingang der AE-5. Beim FOX den Regler „Mix“ ganz nach rechts. Wie laut du dich hörst, stellst du am Mikrofon ein. Der Ton geht am Rechner vorbei."
            : "Für ein Mikrofon, das in der AE-5 steckt. Die Karte mischt es selbst auf den Kopfhörer. Noch nicht mit einem Mikrofon an der Karte getestet."}
        </p>
      )}
    </>
  );
}
