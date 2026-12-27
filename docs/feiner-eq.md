# Der feine EQ

Die Karte hat zehn feste Bänder in ganzen Dezibel. Wer mehr will, braucht Software. AE5 Studio lässt PipeWire rechnen, und zwar direkt im Ausgang der AE-5. Es gibt also kein zusätzliches Ausgabegerät, und der EQ gilt für alles, was dort läuft.

Der Weg des Tons: Programme → **feiner EQ (PipeWire)** → PCM-Regler → EQ und Effekte der Karte → Master, Vorn → Wandler.

- Bis zu 20 Filter: Glocke, Tiefen, Höhen, Tiefen weg, Höhen weg, Kerbe. Formeln aus dem „Audio EQ Cookbook“, wie bei Equalizer APO und AutoEq.
- „Vorher leiser, automatisch“ senkt den Ton vor den Filtern um die höchste Anhebung der Kurve. So hebt der feine EQ keine Frequenz über den ursprünglichen Pegel.
- Crossfeed legt Tiefen und Mitten leicht aufs andere Ohr. Was drüben dazukommt, wird hier abgezogen, ein Ton in der Mitte bleibt unverändert. Nur bei Stereo.
- PipeWire vergisst den EQ, wenn der Ausgang neu angelegt wird. Solange die App läuft, setzt sie ihn dann wieder ein. „Nach dem Anmelden setzen“ legt `~/.config/autostart/ae5-studio-eq.desktop` an, das ruft einmal `ae5-studio --eq-setzen` auf.
- Braucht PipeWire 1.4 oder neuer. Getestet mit 1.6.12.

## Ohne Knacken verstellen

Ändert sich ein Wert, setzt PipeWire den Filter auf null zurück. In einem 200-Hz-Ton war das ein Sprung nur 10 dB unter dem Ton. Darum gibt es jede Filterkette zweimal: verstellt wird die, die gerade nicht zu hören ist, dann blendet die App in etwa 50 ms über. Danach lagen die Sprünge mehr als 70 dB unter dem Ton, auch beim Ein- und Ausschalten.

Nur beim Umschalten von Crossfeed ist ein leiser Knacks möglich.

## Gemessen

An einem stillen Gerät, PipeWire-Takt 192 kHz, 25 Hz bis 17,5 kHz, größte Abweichung von der gezeichneten Kurve:

| Fall | Abweichung |
|---|---|
| jede Filterart einzeln | 0,03 dB |
| zehn Filter zusammen | 0,04 dB |
| zwanzig Filter, Güte 2, ab 30 Hz | 0,6 dB, nur unter 60 Hz |
| Crossfeed, gleicher Ton links und rechts | 0,01 dB |

Der Fehler im Tiefbass kommt von der Rechengenauigkeit in PipeWire. Er wächst mit der Abtastrate und ist bei 48 kHz am kleinsten.
