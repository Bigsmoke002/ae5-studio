# AE5 Studio

[Deutsch](README.de.md)

A control panel for the Creative Sound BlasterX AE-5 and AE-5 Plus on Linux. It talks directly to ALSA and PipeWire and uses the `ca0132` driver that ships with the kernel.

![AE5 Studio](docs/bilder/eq.png)

The interface is in German. Developed and tested on one machine: AE-5 Plus, CachyOS, KDE Plasma on Wayland. The plain AE-5 is detected too but untested. Other Creative cards are ignored.

## What it does

- EQ with 10 or 30 sliders and a live spectrum before and after the DSP, plus the measured effect of EQ and sound effects. The 10 run on the card. The 30, three per octave from 25 Hz to 20 kHz in steps of 0.5 dB, run in PipeWire
- Draw the curve with the mouse, smooth or invert it, paste AutoEq curves, level out the two measured headphones
- Volume and mute for every program that plays sound, and a profile that comes and goes with a program
- Commands for keyboard shortcuts, with or without the window open
- Fine EQ in software: up to 20 filters with free frequency, gain and Q, dragged in the graph, no clicks while you do it. Reads and writes AutoEq and Equalizer APO text. Optional crossfeed
- Separate volume for left and right, set at the DAC
- Measuring: LUFS, true peak, dynamics, stereo image, phase, 10-second history, test tones
- Technical details of the card, driver, PCIe link and PipeWire, live
- Undo and redo for every EQ change with Ctrl+Z and Ctrl+Shift+Z
- Surround, Crystalizer, X-Bass, Dialog+, Smart Volume, Scout Mode, virtual 7.1
- Headphone gain, DAC filter, sample rate up to 96 kHz, buffer, speaker setups from 2.0 to 5.1 with per-channel levels
- Dolby Digital Live and DTS Connect over the optical output, encoded by FFmpeg
- Microphone input, noise reduction, voice effects
- Hear yourself with a USB microphone over a short PipeWire path, with volume, limiter, howl protection, a real delay measurement and noise suppression that adds no delay. A microphone plugged into the AE-5, or cabled into it, is mixed by the card's DSP instead. Headphones only, off by default
- The five LEDs on the card
- Loudness estimate in dB(A) for your headphones, per frequency range, with a weekly limit
- Restarts the card without a reboot when it drops off the PCIe bus, then restores all settings

On first start the app switches off all sound effects and leaves only the EQ on. The button "Nur EQ" does the same at any time.

The loudness figures are estimates, accurate to about ±5 dB. They are no substitute for a measurement and no medical advice.

![30 sliders, example values](docs/bilder/dreissig.png)

![Fine EQ, example values](docs/bilder/feiner-eq.png)

![Loudness per frequency range, example values](docs/bilder/am-ohr.png)

**Untested so far:** Dolby and DTS with a real receiver, sample rates above 48 kHz, hearing yourself with a microphone on the card, the LEDs, and the card restart after a real crash. LED strips need a driver with strip support.

## Keyboard shortcuts

In KDE, add AE5 Studio under "Keyboard", "Shortcuts" and give each action a key. Anywhere else, bind these commands:

| Command | Effect |
|---|---|
| `--lauter`, `--leiser` | 2 dB louder, quieter |
| `--stumm` | mute, unmute |
| `--eq` | EQ off, on |
| `--kopfhoerer`, `--lautsprecher` | headphones, speakers |
| `--mithoeren` | hear yourself, off again (needs the window open) |
| `--profil "Name"` | load a profile, `--profile` lists them all |

## Install

### Arch, CachyOS and relatives

```bash
git clone https://github.com/Bigsmoke002/ae5-studio.git
cd ae5-studio/packaging/arch
makepkg -si
```

Remove it with `sudo pacman -Rns ae5-studio`.

### Other distributions

You need Rust, [bun](https://bun.sh), Node.js and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) including the ALSA headers. At run time it uses `alsa-utils`, `ffmpeg`, `pactl`/`parecord`/`pacat`, `pw-metadata`, `pw-cli`, `pkexec`, `lspci` and Python 3. This path is untested.

```bash
git clone https://github.com/Bigsmoke002/ae5-studio.git
cd ae5-studio
bun install --frozen-lockfile
bun run tauri build --no-bundle
sudo system/install.sh
```

Remove it with `sudo system/install.sh --uninstall`.

## What gets installed with root rights

- `ae5-helper`, a small Python script. It restarts the card, changes PCIe power saving, sets the LED colours and switches microphone monitoring. It refuses any device that is not an AE-5. Restart and power saving ask for your password. LED colours and monitoring do not, but only work for the person sitting at the computer.
- A udev rule that keeps the card and the PCIe bridges above it awake, because the card may drop off the bus otherwise. That is a suspicion, not proven. To switch it off, create an empty file `/etc/udev/rules.d/99-ae5-studio.rules`.

The app itself runs as your user and does not connect to the internet.

## Recording the card's output

Only one program at a time can open "What U Hear", and AE5 Studio measures through it. To record it with OBS or `arecord`, turn off "App misst über What U Hear mit" on the "Mikrofon" tab.

## If the window stays blank

With some NVIDIA drivers WebKitGTK does not draw. Start the app with `WEBKIT_DISABLE_DMABUF_RENDERER=1 ae5-studio`. It works, but the display gets noticeably slower.

The fine EQ and the 30 sliders need PipeWire 1.4 or newer.

## Development

```bash
bun run dev                                     # interface with made-up values, no card needed
bun test ./src/
python3 -I system/test_helper.py                 # helper, no card and no root needed
cd src-tauri && cargo test --workspace --lib                # add -- --include-ignored on a machine with an AE-5
```

The documentation is in German: [inside the card](docs/ae5-innenleben.md), [the fine EQ](docs/feiner-eq.md), [hearing yourself](docs/mithoeren.md), [how loudness is estimated](docs/lautheit.md).

## Credits and licence

GPL-2.0-or-later, see [LICENSE](LICENSE). Register knowledge comes from the Linux `ca0132` driver and from [SbAe9-Drv](https://github.com/3xHelix/SbAe9-Drv), both GPL-2.0-or-later. Headphone curves are averages of published measurements, sources in [docs/lautheit.md](docs/lautheit.md). Typeface: Instrument Sans, SIL Open Font License.

Not affiliated with Creative Technology, Dolby or DTS. All names belong to their owners. No warranty.
