import type { AudioTelemetry } from "../types/ae5";
import { latestTelemetry, onMeter } from "./meter";

/**
 * Eine gemeinsame Bildschleife fuer alles, was sich mit dem Ton bewegt. Die Pegel kommen 30-mal
 * pro Sekunde, dazwischen gleiten die Anzeigen weiter. Ist alles zur Ruhe gekommen, steht sie.
 *
 * `draw` meldet true, solange sich noch etwas bewegt.
 */
export type Draw = (dt: number, t: AudioTelemetry) => boolean;

const all = new Set<Draw>();
let frame = 0;
let last = 0;
const drawn: number[] = [];
/** Bilder in der letzten Sekunde */
export const frameRate = () => drawn.filter((a) => a > performance.now() - 1000).length;

function run(now: number) {
  // Bildschirme mit 120 Hz und mehr brauchen hier nicht jedes Bild.
  if (now - last < 12) {
    frame = requestAnimationFrame(run);
    return;
  }
  const dt = Math.min(0.1, (now - last) / 1000);
  last = now;
  drawn.push(performance.now());
  if (drawn.length > 200) drawn.shift();
  const t = latestTelemetry();
  let moving = false;
  if (t) all.forEach((d) => (moving = d(dt, t) || moving));
  frame = moving ? requestAnimationFrame(run) : 0;
}

const wake = () => {
  if (!frame && all.size) {
    last = performance.now() - 16;
    frame = requestAnimationFrame(run);
  }
};
onMeter(wake);

export function animate(draw: Draw): () => void {
  all.add(draw);
  wake();
  return () => all.delete(draw);
}

/** Weich folgen: schnell hinauf, langsamer hinunter (Zeitkonstanten in Sekunden) */
export const follow = (now: number, goal: number, dt: number, up = 0.03, down = 0.11) =>
  now + (goal - now) * (1 - Math.exp(-dt / (goal > now ? up : down)));
