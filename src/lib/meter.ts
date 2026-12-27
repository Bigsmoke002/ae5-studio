import type { AudioTelemetry } from "../types/ae5";
import { api } from "./api";

/** Pegel kommen 30-mal pro Sekunde. Sie gehen an React vorbei direkt an die Anzeigen. */
type Listener = (t: AudioTelemetry) => void;
const listeners = new Set<Listener>();
let latest: AudioTelemetry | null = null;
const arrived: number[] = [];

void api.onTelemetry((t) => {
  latest = t;
  arrived.push(performance.now());
  if (arrived.length > 90) arrived.shift();
  listeners.forEach((l) => l(t));
});

/** wie oft in der letzten Sekunde Messwerte kamen */
export const meterRate = () => arrived.filter((a) => a > performance.now() - 1000).length;
export const latestTelemetry = () => latest;
export function onMeter(l: Listener): () => void {
  listeners.add(l);
  if (latest) l(latest);
  return () => listeners.delete(l);
}
