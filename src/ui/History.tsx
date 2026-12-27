import { useEffect, useRef } from "react";
import { bandX } from "../lib/axis";
import { colourAt, type Theme } from "../lib/colours";
import { onMeter } from "../lib/meter";

const W = 640;
const ROWS = 300;
/** Millisekunden je Zeile */
const STEP = 10000 / ROWS;

/** Verlauf der letzten zehn Sekunden: links tief, rechts hoch, oben jetzt */
export function History({ theme }: { theme: Theme }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const ctx = canvas.current!.getContext("2d")!;
    const row = ctx.createImageData(W, 1);
    // Farbe je Spalte und Helligkeit je Pegel vorab, sonst waeren es 640 Farbmischungen je Zeile.
    const heat = Array.from({ length: 256 }, (_, i) => colourAt("pegel", i / 255));
    const tint = Array.from({ length: W }, (_, x) => colourAt(theme, x / W));
    let at: { i: number; f: number }[] = [];
    let last = 0;
    ctx.fillStyle = "#0b0c0d";
    ctx.fillRect(0, 0, W, ROWS);
    return onMeter((t) => {
      const now = performance.now();
      // Bei Stille kommen weniger Werte. Die Zeit laeuft trotzdem gleich schnell weiter.
      const rows = Math.min(ROWS, Math.floor((now - last) / STEP));
      if (rows < 1) return;
      last = rows === ROWS ? now : last + rows * STEP;
      const v = t.dsp?.spectrum ?? t.spectrum;
      const n = v.length;
      if (at.length !== W || at[W - 1].i >= n)
        at = Array.from({ length: W }, (_, x) => {
          const p = ((x / W - bandX(0, n)) / (bandX(n - 1, n) - bandX(0, n))) * (n - 1);
          const i = Math.min(n - 2, Math.max(0, Math.floor(p)));
          return { i, f: Math.min(1, Math.max(0, p - i)) };
        });
      for (let x = 0; x < W; x++) {
        const { i, f } = at[x];
        const l = t.active ? Math.min(1, Math.max(0, (v[i] * (1 - f) + v[i + 1] * f - 0.18) / 0.74)) : 0;
        const c = theme === "pegel" ? heat[(l * 255) | 0] : tint[x];
        // ganz oben ins Helle, damit Spitzen herausstechen
        const k = l ** 1.7;
        const white = Math.max(0, l - 0.8) * 2.2;
        for (let j = 0; j < 3; j++) row.data[x * 4 + j] = 11 + (c[j] - 11) * k + (255 - c[j]) * white * k;
        row.data[x * 4 + 3] = 255;
      }
      ctx.drawImage(canvas.current!, 0, rows);
      for (let y = 0; y < rows; y++) ctx.putImageData(row, 0, y);
    });
  }, [theme]);
  return (
    <canvas ref={canvas} className="history" width={W} height={ROWS} role="img" aria-label="Verlauf des Spektrums über zehn Sekunden" />
  );
}
