import { useState } from "react";
import { api } from "../lib/api";
import { useStudio } from "../lib/studio";
import { running, sameEq } from "../lib/softeq";
import { hz } from "../lib/text";
import type { Ae5FullState, UserProfile } from "../types/ae5";
import { Button, Menu, Seg } from "./controls";

function matches(p: UserProfile, s: Ae5FullState): boolean {
  const { sbx, eq } = s;
  if (p.sbxEnabled !== sbx.enabled || p.eqEnabled !== eq.enabled) return false;
  if (p.eqEnabled && p.eqBandsDb.some((b, i) => Math.round(b) !== Math.round(eq.bandsDb[i]))) return false;
  if (p.softEq ? !sameEq(p.softEq, s.softEq) : p.builtin && running(s.softEq)) return false;
  if (!p.sbxEnabled) return true;
  const fx: [boolean, number, boolean, number][] = [
    [p.surroundOn, p.surround, sbx.surroundOn, sbx.surround],
    [p.crystalizerOn, p.crystalizer, sbx.crystalizerOn, sbx.crystalizer],
    [p.bassOn, p.bass, sbx.bassOn, sbx.bass],
    [p.smartVolOn, p.smartVol, sbx.smartVolOn, sbx.smartVol],
    [p.dialogPlusOn, p.dialogPlus, sbx.dialogPlusOn, sbx.dialogPlus],
  ];
  return fx.every(([a, av, b, bv]) => a === b && (!a || av === bv));
}

export function profileFrom(s: Ae5FullState, name: string): UserProfile {
  const { sbx, eq, output } = s;
  return {
    id: `eigen-${Date.now().toString(36)}`,
    name,
    category: "custom",
    builtin: false,
    sbxEnabled: sbx.enabled,
    surroundOn: sbx.surroundOn,
    surround: sbx.surround,
    crystalizerOn: sbx.crystalizerOn,
    crystalizer: sbx.crystalizer,
    bassOn: sbx.bassOn,
    bass: sbx.bass,
    smartVolOn: sbx.smartVolOn,
    smartVol: sbx.smartVol,
    smartVolMode: sbx.smartVolMode,
    dialogPlusOn: sbx.dialogPlusOn,
    dialogPlus: sbx.dialogPlus,
    scoutMode: false,
    eqEnabled: eq.enabled,
    eqBandsDb: eq.bandsDb,
    dacFilter: output.dacFilter,
    directMode: s.capabilities.directMode ? output.directMode : null,
    softEq: s.softEq,
  };
}

const Arrow = ({ d }: { d: string }) => (
  <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" strokeWidth="1.6" aria-hidden="true">
    <path d={d} />
  </svg>
);

export function TopBar({ slot, onSlot, onCopy, onFlat }: { slot: number; onSlot: (i: number) => void; onCopy: () => void; onFlat: () => void }) {
  const { s, profiles, setProfiles, run, recover, recovering, say } = useStudio();
  const [name, setName] = useState("");
  const current = profiles.findIndex((p) => matches(p, s));
  const apply = (p: UserProfile) => {
    if (p.builtin && s.softEq.thirds) say("Dieses Profil stellt den EQ in der Karte, darum wieder zehn Regler. Deine Kurve mit 30 bleibt gemerkt.");
    void run(() => api.applyProfile(p));
  };
  const step = (by: number) => {
    if (!profiles.length) return;
    const from = current < 0 ? (by > 0 ? -1 : 0) : current;
    apply(profiles[(from + by + profiles.length) % profiles.length]);
  };
  const store = (p: UserProfile) =>
    api.saveProfile(p).then(
      (l) => {
        setProfiles(l);
        setName("");
        say(`„${p.name}“ gespeichert.`);
      },
      (e) => say(String(e))
    );
  const rate = s.pipewire.cardRate;
  const dead = s.health.status === "hung" || s.health.status === "missing";
  const own = profiles.filter((p) => !p.builtin);

  return (
    <header className="top">
      <h1>AE5 Studio</h1>
      <div className="top-mid">
        <button className="arrow" aria-label="Vorheriges Profil" onClick={() => step(-1)}>
          <Arrow d="M9 2 4 7l5 5" />
        </button>
        <Menu className="profile" label={current < 0 ? "Eigene Einstellungen" : profiles[current].name}>
          {(close) => (
            <>
              {profiles.filter((p) => p.builtin).map((p) => (
                <button key={p.id} className="item" aria-current={profiles[current]?.id === p.id} onClick={() => (apply(p), close())}>
                  {p.name}
                </button>
              ))}
              {own.length > 0 && <h3>Eigene</h3>}
              {own.map((p) => (
                <div key={p.id} className="item-row">
                  <button className="item" aria-current={profiles[current]?.id === p.id} onClick={() => (apply(p), close())}>
                    {p.name}
                  </button>
                  <button className="arrow" aria-label={`${p.name} löschen`} title="Löschen" onClick={() => void api.deleteProfile(p.id).then(setProfiles, (e) => say(String(e)))}>
                    <Arrow d="m3 3 8 8M11 3l-8 8" />
                  </button>
                </div>
              ))}
              <form
                className="item-row save"
                onSubmit={(e) => {
                  e.preventDefault();
                  const n = name.trim();
                  if (!n) return;
                  void store({ ...profileFrom(s, n), id: own.find((p) => p.name === n)?.id ?? profileFrom(s, n).id });
                  close();
                }}
              >
                <input value={name} onChange={(e) => setName(e.target.value)} placeholder="Name für jetzige Einstellungen" aria-label="Name des neuen Profils" maxLength={40} />
                <button className="btn" disabled={!name.trim()}>
                  Speichern
                </button>
              </form>
            </>
          )}
        </Menu>
        <button className="arrow" aria-label="Nächstes Profil" onClick={() => step(1)}>
          <Arrow d="m5 2 5 5-5 5" />
        </button>
        <span className="gap" />
        <Seg label="Kurve" hideLabel options={["Kurve A", "Kurve B"]} value={slot} onPick={onSlot} title="Zwei Kurven zum Vergleichen, die andere liegt gestrichelt dahinter" />
        <Button onClick={onCopy}>Nach {slot ? "A" : "B"} kopieren</Button>
        <Button onClick={onFlat} title="Alle Bänder auf 0 dB">
          Gerade
        </Button>
      </div>
      <div className="top-end">
        <span className={dead ? "bad" : "dim"} title={dead ? undefined : "Abtastrate, mit der die Karte gerade abspielt"}>
          {dead ? "Karte hängt" : !rate ? "Karte bereit" : `${s.output.directMode ? "Direct Mode" : "Karte läuft"}, ${hz(rate)}`}
        </span>
        <Button onClick={recover} disabled={recovering > 0}>
          Karte neu starten
        </Button>
      </div>
    </header>
  );
}
