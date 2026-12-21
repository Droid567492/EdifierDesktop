"""In-memory Edifier M60 / M90 / MR3 BLE device simulator for Demo Mode and automated testing."""

from __future__ import annotations

import time

from .protocol import (
    HEADER_MAGIC_ED,
    HEADER_SETTER_ALT_ACK,
    HEADER_SPEAKER_REPLY,
    M60_INPUT_GROUP,
    M90_INPUT_GROUP,
    M90_MAX_VOLUME,
    MAX_DEVICE_NAME_BYTES,
    MAX_VOLUME,
    MODEL_M60,
    MODEL_M90,
    MODEL_MR3,
    MR3_CALIBRATION_LEN,
    MR3_CUSTOM_EQ_FORMAT,
    MR3_INPUT_GROUP,
    MR3_MAX_VOLUME,
    CustomEqState,
    EqBand,
    EqPreset,
    InputSource,
    LdacMode,
    M90EqPreset,
    M90InputSource,
    MR3EqPreset,
    Opcode,
    SmartLightSensitivity,
    SmartLightTimer,
    SubOutLevel,
    build_frame,
    db_to_gain_code,
    default_custom_eq_bands,
    normalize_model,
    parse_frame,
)


# Room-compensation bytes the MR3 had out of the box: [group, flag, 35 Hz, 24 dB/oct, 0 dB, off].
MR3_DEFAULT_CALIBRATION = bytes([0x01, 0x00, 0x23, 0x03, 0x00, 0x00])

# Queries the real MR3 never answers (it has no LDAC, smart light, multipoint, ...).
_MR3_SILENT_OPCODES = frozenset(
    {
        Opcode.QUERY_LDAC,
        Opcode.QUERY_CODEC_M90,
        Opcode.QUERY_SMART_LIGHT,
        Opcode.QUERY_MULTIPOINT,
        Opcode.QUERY_POWER_SAVE,
        Opcode.QUERY_TIMED_OFF,
        Opcode.QUERY_CHANNEL,
        Opcode.QUERY_POWER_ON_VOLUME,
        Opcode.QUERY_PAIRING_RECORD,
    }
)


class SimulatedM60Device:
    """Protocol-accurate Edifier M60 / M90 / MR3 emulator for Demo Mode and tests."""

    DEFAULT_CAPABILITIES = bytes.fromhex(
        "00 00 01 04 01 01 01 00 00 00 01 01 0A 13 01 00 00 20 04 03 04 30"
    )
    M90_CAPABILITIES = bytes.fromhex(
        "00 00 01 04 01 01 00 00 00 02 01 01 0A 48 00 00 00 20 00 03 84 20 41 91 00 00 20 00 10"
    )

    # Captured from a real MR3 (firmware 1.0.7).
    MR3_CAPABILITIES = bytes.fromhex(
        "00 00 01 05 01 01 01 00 00 00 01 01 0A 1E 01 00 00 20 00 02 04 20 00 10 00 04"
    )

    def __init__(self, model: str = MODEL_M60) -> None:
        self.model = normalize_model(model)
        if self.model == MODEL_MR3:
            self.name = "EDIFIER MR3"
            self.firmware = bytes([1, 0, 7])
            self.classic_mac = bytes([0xA4, 0x77, 0x58, 0x30, 0x12, 0x34])
            self.input_group = MR3_INPUT_GROUP
            self.max_volume = MR3_MAX_VOLUME
            self.input_source: InputSource | M90InputSource = InputSource.BLUETOOTH
            self.volume = 12
            self.eq_preset: EqPreset | M90EqPreset | MR3EqPreset = MR3EqPreset.CUSTOM
            # Room compensation: [group, flag, low cutoff Hz, slope step, acoustic space, desktop]
            self.eq_calibration = MR3_DEFAULT_CALIBRATION
            self.custom_eq = CustomEqState(
                format_byte=MR3_CUSTOM_EQ_FORMAT,
                bands=[
                    EqBand(0, 62, db_to_gain_code(1.0), 0x07),
                    EqBand(1, 125, db_to_gain_code(0.5), 0x07),
                    EqBand(2, 250, db_to_gain_code(0.0), 0x07),
                    EqBand(3, 500, db_to_gain_code(0.0), 0x07),
                    EqBand(4, 1000, db_to_gain_code(0.0), 0x07),
                    EqBand(5, 2000, db_to_gain_code(0.0), 0x07),
                    EqBand(6, 4000, db_to_gain_code(0.5), 0x07),
                    EqBand(7, 8000, db_to_gain_code(1.0), 0x07),
                    EqBand(8, 16000, db_to_gain_code(0.5), 0x07),
                ],
            )
            self.ldac_mode = LdacMode.DISABLED
            self.prompt_tone = True
            self.powered_off = False
            self.a2dp_state = 0x0D
            self.audio_decoding = 0x00
        elif self.model == MODEL_M90:
            self.name = "EDIFIER M90"
            self.firmware = bytes([2, 5, 1])
            self.classic_mac = bytes([0xA4, 0x77, 0x58, 0x90, 0x56, 0x78])
            self.input_group = M90_INPUT_GROUP
            self.max_volume = M90_MAX_VOLUME
            self.input_source: InputSource | M90InputSource = M90InputSource.USB
            self.volume = 18
            self.eq_preset: EqPreset | M90EqPreset = M90EqPreset.MONITOR
            self.custom_eq = CustomEqState(
                format_byte=0x10,
                bands=[
                    EqBand(0, 62, db_to_gain_code(0.5), 0x07),
                    EqBand(1, 125, db_to_gain_code(0.5), 0x07),
                    EqBand(2, 250, db_to_gain_code(0.0), 0x07),
                    EqBand(3, 500, db_to_gain_code(0.0), 0x07),
                    EqBand(4, 1000, db_to_gain_code(0.0), 0x07),
                    EqBand(5, 2000, db_to_gain_code(0.5), 0x07),
                    EqBand(6, 4000, db_to_gain_code(1.0), 0x07),
                    EqBand(7, 8000, db_to_gain_code(0.5), 0x07),
                    EqBand(8, 16000, db_to_gain_code(0.0), 0x07),
                ],
                timestamp=int(time.time()),
                name="M90 Studio",
            )
            self.ldac_mode = LdacMode.KHZ_48
            self.prompt_tone = True
            self.light_timer = SmartLightTimer.SEC_10
            self.light_sensitivity = SmartLightSensitivity.GENERAL
            self.sub_out_level = SubOutLevel.MEDIUM
            self.multipoint = False
            self.power_save = True
            self.timed_off_minutes = 0
            self.powered_off = False
            self.a2dp_state = 0x03
            self.audio_decoding = 0x05
            self.channel_master = "right"
            self.power_on_volume = "range"
            self.paired_devices_max = 2
            self.paired_devices_connected = 1
            self.paired_devices: list[dict[str, str]] = [
                {"name": "Pixel 9", "mac": "66:55:44:33:22:11"},
                {"name": "MacBook Pro", "mac": "77:66:55:44:33:22"},
            ]
        else:
            self.name = "EDIFIER M60"
            self.firmware = bytes([2, 4, 1])
            self.classic_mac = bytes([0xA4, 0x77, 0x58, 0x60, 0x12, 0x34])
            self.input_group = M60_INPUT_GROUP
            self.max_volume = MAX_VOLUME
            self.input_source = InputSource.USB
            self.volume = 8
            self.eq_preset = EqPreset.MONITOR
            self.custom_eq = CustomEqState(
                format_byte=0x03,
                bands=[
                    EqBand(0, 62, db_to_gain_code(0.5), 0x07),
                    EqBand(1, 250, db_to_gain_code(0.0), 0x07),
                    EqBand(2, 1000, db_to_gain_code(0.0), 0x07),
                    EqBand(3, 4000, db_to_gain_code(1.0), 0x07),
                    EqBand(4, 8000, db_to_gain_code(0.5), 0x07),
                    EqBand(5, 16000, db_to_gain_code(0.0), 0x07),
                ],
                timestamp=int(time.time()),
                name="Studio Desk",
            )
            self.ldac_mode = LdacMode.KHZ_96
            self.prompt_tone = True
            self.light_timer = SmartLightTimer.SEC_10
            self.light_sensitivity = SmartLightSensitivity.GENERAL
            self.sub_out_level = SubOutLevel.MEDIUM
            self.multipoint = False
            self.power_save = False
            self.timed_off_minutes = 0
            self.powered_off = False
            self.a2dp_state = 0x03  # closed when on USB
            self.audio_decoding = 0x05  # Wired Hi-Res on USB
            self.channel_master = "right"
            self.power_on_volume = "range"
            self.paired_devices_max = 0
            self.paired_devices_connected = 0
            self.paired_devices = []

    def handle_request(self, raw_request: bytes) -> list[bytes]:
        """Process one AA EC / AA ED request frame and return 0 or more reply frames."""
        req = parse_frame(raw_request)
        op = req.opcode
        p = req.payload

        if req.magic == HEADER_MAGIC_ED:
            if op == Opcode.QUERY_SUB_OUT:
                return [
                    build_frame(
                        op,
                        bytes([0x00, int(self.sub_out_level)]),
                        HEADER_SPEAKER_REPLY,
                        magic=HEADER_MAGIC_ED,
                    )
                ]
            if op == Opcode.SET_SUB_OUT:
                if len(p) >= 2:
                    self.sub_out_level = SubOutLevel(p[1])
                return [
                    build_frame(
                        op,
                        bytes([0x00, int(self.sub_out_level)]),
                        HEADER_SPEAKER_REPLY,
                        magic=HEADER_MAGIC_ED,
                    )
                ]
            return []

        if self.model == MODEL_MR3 and op in _MR3_SILENT_OPCODES:
            return []

        if op == Opcode.QUERY_CAPABILITIES:
            if self.model == MODEL_MR3:
                caps = self.MR3_CAPABILITIES
            elif self.model == MODEL_M90:
                caps = self.M90_CAPABILITIES
            else:
                caps = self.DEFAULT_CAPABILITIES
            return [build_frame(op, caps, HEADER_SPEAKER_REPLY)]

        if op == Opcode.QUERY_NAME:
            return [build_frame(op, self.name.encode("utf-8"), HEADER_SPEAKER_REPLY)]

        if op == Opcode.SET_NAME:
            if 1 <= len(p) <= MAX_DEVICE_NAME_BYTES:
                self.name = p.decode("utf-8", errors="replace")
                return [build_frame(op, bytes([0x01]), HEADER_SETTER_ALT_ACK)]
            return [build_frame(op, bytes([0x00]), HEADER_SETTER_ALT_ACK)]

        if op == Opcode.QUERY_FIRMWARE:
            return [build_frame(op, self.firmware, HEADER_SPEAKER_REPLY)]

        if op == Opcode.QUERY_CLASSIC_MAC:
            return [build_frame(op, self.classic_mac, HEADER_SPEAKER_REPLY)]

        if op == Opcode.QUERY_INPUT:
            return [
                build_frame(
                    op,
                    bytes([self.input_group, int(self.input_source)]),
                    HEADER_SPEAKER_REPLY,
                )
            ]

        if op == Opcode.SET_INPUT:
            if len(p) >= 2 and p[0] == self.input_group:
                self.input_source = (
                    M90InputSource(p[1])
                    if self.model == MODEL_M90
                    else InputSource(p[1])
                )
                is_bt = int(self.input_source) == 0x01
                if is_bt:
                    self.a2dp_state = 0x0D
                    self.audio_decoding = (
                        0x04
                        if self.ldac_mode in (LdacMode.KHZ_48, LdacMode.KHZ_96)
                        else 0x00
                    )
                else:
                    self.a2dp_state = 0x03
                    self.audio_decoding = 0x05
            return [build_frame(op, bytes([0x01]), HEADER_SPEAKER_REPLY)]

        if op == Opcode.QUERY_VOLUME:
            return [
                build_frame(
                    op, bytes([self.max_volume, self.volume]), HEADER_SPEAKER_REPLY
                )
            ]

        if op == Opcode.SET_VOLUME:
            if p:
                self.volume = max(0, min(self.max_volume, p[0]))
            if self.model == MODEL_M90:
                return [build_frame(op, bytes([0x01]), HEADER_SETTER_ALT_ACK)]
            return [
                build_frame(
                    op, bytes([self.max_volume, self.volume]), HEADER_SPEAKER_REPLY
                )
            ]

        if op == Opcode.MEDIA_PLAYBACK:
            # Speaker forwards AVRCP with no BLE reply.
            return []

        if op == Opcode.QUERY_EQ_PRESET:
            payload = bytes([int(self.eq_preset)])
            if self.model == MODEL_MR3:
                payload += self.eq_calibration
            return [build_frame(op, payload, HEADER_SPEAKER_REPLY)]

        if op == Opcode.SET_EQ_PRESET:
            if self.model == MODEL_MR3 and p:
                self.eq_preset = MR3EqPreset(p[0])
                # Like the real speaker, a write without the six calibration bytes zeroes them.
                calibration = bytearray(p[1 : 1 + MR3_CALIBRATION_LEN])
                calibration.extend(bytes(MR3_CALIBRATION_LEN - len(calibration)))
                if calibration[1] == 1:
                    # "Reset low cutoff": defaults come back and the flag reads back as 0.
                    calibration[1:4] = MR3_DEFAULT_CALIBRATION[1:4]
                self.eq_calibration = bytes(calibration)
            elif p:
                self.eq_preset = (
                    M90EqPreset(p[0]) if self.model == MODEL_M90 else EqPreset(p[0])
                )
            return [build_frame(op, bytes([0x01]), HEADER_SPEAKER_REPLY)]

        if op == Opcode.QUERY_CUSTOM_EQ:
            if not self.custom_eq.bands:
                self.custom_eq.bands = default_custom_eq_bands(self.model)
            payload = bytearray([self.custom_eq.format_byte, len(self.custom_eq.bands)])
            if self.model == MODEL_MR3:
                payload.append(0x00)
            for band in self.custom_eq.bands:
                payload.extend(
                    band.to_m90_bytes()
                    if self.model in (MODEL_M90, MODEL_MR3)
                    else band.to_bytes()
                )
            if self.model != MODEL_MR3 and self.custom_eq.timestamp is not None:
                payload.extend(self.custom_eq.timestamp.to_bytes(4, "little"))
                if self.custom_eq.name:
                    payload.extend(self.custom_eq.name.encode("utf-8"))
            return [build_frame(op, bytes(payload), HEADER_SPEAKER_REPLY)]

        if op == Opcode.SET_CUSTOM_EQ_BAND:
            if self.model == MODEL_MR3 and len(p) == 5:
                # [flag, band index, freq hi, freq lo, gain code]
                band = EqBand.from_m90_bytes(p[1:])
                clamped = EqBand(
                    index=band.index,
                    freq=band.freq,
                    gain_code=max(0x00, min(0x0C, band.gain_code)),
                )
                if 0 <= clamped.index < len(self.custom_eq.bands):
                    self.custom_eq.bands[clamped.index] = clamped
            elif self.model == MODEL_M90 and len(p) == 4:
                band = EqBand.from_m90_bytes(p)
                clamped = EqBand(
                    index=band.index,
                    freq=band.freq,
                    gain_code=max(0x00, min(0x0C, band.gain_code)),
                )
                if 0 <= clamped.index < len(self.custom_eq.bands):
                    self.custom_eq.bands[clamped.index] = clamped
            elif len(p) == 6:
                band = EqBand.from_bytes(p)
                clamped = EqBand(
                    index=band.index,
                    freq=band.freq,
                    gain_code=max(0x00, min(0x0C, band.gain_code)),
                    # M60 FW 2.4.1 reverts raw Q to 0x07 on 0x43 readback across all bands.
                    q_raw=0x07,
                    filter_raw=band.filter_raw,
                )
                if 0 <= clamped.index < len(self.custom_eq.bands):
                    self.custom_eq.bands[clamped.index] = clamped
            return [build_frame(op, bytes([0x01]), HEADER_SPEAKER_REPLY)]

        if op == Opcode.SET_CUSTOM_EQ_META:
            if len(p) >= 4:
                self.custom_eq.timestamp = int.from_bytes(p[:4], "little")
                self.custom_eq.name = p[4:].decode("utf-8", errors="replace")
            return [build_frame(op, bytes([0x01]), HEADER_SPEAKER_REPLY)]

        if op == Opcode.QUERY_LDAC:
            return [
                build_frame(op, bytes([int(self.ldac_mode)]), HEADER_SPEAKER_REPLY)
            ]

        if op == Opcode.SET_LDAC:
            if p:
                self.ldac_mode = LdacMode(p[0])
                self.light_sensitivity = SmartLightSensitivity.HIGH
                if int(self.input_source) == 0x01:
                    self.audio_decoding = (
                        0x04 if self.ldac_mode == LdacMode.KHZ_96 else 0x00
                    )
            return [build_frame(op, bytes([0x01]), HEADER_SPEAKER_REPLY)]

        if op == Opcode.QUERY_CODEC_M90:
            return [
                build_frame(op, bytes([0x0E, int(self.ldac_mode)]), HEADER_SPEAKER_REPLY)
            ]

        if op == Opcode.SET_CODEC_M90:
            if len(p) >= 2:
                self.ldac_mode = LdacMode(p[1])
                if int(self.input_source) == 0x01:
                    self.audio_decoding = (
                        0x04
                        if self.ldac_mode in (LdacMode.KHZ_48, LdacMode.KHZ_96)
                        else 0x00
                    )
            return [
                build_frame(op, bytes([0x0F, int(self.ldac_mode)]), HEADER_SPEAKER_REPLY)
            ]

        if op == Opcode.QUERY_PROMPT_TONE:
            return [
                build_frame(
                    op,
                    bytes([0x02, 0x01 if self.prompt_tone else 0x00]),
                    HEADER_SPEAKER_REPLY,
                )
            ]

        if op == Opcode.SET_PROMPT_TONE:
            if len(p) >= 3:
                self.prompt_tone = p[2] != 0
            return [build_frame(op, bytes([0x01]), HEADER_SPEAKER_REPLY)]

        if op == Opcode.QUERY_SMART_LIGHT:
            return [
                build_frame(
                    op,
                    bytes(
                        [0x03, int(self.light_timer), int(self.light_sensitivity)]
                    ),
                    HEADER_SPEAKER_REPLY,
                )
            ]

        if op == Opcode.SET_SMART_LIGHT:
            if len(p) >= 3:
                self.light_timer = SmartLightTimer(p[1])
                self.light_sensitivity = SmartLightSensitivity(p[2])
            return [build_frame(op, bytes(p[:3]), HEADER_SPEAKER_REPLY)]

        if op == Opcode.QUERY_MULTIPOINT:
            return [
                build_frame(
                    op,
                    bytes([0x00, 0x01 if self.multipoint else 0x00]),
                    HEADER_SPEAKER_REPLY,
                )
            ]

        if op == Opcode.SET_MULTIPOINT:
            if len(p) >= 2:
                self.multipoint = p[1] != 0
            elif p:
                self.multipoint = p[0] != 0
            return [build_frame(op, bytes([0x01]), HEADER_SETTER_ALT_ACK)]

        if op == Opcode.QUERY_POWER_SAVE:
            return [
                build_frame(
                    op,
                    bytes([0x01 if self.power_save else 0x00]),
                    HEADER_SPEAKER_REPLY,
                )
            ]

        if op == Opcode.SET_POWER_SAVE:
            if p:
                self.power_save = p[0] != 0
            return [build_frame(op, bytes([0x01]), HEADER_SETTER_ALT_ACK)]

        if op == Opcode.QUERY_TIMED_OFF:
            return [
                build_frame(
                    op,
                    bytes(
                        [
                            (self.timed_off_minutes >> 8) & 0xFF,
                            self.timed_off_minutes & 0xFF,
                        ]
                    ),
                    HEADER_SPEAKER_REPLY,
                )
            ]

        if op == Opcode.SET_TIMED_OFF:
            if len(p) >= 2:
                self.timed_off_minutes = (p[0] << 8) | p[1]
            return [build_frame(op, bytes([0x01]), HEADER_SETTER_ALT_ACK)]

        if op == Opcode.CANCEL_TIMED_OFF:
            self.timed_off_minutes = 0
            return [build_frame(op, bytes([0x01]), HEADER_SETTER_ALT_ACK)]

        if op == Opcode.POWER_OFF_DEVICE:
            self.powered_off = True
            return []

        if op == Opcode.QUERY_A2DP_STATE:
            return [build_frame(op, bytes([self.a2dp_state]), HEADER_SPEAKER_REPLY)]

        if op == Opcode.QUERY_AUDIO_DECODING:
            return [
                build_frame(op, bytes([self.audio_decoding]), HEADER_SPEAKER_REPLY)
            ]

        if op == Opcode.DISCONNECT_BT_AUDIO:
            self.a2dp_state = 0x03
            return []

        if op == Opcode.QUERY_CHANNEL:
            code = 0x02 if self.channel_master == "left" else 0x01
            return [build_frame(op, bytes([0x04, code]), HEADER_SPEAKER_REPLY)]

        if op == Opcode.SET_CHANNEL:
            if len(p) >= 2:
                self.channel_master = "left" if p[1] == 0x02 else "right"
            return [build_frame(op, bytes([0x01]), HEADER_SPEAKER_REPLY)]

        if op == Opcode.QUERY_POWER_ON_VOLUME:
            code = 0x01 if self.power_on_volume == "restore" else 0x00
            return [build_frame(op, bytes([0x00, code]), HEADER_SPEAKER_REPLY)]

        if op == Opcode.SET_POWER_ON_VOLUME:
            if len(p) >= 2:
                self.power_on_volume = "restore" if p[1] == 0x01 else "range"
                return [build_frame(op, bytes([p[0], p[1]]), HEADER_SPEAKER_REPLY)]
            return [build_frame(op, bytes([0x00, 0x00]), HEADER_SPEAKER_REPLY)]

        if op == Opcode.QUERY_PAIRING_RECORD:
            payload = bytearray([self.paired_devices_max, self.paired_devices_connected])
            for dev in self.paired_devices:
                name_b = dev["name"].encode("utf-8")
                mac_b = bytes.fromhex(dev["mac"].replace(":", ""))
                payload.append(len(name_b) + 6)
                payload.extend(name_b)
                payload.extend(mac_b)
            return [build_frame(op, bytes(payload), HEADER_SPEAKER_REPLY)]

        if op == Opcode.CONNECT_PAIRED_DEVICE:
            if self.paired_devices_connected > 0 and not self.multipoint:
                return [build_frame(op, bytes([0x04]), HEADER_SPEAKER_REPLY)]
            self.paired_devices_connected = min(self.paired_devices_max, max(1, self.paired_devices_connected + 1))
            return [build_frame(op, bytes([0x01]), HEADER_SPEAKER_REPLY)]

        if op == Opcode.DISCONNECT_PAIRED_DEVICE:
            self.paired_devices_connected = max(0, self.paired_devices_connected - 1)
            return [build_frame(op, bytes([0x01]), HEADER_SPEAKER_REPLY)]

        if op == Opcode.FORGET_PAIRED_DEVICE:
            if len(p) >= 6:
                target_mac = ":".join(f"{b:02X}" for b in p[:6])
                self.paired_devices = [d for d in self.paired_devices if d["mac"].upper() != target_mac]
                self.paired_devices_connected = min(self.paired_devices_connected, len(self.paired_devices))
            return [build_frame(op, bytes([0x01]), HEADER_SPEAKER_REPLY)]

        return []


SimulatedEdifierDevice = SimulatedM60Device
