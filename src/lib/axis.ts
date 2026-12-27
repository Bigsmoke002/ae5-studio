// Frequenzachse aller Ansichten: zehn Oktaven, 0 = 22 Hz, 1 = 22,6 kHz. Die Regler des
// Hardware-EQ sitzen damit genau in der Mitte ihrer Spalte.

export const xOf = (hz: number) => (Math.log2(hz / 1000) + 5.5) / 10;
export const hzAt = (x: number) => 1000 * 2 ** (x * 10 - 5.5);

/** Lage eines Anzeigebandes, 24 Hz bis 19,5 kHz wie in fft_meter.rs */
export const bandX = (i: number, n: number) => xOf(24 * (19500 / 24) ** ((i + 0.5) / n));

/** Pegel an einer Stelle der Achse in dBFS, aus den Anzeigewerten zurueckgerechnet */
export function levelAt(spectrum: readonly number[], x: number): number | null {
  const n = spectrum.length;
  if (!n) return null;
  const p = Math.min(n - 1, Math.max(0, ((x - bandX(0, n)) / (bandX(n - 1, n) - bandX(0, n))) * (n - 1)));
  const i = Math.min(n - 2, Math.floor(p));
  const v = spectrum[i] + (spectrum[i + 1] - spectrum[i]) * (p - i);
  return v <= 0.001 ? null : v * 80 - 80 - (p / n) * 5.5;
}

const NOTES = ["C", "Cis", "D", "Dis", "E", "F", "Fis", "G", "Gis", "A", "Ais", "H"];
export function note(hz: number): string {
  const n = Math.round(69 + 12 * Math.log2(hz / 440));
  return `${NOTES[((n % 12) + 12) % 12]}${Math.floor(n / 12) - 1}`;
}
