import { useEffect, useRef } from "react";
import { bandX } from "../lib/axis";
import { backdrop, paint, type Theme } from "../lib/colours";
import { animate, follow } from "../lib/motion";

function trace(p: Path2D, v: Float32Array, xs: Float32Array, w: number, h: number) {
  const y = (i: number) => h - Math.max(0.002, v[i]) * h * 0.86;
  p.moveTo(0, y(0));
  p.lineTo(xs[0] * w, y(0));
  for (let i = 1; i < v.length - 1; i++) {
    const x = xs[i] * w;
    p.quadraticCurveTo(x, y(i), (x + xs[i + 1] * w) / 2, (y(i) + y(i + 1)) / 2);
  }
  p.lineTo(w, y(v.length - 1));
}

/** Farbiges Live-Spektrum hinter dem EQ. Zeichnet an React vorbei. */
export function Spectrum({ theme, before, peaks }: { theme: Theme; before: boolean; peaks: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const el = canvas.current!;
    const ctx = el.getContext("2d")!;
    let w = 0;
    let h = 0;
    let fill: CanvasGradient;
    let line: CanvasGradient;
    let fade: CanvasGradient;
    let now = new Float32Array(0);
    let raw = new Float32Array(0);
    let top = new Float32Array(0);
    let xs = new Float32Array(0);
    let sized = true;

    const size = () => {
      const scale = Math.min(1.5, window.devicePixelRatio || 1);
      w = el.clientWidth;
      h = el.clientHeight;
      el.width = Math.round(w * scale);
      el.height = Math.round(h * scale);
      ctx.setTransform(scale, 0, 0, scale, 0, 0);
      fill = paint(ctx, theme, w, h);
      line = paint(ctx, theme, w, h);
      fade = ctx.createLinearGradient(0, h * 0.1, 0, h);
      fade.addColorStop(0, "rgba(0,0,0,.72)");
      fade.addColorStop(1, "rgba(0,0,0,.12)");
      sized = true;
    };
    const watch = new ResizeObserver(size);
    watch.observe(el);
    size();

    const stop = animate((dt, t) => {
      const goal = t.dsp?.spectrum ?? t.spectrum;
      const n = goal.length;
      if (now.length !== n) {
        now = new Float32Array(n);
        raw = new Float32Array(n);
        top = new Float32Array(n);
        xs = Float32Array.from({ length: n }, (_, i) => bandX(i, n));
      }
      let moving = sized;
      sized = false;
      for (let i = 0; i < n; i++) {
        const g = t.active ? goal[i] : 0;
        const b = t.active ? t.spectrum[i] : 0;
        now[i] = follow(now[i], g, dt);
        raw[i] = follow(raw[i], b, dt);
        top[i] = Math.max(now[i], top[i] - dt * 0.09);
        if (Math.abs(now[i] - g) > 0.002 || top[i] - now[i] > 0.002) moving = true;
      }
      if (!moving && now[0] < 0.004) now.fill(0);

      ctx.clearRect(0, 0, w, h);
      const area = new Path2D();
      trace(area, now, xs, w, h);
      const body = new Path2D(area);
      body.lineTo(w, h);
      body.lineTo(0, h);
      body.closePath();
      ctx.fillStyle = fill;
      ctx.fill(body);
      ctx.globalCompositeOperation = "destination-in";
      ctx.fillStyle = fade;
      ctx.fillRect(0, 0, w, h);
      ctx.globalCompositeOperation = "source-over";
      ctx.strokeStyle = line;
      ctx.lineWidth = 1.5;
      ctx.stroke(area);
      if (peaks) {
        const p = new Path2D();
        trace(p, top, xs, w, h);
        ctx.globalAlpha = 0.45;
        ctx.lineWidth = 1;
        ctx.stroke(p);
        ctx.globalAlpha = 1;
      }
      if (before && t.dsp) {
        const p = new Path2D();
        trace(p, raw, xs, w, h);
        ctx.strokeStyle = "rgba(233,231,226,.38)";
        ctx.lineWidth = 1;
        ctx.stroke(p);
      }
      return moving;
    });
    return () => {
      stop();
      watch.disconnect();
    };
  }, [theme, before, peaks]);
  return (
    <>
      <div className="backdrop" style={{ background: backdrop(theme) }} />
      <canvas ref={canvas} className="spectrum" aria-hidden="true" />
    </>
  );
}
