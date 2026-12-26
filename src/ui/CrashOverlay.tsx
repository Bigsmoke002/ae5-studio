import { useStudio } from "../lib/studio";

const STEPS = ["Karte vom Bus nehmen", "Neu einlesen", "DSP laden", "Einstellungen zurückschreiben", "Ton wieder verbinden"];

export function CrashOverlay() {
  const { s, recovering, recover, notice } = useStudio();
  const dead = s.health.status === "hung" || s.health.status === "missing";
  if (!dead && !recovering) return null;
  return (
    <section className="crash" role="alertdialog" aria-labelledby="crash-title">
      <div>
        <h2 id="crash-title">{recovering && !dead ? "Karte startet neu" : "Die Karte antwortet nicht mehr"}</h2>
        <p>
          {dead ? "Sie ist vom PCIe-Bus gefallen. " : ""}Der Rechner muss nicht neu starten, deine Einstellungen bleiben erhalten.
          {!s.health.helperInstalled || recovering === 1 ? " Es wird nach deinem Passwort gefragt." : ""}
        </p>
        <ol>
          {STEPS.map((t, i) => (
            <li key={t} data-on={recovering > i || undefined}>
              <span>{t}</span>
              <span>{recovering > i + 1 ? "fertig" : recovering === i + 1 ? "läuft" : ""}</span>
            </li>
          ))}
        </ol>
        {notice && <p className="bad">{notice}</p>}
        {recovering ? (
          <div className="crash-wait">Läuft, bitte kurz warten</div>
        ) : (
          <button className="btn btn-main btn-big" onClick={recover}>
            Karte wiederbeleben
          </button>
        )}
      </div>
    </section>
  );
}
