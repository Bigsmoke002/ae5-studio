import { useState } from "react";
import type { Fine } from "../lib/fine";
import type { Sliders } from "../lib/sliders";
import { NO_EQ, parseEq, parseGraphic, shape, THIRD_HZ } from "../lib/softeq";
import { useStudio } from "../lib/studio";
import { Button } from "./controls";

const EXAMPLE = {
  filters: "Preamp: -6.2 dB\nFilter 1: ON LSC Fc 105 Hz Gain 5.5 dB Q 0.70\nFilter 2: ON PK Fc 2934 Hz Gain -4.1 dB Q 1.93",
  sliders: "GraphicEQ: 20 -0.5; 25 -0.4; 31 -0.2; 40 0.0; 50 -0.6 …",
};

/** Fertige Kurven von AutoEq oder Equalizer APO, als Filter oder auf die 30 Regler */
export function PasteCurve({ into, fine, sliders, onClose }: { into: "filters" | "sliders"; fine: Fine; sliders: Sliders; onClose: (taken: boolean) => void }) {
  const { say } = useStudio();
  const [text, setText] = useState("");
  const { eq, skipped } = parseEq(text);
  const graphic = parseGraphic(text);
  const n = eq.filters.length;
  const found = graphic
    ? "Kurve mit festen Frequenzen erkannt, sie kommt auf die 30 Regler"
    : n
      ? `${n} Filter erkannt${skipped ? `, ${skipped} übersprungen` : ""}`
      : "Darin ist keine Kurve, die ich lesen kann.";
  const take = () => {
    if (graphic) sliders.take30(graphic);
    else if (into === "sliders") sliders.take30(THIRD_HZ.map((hz) => shape({ ...NO_EQ, on: true, filters: eq.filters }, hz, fine.rate)));
    else fine.change({ on: true, filters: eq.filters, preamp: eq.preamp });
    if (graphic && into === "filters") say("Die Kurve liegt jetzt auf den 30 Reglern in der Ansicht „EQ“.");
    onClose(true);
  };
  return (
    <div className="modal" onClick={(e) => e.target === e.currentTarget && onClose(false)}>
      <div role="dialog" aria-label="Kurve einfügen">
        <p className="modal-text">
          Text von AutoEq („GraphicEQ.txt“ oder „ParametricEQ.txt“) oder Equalizer APO. {into === "filters" ? "Filter ersetzen die jetzigen." : "Er ersetzt die Stellung der 30 Regler."}
        </p>
        <textarea autoFocus className="short" value={text} onChange={(e) => setText(e.target.value)} aria-label="Kurve als Text" placeholder={EXAMPLE[into]} />
        <div className="modal-end">
          <span className="dim">{text.trim() ? found : ""}</span>
          <Button onClick={() => onClose(false)}>Abbrechen</Button>
          <Button primary disabled={!graphic && !n} onClick={take}>
            Übernehmen
          </Button>
        </div>
      </div>
    </div>
  );
}
