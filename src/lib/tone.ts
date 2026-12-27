import { useEffect, useRef, useState } from "react";
import type { ToneSettings } from "../types/ae5";
import { api } from "./api";
import { useStudio } from "./studio";

export interface Tone {
  on: boolean;
  settings: ToneSettings;
  set: (p: Partial<ToneSettings>) => void;
  flip: (on: boolean) => void;
}

/** Testton. Er laeuft weiter, wenn man den Bereich wechselt, darum haengt er an der ganzen App. */
export function useTone(): Tone {
  const { say } = useStudio();
  const [on, setOn] = useState(false);
  const [settings, setSettings] = useState<ToneSettings>({ kind: "sinus", hz: 1000, db: -40, side: "beide" });
  const last = useRef(settings);
  const send = (t: ToneSettings | null) =>
    void api.setTone(t).catch((e) => {
      setOn(false);
      say(String(e));
    });
  // Nach fuenf Minuten hoert der Ton von selbst auf, siehe tone.rs.
  useEffect(() => {
    if (!on) return;
    const t = setTimeout(() => setOn(false), 5 * 60 * 1000);
    return () => clearTimeout(t);
  }, [on]);
  return {
    on,
    settings,
    set: (p) => {
      last.current = { ...last.current, ...p };
      setSettings(last.current);
      if (on) send(last.current);
    },
    flip: (v) => {
      setOn(v);
      send(v ? last.current : null);
    },
  };
}
