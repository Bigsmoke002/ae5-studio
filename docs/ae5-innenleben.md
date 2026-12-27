# Sound BlasterX AE-5 Plus von innen

Stand 27.12.2026, für diese Karte: PCI `0000:09:00.0`, `1102:0012`, Subsystem `1102:0191`, Kernel 6.18.68-1-cachyos-lts, Treiber `snd_hda_codec_ca0132`.

Woher eine Angabe stammt, steht jeweils dabei:

- **[K]** an dieser Karte abgelesen (sysfs, `/proc/asound`, Kernel-Log, Mixer), ohne etwas zu schreiben
- **[L]** aus dem Linux-Treiber `ca0132.c`
- **[S]** aus dem offenen Treiber SbAe9-Drv 0.15.0, der auf Windows-Mitschnitten beruht
- **[R]** hier nachgerechnet
- **[M]** am 27.12.2026 an dieser Karte gemessen: leises Testsignal auf die stummgeschaltete AE-5, Aufnahme über „What U Hear“, Regler danach zurückgestellt

Was niemand außerhalb von Creative kennt, steht am Ende unter „Offen“.

## 1. Bausteine

| Baustein | Aufgabe | Zugang | Quelle |
|---|---|---|---|
| CA0132 „Sound Core3D“, Codec 1, ID `1102:0011`, Rev. `100918` | HD-Audio-Codec mit Quartett-DSP und 8051-Controller | HDA-Verben | K, L |
| CA0113 | PCIe-Brücke mit I²C, GPIO und Serialisierern | BAR2, 16 KB ab `0xeb600000` | K, L |
| ESS ES9016K2M | DAC für Front und Kopfhörer | I²C `0x48`, Chip-ID 6 | S |
| Schaltchip | legt Front oder Kopfhörer auf den Ausgang | I²C `0x30`, Werte `0x00` / `0x3f` | L, S |
| Kopfhörerverstärker „Xamp“ | getrennt aufgebaut, ohne eigene Register | nur über Schaltchip und DAC | L |
| CA0132-eigene DACs | Center/Sub (Knoten `0x03`) und hinten (`0x04`) | HDA | K, L |
| 5 × APA102 | Beleuchtung auf der Karte | GPIO 2 (Daten), 3 (Takt) | L |
| WS2812-Anschluss | externer LED-Streifen, bis 100 LEDs | HDA-DMA über die Serialisierer | L |

BAR0 (16 KB ab `0xeb604000`) ist der normale HDA-Controller. Die Karte läuft ohne MSI und ohne Snooping. [K]

## 2. Der Weg des Tons

```
Programm
  → PipeWire
  → "PCM" (Software, 0,2 dB je Schritt, −51 … 0 dB)
  → HDA-Knoten 0x02, Stream 0x05
  → DSP: Modul 0x96 (Effekte, EQ), 96 kHz
  → DSP: Modul 0x32 (Lautstärke, dB als Fließkomma)
  → Stream 0x18, Anschlusspunkt 0xd0, I²S
  → ES9016K2M (Filter, Trimmung = Kopfhörer-Verstärkung)
  → Schaltchip 0x30
  → Kopfhörerverstärker oder Line-Out vorne
```

Vier Folgerungen, die man den Reglern nicht ansieht:

1. **Kopfhörer und Front teilen sich den Wandler `0x02`.** „Front“ stumm heißt darum auch: Kopfhörer stumm. Siehe Abschnitt 9. „Front“ hat zwei Kanäle: 90,89 am Regler ergibt `0x50 0x4f` am Wandler, die rechte Seite ist also genau 1 dB leiser. Darauf beruht die getrennte Lautstärke für links und rechts. [M]
2. **Der DAC selbst steht immer auf 0 dB.** Die Lautstärke liegt im Verstärker von Knoten `0x02` und im DSP. [L, S]
3. **Der EQ hat keine Reserve.** Der Treiber setzt die DSP-Aussteuerreserve (`0x96/0x3c`) auf 0 und reicht die EQ-Vorverstärkung (`0x96/0x0a`) nicht als Regler heraus. Anheben kann also übersteuern. [L]
4. **Dolby und DTS rechnet nicht die Karte.** Auch unter Windows macht das der Prozessor. Die Karte schickt nur den fertigen IEC-61937-Strom durch den optischen Ausgang; Knoten `0x05` und `0x06` melden dafür `PCM AC3`. [K]

## 3. DSP-Befehle

Der DSP hört auf Nachrichten aus Kopf und Daten über Knoten `0x16`. Kopf (32 Bit): Größe `[31:27]`, Fehler `26`, Antwort `25`, Gerät `24`, Befehl `[23:17]`, Lesen `16`, Quelle `[15:8]`, Modul `[7:0]`. Werte sind IEEE-754-Fließkommazahlen. [L]

### Modul `0x96`: Ausgang

| Befehl | Bedeutung | Werte |
|---|---|---|
| `0x00` `0x01` | Surround an, Stärke | 0/1, 0…1 |
| `0x02` `0x03` | Dialog+ an, Stärke | 0/1, 0…1 |
| `0x04` `0x05` `0x06` | Smart Volume an, Stärke, Modus | Modus 0 normal, 1 laut, 2 Nacht |
| `0x07` `0x08` | Crystalizer an, Stärke | 0/1, 0…1 |
| `0x09` | EQ an | 0/1 |
| `0x0a` | EQ-Vorverstärkung | dB, im Kernel-Treiber nicht erreichbar |
| `0x0b`…`0x14` | EQ 31 Hz … 16 kHz | −24 … +24 dB |
| `0x15` `0x16` | Bassumleitung an, Grenze | Hz |
| `0x17` | X-Bass-Grenze | 10 … 1000 Hz, Regler × 10 |
| `0x18` `0x19` | X-Bass an, Stärke | 0/1, 0…1 |
| `0x1a`…`0x1d` | Vollbereich vorn, Center/Sub, hinten, Seite | 0 = Vollbereich |
| `0x1e` | Subwoofer-Anhebung | 0/1 |
| `0x1f` | Lautsprecher-EQ benutzen (Kopfhörer-Profile) | 0/1 |
| `0x20` | Center-EQ | 0/1 |
| `0x21`…`0x28` | Pegel je Lautsprecher | dB |
| `0x29`…`0x30` | Phase je Lautsprecher drehen | 0/1 |
| `0x31`…`0x38` | Verzögerung je Lautsprecher | Sekunden, Grundwert 0,0001 |
| `0x3a` | Ausgang stumm | 0/1 |
| `0x3c` | Aussteuerreserve | 0 = keine |

### Modul `0x95`: Mikrofon

| Befehl | Bedeutung |
|---|---|
| `0x00`…`0x03` | Echo-Unterdrückung, im Kernel-Treiber nicht erreichbar |
| `0x04` `0x05` | Rauschfilter an, Stärke. Dazu `0x47/0x00` mit demselben Wert |
| `0x06`…`0x09` | Voice Focus, `0x08` = Winkel 20 … 180° |
| `0x0a`…`0x12` | Stimmverfremdung, an + 8 Werte. `0x0e` Tonhöhe, `0x0f` Formanten |
| `0x13`…`0x1b` | Mikrofon-EQ, an + 8 Bänder, im Kernel-Treiber nicht erreichbar |
| `0x2c` `0x2d` | Mikrofon-Smart-Volume an, Stärke |

### Übrige Module

| Modul | Bedeutung |
|---|---|
| `0x80` | Hauptsteuerung. `0x00` Mikrofonquelle, `0x04` Lautsprecheranordnung (2.0 = 1, 2.1 = 2, 4.0 = 5, 4.1 = 6, 5.1 = 8), `0x05` Sprachverarbeitung, `0x0d` Mikrofon mithören, siehe Abschnitt 11 |
| `0x32` | Ausgangslautstärke, `0x03` links, `0x04` rechts, danach `0x02` |
| `0x37` | Eingangslautstärke, `0x02` links, `0x03` rechts, danach `0x01`. `0x08`, `0x10` interne Schleife, `0x23` Weg zur Aufnahme |
| `0x31` | Quelle für What U Hear |
| `0x8f` | Dämpfung bei umgangenem Lautsprecher-EQ |

## 4. DAC-Register (I²C `0x48`)

| Register | Bedeutung | Werte |
|---|---|---|
| `0x01` | Eingang | `0x80` I²S 32 Bit, `0x81` S/PDIF |
| `0x04` | automatische Stummschaltung | 0 = aus |
| `0x06` | De-Emphasis | `0x48` = aus |
| `0x07` | Filter und Stummschaltung | `0xa0` langsam, `0xc0` minimalphasig, `0x80` schnell. Bits 0–1 = stumm |
| `0x0a` | Takt | `0x05` Slave, `0x15` synchron (384 kHz) |
| `0x0b` | S/PDIF-Quelle | `0x12` |
| `0x0d` `0x17` `0x19` | Klirr-Kompensation | Lautsprecher `40 00 00`, Kopfhörer `00 00 00` (Kernel), `00 00 02` (Windows) |
| `0x0f` `0x10` | Dämpfung links, rechts | 0,5 dB je Schritt |
| `0x11`…`0x14` | Trimmung = Kopfhörer-Verstärkung | siehe unten |
| `0x40` | Chip-ID | Bits 4–2 = 6 |

Die Verstärkungsstufen sind reine DAC-Trimmung, 32 Bit, niederwertiges Byte zuerst, `0x7fffffff` = 0 dB. Nachgerechnet [R]:

| Stufe | Bytes | Wert | Pegel | Vollausschlag |
|---|---|---|---|---|
| 16–31 Ω | `ff 2c f5 32` | `0x32f52cff` | −8,0 dB | rund 2,1 V |
| 32–149 Ω | `38 a8 3e 4c` | `0x4c3ea838` | −4,5 dB | rund 3,2 V |
| 150–600 Ω | `ff ff ff 7f` | `0x7fffffff` | 0 dB | rund 5,3 V |

Die Spannungen beruhen auf einer fremden Messung an der AE-5 **ohne** Plus (14,46 dBV Leerlauf, 1,11 Ω Ausgangswiderstand). Einzelheiten in [lautheit.md](lautheit.md).

## 5. Schaltchip (I²C `0x30`)

| Register | Lautsprecher | Kopfhörer |
|---|---|---|
| `0x2e` | `00` | `3f` |
| `0x30` | `00` | `3f` |
| `0x32` | `3f` | `00` |
| `0x2b` `0x2d` | `3f` (Versorgung, beim Start) | `3f` |
| `0x28` | `00` | `00` |

Dazu kommt der Port-Plan des Codecs: `0xa4` für Lautsprecher, `0xa1` für Kopfhörer. [L, S]

## 6. BAR2

| Adresse | Bedeutung |
|---|---|
| `0x004` | Board-Kennung, `0x01910002` bei der AE-5 Plus [S] |
| `0x01c` | Grundschaltung, `0x00880680` |
| `0x100` `0x104` | Format und Kanal-Zuordnung der Serialisierer |
| `0x204` `0x20c` `0x210` `0x804` | I²C-Schreiben, Ablauf unten |
| `0x304` | Reset-Leitungen |
| `0x320` | GPIO, 16 Bit: Bits 0–3 = Pin, Bit 8 = Pegel |
| `0x400` `0x408` `0x40c` `0x410` | Serialisierer an, Takt |
| `0x42c`…`0x4fc` | vier Serialisierer |
| `0x840` `0x854` `0x860` | I²C-Status |
| `0xc00`…`0xc14` | UART, bei der AE-9 für die Bedieneinheit, hier ungenutzt |

Ein I²C-Befehl: `0x210` ← `7e`, dann `5a` (Freigabe) · `0x20c` ← `00800005` · `0x804` ← Gerät · `0x20c` ← `00800005` · `0x204` ← Register + Wert × 256 · 20 ms warten · `0x20c` ← `00800004` · `0x210` ← `0`. [L]

GPIO 0 und 1 geben den Ton frei, 2 und 3 gehören den LEDs.

## 7. Beleuchtung

**Auf der Karte:** 32 Nullen, fünf Blöcke `ff B G R`, 32 Einsen. Jedes Bit sind drei 16-Bit-Schreibzugriffe auf `0x320`: `0x102` oder `0x002`, dann `0x103`, dann `0x003`. [L]

**Streifen:** 24 Bit je LED werden auf vier 32-Bit-Tonworte gestreckt und als 44,1-kHz-Stream über einen freien HDA-Kanal gesendet. Danach müssen 19 Register genau so zurückgeschrieben werden, wie sie waren, sonst schweigen die Analogausgänge. Das kann nur ein Treiber sauber. [L]

Der hier laufende Kernel 6.18 LTS kennt beide Regler noch nicht. Die LEDs auf der Karte gehen über den Helfer `ae5-helper`, der Streifen erst mit einem Kernel, der `AE-5 LED Strip` mitbringt. In `linux-cachyos` 7.4.0 ist der Regler enthalten, ausprobiert ist er noch nicht. [K]

## 8. Start und Direct Mode

Start: BAR2 einrichten (37 Schreibzugriffe) → Codec zurücksetzen → `ctefx-desktop.bin` in den DSP laden → Mikrofon und Streams → DAC einrichten → Effekte auf Grundwerte. Dabei schreibt der Treiber die EQ-Bänder im DSP auf 0, merkt sich aber die alten Reglerwerte. **Regler und Klang passen dann nicht mehr zusammen**, bis jedes Band neu geschrieben wird. AE5 Studio macht das beim Start. [L]

Direct Mode umgeht den DSP:

| Rate | Weg |
|---|---|
| 48, 96, 192 kHz | I²S, DAC im Slave-Takt |
| 384 kHz | I²S, DAC synchron (`0x0a` = `0x15`) |
| 44,1 und 88,2 kHz | S/PDIF-Sender der Karte, DAC-Eingang `0x81` |

Beim Kernel-Treiber gibt es keinen Direct Mode. Dafür braucht es SbAe9-Drv. [S]

Ohne Direct Mode nimmt Knoten `0x02` nur 16, 44,1, 48, 88,2 und 96 kHz an. Steht PipeWire höher, muss es für die Karte umrechnen. [K]

Setzt eine WirePlumber-Regel `audio.rate` für den Ausgang, bleibt die Karte immer bei diesem Wert, auch wenn PipeWire auf etwas anderes gestellt ist. AE5 Studio liest das aus und bietet dann nur diese Rate an. Oben rechts steht die Rate, die ALSA an der Karte wirklich eingestellt hat. [K]

## 9. Fehler, die hier gefunden wurden

**Kopfhörer stumm durch PipeWire.** Das PipeWire-Profil `analog-output-headphones` setzt `Front` auf aus, weil Kopfhörer sonst meist einen eigenen Wandler haben. An dieser Karte sitzt der Kopfhörer aber auf dem Front-Wandler. Gemessen: aktiver Anschluss „Kopfhörer / Kopfhörer“, `Front [off]`, Knoten `0x02` meldet `0xd8` = −2 dB **mit gesetztem Stumm-Bit**. Gehört wurde es nicht, denn dafür hätte unangekündigt Ton kommen müssen. [K, L]

**Bassumleitung nimmt den falschen Regler.** `ca0132_alt_surround_set_bass_redirection()` schreibt beim Einschalten die X-Bass-Grenze statt der Umleitungs-Grenze. AE5 Studio setzt die richtige danach noch einmal. [L]

**Bassumleitung eine Stufe daneben.** Für „Bass Redirection Crossover“ liest der Treiber `float_xbass_xover_lookup[idx]` ohne das nötige −1. Stufe N ergibt darum (N + 1) · 10 Hz, und Stufe 100 liest hinter dem Ende der Tabelle. Bei der X-Bass-Grenze stimmt es (N · 10 Hz). AE5 Studio rechnet das um und geht höchstens bis Stufe 99. [L]

**EQ-Voreinstellung verstellt die Bänder nicht.** „FX: Equalizer Preset Switch“ schreibt neue Werte in den DSP, die Bandregler bleiben stehen. AE5 Studio schreibt darum immer die Bänder selbst. [L]

**X-Bass bei 2.1 und mehr.** Mit Lautsprechern und Subwoofer schaltet der Treiber X-Bass still ab. [L]

**„What U Hear“-Regler ohne Wirkung.** Lautstärke und Schalter von „What U Hear“ ändern an der Aufnahme nichts (0,0 dB bei Stufe 50, 70 und 99 und bei „aus“). AE5 Studio zeigt den Regler deshalb nicht. [M]

## 10. Wenn die Karte abstürzt

Zeichen: im PCI-Befehlsregister fehlen „Memory“ (Bit 1) oder „Bus Master“ (Bit 2), der Codec meldet keinen Zustand mehr. Abhilfe ohne Neustart: Gerät vom Bus nehmen (`remove`), Bus neu einlesen (`rescan`), Treiber lädt den DSP neu, Regler zurückschreiben.

Der Pfad zur Karte ist `00:01.2` → `02:00.0` → `03:05.0` → `09:00.0`. Alle vier dürfen nicht in den Stromsparzustand. Dass Stromsparen der Auslöser der Abstürze ist, ist eine begründete Vermutung, kein Nachweis.

Der SbAe9-Autor beschreibt außerdem: Nach einem Warmstart von Linux mit Kernel-Treiber nach Windows klingt der DSP dort kratzig und verstimmt. Abhilfe: Netzteil 30 Sekunden aus. [S]

## 11. Was Windows hat und der Kernel-Treiber nicht

| Funktion | Lösung in AE5 Studio |
|---|---|
| Scout Mode | nachgebaut: Smart Volume 90 % und Creatives EQ-Kurve |
| 20 EQ-Voreinstellungen | als Bandwerte hinterlegt, auf ganze dB gerundet |
| Dolby Digital Live, DTS Connect | FFmpeg, über den optischen Ausgang |
| LEDs auf der Karte | über den Helfer |
| EQ-Vorverstärkung | „Reserve schaffen“ schiebt die ganze Kurve nach unten |
| Mikrofon mithören | über den Helfer, siehe unten |
| Direct Mode bis 384 kHz, optischer Spiegel, Kopfhörer-Profile, Lautsprecher-Abstände | nur mit SbAe9-Drv. Die Schalter sind da und erklären das |

### Mikrofon mithören

Der DSP mischt das Mikrofon selbst auf den Ausgang, der Ton läuft also nicht durch den Rechner. Der Kernel-Treiber hat dafür keinen Regler. Der Helfer schickt den Befehl `0x80/0x0d` mit 1,0 oder 0,0 auf demselben Weg wie der Treiber: je 32-Bit-Wort zwei Verben an Knoten `0x16`, davor und danach auf „bereit“ warten. [L, S]

Mit einem Mikrofon an der Karte ist das noch nicht ausprobiert. Geprüft ist bisher nur, dass der Helfer genau die Befehlsfolge des Treibers schickt.

- Es geht nur, solange der Mikrofoneingang aufnimmt. AE5 Studio hält ihn dafür offen und verwirft den Ton. [S]
- Nach dem Ausschalten muss `0x37/0x23` nach 50 ms wieder auf 1,0, sonst sind spätere Aufnahmen rund 20 dB zu leise. [S]
- Kernel-Treiber und Helfer dürfen sich nicht ins Wort fallen. Der Helfer sperrt darum für die paar Millisekunden alle Regler der Karte über ALSA und gibt sie sofort wieder frei.
- Endet die App oder stürzt sie ab, schaltet der Helfer das Mithören selbst aus. Ein Neustart der Karte setzt es ohnehin zurück.

## 12. Was der DSP mit dem Ton macht, gemessen

„What U Hear“ (Gerät 2) liefert den Ton **nach** PCM-Regler, EQ und Effekten und **vor** Master, Vorn und Kopfhörer-Verstärkung. Ohne EQ und Effekte kommt er mit −0,16 dB unverändert heraus. „Master stumm“ schaltet ihn mit ab. Das Gerät lässt sich nur einmal öffnen. [M]

**EQ:** Band 31 Hz ist ein Kuhschwanzfilter nach unten, Band 16 kHz einer nach oben. Die acht dazwischen sind Glocken genau auf 62, 125, … 8000 Hz, auf halber Höhe rund 0,82 Oktaven breit. Der Nachbarregler bekommt nur etwa 0,5 dB ab. Ein einzelner Regler auf +12 bringt 11,3 dB, auf +6 nur 4,9 dB. Alle zusammen auf +12 ergeben 10,5 bis 13,8 dB. [M]

| Einstellung | 31 | 62 | 125 | 250 | 500 | 1k | 2k | 4k | 8k | 16k |
|---|---|---|---|---|---|---|---|---|---|---|
| Kurve am Regler | 4 | 3 | 2 | 0 | −1 | −2 | −1 | 0 | 1 | 1 |
| gemessen, dB | 4,2 | 3,4 | 1,6 | 0,1 | −1,1 | −1,8 | −1,1 | 0,0 | 1,0 | 1,3 |

**Effekte**, Änderung je Bereich in dB bei Rauschen mit −50 dBFS, auf etwa 1 dB genau. Bei lauter Musik kann das anders aussehen, falls Crystalizer und Smart Volume auf den Pegel reagieren. Das ist nicht geprüft. [M]

| Effekt | 31 | 62 | 125 | 250 | 500 | 1k | 2k | 4k | 8k | 16k |
|---|---|---|---|---|---|---|---|---|---|---|
| X-Bass 50 %, bis 80 Hz | 12 | 19 | 10 | 1 | 0 | 0 | 0 | 0 | 0 | 0 |
| Crystalizer 100 % | 6 | 3 | 3 | 2 | 1 | 2 | 4 | 6 | 7 | 7 |
| Dialog+ 100 % | −3 | −1 | −2 | −2 | −2 | −2 | −2 | −2 | −2 | −2 |

Auch mit einer Grenze von 10 Hz wirkt X-Bass noch: 30 % heben 31 Hz um 18 dB und 62 Hz um 4 dB. [M]

**Übersteuern:** An diesem Abgriff wird hart bei 0 dBFS abgeschnitten. Ein 60-Hz-Ton mit −6 dBFS klirrt bei +4 dB nicht (−101 dB), bei +8 dB deutlich (−54 dB). [M]

## 13. Offen

- **Der Inhalt der DSP-Firmware.** `ctefx-desktop.bin` ist Maschinencode eines undokumentierten Prozessors. Bekannt ist, welche Befehle er versteht, nicht wie Surround oder Crystalizer rechnen.
- **Der Programmcode des 8051** im Codec. Bekannt sind nur die benutzten Speicherstellen und Parameter.
- Die Bedeutung von BAR2 `0x800`, `0x830`, `0x86c` und mehrerer Werte in `0x40x` und `0xc0x`. Sie werden aus Windows-Mitschnitten übernommen.
- Die echte Ausgangsspannung dieser AE-5 **Plus**. Dafür müsste man mit einem Multimeter messen.

## Quellen

- Linux: `sound/hda/codecs/ca0132.c` (GPL-2.0)
- SbAe9-Drv 0.15.0, Commit `bc843ba`: <https://github.com/3xHelix/SbAe9-Drv>, besonders `docs/AE5.md`
- Messung AE-5: <https://reference-audio-analyzer.pro/en/user-report-amp.php?id=1192>
