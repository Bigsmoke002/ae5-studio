const MINUS = "−";

/** 3 → "+3", -2 → "−2", 0 → "0" */
export const signed = (v: number) =>
  (v > 0 ? "+" : v < 0 ? MINUS : "") + String(Math.abs(v)).replace(".", ",");

/** Deutsche Zahl mit echtem Minuszeichen */
export const num = (v: number, digits = 0) => {
  const t = Math.abs(v).toFixed(digits).replace(".", ",");
  return v < 0 && Number(Math.abs(v).toFixed(digits)) !== 0 ? MINUS + t : t;
};

const WORDS: Record<string, string> = {
  Speakers: "Lautsprecher",
  Headphone: "Kopfhörer",
  "Slow Roll Off": "Langsam",
  "Minimum Phase": "Minimalphase",
  "Fast Roll Off": "Schnell",
  Loud: "Laut",
  Night: "Nacht",
  Microphone: "Mikrofon",
  "Line In": "Line-In",
  "Front Microphone": "Front-Mikrofon",
  Off: "Aus",
  Female2Male: "Frau zu Mann",
  Male2Female: "Mann zu Frau",
  ScrappyKid: "Kind",
  Elderly: "Alter Mensch",
  Orc: "Ork",
  Dwarf: "Zwerg",
  AlienBrute: "Alien",
  Robot: "Roboter",
  Marine: "Soldat",
  DeepVoice: "Tiefe Stimme",
  Munchkin: "Wichtel",
  Male: "Mann",
  Female: "Frau",
  Kid: "Kind",
  "Deep Voice": "Tiefe Stimme",
  Chipmunk: "Streifenhörnchen",
  Brute: "Rohling",
  Unstable: "Zittrig",
};

/** Bezeichnungen des Treibers auf Deutsch, Unbekanntes bleibt stehen */
export const de = (label: string) =>
  WORDS[label] ??
  (/16.31/.test(label) ? "16–31 Ω" : /32.149/.test(label) ? "32–149 Ω" : /150.600/.test(label) ? "150–600 Ω" : label);

export const hz = (f: number) => (f >= 1000 ? `${num(f / 1000, f % 1000 ? 1 : 0)} kHz` : `${f} Hz`);
