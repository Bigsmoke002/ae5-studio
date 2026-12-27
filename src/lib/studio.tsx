import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { Ae5FullState, ListenSettings, RgbZoneConfig, UserProfile } from "../types/ae5";
import { api } from "./api";
import { withBands, withControl, type ControlKey } from "./controls";
import { running, type SoftEq } from "./softeq";

type Call = () => Promise<Ae5FullState>;

export interface Studio {
  s: Ae5FullState;
  /** 0 = kein Neustart, 1 … 5 = Schritt */
  recovering: number;
  notice: string | null;
  say: (text: string | null) => void;
  profiles: UserProfile[];
  setProfiles: (p: UserProfile[]) => void;
  bool: (key: ControlKey, v: boolean) => void;
  int: (key: ControlKey, v: number | number[]) => void;
  pick: (key: ControlKey, index: number) => void;
  distance: (speaker: number, cm: number) => void;
  band: (i: number, db: number) => void;
  bands: (db: number[]) => void;
  softEq: (eq: SoftEq) => void;
  listen: (l: ListenSettings) => void;
  rgb: (master: boolean, internal: RgbZoneConfig, external: RgbZoneConfig) => void;
  /** Alles, was nicht beim Ziehen passiert: laeuft einzeln und meldet Fehler. */
  run: (call: Call) => Promise<boolean>;
  recover: () => void;
}

const Ctx = createContext<Studio | null>(null);
export const useStudio = () => useContext(Ctx)!;

const message = (e: unknown) => (typeof e === "string" ? e : e instanceof Error ? e.message : String(e));

export function StudioProvider({ children, loading }: { children: ReactNode; loading: ReactNode }) {
  const [s, setS] = useState<Ae5FullState | null>(null);
  const [recovering, setRecovering] = useState(0);
  const [notice, say] = useState<string | null>(null);
  const [profiles, setProfiles] = useState<UserProfile[]>([]);

  const queue = useRef(new Map<string, Call>());
  const pumping = useRef(false);
  const touched = useRef(0);
  const waiting = useRef<Ae5FullState | null>(null);
  const timer = useRef(0);

  // Waehrend jemand zieht, zaehlt die Hand, nicht das Echo der Karte. Sonst springt der Regler.
  const accept = useCallback((n: Ae5FullState) => {
    waiting.current = n;
    const settle = () => {
      const rest = 350 - (performance.now() - touched.current);
      if (pumping.current || rest > 0) {
        clearTimeout(timer.current);
        timer.current = window.setTimeout(settle, Math.max(60, rest));
      } else if (waiting.current) {
        setS(waiting.current);
        waiting.current = null;
      }
    };
    settle();
  }, []);

  // Ein Aufruf nach dem anderen, je Regler nur der neueste Wert.
  const pump = useCallback(async () => {
    if (pumping.current) return;
    pumping.current = true;
    let last: Ae5FullState | null = null;
    for (;;) {
      const first = queue.current.entries().next();
      if (first.done) break;
      const [key, call] = first.value;
      queue.current.delete(key);
      try {
        last = await call();
      } catch (e) {
        say(message(e));
        last = await api.getFullState().catch(() => last);
      }
    }
    pumping.current = false;
    if (last) accept(last);
  }, [accept]);

  const send = useCallback(
    (key: string, call: Call, now: (s: Ae5FullState) => Ae5FullState) => {
      touched.current = performance.now();
      waiting.current = null;
      setS((old) => old && now(old));
      queue.current.set(key, call);
      void pump();
    },
    [pump]
  );

  const run = useCallback(
    async (call: Call) => {
      try {
        accept(await call());
        return true;
      } catch (e) {
        say(message(e));
        await api.getFullState().then(accept, () => {});
        return false;
      }
    },
    [accept]
  );

  useEffect(() => {
    api.getFullState().then(setS, (e) => say(message(e)));
    api.listProfiles().then(setProfiles, () => {});
    const off = [
      api.onStateChanged(accept),
      api.onHealthChanged((health) => setS((o) => o && { ...o, health })),
      api.onRgbPreview((p) =>
        setS((o) => o && { ...o, rgb: { ...o.rgb, transport: p.transport, previewInternal: p.previewInternal, previewExternal: p.previewExternal } })
      ),
      api.onRecoverStep(setRecovering),
    ];
    return () => off.forEach((p) => void p.then((f) => f()));
  }, [accept]);

  useEffect(() => {
    if (!notice) return;
    const t = setTimeout(() => say(null), 9000);
    return () => clearTimeout(t);
  }, [notice]);

  const actions = useMemo(
    () => ({
      say,
      setProfiles,
      run,
      bool: (key: ControlKey, v: boolean) => send(key, () => api.setBool(key, v), (o) => withControl(o, key, v)),
      int: (key: ControlKey, v: number | number[]) =>
        send(key, () => api.setInt(key, Array.isArray(v) ? v : [v]), (o) => withControl(o, key, v)),
      pick: (key: ControlKey, i: number) => send(key, () => api.setEnum(key, i), (o) => withControl(o, key, i)),
      distance: (n: number, cm: number) =>
        send(`speaker_dist_${n}`, () => api.setInt(`speaker_dist_${n}`, [cm]), (o) => ({
          ...o,
          output: { ...o.output, speakerDistancesCm: o.output.speakerDistancesCm.map((d, i) => (i === n ? cm : d)) },
        })),
      band: (i: number, db: number) =>
        send(`band${i}`, () => api.setEqBand(i, db), (o) => withBands(o, o.eq.bandsDb.map((b, k) => (k === i ? db : b)))),
      bands: (db: number[]) => {
        for (let i = 0; i < 10; i++) queue.current.delete(`band${i}`);
        send("bands", () => api.setAllEqBands(db), (o) => withBands(o, db));
      },
      softEq: (eq: SoftEq) => send("softeq", () => api.setSoftEq(eq), (o) => ({ ...o, softEq: eq, softEqActive: running(eq) })),
      listen: (l: ListenSettings) => send("listen", () => api.setListen(l), (o) => ({ ...o, listen: { ...o.listen, ...l } })),
      rgb: (masterEnabled: boolean, internal: RgbZoneConfig, external: RgbZoneConfig) =>
        send(
          "rgb",
          async () => {
            await api.updateRgbConfig(masterEnabled, internal, external);
            return api.getFullState();
          },
          (o) => ({ ...o, rgb: { ...o.rgb, masterEnabled, internal, external } })
        ),
      recover: () => {
        setRecovering(1);
        void run(api.recoverHardware).then((ok) => {
          setRecovering(0);
          if (ok) say("Die Karte läuft wieder, alle Einstellungen sind zurück.");
        });
      },
    }),
    [run, send]
  );

  if (!s) return <>{notice ?? loading}</>;
  return <Ctx.Provider value={{ s, recovering, notice, profiles, ...actions }}>{children}</Ctx.Provider>;
}
