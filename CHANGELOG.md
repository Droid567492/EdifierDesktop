# Changelog

All notable end-user changes for **Edifier Desktop** (and legacy **Edifier M60 Desktop Control**) are documented in this file.

> For native Rust + Tauri v2 (`v2.x`) prereleases (including macOS Universal support), see the [`v2-tauri`](https://github.com/Droid567492/EdifierDesktop/tree/v2-tauri) branch and [Releases](https://github.com/Droid567492/EdifierDesktop/releases).

## [v1.5.2] - 2027-01-01
- **Linux Volume Key Binding**: Added two-tier Linux support for **Bind PC Volume Keys → Speaker Hardware Volume** — uses `evdev` (`/dev/input/event*`) on X11 & Wayland when the user has read access (e.g. `input` group), and automatically falls back with zero extra permissions to a PipeWire/PulseAudio `pactl subscribe` anchor (`95%`) on the Edifier USB-C sink (restoring `100%` when turned off, never touching non-Edifier sinks).
- **M60 USB-C Cold-Boot Hint (#4)**: Added a targeted hint in the Connect modal when an M60 is active on USB-C and BLE scan/connect fails, plus README troubleshooting notes for M60 FW `2.4.1` cold-boot USB-C behavior.

## [v1.5.1] - 2026-12-29
- **EQ Curve Rendering Fix (#6)**: Dynamically measures the EQ chart SVG viewport with `ResizeObserver` and maps SVG coordinates 1:1 to rendered CSS pixels (`preserveAspectRatio="xMidYMid meet"`), preventing dB labels, circular band markers, and stroke widths from stretching on wide or maximized windows across both 6-band and 9-band layouts.

## [v1.5.0] - 2026-12-28
- **Edifier MR3 Support**: Auto-detects the MR3 over BLE (GATT service `4809f301-...`) with volume (`0–30`), Music / Monitor / Custom EQ modes, the 9-band custom EQ, a read-only input display, Prompt Tone, Disconnect BT Audio, Remote Shutdown, and a built-in **Demo Mode: MR3** emulator. The USB-C panel and status pill are hidden for it (the MR3 has no USB input).
- **MR3 Acoustic Tuning**: New card for the speaker's room compensation: Low Cutoff (`20–100 Hz`, with Reset), Slope (`6–24 dB`/octave), Acoustic Space (`0` to `-4 dB`) and Desktop Control.
- **Safer MR3 EQ Writes**: MR3 EQ mode writes always echo the six Acoustic Tuning bytes read from the speaker (a bare mode byte zeroes them and the speaker buzzes until power-cycled), and are refused when they can't be read. Commands for features the MR3 lacks (LDAC, Smart Light, rename, pairing list, ...) are refused instead of being sent.
- **Shared 9-band profiles**: Saved EQ profiles are shown for any speaker with the same band layout, so M90 and MR3 can share curves.

## [v1.4.2] - 2026-12-15
- **Auto-Reconnect on Wake**: Added a toggleable setting (default On) to automatically reconnect over BLE when the speaker wakes from standby.
- **New M90 & M60 Hardware Controls**: Added **Master Speaker L/R Swap** (`0xBB`/`0xBC`), **Power-On Volume Memory** (`0x1B`/`0x1C`), and a **Paired Bluetooth Devices** manager (`0xAD`–`0xB0`, refresh/connect/disconnect/forget) driven by the speaker's `D8` capability bitmap, plus Demo Mode support.
- **USB-C & Protocol Improvements**: Added real Edifier M90 USB-C PID (`2D99:A137`), `0xA5` payload XOR framing support, state-emission deduplication for repeated remote frames, M90 `0xCD` backend guard, and credited [`Xeriioo/edifier-ctl`](https://github.com/Xeriioo/edifier-ctl).
- **Custom EQ Accuracy**: Re-queries `0x43` after `0x44` frequency/Q edits so M60 FW `2.4.1` `q_raw = 0x07` hardware readback displays accurately, documented M60 FW `2.4.1` EQ findings from `kralonur/edifier-speakers-ble#1`, and hid uneditable frequency inputs on M90.
- **UI, Updater & macOS Docs**: Added a **Forget** button for the saved last device, routed external GitHub links through the system browser, fixed the non-Windows autostart label, added macOS clean-reinstall docs, and made the updater pre-release-aware.

## [v1.4.1] - 2026-12-12
- **Local API & WebSocket Security Fix (#1)**: Reject HTTP and WebSocket requests with non-loopback `Host` headers, foreign or `null` `Origin` headers, or `Sec-Fetch-Site: cross-site` to prevent CSRF, DNS rebinding, and Cross-Site WebSocket Hijacking from other websites.
- **Auto-Updater Hardening (#1)**: Added `SHA256SUMS.txt` verification for downloaded updates and `filter="data"` safe tar extraction on Linux portable archives.
- **Issue Templates**: Added macOS and additional Linux distribution options to the GitHub bug report and feature request templates.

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
