# Mich selbst hören

Reiter „Mikrofon“, Ansicht „Mithören“. Beim Start der App ist es immer aus. Es gibt drei Wege:

| Weg | Wofür | Verzögerung |
|---|---|---|
| USB-Mikrofon | Mikrofon steckt am Rechner, der Ton läuft durch PipeWire | hängt am Puffer, die App misst sie |
| Mit Kabel | Mikrofon mit eigenem Kopfhörerausgang, Klinkenkabel in den Eingang der AE-5 | der Ton geht am Rechner vorbei |
| An der AE-5 | Mikrofon steckt in der Karte | der Ton geht am Rechner vorbei |

Zum Kabelweg: Kann das Mikrofon seinen Ton mit dem vom Rechner mischen, dort nur das Mikrofon wählen. Beim beyerdynamic FOX heißt das: Regler „Mix“ ganz nach rechts. Wie laut du dich hörst, stellst du dann am Mikrofon ein. Die App stellt den Eingang der Karte auf „Line-In“ und beim Ausschalten wieder zurück. Brummt es, hilft ein Massetrennfilter im Kabel.

## USB-Mikrofon

Der Ton nimmt den kurzen Weg vom Mikrofon zur AE-5, an EasyEffects und anderen Filtern vorbei. Der EQ mit 30 Reglern und der feine EQ wirken auch auf die eigene Stimme, denn sie sitzen im Ausgang. Andere Programme nehmen das Mikrofon ungestört weiter auf.

**Puffer.** Kleiner ist schneller, braucht aber mehr Rechenzeit. Knackt es, eine Stufe größer nehmen. Die App fordert den Puffer nur an, solange du dich hörst. Danach nimmt PipeWire wieder seinen eigenen. Ist im Bereich „Kopfhörer“ ein Puffer fest eingestellt, gilt der.

**USB-Puffer.** PipeWire legt den Puffer eines USB-Mikrofons beim Öffnen fest. Hat ein anderes Programm es schon mit großem Puffer offen, öffnet die App es einmal neu. Eine laufende Aufnahme setzt dabei für einen Augenblick aus.

**Verzögerung.** „Ab … ms“ ist aus den Puffern gerechnet, Wandler und USB fehlen darin. Genau wird es mit „Messen“: eine Ohrmuschel direkt ans Mikrofon halten, die App spielt acht leise Klicks (höchstens −20 dBFS) und wartet, bis sie im Mithörweg wieder auftauchen. Darin steckt alles vom Mikrofon bis zum Kopfhörer. Gespeichert wird kein Ton, nur die Zahl, und auch die nur bis zum Beenden.

## Rauschunterdrückung

Der Schalter unter dem Pegel dämpft Lüfter, Tastatur und Stimmen im Raum, solange du nicht sprichst. Er gilt nur für dich im Kopfhörer. Discord, OBS und andere Programme bekommen das Mikrofon unverändert. Umschalten geht mitten im Hören, beim ersten Start ist sie aus.

| Stärke | In den Pausen | Wofür |
|---|---|---|
| leicht | rund 20 dB leiser | etwas Raum soll bleiben |
| mittel | rund 40 dB leiser | normales Zimmer |
| stark | rund 60 dB leiser, praktisch still | lauter Raum, kann leise Wortanfänge verschlucken |

Übliche KI-Filter rechnen in Blöcken von etwa 10 ms. Die hört man hier als Echo. Dieser Filter rechnet Wert für Wert und kostet keine Zeit. Er teilt den Ton in fünf Bereiche, lernt in jedem das Grundrauschen der letzten acht Sekunden und merkt sich, wie laut du ungefähr sprichst. Was deutlich leiser ist als du, gilt als Umgebung.

Das hat Grenzen:

- Während du sprichst, ist der Raum teilweise mit zu hören. Geräusche und Stimme liegen dann übereinander, und das trennt so ein Filter nicht.
- Tippt jemand so laut, wie du redest, kommt es durch. Dann hilft es, näher ans Mikrofon zu gehen.
- Ein Ton, der länger als acht Sekunden gleich bleibt, gilt als Rauschen. Für Musik oder ein Instrument ausschalten.

## Schutz fürs Gehör

- Nur mit Kopfhörern. Schaltest du auf Lautsprecher, geht es aus.
- Beim Einschalten wird es über gut eine Sekunde langsam lauter.
- Ein Begrenzer hält laute Spitzen bei −6 dBFS fest, der Balken wird dann rot.
- Liegt der Ton eine Sekunde lang ohne Pause am Begrenzer, pfeift es. Dann geht das Mithören aus.
- Während der Messung und ein paar Sekunden danach ist der Weg leise, weil Kopfhörer und Mikrofon so nah beieinander pfeifen würden.
- Endet die App oder stürzt sie ab, ist das Mithören vorbei.

Langsames Einblenden, Begrenzer und Pfeifschutz gibt es nur beim USB-Mikrofon. Auf den beiden anderen Wegen mischt die Karte, dort regelst du die Lautstärke am Mikrofon.

## Gemessen

An stummen Geräten in einem eigenen PipeWire, 48 kHz:

| Was | Ergebnis |
|---|---|
| Weg durch PipeWire, Puffer 64 / 128 / 256 | 1,3 / 2,7 / 5,3 ms |
| ohne eigenen Puffer | 42,7 ms |
| zusätzliche Zeit durch Lautstärke und Begrenzer | keine |
| zusätzliche Zeit durch die Rauschunterdrückung | keine |
| Rauschunterdrückung bei Lüfter und Tastatur, mittel / stark | Pausen 39 / 63 dB leiser, Stimme höchstens 0,1 dB |
| Rechenlast mit Rauschunterdrückung, Puffer 32 | unter 2 % eines Kerns |
| Messung mit Klicks gegen eine zweite Rechnung | gleich, auf den Abtastwert |
| nach hartem Beenden der App still | nach 0,01 s |

Sprache, Lüfter und Tastatur waren dabei künstlich gemischt. Dazu kommen die Puffer der Geräte, USB und die Wandler. Mit echten Geräten ist das noch nicht gemessen.
