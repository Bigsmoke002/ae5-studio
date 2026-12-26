# Wie AE5 Studio schätzt, was zu laut ist

Stand: 27.12.2026. Rechenweg in `src/lib/loudness.ts`, Messdaten in `src/lib/measurements.ts`, Tests in `src/lib/loudness.test.ts`.

**Es ist eine Schätzung, kein Messgerät.** Realistisch sind etwa ±5 dB, bei 8 kHz auch mehr. Wer ein Messmikrofon mit Kuppler hat, trägt die Abweichung unter „Gehör → Abgleich“ ein.

## Rechenweg

Für jedes von 64 Bändern (24 Hz bis 19,5 kHz):

```
Pegel im Band (dBFS, gemessen am Ausgang des PCs)
+ EQ an dieser Frequenz (nur wenn EQ und Klangeffekte an sind)
+ 20 · log10(Ausgangsspannung der Verstärkungsstufe)
+ Lautstärke (Master + PCM + Vorn)
+ Empfindlichkeit des Kopfhörers (dB bei 1 V)
+ Frequenzgang des Kopfhörers
− Diffusfeld-Übertragung ans Trommelfell
+ A-Bewertung
```

Läuft Ton, misst die App zusätzlich über „What U Hear“ **hinter** dem DSP. Dann kommen EQ, PCM-Regler, X-Bass, Crystalizer und alle anderen Effekte aus der Messung und nicht aus der Rechnung. Gemittelt wird über die letzten 1,5 Sekunden. An der Karte geprüft: Die gemessene Kurve trifft eine genaue Referenzmessung auf etwa 0,2 dB.

Das Diffusfeld wird abgezogen, weil die Grenzwerte für Schall im Raum gelten und nicht für den Pegel direkt am Trommelfell. Die Summe aller Bänder ist der angezeigte Wert in dB(A).

| Kopfhörer-Verstärkung | Vollausschlag |
|---|---|
| 16–31 Ω | 2,11 V |
| 32–149 Ω | 3,16 V |
| 150–600 Ω | 5,30 V |

Der höchste Wert stammt aus einer fremden Messung an der AE-5 **ohne** Plus, die beiden anderen folgen aus den DAC-Registern (−4,5 und −8,0 dB).

## Kopfhörer

| | SuperMix 5 | DT 700 PRO X |
|---|---|---|
| Impedanz | 19 Ω | 48 Ω |
| Empfindlichkeit | 120 dB bei 1 V | 113,2 dB bei 1 V (100 dB bei 1 mW) |
| Dauerbelastbarkeit | keine Angabe gefunden | 30 mW |
| Frequenzgang | Mittel aus 3 Messungen (HBB, Jaytiss, Timmy) | Mittel aus 3 Messungen (oratory1990, Rtings, Kuulokenurkka) |

Der DT 770 PRO ist ein anderer Kopfhörer, dafür „Anderer“ wählen und Empfindlichkeit und Impedanz eintragen.

## Grenze

80 dB(A) für 40 Stunden pro Woche, nach WHO und ITU-T H.870 für Erwachsene. Wählbar sind auch 85 dB(A) aus dem Arbeitsschutz. Je 3 dB mehr halbiert sich die Zeit:

| Pegel | Zeit pro Woche |
|---|---|
| 80 dB(A) | 40 Stunden |
| 83 dB(A) | 20 Stunden |
| 86 dB(A) | 10 Stunden |
| 89 dB(A) | 5 Stunden |
| 95 dB(A) | 1¼ Stunden |

Mit typischer lauter Popmusik und geradem EQ liegt die 80-dB(A)-Grenze ungefähr bei diesem Reglerstand:

| Verstärkung | SuperMix 5 | DT 700 PRO X |
|---|---|---|
| 16–31 Ω | −28 dB | −22 dB |
| 32–149 Ω | −32 dB | −26 dB |
| 150–600 Ω | −36 dB | −30 dB |

## Die rote Linie im EQ

- **Noch unter der Grenze:** Sie zeigt für jeden Regler einzeln, wie weit er noch hoch darf, bis es insgesamt zu laut wird. Zwei Regler zugleich bis zur Linie sind schon zu viel.
- **Schon darüber:** Die rote Fläche zeigt, was weg muss. Bis zur Linie gesenkt, trifft die Summe genau die Grenze.

## Ansicht „Am Ohr“

Ein Balken je EQ-Bereich, in dB(A), mit der Messkurve des gewählten Kopfhörers gerechnet. Der rote Strich ist die Grenze für diesen Bereich, alles darüber ist rot. Beim Überfahren steht dabei, wie viel der Kopfhörer selbst hier dazugibt oder wegnimmt.

## Was nicht mitgerechnet wird

- X-Bass, Crystalizer und die anderen Effekte, solange kein Ton läuft oder ein anderes Programm „What U Hear“ belegt. Die App sagt es dann unter „Gehör“.
- Sitz und Tiefe im Ohr, undichte Polster oder Ohrstöpsel.
- Streuung zwischen einzelnen Exemplaren.
- Zeiten, in denen AE5 Studio nicht läuft, und andere Ausgabegeräte. Der Wochenzähler kennt nur, was über die AE-5 lief.

Klingeln, dumpfes Hören oder Druck nach dem Hören heißt: Es war zu laut, egal was hier steht.

## Quellen

- SuperMix 5: [Linsoul](https://www.linsoul.com/products/simgot-supermix-5), Messungen auf [hbb.squig.link](https://hbb.squig.link), [jaytiss.squig.link](https://jaytiss.squig.link), [timmyv.squig.link](https://timmyv.squig.link)
- DT 700 PRO X: [beyerdynamic](https://www.beyerdynamic.de/p/dt-700-pro-x), Messungen aus [AutoEq](https://github.com/jaakkopasanen/AutoEq)
- Ausgang der AE-5: [Reference Audio Analyzer](https://reference-audio-analyzer.pro/en/user-report-amp.php?id=1192)
- Grenzwerte: [WHO](https://who.int/publications/i/item/9789241515276), [ITU-T H.870](https://www.itu.int/ITU-T/recommendations/rec.aspx?rec=14953)
