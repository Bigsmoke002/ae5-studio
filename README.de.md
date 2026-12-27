# AE5 Studio

[English](README.md)

Einstellungen für die Creative Sound BlasterX AE-5 und AE-5 Plus unter Linux. Spricht direkt mit ALSA und PipeWire und nutzt den Treiber `ca0132`, der im Kernel steckt.

![AE5 Studio](docs/bilder/eq.png)

Entwickelt und getestet auf einem Rechner: AE-5 Plus, CachyOS, KDE Plasma unter Wayland. Die AE-5 ohne Plus wird erkannt, ist aber nicht getestet. Andere Creative-Karten fasst die App nicht an.

## Was wo ist

| Bereich | Inhalt |
|---|---|
| oben | Profile, Kurve A/B, Karte neu starten |
| Mitte | EQ mit 10 oder 30 Reglern, Live-Spektrum vor und nach der Karte, gemessene Wirkung, 23 Voreinstellungen, rote Grenze. Kurven zeichnen, glätten, umkehren, als Text einfügen, Kopfhörer ausgleichen. Umschaltbar auf „Feiner EQ“, „Am Ohr“ (dB(A) je Bereich) und „Verlauf“ (die letzten zehn Sekunden) |
| rechts | Pegel, Lautstärke, links und rechts getrennt, Kopfhörer/Lautsprecher, Stumm, geschätzte dB(A) |
| Klang | Surround, Crystalizer, X-Bass, Dialog+, Smart Volume, Scout Mode, virtuelles 7.1 |
| Feiner EQ | bis zu 20 Filter mit freier Frequenz, Stärke und Güte, Kurven von AutoEq und Equalizer APO, Crossfeed |
| Programme | Lautstärke und Stumm für jedes Programm, auf Wunsch ein eigenes Profil, solange es Ton ausgibt |
| Kopfhörer | Verstärkung, DAC-Filter, Erkennung, Abtastrate bis 96 kHz, Puffer |
| Lautsprecher | 2.0 bis 5.1, Pegel je Kanal, Bassumleitung, Kanaltest |
| Dolby & DTS | Dolby Digital Live und DTS Connect über den optischen Ausgang |
| Mikrofon | Eingang, Vorverstärkung, Rauschfilter, Voice Focus, 14 Stimmen, sich selbst hören |
| Licht | LEDs auf der Karte und am Streifen, 7 Effekte |
| Gehör | Kopfhörer wählen, Pegel, Wochenmenge, Grenze, auf Wunsch automatisch leiser |
| Messen | Lautheit in LUFS, Spitzen, Dynamik, Stereobild, Phase, Testton |
| Technik | Wiedergabe, Steckplatz, Chip und PipeWire live |
| Karte | Zustand, Neustart nach Absturz, Bericht, Tastenkürzel |

Regler: senkrecht ziehen, Umschalt für fein, Mausrad, Pfeiltasten, Doppelklick für den Grundwert. Ein einfacher Klick verstellt nichts. Im feinen EQ setzt ein Doppelklick einen Filter, das Mausrad ändert die Breite, Entf löscht. Strg+Z nimmt Änderungen am EQ zurück.

## 10 oder 30 Regler

Die zehn Regler rechnet die Karte selbst. Die 30, drei je Oktave von 25 Hz bis 20 kHz, rechnet PipeWire davor, der EQ in der Karte bleibt dann aus. Jede Seite merkt sich ihre Kurve, Kurve A und B gibt es für beide getrennt.

Was über 0 dB liegt, wird vorher abgesenkt, damit nichts übersteuert. Mit Anhebungen ist es darum etwas leiser als mit zehn Reglern. Abschalten lässt sich das unter „Feiner EQ“ mit „Vorher leiser, automatisch“. Damit die 30 Regler auch ohne die App gelten, dort „Nach dem Anmelden setzen“ einschalten.

![30 Regler](docs/bilder/dreissig.png)

## Tastenkürzel

In KDE unter „Tastatur“, „Kurzbefehle“ AE5 Studio als Programm hinzufügen, dann bekommt jeder Punkt eine eigene Taste. Die Befehle gehen auch ohne offenes Fenster und lassen sich in jeder anderen Oberfläche eintragen:

```
ae5-studio --lauter          ae5-studio --leiser
ae5-studio --stumm           ae5-studio --eq
ae5-studio --kopfhoerer      ae5-studio --lautsprecher
ae5-studio --profil "Name"   ae5-studio --profile
ae5-studio --mithoeren       (nur mit offener App)
```

## Gut zu wissen

Beim ersten Start schaltet die App alle Klangeffekte aus, nur der EQ bleibt an. Der Knopf „Nur EQ“ macht das jederzeit wieder.

„Mich selbst hören“ geht mit einem USB-Mikrofon, mit einem Kabel vom Mikrofon in die Karte und mit einem Mikrofon an der AE-5. Nur mit Kopfhörern, weil es über Lautsprecher pfeifen würde. Für USB-Mikrofone gibt es eine Rauschunterdrückung ohne zusätzliche Verzögerung. Wie das alles geht: [Mich selbst hören](docs/mithoeren.md).

Grau und mit „Nur mit SbAe9-Drv“ beschriftet ist, was der Kernel-Treiber nicht kann.

Die Lautheit ist eine Schätzung auf etwa ±5 dB. Sie ersetzt keine Messung und keinen ärztlichen Rat.

**Noch ungetestet:** Dolby und DTS an einem echten Receiver, Abtastraten über 48 kHz, „Mich selbst hören“ mit Kabel oder mit einem Mikrofon an der Karte, die LEDs und der Neustart nach einem echten Absturz. LED-Streifen brauchen einen Treiber, der sie unterstützt.

„Feiner EQ“ und „Am Ohr“ mit Beispielwerten:

![Feiner EQ](docs/bilder/feiner-eq.png)

![Am Ohr](docs/bilder/am-ohr.png)

## Installieren

### Arch, CachyOS und Verwandte

```bash
git clone https://github.com/Bigsmoke002/ae5-studio.git
cd ae5-studio/packaging/arch
makepkg -si
```

Entfernen: `sudo pacman -Rns ae5-studio`

### Andere Distributionen

Gebraucht werden Rust, [bun](https://bun.sh), Node.js und die [Voraussetzungen für Tauri 2](https://v2.tauri.app/start/prerequisites/) samt ALSA-Headern. Zur Laufzeit: `alsa-utils`, `ffmpeg`, `pactl`/`parecord`/`pacat`, `pw-metadata`, `pw-cli`, `pkexec`, `lspci` und Python 3. Dieser Weg ist nicht getestet.

```bash
git clone https://github.com/Bigsmoke002/ae5-studio.git
cd ae5-studio
bun install --frozen-lockfile
bun run tauri build --no-bundle
sudo system/install.sh
```

Entfernen: `sudo system/install.sh --uninstall`

## Was mit Root-Rechten installiert wird

- `ae5-helper`, ein kleines Python-Skript. Es startet die Karte neu, ändert das PCIe-Stromsparen, setzt die LED-Farben und schaltet das Mithören des Mikrofons. Geräte, die keine AE-5 sind, lehnt es ab. Neustart und Stromsparen fragen nach dem Passwort. LED-Farben und Mithören nicht, das geht aber nur für die Person am Rechner.
- Eine udev-Regel hält die Karte und die PCIe-Brücken davor wach, weil die Karte sonst vom Bus fallen kann. Das ist eine Vermutung, kein Nachweis. Abschalten: leere Datei `/etc/udev/rules.d/99-ae5-studio.rules` anlegen.

Die App selbst läuft mit normalen Rechten und geht nicht ins Internet.

## Aufnehmen, was die Karte ausgibt

„What U Hear“ kann immer nur ein Programm öffnen, und AE5 Studio misst darüber mit. Zum Aufnehmen mit OBS oder `arecord` unter „Mikrofon“ den Schalter „App misst über What U Hear mit“ ausschalten.

## Wenn das Fenster leer bleibt

Mit manchen NVIDIA-Treibern zeichnet WebKitGTK nichts. Dann so starten: `WEBKIT_DISABLE_DMABUF_RENDERER=1 ae5-studio`. Das geht, die Anzeige wird aber deutlich langsamer.

Der feine EQ und die 30 Regler brauchen PipeWire 1.4 oder neuer.

## Entwickeln

```bash
bun run dev                                     # Oberfläche mit erfundenen Werten, ohne Karte
bun test ./src/
python3 -I system/test_helper.py                 # Helfer, ohne Karte und ohne Root
cd src-tauri && cargo test --workspace --lib                # mit AE-5 zusätzlich: -- --include-ignored
```

Mehr: [Innenleben der Karte](docs/ae5-innenleben.md), [der feine EQ](docs/feiner-eq.md), [sich selbst hören](docs/mithoeren.md), [wie die Lautheit geschätzt wird](docs/lautheit.md)

## Quellen und Lizenz

GPL-2.0-or-later, siehe [LICENSE](LICENSE). Das Wissen über die Register stammt aus dem Linux-Treiber `ca0132` und aus [SbAe9-Drv](https://github.com/3xHelix/SbAe9-Drv), beide GPL-2.0-or-later. Die Kopfhörerkurven sind Mittelwerte veröffentlichter Messungen, Quellen in [docs/lautheit.md](docs/lautheit.md). Schrift: Instrument Sans, SIL Open Font License.

Kein Produkt von Creative Technology, Dolby oder DTS. Alle Namen gehören ihren Inhabern. Ohne Gewähr.
