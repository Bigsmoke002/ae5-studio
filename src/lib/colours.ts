/** Farben fuer den Hintergrund des EQ, von 22 Hz (0) bis 22 kHz (1) */
export type Theme = "frequenz" | "pegel" | "eis" | "grau";
export const THEMES: { value: Theme; text: string }[] = [
  { value: "frequenz", text: "Nach Frequenz" },
  { value: "pegel", text: "Nach Pegel" },
  { value: "eis", text: "Eis" },
  { value: "grau", text: "Grau" },
];

type Rgb = [number, number, number];
const STOPS: Record<Theme, [number, Rgb][]> = {
  frequenz: [
    [0, [214, 74, 78]],
    [0.2, [226, 128, 58]],
    [0.37, [214, 180, 72]],
    [0.52, [122, 178, 98]],
    [0.67, [58, 176, 166]],
    [0.82, [74, 138, 222]],
    [1, [148, 108, 214]],
  ],
  // hier zaehlt die Hoehe: unten ruhig, oben heiss
  pegel: [
    [0, [52, 96, 92]],
    [0.45, [108, 158, 92]],
    [0.7, [218, 180, 72]],
    [1, [224, 82, 74]],
  ],
  eis: [
    [0, [58, 98, 178]],
    [1, [96, 206, 206]],
  ],
  grau: [
    [0, [150, 153, 159]],
    [1, [150, 153, 159]],
  ],
};

export function colourAt(theme: Theme, x: number): Rgb {
  const s = STOPS[theme];
  const i = Math.max(1, s.findIndex(([p]) => p >= x) === -1 ? s.length - 1 : s.findIndex(([p]) => p >= x));
  const [p0, a] = s[i - 1];
  const [p1, b] = s[i];
  const t = Math.min(1, Math.max(0, (x - p0) / (p1 - p0)));
  return a.map((v, k) => Math.round(v + (b[k] - v) * t)) as Rgb;
}
export const css = (c: Rgb, alpha = 1) => `rgba(${c.join(",")},${alpha})`;

/** Punkte und Streifen im feinen EQ behalten ihre Frequenzfarbe, auch wenn der Hintergrund anders ist. */
export const dotColour = (theme: Theme, x: number) => css(colourAt(theme === "pegel" ? "frequenz" : theme, x));

export function paint(ctx: CanvasRenderingContext2D, theme: Theme, w: number, h: number, alpha = 1): CanvasGradient {
  const g = theme === "pegel" ? ctx.createLinearGradient(0, h, 0, h * 0.1) : ctx.createLinearGradient(0, 0, w, 0);
  for (const [p, c] of STOPS[theme]) g.addColorStop(p, css(c, alpha));
  return g;
}

/** Hauch von Farbe, der auch bei Stille da ist */
export const backdrop = (theme: Theme) =>
  theme === "pegel"
    ? `linear-gradient(to top, ${css(colourAt(theme, 0.1), 0.9)}, ${css(colourAt(theme, 0.5), 0.4)})`
    : `linear-gradient(to right, ${STOPS[theme].map(([p, c]) => `${css(c)} ${p * 100}%`).join(", ")})`;

/** Namen der Bereiche, wie man sie beim Mischen benutzt: bis zu dieser Stelle auf der Achse */
export const ZONES: [string, number][] = [
  ["Tiefbass", 0.145],
  ["Bass", 0.35],
  ["Grundton", 0.48],
  ["Mitten", 0.68],
  ["Präsenz", 0.81],
  ["Brillanz", 1],
];
