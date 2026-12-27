import { useState } from "react";
import { api } from "../lib/api";
import { useStudio } from "../lib/studio";
import { Button, Stack } from "../ui/controls";
import { Shortcuts } from "../ui/Shortcuts";
import { HelperHint } from "./HelperHint";

export function Card() {
  const { s, run, say, recover } = useStudio();
  const [report, setReport] = useState<string | null>(null);
  const [keys, setKeys] = useState(false);
  const h = s.health;
  const awake = h.upstreamBridges.length > 0 && h.upstreamBridges.every((b) => b.powerControl === "on") && h.powerControl === "on";
  return (
    <>
      <dl>
        <dt>Karte</dt>
        <dd>{s.cardName}</dd>
        <dt>Steckplatz</dt>
        <dd>
          {h.pciBdf.slice(5)}, Kennung {h.pciSubsystem}
        </dd>
        <dt>Treiber</dt>
        <dd>{s.backend === "sb_ae9_drv" ? "SbAe9-Drv" : "ca0132 aus dem Kernel"}</dd>
        <dt>Codec</dt>
        <dd>{h.codecHealthy ? (/D0/.test(h.codecPower) ? "wach (D0)" : "schläft, wacht beim Abspielen auf") : "antwortet nicht"}</dd>
        <dt>Speicher, Busmaster</dt>
        <dd>
          {h.memEnabled ? "an" : "aus"}, {h.busMasterEnabled ? "an" : "aus"} ({h.commandRegHex})
        </dd>
        <dt>Interrupts</dt>
        <dd>
          {h.irqCount.toLocaleString("de-DE")} auf Leitung {h.irqNumber}
        </dd>
      </dl>
      <dl>
        <dt>Überwachung</dt>
        <dd>alle 3 Sekunden</dd>
        <dt>Weg zur Karte</dt>
        <dd>{awake ? "bleibt wach" : "darf Strom sparen"}</dd>
        {h.upstreamBridges.map((b) => (
          <div key={b.bdf} className="pair">
            <dt className="indent">{b.bdf.slice(5)}</dt>
            <dd>
              {b.powerControl === "on" ? "wach" : "automatisch"}, {b.powerState}
            </dd>
          </div>
        ))}
        <dt>Helfer</dt>
        <dd>{h.helperInstalled ? "installiert" : "fehlt"}</dd>
      </dl>
      <Stack>
        <Button onClick={recover}>Karte neu starten</Button>
        <Button disabled={awake || !h.helperInstalled} onClick={() => void run(api.hardenPcie)} title="Stromsparen am Steckplatz abschalten. Der Helfer macht das auch bei jedem Rechnerstart.">
          Steckplatz wach halten
        </Button>
        <Button onClick={() => setKeys(true)} title="Lautstärke, Stumm, EQ, Ausgang und Profile per Taste, auch ohne offenes Fenster">
          Tastenkürzel
        </Button>
      </Stack>
      <Stack>
        <Button onClick={() => void run(api.syncHardwareEq).then((ok) => ok && say("Alle zehn Bänder neu in den DSP geschrieben."))} title="Schreibt jedes Band neu in den DSP. Hilft, wenn Kurve und Klang nicht zusammenpassen.">
          EQ neu in die Karte schreiben
        </Button>
        <Button onClick={() => void api.exportDiagnostics().then(setReport, (e) => say(String(e)))}>Bericht anzeigen</Button>
      </Stack>
      {!h.helperInstalled && <HelperHint what="Mit dem Helfer bleibt der Steckplatz dauerhaft wach und die LEDs gehen." />}
      {keys && <Shortcuts onClose={() => setKeys(false)} />}
      {report !== null && (
        <div className="modal" onClick={(e) => e.target === e.currentTarget && setReport(null)}>
          <div role="dialog" aria-label="Bericht">
            <textarea readOnly value={report} aria-label="Bericht" />
            <div className="modal-end">
              <Button onClick={() => void navigator.clipboard.writeText(report).then(() => say("Bericht kopiert."))}>Kopieren</Button>
              <Button primary onClick={() => setReport(null)}>
                Schließen
              </Button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
