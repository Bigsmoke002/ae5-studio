# AE5 Studio

[Deutsch](README.de.md)

A control panel for the Creative Sound BlasterX AE-5 and AE-5 Plus on Linux. It talks directly to ALSA and PipeWire and uses the `ca0132` driver that ships with the kernel.

![AE5 Studio](docs/bilder/eq.png)

The interface is in German. Developed and tested on one machine: AE-5 Plus, CachyOS, KDE Plasma on Wayland. The plain AE-5 is detected too but untested. Other Creative cards are ignored.

## What it does

- 10-band EQ of the card with a live spectrum before and after the DSP, and the measured effect of EQ and sound effects
- Surround, Crystalizer, X-Bass, Dialog+, Smart Volume, Scout Mode, virtual 7.1
- Headphone gain, DAC filter, sample rate, buffer, speaker setups from 2.0 to 5.1 with per-channel levels
- Dolby Digital Live and DTS Connect over the optical output, encoded by FFmpeg
- Microphone input, noise reduction, voice effects
- The five LEDs on the card
- Loudness estimate in dB(A) for your headphones, per frequency range, with a weekly limit
- Restarts the card without a reboot when it drops off the PCIe bus, then restores all settings

The loudness figures are estimates, accurate to about ±5 dB. They are no substitute for a measurement and no medical advice.

![Loudness per frequency range, example values](docs/bilder/am-ohr.png)

**Untested so far:** Dolby and DTS with a real receiver, the LEDs, and the card restart after a real crash. LED strips need a driver with strip support.

## Install

### Arch, CachyOS and relatives

```bash
git clone https://github.com/Bigsmoke002/ae5-studio.git
cd ae5-studio/packaging/arch
makepkg -si
```

Remove it with `sudo pacman -Rns ae5-studio`.

### Other distributions

You need Rust, [bun](https://bun.sh), Node.js and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) including the ALSA headers. At run time it uses `alsa-utils`, `ffmpeg`, `pactl`/`parecord`/`pacat`, `pw-metadata`, `pkexec`, `lspci` and Python 3. This path is untested.

```bash
git clone https://github.com/Bigsmoke002/ae5-studio.git
cd ae5-studio
bun install --frozen-lockfile
bun run tauri build --no-bundle
sudo system/install.sh
```

Remove it with `sudo system/install.sh --uninstall`.

## What gets installed with root rights

- `ae5-helper`, a small Python script. It restarts the card, changes PCIe power saving and sets the LED colours. It refuses any device that is not an AE-5. Restart and power saving ask for your password. LED colours do not, but only work for the person sitting at the computer.
- A udev rule that keeps the card and the PCIe bridges above it awake, because the card may drop off the bus otherwise. That is a suspicion, not proven. To switch it off, create an empty file `/etc/udev/rules.d/99-ae5-studio.rules`.

The app itself runs as your user and does not connect to the internet.

## Recording the card's output

Only one program at a time can open "What U Hear", and AE5 Studio measures through it. To record it with OBS or `arecord`, turn off "App misst über What U Hear mit" on the "Mikrofon" tab.

## Development

```bash
bun run dev                                     # interface with made-up values, no card needed
bun test src/lib/loudness.test.ts
cd src-tauri && cargo test --lib                # add -- --include-ignored on a machine with an AE-5
```

The documentation is in German: [inside the card](docs/ae5-innenleben.md), [how loudness is estimated](docs/lautheit.md).

## Credits and licence

GPL-2.0-or-later, see [LICENSE](LICENSE). Register knowledge comes from the Linux `ca0132` driver and from [SbAe9-Drv](https://github.com/3xHelix/SbAe9-Drv), both GPL-2.0-or-later. Headphone curves are averages of published measurements, sources in [docs/lautheit.md](docs/lautheit.md). Typeface: Instrument Sans, SIL Open Font License.

Not affiliated with Creative Technology, Dolby or DTS. All names belong to their owners. No warranty.
