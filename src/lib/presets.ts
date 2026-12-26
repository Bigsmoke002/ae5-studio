export interface EqPreset {
  name: string;
  bands: number[];
}

/** Voreinstellungen aus Sound Blaster Command unter Windows */
export const CREATIVE_PRESETS: EqPreset[] = [
  { name: "Akustik", bands: [0, 0, 2, 0, 0, 2.5, 2, 2, 2, 3] },
  { name: "Kino", bands: [0, 0, 0, 0, 2, 3, 0, 0, 1, 1] },
  { name: "Klassik", bands: [0, 0, 1.5, 2, 1, 3, 1, 0, 3, 3] },
  { name: "Konzert", bands: [0, 0, 0, 0, 0, 0, 0, -1, 3, -5] },
  { name: "Country", bands: [0, 0, 0, 0, 2, 2.5, 2.5, 2, 3, 3] },
  { name: "Dance", bands: [0, 0, 1, 1.5, 0.5, 1.5, 2, 1, 2.5, 2.5] },
  { name: "Spiele", bands: [0, 0, 3, -2, 0, 3, 0, 0, 3, 2] },
  { name: "Hip-Hop", bands: [0, 0, 2, 2.5, 1.5, 2.5, 0, -2.5, -1, -1.5] },
  { name: "Jazz", bands: [0, 0, 0, 2.5, 2.5, 3, 1, 1, 3, 3] },
  { name: "Pop", bands: [1.7, 2.6, 2.1, 2.7, 0.7, 3.4, 1.2, 5.6, 6, 5.2] },
  { name: "R&B", bands: [0, 0, 0, -1.5, 2.5, 1.5, 2, 0, 2, 1] },
  { name: "Rock", bands: [0, 0, 2, 1, 0, 3, 1, -1, 3, 3] },
  { name: "Stadion", bands: [3.9, 5.7, 4.3, 3, 3.6, 3.5, 3.3, 4, 6, 6.8] },
  { name: "Stimme", bands: [0, 0, -1.5, -0.5, 3, 3, 3, 0, 0, 1] },
];

/** Voreinstellungen, die der Linux-Treiber selbst mitbringt */
export const DRIVER_PRESETS: EqPreset[] = [
  { name: "Akustik", bands: [0, 1.1, 2, 0, 0, 0, 0, 2, 2, 2] },
  { name: "Klassik", bands: [0, 6, 6, 3.1, 0, 0, 0, 0, 3.1, 3.1] },
  { name: "Country", bands: [-1.2, 0, 1.3, 1.3, 1.1, 0, 0, 2, 3.1, 4] },
  { name: "Dance", bands: [-1.2, 2, 3.1, 4.2, -1.2, -1.2, 0, 0, 4, 4] },
  { name: "Jazz", bands: [0, 0, 1.1, 4, 4, 4, 0, 1.1, 3.1, 3.1] },
  { name: "New Age", bands: [0, 2, 2, 0, 0, 0, 1.1, 2, 2, 2] },
  { name: "Pop", bands: [-1.6, 0, 2, 2, 0, -1.2, -1.2, 0, 3.1, 6] },
  { name: "Rock", bands: [-1.2, -1.2, 1.1, 2, -1.2, -1.2, 0, 0, 4, 4] },
  { name: "Stimme", bands: [-2, -1.2, -1.2, 0, 3.1, 4, 3.1, 0, 0, 1.1] },
];
