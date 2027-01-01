# Edifier Desktop

> **AI Disclaimer:** This project was built using AI assistance. It is an unofficial community tool for the **Edifier M60**, **Edifier M90** and **Edifier MR3** speakers, is not affiliated with or endorsed by Edifier, and is provided as-is without warranty.

A native cross-platform (**Windows, macOS & Linux**) unofficial desktop alternative to **EDIFIER ConneX** powered by **Rust + Tauri v2** to control your **Edifier M60**, **Edifier M90** and **Edifier MR3** speakers over **Bluetooth Low Energy (BLE)**, paired with **USB-C** OS audio integration.

## Screenshots

### Edifier M60 View (0–16 Volume, 3 Inputs, 6-Band EQ & Smart Light)
![Edifier Desktop — M60 View](docs/screenshots/edifier-m60-view.png)

### Edifier M90 View (0–50 Volume, 5 Inputs, 9-Band EQ, Sub Out & Power Controls)
![Edifier Desktop — M90 View](docs/screenshots/edifier-m90-view.png)

## Supported Devices

| Device | Connection | Key Supported Controls | GATT / USB Identifiers |
| :--- | :--- | :--- | :--- |
| **Edifier M60** | BLE Control + USB-C Audio | Volume (`0–16`), Inputs (Bluetooth / USB-C / AUX), EQ presets & 6-band custom EQ, Smart Light, LDAC, Prompt Tone, AVRCP Playback, Paired BT Devices, L/R Swap, Power-on Volume | BLE Adv `0000f600-...` / Svc `4809f601-...`, USB `2D99:A094` |
| **Edifier M90** | BLE Control + USB-C Audio | Volume (`0–50`), Inputs (Bluetooth / USB-C / HDMI ARC / Optical / AUX), EQ presets & 9-band custom EQ, Sub Out, Multipoint, Auto Power-Save, Timed Power-Off, Remote Shutdown, LDAC, Prompt Tone, AVRCP Playback, Paired BT Devices | BLE Adv `00004503-...` / Svc `48094503-...`, USB `2D99:A137` |
| **Edifier MR3** | BLE Control (audio streams over classic Bluetooth) | Volume (`0–30`), EQ modes (Music / Monitor / Custom) & 9-band custom EQ, Acoustic Tuning (Low Cutoff, Slope, Acoustic Space, Desktop Control), Prompt Tone, Disconnect BT Audio, Remote Shutdown | BLE Adv `0000f300-...` / Svc `4809f301-...` |

> **MR3 status:** volume, the 9-band custom EQ table (write and read-back), EQ mode switching (Music = 0, Monitor = 1, Custom = 2; the speaker's LED colour follows the switch), Acoustic Tuning writes (cutoff, space, desktop control, slope) and Prompt Tone were tested on a real speaker. Not yet confirmed on hardware: that EQ band edits are audible, Reset Low Cutoff, Disconnect BT Audio, Remote Shutdown and the previous / play / pause / next buttons. They follow the official ConneX app's protocol — see [`docs/MR3_NOTES.md`](docs/MR3_NOTES.md).

### Requesting Support for Another Device

Don't see your Edifier speaker listed above? You can open a **[Device Support Request](https://github.com/Droid567492/EdifierDesktop/issues/new?template=device_support.yml)** issue on GitHub!

Because we don't physically own every speaker model, **if you are willing to help test preview builds or share protocol details for your device** (such as advertised BLE service UUIDs, USB VID/PID, or Bluetooth HCI logs from the official app), we can work with you to add support for it in Edifier Desktop. See the **[Add a Device Guide](docs/ADD_A_DEVICE.md)** (no coding required) or join **[GitHub Discussions](https://github.com/Droid567492/EdifierDesktop/discussions)** to discuss and vote on speaker models.

## Features

- **Native Desktop App (Rust + Tauri v2)**: Native WebView window with system tray icon (left-click restores/focuses existing window without opening duplicates, close minimizes to tray), single-instance lock, and zero browser popups or localhost ports.
- **Full Edifier M60, M90 & MR3 BLE Control Protocol** (auto-detected via GATT service UUID `4809f601-...` for M60, `48094503-...` for M90 or `4809f301-...` for MR3):
  - **Hardware Volume**: `0–16` on M60 / `0–50` on M90 / `0–30` on MR3 with step meter, mute toggle, fine slider, and automatic live sync when changed physically on the speaker
  - **Input Source Switching**:
    - **M60** (group `0x0F`): Bluetooth, USB-C, and AUX
    - **M90** (group `0x1D`): Bluetooth, USB-C, HDMI (ARC), Optical, and AUX
    - **MR3**: shows the current input only — the speaker doesn't report input switching over BLE
  - **AVRCP Media Playback**: Play, Pause, Next, Previous
  - **EQ Presets**:
    - **M60**: Music, Monitor, Game, Movie, Customized
    - **M90**: Classic, Monitor, Dynamic, Custom
    - **MR3**: Music, Monitor, Custom (`0xD5` / `0xC4`; the write always carries the speaker's Acoustic Tuning bytes)
  - **Custom Parametric / Graphic EQ (`0x43` / `0x44` / `0x47`)**:
    - **M60**: Live SVG curve + **6 band faders** (`62 Hz`, `250 Hz`, `1 kHz`, `4 kHz`, `8 kHz`, `16 kHz`, `-3.0 dB` to `+3.0 dB` in `0.5 dB` steps), optional Frequency & Q editing
    - **M90**: Live SVG curve + **9 band faders** (`62 Hz`, `125 Hz`, `250 Hz`, `500 Hz`, `1 kHz`, `2 kHz`, `4 kHz`, `8 kHz`, `16 kHz`, `-3.0 dB` to `+3.0 dB` in `0.5 dB` steps)
    - **MR3**: Same 9 faders as the M90 with fixed centre frequencies (5-byte `0x44` records, `0x43` format `0x0C`)
    - **Local Saved Profiles**: Built-in starter profiles + custom saved curves, shared between speakers with the same band layout
  - **MR3 Acoustic Tuning (`0xD5` / `0xC4`)**: Low Cutoff (`20–100 Hz`) with Reset, Slope (`6 / 12 / 18 / 24 dB` per octave), Acoustic Space (`0` to `-4 dB`), and Desktop Control (On / Off)
  - **M60 Smart Light (`0x84` / `0x85`)**: Backlight timer (`5s`, `10s`, `20s`, `Always On`) and proximity sensitivity (`High`, `General`, `Low`)
  - **M90 Hardware Extras**:
    - **Subwoofer Output (`AA ED 13` / `AA ED 14`)**: Low / Medium / High
    - **Bluetooth Multipoint (`0x7C` / `0x7D`)**: On / Off
    - **Auto Power-Save Mode (`0xB1` / `0xB2`)**: On / Off
    - **Timed Power-Off (`0xD1` / `0xD2` / `0xD3`)**: Off, `15m`, `30m`, `60m`, `90m`
    - **Remote Shutdown (`0xCE`)**: Power off the M90 (and MR3) over BLE
  - **Bluetooth Prompt Tone (`0x86` / `0x87`)**: On / Off
  - **LDAC Codec Preference**: M60 (`0x48` / `0x49`) & M90 (`0x91` / `0x92`) — Off, 44.1/48 kHz, 96 kHz
  - **Device Management**: Read firmware, Classic BT MAC, capabilities (`0xD8`), rename speaker (`0xCA`, max 35 UTF-8 bytes, M60 / M90), disconnect BT audio (`0xCD`, M60 / MR3), and three built-in emulators (**Demo Mode: M60** / **M90** / **MR3**)
- **USB-C Audio Integration (Windows, macOS & Linux)**:
  - **Windows**: Automatically detects active `EDIFIER M60` / `EDIFIER M90` USB WASAPI endpoints (`VID 2D99`), controls Windows volume/mute, provides a **100% Bit-Perfect** lock, and offers opt-in global Volume Key sync (`RegisterHotKey`).
  - **macOS**: Detects Edifier USB hardware (`system_profiler`) and controls output device volume/mute via CoreAudio (`osascript`).
  - **Linux**: Detects Edifier USB hardware (`VID 2d99`) via `/sys/bus/usb/devices`, controls the USB audio sink via `pactl` (PipeWire / PulseAudio), and binds PC volume keys via `evdev` (when the user is in the `input` group) or automatic `pactl subscribe` Edifier USB sink sync (95% anchor) out of the box.
- **Auto-Update & Repo Move Detection**:
  - **Check for Updates** is **ON by default** inside the **3-dot menu** (`⋮`) and checks GitHub Releases automatically on startup.
  - If an update is available, click **Update Now** to download and install it automatically.
  - If the GitHub repository changes name or cannot be found (`301` / `404`), the app alerts you and recommends looking up **Edifier Desktop** on GitHub so you don't mistake a renamed repo for a broken updater.
- **Universal "Don't show again" Alerts**:
  - Every alert banner and confirmation modal includes a **Don't show again** option (and you can restore hidden alerts anytime from the **3-dot menu**).
- **Start at Login**:
  - **Windows**: Registry `HKCU\...\Run` (`--background` starts minimized in tray)
  - **macOS**: LaunchAgent plist (`~/Library/LaunchAgents/com.droid567492.edifierdesktop.plist`)
  - **Linux**: XDG autostart (`~/.config/autostart/edifier-desktop.desktop`)

## Installation

Download the package for your OS from the [Releases](https://github.com/Droid567492/EdifierDesktop/releases) page:

### Windows
- **Installer (`EdifierDesktop-v*-win64-setup.exe`)**: Standard NSIS Windows installer (`%LOCALAPPDATA%\Edifier Desktop`, Start Menu/Desktop shortcuts, uninstaller, and optional Start with Windows).
- **Portable (`EdifierDesktop-v*-win64-portable.exe`)**: Single native `.exe` — run directly with no installation required.

### macOS (Apple Silicon & Intel, macOS 12+)

> **macOS tester needed:** The macOS build isn't regularly tested on real hardware yet — if you have a Mac and an Edifier speaker, please try the latest `v2.0.0-beta.*` build from [Releases](https://github.com/Droid567492/EdifierDesktop/releases) and share feedback in [Issues](https://github.com/Droid567492/EdifierDesktop/issues)!

- **Homebrew Cask** (zero-cost unsigned/ad-hoc build):
  Download `edifier-desktop.rb` from the release assets (or tap it) and install with `--no-quarantine`:
  ```bash
  brew install --cask --no-quarantine ./edifier-desktop.rb
  ```
- **DMG (`EdifierDesktop-v*-macos-universal.dmg`)**:
  Drag **Edifier Desktop.app** into `/Applications`. Because the release binary is ad-hoc signed (no paid Apple Developer ID certificate), clear Gatekeeper quarantine once before opening:
  ```bash
  xattr -cr "/Applications/Edifier Desktop.app"
  ```
  Allow **Bluetooth** permission in **System Settings → Privacy & Security → Bluetooth** when prompted.

### Linux (x86_64)
Native packages install the WebKitGTK + Rust native app with a `/usr/bin/edifier-desktop` launcher, desktop entry, and icon:

- **Debian / Ubuntu / Mint / Pop!_OS (`edifier-desktop_*_amd64.deb`)**:
  ```bash
  sudo apt install ./edifier-desktop_*_amd64.deb
  ```
- **Fedora / RHEL / Alma / Rocky (`edifier-desktop-*.x86_64.rpm`)**:
  ```bash
  sudo dnf install ./edifier-desktop-*.x86_64.rpm
  ```
  **openSUSE**:
  ```bash
  sudo zypper install --allow-unsigned-rpm ./edifier-desktop-*.x86_64.rpm
  ```
- **Arch / EndeavourOS / Manjaro / CachyOS (`edifier-desktop-*-x86_64.pkg.tar.zst`)**:
  ```bash
  sudo pacman -U ./edifier-desktop-*-x86_64.pkg.tar.zst
  ```
- **AppImage (`EdifierDesktop-v*-linux-x86_64.AppImage`)**:
  ```bash
  chmod +x EdifierDesktop-v*-linux-x86_64.AppImage
  ./EdifierDesktop-v*-linux-x86_64.AppImage
  ```
- **Portable Archive (`edifier-desktop-v*-linux-x86_64.tar.gz`)**:
  ```bash
  tar -xzf edifier-desktop-v*-linux-x86_64.tar.gz
  cd edifier-desktop-v*-linux-x86_64
  ./install.sh   # optional per-user install (see locations below)
  ```
  When run, `./install.sh` installs only for the current user (`$HOME`) into `~/.local/share/edifier-desktop/`, `~/.local/bin/edifier-desktop`, `~/.local/share/applications/edifier-desktop.desktop`, and `~/.local/share/icons/hicolor/256x256/apps/edifier-desktop.png`. Run `~/.local/share/edifier-desktop/uninstall.sh` to remove all four.

  *Linux notes*: Requires BlueZ (`bluetoothd`) for BLE, `libwebkit2gtk-4.1` for the native window, and `pulseaudio-utils` or `pipewire-pulse` (`pactl`) for USB-C volume sync.

## How Bluetooth & USB-C Work on the Edifier M60 / M90 / MR3

Over **USB-C** (Edifier USB VID `0x2D99`, e.g. `PID 0xA094` on M60), the speakers expose standard **UAC stereo PCM audio** only—Edifier's firmware does not expose ConneX DSP/EQ/input commands over USB HID. Just like the official EDIFIER ConneX phone app, this desktop app sends hardware commands over **BLE concurrently while audio streams over USB-C** (or Bluetooth / HDMI / Optical / AUX).

The **MR3** has no USB audio path this app uses: audio streams over **classic Bluetooth (A2DP)** while BLE carries control only. Pair the speaker in your OS Bluetooth settings for sound, then connect from this app (it advertises as `EDIFIER BLE`) for volume, EQ and Acoustic Tuning.

## Troubleshooting BLE Connection

1. **Close the EDIFIER ConneX phone app**: M60, M90 and MR3 accept only **one active BLE connection at a time**.
2. **Speaker not showing up when idle**: On some firmware versions (such as M60 `2.4.1` or M90 `2.5.1`), BLE advertising (`0000f600-...` / `00004503-...`) or GATT service exposure (`4809f601-...` / `48094503-...`) can sleep while idle. Wake the speaker by playing audio or toggling Bluetooth/power, then rescan.
3. **M60 cold boot on USB-C (FW `2.4.1`)**: After a power cycle while already on USB-C, the M60's Bluetooth radio stays dormant (neither BLE nor Classic BT will accept connections from PC or Android). Briefly tap **Bluetooth** on the speaker's touch panel so Edifier Desktop can connect, then switch back to **USB-C** — BLE control remains active while USB-C audio plays.
4. **Changing LDAC drops Bluetooth**: Writing LDAC (`0x49` on M60, `0x92` on M90) can drop Classic BT and BLE momentarily; on M60 it may also reset smart-light sensitivity to `High`.
5. **M60 FW `2.4.1` custom EQ (`0x44` / `0x43`) behavior**: Per acoustic & BLE testing reported in [`kralonur/edifier-speakers-ble#1`](https://github.com/kralonur/edifier-speakers-ble/issues/1), M60 FW `2.4.1` reverts custom raw `Q` values back to `0x07` (`7`) on `0x43` hardware readback, and custom center frequencies are stored in BLE memory with unverified acoustic DSP effect. Band gain sliders work normally.

### macOS Clean Reinstall & Bluetooth Cache Reset

If macOS fails to reconnect to your speaker after an app/system restart, remove the app, saved configuration, and cached CoreBluetooth state before reinstalling:

```bash
rm -rf "/Applications/Edifier Desktop.app"
rm -rf "$HOME/Library/Application Support/com.Droid567492.EdifierDesktop" \
       "$HOME/Library/Application Support/com.droid567492.edifierdesktop" \
       "$HOME/Library/Application Support/EdifierDesktop" \
       "$HOME/Library/Caches/com.droid567492.edifierdesktop" \
       "$HOME/Library/Caches/EdifierDesktop" \
       "$HOME/Library/WebKit/com.droid567492.edifierdesktop" \
       "$HOME/Library/Preferences/com.droid567492.edifierdesktop.plist" \
       "$HOME/Library/LaunchAgents/com.droid567492.edifierdesktop.plist"
tccutil reset BluetoothAll com.droid567492.edifierdesktop
sudo pkill bluetoothd
```

Then power-cycle the speaker (making sure the EDIFIER ConneX phone app is closed) and reinstall Edifier Desktop.

## Building from Source

Prerequisites: **Rust (1.77+)**, **Node.js (20+)**, and platform WebView/MSVC dependencies ([Tauri v2 Prerequisites](https://v2.tauri.app/start/prerequisites/)).

```powershell
# Install frontend deps & build UI
Push-Location frontend; npm ci; npm run build; Pop-Location

# Run Rust protocol, simulator, store, USB & updater tests
cargo test --manifest-path src-tauri/Cargo.toml

# Build native release app & installer
npm --prefix frontend run tauri build
```

On Arch Linux:
```bash
bash installer/linux/build_arch.sh
```

## Feature Requests & Bug Reports

Have an idea for a new feature or ran into an issue?

- **[Request a Feature](https://github.com/Droid567492/EdifierDesktop/issues/new?template=feature_request.yml)**
- **[Report a Bug](https://github.com/Droid567492/EdifierDesktop/issues/new?template=bug_report.yml)**
- **[Browse Existing Issues](https://github.com/Droid567492/EdifierDesktop/issues)**

## Contributors

- **[Droid567492](https://github.com/Droid567492)** — Project creator & maintainer
- **[JoeNavark](https://github.com/JoeNavark)** — Edifier MR3 BLE protocol reverse-engineering, Acoustic Tuning, and MR3 support
- **Google Antigravity** — AI coding assistant (implementation, packaging, testing, and CI/CD)

## Acknowledgements & Thanks

This project builds on community reverse-engineering and prior open-source work for Edifier speakers:

- **[`kralonur/edifier-speakers-ble`](https://github.com/kralonur/edifier-speakers-ble)** — Thank you for reverse-engineering and documenting both the Edifier M60 (`docs/edifier-m60-ble.md`) and Edifier M90 (`docs/edifier-m90-ble.md`) BLE protocols (GATT service/characteristic UUIDs, `AA EC` / `BB EC` / `AA ED` / `CC EC` frame structures, opcodes, 6-band and 9-band EQ layouts, Sub Out, multipoint, power-save/timed-off, smart light, LDAC quirks, and firmware behavior) that power this app's communication layer.
- **[`Xeriioo/edifier-ctl`](https://github.com/Xeriioo/edifier-ctl)** — Thank you for sharing hardware-verified Edifier M90 (FW `2.5.1`) protocol notes (`docs/PROTOCOL-M90.md`), including M90 USB PID `2D99:A137`, L/R channel swap (`0xBB` / `0xBC`), power-on volume memory (`0x1B` / `0x1C`), paired Bluetooth device management (`0xAD`–`0xB0`), `0xA5` payload XOR obfuscation details, fixed M90 EQ frequencies, and auto-reconnect on wake patterns.
- **[`Spectra456/edifier-m60-controller`](https://github.com/Spectra456/edifier-m60-controller)** — Thank you for pioneering the Windows USB-C + BLE hardware volume workflow (using `RegisterHotKey` to drive the speaker hardware amp while keeping Windows USB digital audio at 100%).
