# Der feine EQ

Die Karte hat zehn feste Bänder in ganzen Dezibel. Wer mehr will, braucht Software. AE5 Studio lässt PipeWire rechnen, und zwar direkt im Ausgang der AE-5. Es gibt also kein zusätzliches Ausgabegerät, und der EQ gilt für alles, was dort läuft.

Der Weg des Tons: Programme → **feiner EQ und 30 Regler (PipeWire)** → PCM-Regler → EQ und Effekte der Karte → Master, Vorn → Wandler.

- Bis zu 20 Filter: Glocke, Tiefen, Höhen, Tiefen weg, Höhen weg, Kerbe. Formeln aus dem „Audio EQ Cookbook“, wie bei Equalizer APO und AutoEq.
- „Vorher leiser, automatisch“ senkt den Ton vor den Filtern um die höchste Anhebung der Kurve. So hebt der feine EQ keine Frequenz über den ursprünglichen Pegel.
- Crossfeed legt Tiefen und Mitten leicht aufs andere Ohr. Was drüben dazukommt, wird hier abgezogen, ein Ton in der Mitte bleibt unverändert. Nur bei Stereo.
- PipeWire vergisst den EQ, wenn der Ausgang neu angelegt wird. Solange die App läuft, setzt sie ihn dann wieder ein. „Nach dem Anmelden setzen“ legt `~/.config/autostart/ae5-studio-eq.desktop` an, das ruft einmal `ae5-studio --eq-setzen` auf.
- Spielt nichts, schläft der Ausgang nach ein paar Sekunden. Einen neuen Aufbau nimmt PipeWire dann an, die Werte aber nicht, und der Ton liefe später am EQ vorbei. Darum hält die App den Ausgang beim Setzen kurz mit Stille wach. Einmal gesetzt, übersteht der EQ den Schlaf.
- Braucht PipeWire 1.4 oder neuer. Getestet mit 1.6.12.

## 30 Regler

Drei je Oktave, 25 Hz bis 20 kHz, jeder in Schritten von 0,5 dB zwischen −24 und +15 dB. Jeder Regler ist eine Glocke mit Güte 3, sie hängen hinter den eigenen Filtern in derselben Kette.

Benachbarte Glocken überlappen sich. Stellt man alle 30 auf +6 dB, käme ohne Ausgleich deutlich mehr heraus. Darum rechnet die App aus, wie stark jede Glocke wirklich sein muss, damit die Summe genau durch alle Regler geht. Nahe der halben Abtastrate werden solche Filter außerdem schmaler, das gleicht eine angepasste Güte aus. Zwischen zwei gleich hohen Reglern weicht die Kurve höchstens 0,3 dB ab. Die Filterwerte passen zu einem Takt; wechselt PipeWire ihn, rechnet die App neu.

„Ausgleichen“ zieht einen gemessenen Kopfhörer Richtung Diffusfeld: gemittelt über rund ein Drittel einer Oktave, höchstens +8 und −12 dB, über 8 kHz schrittweise nur noch zur Hälfte, weil die Messung dort stark vom Sitz abhängt. Zahlen und Quellen: [lautheit.md](lautheit.md).

An einem stillen Gerät gemessen, Takt 96 kHz, 24 Hz bis 20,5 kHz, größte Abweichung von der gezeichneten Kurve:

| Fall | unter 200 Hz | darüber |
|---|---|---|
| alle auf +6 dB | 0,20 dB | 0,01 dB |
| abwechselnd +6 und −6 dB | 0,29 dB | 0,02 dB |
| nur 25 Hz auf +15 dB | 0,51 dB | 0,02 dB |
| 30 Regler und 20 eigene Filter | 0,35 dB | 0,01 dB |

Beim Ziehen lagen die Sprünge mehr als 70 dB unter dem Ton. Eine Änderung ist nach 0,1 Sekunden zu hören, im Tiefbass nach 0,2. PipeWire brauchte dafür bei 96 kHz rund 6 % eines Kerns (Ryzen, 24 Threads), mit 20 Filtern dazu 9 %.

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
