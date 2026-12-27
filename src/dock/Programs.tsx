import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { useStudio } from "../lib/studio";
import type { Program } from "../types/ae5";
import { Knob } from "../ui/controls";

/** Jedes Programm, das gerade Ton ausgibt: Lautstaerke, stumm und ein eigenes Profil */
export function Programs() {
  const { profiles, say } = useStudio();
  const [list, setList] = useState<Program[] | null>(null);
  const touched = useRef(-1e9);
  const wanted = useRef(new Map<string, number>());
  const busy = useRef(false);

  useEffect(() => {
    let open = true;
    const load = () => {
      // Waehrend jemand dreht, zaehlt die Hand.
      if (performance.now() - touched.current > 700) void api.listPrograms().then((l) => open && performance.now() - touched.current > 700 && setList(l), () => {});
    };
    load();
    const t = setInterval(load, 1500);
    return () => {
      open = false;
      clearInterval(t);
    };
  }, []);

  const failed = (e: unknown) => say(String(e));
  const patch = (app: string, p: Partial<Program>) => {
    touched.current = performance.now();
    setList((l) => l && l.map((x) => (x.app === app ? { ...x, ...p } : x)));
  };
  // Beim Drehen nur den neuesten Wert schicken, einen nach dem anderen
  const turn = async (app: string, percent: number) => {
    patch(app, { volume: percent });
    wanted.current.set(app, percent);
    if (busy.current) return;
    busy.current = true;
    for (let next = wanted.current.entries().next(); !next.done; next = wanted.current.entries().next()) {
      const [name, value] = next.value;
      wanted.current.delete(name);
      await api.setProgramVolume(name, value).catch(failed);
    }
    busy.current = false;
  };

  if (!list) return null;
  if (!list.length) return <p className="dim">Gerade gibt kein Programm Ton aus. Sobald eins spielt, steht es hier mit eigener Lautstärke.</p>;
  return (
    <>
      {list.map((p) => (
        <div key={p.app} className="program">
          <Knob
            label={p.name}
            unit="%"
            min={0}
            max={100}
            value={p.volume}
            text={p.playing ? undefined : "spielt nicht"}
            on={p.playing && !p.muted}
            disabled={!p.playing}
            reset={100}
            onChange={(v) => void turn(p.app, v)}
            onToggle={(on) => {
              patch(p.app, { muted: !on });
              void api.setProgramMute(p.app, !on).then(setList, failed);
            }}
            title={p.playing ? "Ziehen ändert nur dieses Programm. Der Schalter macht es stumm." : "Kommt zurück, sobald es wieder Ton ausgibt"}
          />
          <select
            aria-label={`Profil für ${p.name}`}
            title="Dieses Profil kommt von selbst, solange das Programm Ton ausgibt. Danach gilt wieder, was vorher eingestellt war."
            data-active={p.active || undefined}
            value={p.profile ?? ""}
            onChange={(e) => {
              const profile = e.target.value || null;
              patch(p.app, { profile });
              void api.setProgramProfile(p.app, profile).then(setList, failed);
            }}
          >
            <option value="">Kein eigenes Profil</option>
            {profiles.map((x) => (
              <option key={x.id} value={x.id}>
                {x.name}
              </option>
            ))}
            {p.profile && !profiles.some((x) => x.id === p.profile) && <option value={p.profile}>Profil gelöscht</option>}
          </select>
        </div>
      ))}
    </>
  );
}
