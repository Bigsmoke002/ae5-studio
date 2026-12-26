import type { AudioTelemetry } from "../types/ae5";
import { api } from "./api";

/** Pegel kommen 20-mal pro Sekunde. Sie gehen an React vorbei direkt an die Anzeigen. */
type Listener = (t: AudioTelemetry) => void;
const listeners = new Set<Listener>();
let latest: AudioTelemetry | null = null;

void api.onTelemetry((t) => {
  latest = t;
  listeners.forEach((l) => l(t));
});

export const latestTelemetry = () => latest;
export function onMeter(l: Listener): () => void {
  listeners.add(l);
  if (latest) l(latest);
  return () => listeners.delete(l);
}
