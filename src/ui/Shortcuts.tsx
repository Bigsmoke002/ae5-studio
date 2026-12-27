import { Button } from "./controls";

const LIST = [
  ["Lauter, leiser", "ae5-studio --lauter", "ae5-studio --leiser"],
  ["Stumm, wieder an", "ae5-studio --stumm"],
  ["EQ aus, wieder an", "ae5-studio --eq"],
  ["Kopfhörer, Lautsprecher", "ae5-studio --kopfhoerer", "ae5-studio --lautsprecher"],
  ["Mich selbst hören, wieder aus", "ae5-studio --mithoeren"],
  ["Ein Profil", 'ae5-studio --profil "Name"'],
];

/** Befehle fuer eigene Tastenkuerzel. Sie gehen auch, wenn das Fenster zu ist. */
export function Shortcuts({ onClose }: { onClose: () => void }) {
  return (
    <div className="modal" onClick={(e) => e.target === e.currentTarget && onClose()}>
      <div role="dialog" aria-label="Tastenkürzel" className="keys">
        <p className="modal-text">
          In den Systemeinstellungen unter „Tastatur“, „Kurzbefehle“ lässt sich AE5 Studio als Programm hinzufügen, dann bekommt jeder Punkt eine eigene Taste. Für ein Profil dort „Befehl“ wählen und die letzte Zeile eintragen. Das Fenster muss dafür nicht offen sein.
        </p>
        <dl>
          {LIST.map(([what, ...how]) => (
            <div key={what} className="pair">
              <dt>{what}</dt>
              <dd>
                {how.map((c) => (
                  <code key={c}>{c}</code>
                ))}
              </dd>
            </div>
          ))}
        </dl>
        <div className="modal-end">
          <Button primary onClick={onClose}>
            Schließen
          </Button>
        </div>
      </div>
    </div>
  );
}
