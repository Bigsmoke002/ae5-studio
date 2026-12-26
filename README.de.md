# AE5 Studio

[English](README.md)

Einstellungen für die Creative Sound BlasterX AE-5 und AE-5 Plus unter Linux. Spricht direkt mit ALSA und PipeWire und nutzt den Treiber `ca0132`, der im Kernel steckt.

![AE5 Studio](docs/bilder/eq.png)

Entwickelt und getestet auf einem Rechner: AE-5 Plus, CachyOS, KDE Plasma unter Wayland. Die AE-5 ohne Plus wird erkannt, ist aber nicht getestet. Andere Creative-Karten fasst die App nicht an.

## Was wo ist

| Bereich | Inhalt |
|---|---|
| oben | Profile, Kurve A/B, Karte neu starten |
| Mitte | 10-Band-EQ mit Live-Spektrum vor und nach der Karte, gemessene Wirkung, 23 Voreinstellungen, rote Grenze. Umschaltbar auf „Am Ohr“: dB(A) je Bereich |
| rechts | Pegel, Lautstärke, Kopfhörer/Lautsprecher, Stumm, geschätzte dB(A) |
| Klang | Surround, Crystalizer, X-Bass, Dialog+, Smart Volume, Scout Mode, virtuelles 7.1 |
| Kopfhörer | Verstärkung, DAC-Filter, Erkennung, Abtastrate, Puffer |
| Lautsprecher | 2.0 bis 5.1, Pegel je Kanal, Bassumleitung, Kanaltest |
| Dolby & DTS | Dolby Digital Live und DTS Connect über den optischen Ausgang |
| Mikrofon | Eingang, Vorverstärkung, Rauschfilter, Voice Focus, 14 Stimmen |
| Licht | LEDs auf der Karte und am Streifen, 7 Effekte |
| Gehör | Kopfhörer wählen, Pegel, Wochenmenge, Grenze |
| Karte | Zustand, Neustart nach Absturz, Bericht |

Regler: senkrecht ziehen, Umschalt für fein, Mausrad, Pfeiltasten, Doppelklick für den Grundwert. Ein einfacher Klick verstellt nichts.

Grau und mit „Nur mit SbAe9-Drv“ beschriftet ist, was der Kernel-Treiber nicht kann.

Die Lautheit ist eine Schätzung auf etwa ±5 dB. Sie ersetzt keine Messung und keinen ärztlichen Rat.

**Noch ungetestet:** Dolby und DTS an einem echten Receiver, die LEDs und der Neustart nach einem echten Absturz. LED-Streifen brauchen einen Treiber, der sie unterstützt.

Ansicht „Am Ohr“ mit Beispielwerten:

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

Gebraucht werden Rust, [bun](https://bun.sh), Node.js und die [Voraussetzungen für Tauri 2](https://v2.tauri.app/start/prerequisites/) samt ALSA-Headern. Zur Laufzeit: `alsa-utils`, `ffmpeg`, `pactl`/`parecord`/`pacat`, `pw-metadata`, `pkexec`, `lspci` und Python 3. Dieser Weg ist nicht getestet.

```bash
git clone https://github.com/Bigsmoke002/ae5-studio.git
cd ae5-studio
bun install --frozen-lockfile
bun run tauri build --no-bundle
sudo system/install.sh
```

Entfernen: `sudo system/install.sh --uninstall`

## Was mit Root-Rechten installiert wird

- `ae5-helper`, ein kleines Python-Skript. Es startet die Karte neu, ändert das PCIe-Stromsparen und setzt die LED-Farben. Geräte, die keine AE-5 sind, lehnt es ab. Neustart und Stromsparen fragen nach dem Passwort. Die LED-Farben nicht, das geht aber nur für die Person am Rechner.
- Eine udev-Regel hält die Karte und die PCIe-Brücken davor wach, weil die Karte sonst vom Bus fallen kann. Das ist eine Vermutung, kein Nachweis. Abschalten: leere Datei `/etc/udev/rules.d/99-ae5-studio.rules` anlegen.

Die App selbst läuft mit normalen Rechten und geht nicht ins Internet.

## Aufnehmen, was die Karte ausgibt

„What U Hear“ kann immer nur ein Programm öffnen, und AE5 Studio misst darüber mit. Zum Aufnehmen mit OBS oder `arecord` unter „Mikrofon“ den Schalter „App misst über What U Hear mit“ ausschalten.

## Entwickeln

```bash
bun run dev                                     # Oberfläche mit erfundenen Werten, ohne Karte
bun test src/lib/loudness.test.ts
cd src-tauri && cargo test --lib                # mit AE-5 zusätzlich: -- --include-ignored
```

Mehr: [Innenleben der Karte](docs/ae5-innenleben.md), [wie die Lautheit geschätzt wird](docs/lautheit.md)

## Quellen und Lizenz

GPL-2.0-or-later, siehe [LICENSE](LICENSE). Das Wissen über die Register stammt aus dem Linux-Treiber `ca0132` und aus [SbAe9-Drv](https://github.com/3xHelix/SbAe9-Drv), beide GPL-2.0-or-later. Die Kopfhörerkurven sind Mittelwerte veröffentlichter Messungen, Quellen in [docs/lautheit.md](docs/lautheit.md). Schrift: Instrument Sans, SIL Open Font License.

Kein Produkt von Creative Technology, Dolby oder DTS. Alle Namen gehören ihren Inhabern. Ohne Gewähr.
