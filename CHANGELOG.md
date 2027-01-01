# Changelog

All notable end-user changes for **Edifier Desktop** (and legacy **Edifier M60 Desktop Control**) are documented in this file.

## [v2.0.0-beta.16] - 2027-01-01
- **Linux Volume Key Binding**: Added two-tier Linux support for **Bind PC Volume Keys → Speaker Hardware Volume** — uses `evdev` (`/dev/input/event*`) on X11 & Wayland when the user has read access (e.g. `input` group), and automatically falls back with zero extra permissions to a PipeWire/PulseAudio `pactl subscribe` anchor (`95%`) on the Edifier USB-C sink (restoring `100%` when turned off, never touching non-Edifier sinks).
- **M60 USB-C Cold-Boot Hint (#4)**: Added a targeted hint in the Connect modal when an M60 is active on USB-C and BLE scan/connect fails, plus README troubleshooting notes for M60 FW `2.4.1` cold-boot USB-C behavior.

## [v2.0.0-beta.15] - 2026-12-29
- **Direct BLE Connect & Auto-Reconnect in USB-C Mode (#4)**: Manual Connect and startup auto-reconnect now connect directly to the speaker's BLE endpoint without requiring Classic Bluetooth audio (A2DP) first, keeping USB-C / AUX / Optical / HDMI inputs untouched. Classic Bluetooth wake is only used as a fallback if direct BLE fails on manual connect, Disconnect leaves system Bluetooth alone when A2DP is closed, and a connection mutex prevents overlapping connection attempts.
- **EQ Curve Rendering Fix (#6)**: Dynamically measures the EQ chart SVG viewport with `ResizeObserver` and maps SVG coordinates 1:1 to rendered CSS pixels (`preserveAspectRatio="xMidYMid meet"`), preventing dB labels, circular band markers, and stroke widths from stretching on wide or maximized windows across both 6-band and 9-band layouts.

## [v2.0.0-beta.14] - 2026-12-28
- **Edifier MR3 Support**: Auto-detects the MR3 over BLE (GATT service `4809f301-...`) with volume (`0–30`), Music / Monitor / Custom EQ modes, the 9-band custom EQ, a read-only input display, Prompt Tone, Disconnect BT Audio, Remote Shutdown, and a built-in **Demo Mode: MR3** emulator. The USB-C panel and status pill are hidden for it (the MR3 has no USB input).
- **MR3 Acoustic Tuning**: New card for the speaker's room compensation: Low Cutoff (`20–100 Hz`, with Reset), Slope (`6–24 dB`/octave), Acoustic Space (`0` to `-4 dB`) and Desktop Control.
- **Safer MR3 EQ Writes**: MR3 EQ mode writes always re-read and echo the six Acoustic Tuning bytes from the speaker (a bare mode byte zeroes them and the speaker buzzes until power-cycled), and are refused when they can't be read or when the mode byte is unknown. Commands for features the MR3 lacks (LDAC, Smart Light, rename, pairing list, etc.) are refused instead of being sent.
- **Shared 9-band profiles**: Saved EQ profiles are shown for any speaker with the same band layout, so M90 and MR3 can share curves.

## [v2.0.0-beta.13] - 2026-12-16
- **Copy BLE Scan Diagnostics for GitHub (Diagnostics Mode)**: Added a 1-click **Copy BLE Scan Diagnostics for GitHub** button inside both the Connect modal and the Hardware Telemetry & BLE Frame Inspector drawer when Diagnostics mode is enabled, copying formatted Markdown with scanned BLE service UUIDs, manufacturer data (`0xXXXX`), USB-C IDs, and device telemetry for Device Support Requests.
- **Add-a-Device Contribution Guide**: Added `docs/ADD_A_DEVICE.md` and linked GitHub Discussions in the issue chooser to make requesting and testing new Edifier speaker models effortless.

## [v2.0.0-beta.12] - 2026-12-15
- **Linux Auto-Close & Relaunch After Updates**: After installing `.deb`, `.rpm`, `.pkg.tar.zst`, or portable `.tar.gz` updates on Linux, the app now waits for `pkexec` installation to succeed, cleanly exits the old instance to release the single-instance lock, and automatically relaunches the updated version.
- **Supported Devices & Device Support Requests**: Added a Supported Devices list (`Edifier M60`, `Edifier M90`) to the README along with a new **Device Support Request** GitHub issue template for community hardware requests and testing collaboration.

## [v2.0.0-beta.11] - 2026-12-15
- **Dual-MAC Classic Bluetooth & BLE Fix (Linux, Windows, macOS)**:
  - Collapses Classic Bluetooth audio and BLE (`EDIFIER BLE`) entries into a single recognized speaker entry during scans even when they use separate MAC addresses, and includes paired Classic speakers when BLE isn't advertising yet.
  - Resolves and persists the speaker's Classic Bluetooth audio MAC (`last_classic_mac`) alongside its BLE control address so Bluetooth-first connect, full Bluetooth audio disconnect, and automatic power-on presence detection all target the real Classic + BLE endpoints cleanly.

## [v2.0.0-beta.10] - 2026-12-15
- **Auto-Connect on Speaker Power-On**: Automatically detects across Windows, macOS, and Linux when your saved speaker powers on and connects to the PC over Bluetooth, then connects the app's BLE control link without requiring a manual click (respects **Disconnect** until Bluetooth drops and reconnects).
- **Single-Entry Device Scan**: Merges duplicate `EDIFIER BLE` entries into the recognized speaker item (`EDIFIER M60` / `EDIFIER M90`) during BLE scans.

## [v2.0.0-beta.9] - 2026-12-15
- **Cross-Platform Bluetooth-First Connect & Full Disconnect (Windows, macOS, Linux)**:
  - Before opening BLE on manual **Connect**, checks whether the paired speaker is currently disconnected and automatically connects the system Bluetooth audio link first across **Windows** (Win32 `BluetoothSetServiceState` A2DP Audio Sink + AVRCP), **macOS** (`IOBluetoothDevice.openConnection`), and **Linux** (`bluetoothctl connect`), waiting briefly for the speaker's BLE radio to wake and resetting the BLE adapter cache.
  - Shows a clear warning to connect via system Bluetooth settings if the audio link cannot be established instead of failing with repeated BLE GATT errors.
  - Pressing **Disconnect** in the app now disconnects both the BLE control link and the system Bluetooth audio device across all three platforms (`BluetoothSetServiceState` disable on Windows, `closeConnection` on macOS, `bluetoothctl disconnect` on Linux).

## [v2.0.0-beta.8] - 2026-12-15
- **Linux Bluetooth-First Connect & Full Disconnect**:
  - When connecting on Linux to a paired-but-disconnected Classic Bluetooth device (`Paired: yes`), runs `bluetoothctl connect <MAC>` first, verifies `Connected: yes`, resets the `btleplug` BlueZ adapter cache, and waits for a confirmed BLE advertisement (`EDIFIER BLE` / Edifier company data / service UUID, `score >= 30`) before initiating BLE GATT discovery.
  - Fails fast with an actionable warning asking the user to connect in system Bluetooth settings if `bluetoothctl connect` cannot establish the Classic Bluetooth link.
  - Pressing **Disconnect** in the app now disconnects both BLE and the Linux Bluetooth audio device (`bluetoothctl disconnect <MAC>`).

## [v2.0.0-beta.7] - 2026-12-15
- **Fix Linux Classic BT -> `EDIFIER BLE` Wake Sequence**:
  - Skips the premature Classic-only connect/disconnect cycle when no `EDIFIER BLE` endpoint is advertised yet and keeps Classic Bluetooth connected while waking the speaker's BLE radio.
  - Actively polls up to 8 seconds during BLE scan after `bluetoothctl connect` until BlueZ registers the `EDIFIER BLE` advertisement.
  - Invokes `connect()` unconditionally on the woken peripheral so BlueZ opens the LE GATT bearer even when Classic BR/EDR audio already reports the device as connected.

## [v2.0.0-beta.6] - 2026-12-15
- **Auto-Wake BLE via Classic Bluetooth on Linux**: Automatically runs `bluetoothctl connect <MAC>` and re-scans for `EDIFIER BLE` if the initial BLE GATT connection finds no services or cannot locate the speaker yet, so you no longer need to connect Bluetooth manually first.
- **`EDIFIER BLE` Peripheral Prioritization**: Scores and prioritizes `EDIFIER BLE` / Edifier service advertisements when multiple BlueZ entries share the same MAC address.

## [v2.0.0-beta.5] - 2026-12-15
- **Linux BlueZ GATT Service Discovery Retry**: Retries GATT service resolution up to 6 attempts (~3 s) after connecting so BlueZ has time to expose Edifier M60 (`4809f601-...`) / M90 (`48094503-...`) services cleanly, and prints discovered service UUIDs if missing.
- **Linux BLE Scan Prioritization**: Recognizes Edifier's `0x07E0` BLE manufacturer data during scans and prioritizes live BLE service advertisements over cached Classic Bluetooth audio entries.
- **Arch Linux Bundle Fix**: Ensures `build_arch.sh` builds with Tauri's `custom-protocol` feature so the native Arch package loads embedded UI assets instead of `localhost:5173`.

## [v2.0.0-beta.4] - 2026-12-15
- **Pre-Release-Aware Auto-Updater**: Pre-release builds now check both newer pre-releases and higher stable releases using SemVer 2.0 precedence.
- **Auto-Reconnect on Wake**: Added a toggleable setting (default On) to automatically reconnect over BLE when the speaker wakes from standby, plus automatic CoreBluetooth/`btleplug` adapter cache recovery on scan or state errors.
- **New M90 & M60 Hardware Controls**: Added **Master Speaker L/R Swap** (`0xBB`/`0xBC`), **Power-On Volume Memory** (`0x1B`/`0x1C`), and a **Paired Bluetooth Devices** manager (`0xAD`–`0xB0`, refresh/connect/disconnect/forget) driven by the speaker's `D8` capability bitmap, plus Demo Mode support.
- **USB-C & Protocol Improvements**: Added real Edifier M90 USB-C PID (`2D99:A137`), `0xA5` payload XOR framing support, state-emission deduplication for repeated remote frames, M90 `0xCD` backend guard, and credited [`Xeriioo/edifier-ctl`](https://github.com/Xeriioo/edifier-ctl).
- **Custom EQ Accuracy**: Re-queries `0x43` after `0x44` frequency/Q edits so M60 FW `2.4.1` `q_raw = 0x07` hardware readback displays accurately, documented M60 FW `2.4.1` EQ findings from `kralonur/edifier-speakers-ble#1`, and hid uneditable frequency inputs on M90.
- **UI, Browser Links & macOS Reset**: Added a **Forget** button for the saved last device, fixed external GitHub links (`Release Notes`, `Look Up Project on GitHub`, footer `GitHub Repository`) to launch the OS default browser, fixed the macOS autostart label, and updated macOS clean-reinstall docs & Homebrew `zap` paths.

## [v2.0.0-beta.3] - 2026-12-12
- **macOS BLE Discovery Fix (#2)**: Upgraded `btleplug` to `0.13`, reused the CoreBluetooth adapter across scans and connections, waited for `CentralState::PoweredOn` before scanning, normalized CoreBluetooth `PeripheralId` matching, and labeled unnamed M60/M90 service advertisements.
- **Updater Integrity & Archive Hardening (#1)**: Added `SHA256SUMS.txt` verification for downloaded updates and hardened Linux portable `.tar.gz` extraction against path traversal and unsafe symlinks.
- **Issue Templates**: Added macOS and additional Linux distribution options to the GitHub bug report and feature request forms.

## [v2.0.0-beta.2] - 2026-11-30
- **Color Palette Themes**: Ported the 5 selectable color palette themes (**Studio Amber**, **Midnight Cyan**, **Emerald Console**, **Crimson Noir**, and **Daylight Studio**) from `v1.4.0` to the native Rust + Tauri v2 build.

## [v2.0.0-beta.1] - 2026-11-30
- **Native Rust + Tauri v2 Rewrite**: Replaced the Python/FastAPI/Chromium-popup architecture with a native Rust backend and OS WebView (`WebView2` on Windows, `WKWebView` on macOS, `WebKitGTK` on Linux) — smaller binaries, lower memory use, single-instance lock, close-to-tray, and tray left-click window focus.
- **macOS Universal Support**: Added Apple Silicon & Intel (`macos-12+`) builds with DMG, ZIP, Homebrew Cask (`--no-quarantine`), CoreBluetooth BLE, and `osascript` / `system_profiler` USB-C integration.
- **Linux AppImage & Native Packages**: Added `.AppImage` alongside `.deb`, `.rpm`, Arch `.pkg.tar.zst`, and portable `.tar.gz`.

## [v1.4.0] - 2026-11-30
- **Color Palette Themes**: Added 5 selectable themes (**Studio Amber**, **Midnight Cyan**, **Emerald Console**, **Crimson Noir**, and **Daylight Studio**) in the 3-dot menu (`⋮`), saved locally across sessions.
- **System Tray Focus Fix**: Clicking the system tray icon now restores and focuses the existing app window instead of launching a duplicate browser window.

## [v1.3.2] - 2026-11-29
- **Windows Upgrade Fix**: Stopped Windows Setup from reusing broken legacy `v1.2.0` Start Menu groups when upgrading existing installations.
- **WebSocket Snapshot Fix**: Fixed initial snapshot delivery order so UI state populates reliably immediately upon launch.
- **Documentation**: Added Edifier M60 and M90 application screenshots to the README.

## [v1.3.1] - 2026-11-29
- **Complete App Rebrand**: Updated remaining install directories, shortcuts, tray/launcher labels, and Linux package references to **Edifier Desktop**, while keeping `"Edifier M60 / M90 // Studio Control"` in the app window title bar.

## [v1.3.0] - 2026-11-29
- **Edifier Desktop Rebrand**: Updated installer paths, app identifiers, and package metadata from `Edifier M60` to `Edifier Desktop` across Windows and Linux.
- **RPM & Arch Linux Packages**: Added native `.rpm` builds for Fedora/RHEL/openSUSE and `.pkg.tar.zst` builds for Arch-based distributions (`Arch`, `EndeavourOS`, `Manjaro`, `CachyOS`).
- **Windows Installer Fix**: Fixed invalid Start Menu shortcut folder characters (`/`) that caused Windows Setup errors during `v1.2.0` installation.

## [v1.2.0] - 2026-11-26
- **Full Edifier M90 Support**: Auto-detects M90 speakers over BLE (`0–50` volume steps, Bluetooth / USB-C / HDMI ARC / Optical / AUX inputs, `Classic` / `Monitor` / `Dynamic` / `Custom` presets, and 9-band EQ).
- **M90 Hardware Controls**: Added Subwoofer Output (`AA ED 14`), Bluetooth Multipoint, Auto Power-Save Mode, Timed Power-Off, Remote BLE Shutdown (`0xCE`), and a built-in M90 Demo Mode emulator.
- **Community & Docs**: Added GitHub issue templates and acknowledgements to the community BLE protocol documentation.

## [v1.1.0] - 2026-11-26
- **Native Linux Support**: Added `.deb` installer and portable `.tar.gz` archive (`install.sh` / `uninstall.sh`) with PipeWire/PulseAudio (`pactl`) USB-C audio sync, BlueZ BLE support, and XDG login autostart.
- **Windows Installer**: Added a guided Windows Setup installer alongside the standalone portable executable.
- **Auto-Updater & Repo Move Detection**: Checks GitHub Releases on startup (toggleable in the 3-dot menu) and warns clearly if the repository is renamed or moved.
- **Alert Controls**: Added "Don't show again" persistence to alert banners and confirmation dialogs, plus a restore option in the 3-dot menu.

## [v1.0.1] - 2026-11-26
- **Live Physical Button Sync**: Automatically refreshes the desktop UI whenever speaker settings change on the physical unit (instant unsolicited BLE notification broadcast + lightweight 2s background polling of volume, input source, EQ preset, audio decoding, and periodic smart-light/A2DP state).
- **Drag-Safe Volume Slider**: Prevents background sync ticks from snapping the hardware volume slider while dragging.

## [v1.0.0] - 2026-11-26
- **Initial Windows Release**: Full Edifier M60 BLE protocol control (0–16 volume, Bluetooth / USB-C / AUX inputs, 5 EQ presets + 6-band custom EQ, smart light, prompt tone, LDAC, playback, device rename), Windows USB-C WASAPI audio integration & 100% Bit-Perfect lock, opt-in global Volume key sync, and Start with Windows (`--background` tray mode).
