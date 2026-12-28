# Edifier MR3 protocol notes

Captured on real hardware (firmware reply `01 00 07`) and cross-checked against the ConneX Android app (1.0.32).

## Connection
- BLE name `EDIFIER BLE`, advertising service `0000f300-...`, GATT service `4809f301-1a48-11e9-ab14-d663bd873d93`.
- Same `48090001` (notify) / `48090002` (write) characteristics and `AA EC` / `BB EC` framing as M60/M90.
- Audio is classic Bluetooth (A2DP); BLE is control only.

## Verified on hardware
- Volume `0x66`/`0x67`: reply is `(max, current)`, max = 30. Writes work.
- Name `0xC9` = `EDIFIER MR3`; classic MAC `0xC8`; firmware `0xC6` = `01 00 07`; prompt tone query `0x86` = `02 01`.
- Input `0x61` replies group `0x04`; only `01` (Bluetooth) is verified.
- EQ mode `0xD5` read: `[mode, group, flag, low cutoff Hz, slope step, acoustic space step, desktop control]`
  (7 bytes). Mode `0x02` = Custom (white LED).
- Custom EQ read `0x43`: `[0x0C, 9, flag]` + 9 x `[index, freq hi, freq lo, gain code]`
  (62, 125, 250, 500, 1k, 2k, 4k, 8k, 16k Hz). Gain code `(dB + 3) / 0.5`, i.e. 0..12 = -3..+3 dB.
- Custom EQ write `0x44`: 5-byte record `[flag=0, index, freq hi, freq lo, gain code]`. All 9 bands read back
  correctly. (The audible effect of band edits has not been confirmed by ear.)
- Capability bitmap `0xD8` (26 bytes): `00 00 01 05 01 01 01 00 00 00 01 01 0A 1E 01 00 00 20 00 02 04 20 00 10 00 04`.
- A2DP state `0xC3` reads `0D` (streaming) while audio plays. The audio-decoding register `0x68` reads `05`
  (the app's enum calls it "Hi-Res wired on") even though the stream is Bluetooth, so the M60 / M90 "Wired Hi-Res
  (USB 96 kHz / AUX)" label doesn't fit and this app doesn't show the value for the MR3.
- The MR3's inputs are balanced TRS, RCA, 3.5 mm AUX and Bluetooth; it has no USB audio input, so the USB-C
  audio panel and status pill are hidden for it.

## Verified by write tests (read back from the speaker)
- EQ mode `0xC4` with the full 7 bytes: Music = `0`, Monitor = `1`, Custom = `2`, calibration kept each time. Switching the preset in the
  app changes the speaker's LED colour end to end. (Two earlier script runs showed no LED change; the cause is unknown.)
- Acoustic Tuning writes: low cutoff, slope, acoustic space and desktop control all read back correctly. Prompt tone `0x87` toggles.

## Taken from the ConneX app, not yet exercised on hardware
- **Acoustic Tuning** (the app's "Acoustic Tuning" screen) lives in the `0xD5` / `0xC4` payload, not in its own opcode:
  - Low cutoff: raw byte = Hz, 20..100, in 5 Hz steps (10 Hz when the group byte is 2; the MR3 reports 1). Out of the
    box it reads 35 Hz. The app sends 20 instead of 0.
  - Slope: step `0..3` = 6 / 12 / 18 / 24 dB per octave (out of the box: 3).
  - Acoustic space: step `0..4` = 0 / -1 / -2 / -3 / -4 dB (0 = middle of the room, -4 = in a corner).
  - Desktop control: `0` / `1`.
  - Flag byte: writing `1` asks the speaker to reset the low cutoff to its defaults.
  - The app disables Acoustic Tuning while headphones are plugged in (headset state notification `0xC0`).
- **Capability bits (`0xD8`)** that matter: Bluetooth audio disconnect `0xCD` yes, remote shutdown `0xCE` yes,
  prompt tones yes, factory reset yes; input-source settings **no**, LDAC / LHDC no, timed power-off no, battery,
  ANC, sub-out, multipoint, pairing list, channel swap and power-on volume no. The set-name type is `5`, outside
  the app's known `1..4` map, so the name length limit is unknown.
- Prompt tone write `0x87 [02 01 on/off]`, same as the M60 / M90.
- Media transport `0xC2` (previous / play / pause / next): it is in the app's shared command table but the app never
  sends it, so whether the MR3 acts on it is unknown.

## Do not
- **EQ mode write `0xC4` must carry all six calibration bytes from the last `0xD5` reply** (what the app does).
  Sending the mode byte alone zeroes the speaker's Acoustic Tuning settings and the speaker pops/buzzes
  until power-cycled. This app re-reads them right before every mode write and refuses to write if it can't.
- **Input writes `0x62` with codes 2 or 3 left the speaker buzzing then silent** until power-cycled. Input
  switching is disabled for the MR3 until the real codes are known (and the capability bitmap says it has none).
- Never touch the BLE OTA / firmware update opcodes (capability byte 12 = `0x0A`).

## Not implemented
- Mode byte `3` (accepted by the speaker, meaning unknown), the `0xC0` headset-state notification, factory reset,
  firmware update, renaming, and the `0x47` profile-name write (the MR3's `0x43` reply has no name field).
