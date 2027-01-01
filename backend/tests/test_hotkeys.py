"""Unit tests for cross-platform Linux volume hotkey helpers."""

from __future__ import annotations

import struct
import unittest

from backend.hotkeys import (
    EV_KEY,
    KEY_MUTE,
    KEY_VOLUMEDOWN,
    KEY_VOLUMEUP,
    decode_linux_input_event,
    evaluate_pactl_anchor,
    parse_sysfs_key_bitmap,
    sysfs_bitmap_has_key,
)
from backend.usb_audio import is_edifier_usb_sink_name


class LinuxHotkeyHelpersTests(unittest.TestCase):
    def test_sysfs_key_bitmap_64bit_real_vc4_sample(self) -> None:
        sample = (
            "ffffc000000000 3ff 0 400000320fc200 40830c900000000 "
            "0 210300 49d2c040ec00 1e378000000000 8010000010000000"
        )
        words = parse_sysfs_key_bitmap(sample)
        self.assertEqual(len(words), 10)
        # Word 1 (bits 64..127) is 0x1e378000000000; keys 113, 114, 115 are bits 49, 50, 51
        self.assertTrue(sysfs_bitmap_has_key(words, KEY_MUTE, word_bits=64))
        self.assertTrue(sysfs_bitmap_has_key(words, KEY_VOLUMEDOWN, word_bits=64))
        self.assertTrue(sysfs_bitmap_has_key(words, KEY_VOLUMEUP, word_bits=64))
        self.assertFalse(sysfs_bitmap_has_key(words, 117, word_bits=64))

    def test_sysfs_key_bitmap_zero_and_32bit(self) -> None:
        zero = parse_sysfs_key_bitmap("0")
        self.assertFalse(sysfs_bitmap_has_key(zero, KEY_VOLUMEUP, word_bits=64))
        self.assertFalse(sysfs_bitmap_has_key(zero, -1, word_bits=64))

        # 32-bit word layout: key 115 = word 3, bit 19 (1 << 19 == 0x80000)
        words32 = parse_sysfs_key_bitmap("80000 0 0 0")
        self.assertTrue(sysfs_bitmap_has_key(words32, KEY_VOLUMEUP, word_bits=32))
        self.assertFalse(sysfs_bitmap_has_key(words32, KEY_VOLUMEDOWN, word_bits=32))

    def test_decode_linux_input_event_64_and_32_bit(self) -> None:
        ev64 = struct.pack("<qqHHi", 123456, 789, EV_KEY, KEY_VOLUMEUP, 1)
        self.assertEqual(
            decode_linux_input_event(ev64, long_size=8),
            (EV_KEY, KEY_VOLUMEUP, 1),
        )
        self.assertIsNone(decode_linux_input_event(ev64[:10], long_size=8))

        ev32 = struct.pack("<iiHHi", 100, 200, EV_KEY, KEY_MUTE, 1)
        self.assertEqual(
            decode_linux_input_event(ev32, long_size=4),
            (EV_KEY, KEY_MUTE, 1),
        )
        self.assertIsNone(decode_linux_input_event(ev32[:8], long_size=4))

    def test_evaluate_pactl_anchor(self) -> None:
        self.assertEqual(evaluate_pactl_anchor(95, False, 95), "none")
        self.assertEqual(evaluate_pactl_anchor(100, False, 95), "up")
        self.assertEqual(evaluate_pactl_anchor(90, False, 95), "down")
        self.assertEqual(evaluate_pactl_anchor(95, True, 95), "mute")
        self.assertEqual(evaluate_pactl_anchor(100, True, 95), "mute")
        self.assertEqual(evaluate_pactl_anchor(None, False, 95), "none")

    def test_is_edifier_usb_sink_name(self) -> None:
        self.assertTrue(
            is_edifier_usb_sink_name(
                "alsa_output.usb-bestechnic_EDIFIER_M60-00.analog-stereo"
            )
        )
        self.assertTrue(
            is_edifier_usb_sink_name("alsa_output.usb-EDIFIER_M90-00.analog-stereo")
        )
        self.assertTrue(
            is_edifier_usb_sink_name("alsa_output.usb-2d99_a094-00.iec958-stereo")
        )
        self.assertFalse(
            is_edifier_usb_sink_name("bluez_output.6C_16_29_61_E6_63.1")
        )
        self.assertFalse(
            is_edifier_usb_sink_name("alsa_output.pci-0000_00_1f.3.analog-stereo")
        )
        self.assertFalse(
            is_edifier_usb_sink_name("alsa_output.usb-Sony_WH-1000XM6-00.analog-stereo")
        )


if __name__ == "__main__":
    unittest.main()
