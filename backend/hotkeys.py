"""Opt-in global media volume key hook -> Edifier M60 / M90 / MR3 BLE hardware volume.

Supports:
- Windows: Win32 ``RegisterHotKey`` (``VK_VOLUME_UP`` / ``DOWN`` / ``MUTE``).
- Linux (Tier 1): ``evdev`` reading ``/dev/input/event*`` (works on X11 and Wayland when the user
  has read permission, typically via the ``input`` group).
- Linux (Tier 2): zero-permission ``pactl subscribe`` fallback anchored at 95% on the Edifier
  USB-C PipeWire/PulseAudio sink when it is the default output sink.
"""

from __future__ import annotations

import asyncio
import ctypes
from ctypes import wintypes
import errno
import logging
import os
from pathlib import Path
import select
import struct
import subprocess
import sys
import threading
import time
from typing import Any, Callable, Coroutine

from .usb_audio import is_edifier_usb_sink_name, parse_linux_pactl_volume

logger = logging.getLogger(__name__)

WM_HOTKEY = 0x0312
WM_QUIT = 0x0012
MOD_NOREPEAT = 0x4000

VK_VOLUME_MUTE = 0xAD
VK_VOLUME_DOWN = 0xAE
VK_VOLUME_UP = 0xAF

HOTKEY_VOL_UP = 1
HOTKEY_VOL_DOWN = 2
HOTKEY_VOL_MUTE = 3

# Linux input event constants (<linux/input-event-codes.h>)
EV_KEY = 1
KEY_MUTE = 113
KEY_VOLUMEDOWN = 114
KEY_VOLUMEUP = 115

PACTL_ANCHOR_PCT = 95


def parse_sysfs_key_bitmap(text: str) -> list[int]:
    """Parse ``/sys/class/input/event*/device/capabilities/key`` into LSB-first words."""
    words: list[int] = []
    for tok in text.strip().split():
        try:
            words.append(int(tok, 16))
        except ValueError:
            return []
    words.reverse()
    return words


def sysfs_bitmap_has_key(
    words_lsb_first: list[int],
    keycode: int,
    word_bits: int | None = None,
) -> bool:
    """Return True if ``keycode`` is set in an LSB-first sysfs capability bitmap."""
    if keycode < 0:
        return False
    bits = word_bits if word_bits is not None else struct.calcsize("L") * 8
    if bits <= 0:
        return False
    idx = keycode // bits
    bit = keycode % bits
    if idx >= len(words_lsb_first):
        return False
    return bool((words_lsb_first[idx] >> bit) & 1)


def decode_linux_input_event(
    data: bytes,
    long_size: int | None = None,
) -> tuple[int, int, int] | None:
    """Decode a Linux ``struct input_event`` into ``(ev_type, code, value)``."""
    ls = long_size if long_size is not None else struct.calcsize("l")
    if ls == 8:
        fmt = "<qqHHi"
    elif ls == 4:
        fmt = "<iiHHi"
    else:
        return None
    size = struct.calcsize(fmt)
    if len(data) < size:
        return None
    _sec, _usec, ev_type, code, value = struct.unpack_from(fmt, data, 0)
    return ev_type, code, value


def evaluate_pactl_anchor(
    vol_pct: int | None,
    muted: bool | None,
    anchor_pct: int = PACTL_ANCHOR_PCT,
) -> str:
    """Compare a sink's current volume/mute against the anchor level."""
    if muted is True:
        return "mute"
    if vol_pct is None:
        return "none"
    if vol_pct > anchor_pct:
        return "up"
    if vol_pct < anchor_pct:
        return "down"
    return "none"


def _run_pactl(args: list[str], timeout: float = 2.0) -> str | None:
    try:
        res = subprocess.run(
            ["pactl", *args],
            capture_output=True,
            text=True,
            timeout=timeout,
            check=False,
        )
        if res.returncode != 0:
            return None
        return res.stdout
    except (OSError, subprocess.SubprocessError):
        return None


def _discover_linux_volume_key_devices() -> list[str]:
    """Return ``/dev/input/eventN`` paths advertising volume or mute keys."""
    root = Path("/sys/class/input")
    if not root.exists():
        return []
    found: list[str] = []
    word_bits = struct.calcsize("L") * 8
    try:
        for entry in sorted(root.iterdir()):
            name = entry.name
            if not name.startswith("event"):
                continue
            cap_file = entry / "device" / "capabilities" / "key"
            if not cap_file.exists():
                continue
            try:
                raw = cap_file.read_text(encoding="utf-8", errors="ignore")
            except OSError:
                continue
            words = parse_sysfs_key_bitmap(raw)
            if any(
                sysfs_bitmap_has_key(words, code, word_bits)
                for code in (KEY_VOLUMEUP, KEY_VOLUMEDOWN, KEY_MUTE)
            ):
                dev_path = f"/dev/input/{name}"
                if os.path.exists(dev_path):
                    found.append(dev_path)
    except OSError:
        return []
    return found


class WindowsVolumeHotkeyBridge:
    """Captures Volume Up/Down/Mute keys when enabled and drives Edifier BLE volume."""

    def __init__(
        self,
        loop: asyncio.AbstractEventLoop,
        on_step: Callable[[int], Coroutine[Any, Any, None]],
        on_toggle_mute: Callable[[], Coroutine[Any, Any, None]],
        is_connected: Callable[[], bool] | None = None,
    ) -> None:
        self._loop = loop
        self._on_step = on_step
        self._on_toggle_mute = on_toggle_mute
        self._is_connected = is_connected or (lambda: True)
        self._thread: threading.Thread | None = None
        self._thread_id: int | None = None
        self._running = False
        self._lock = threading.Lock()
        self._stop_event = threading.Event()
        self._suppress_until = 0.0
        self._pactl_proc: subprocess.Popen[str] | None = None
        self._anchored_sink: str | None = None
        self._anchor_pct = PACTL_ANCHOR_PCT
        self.mode: str | None = None
        self.last_error: str | None = None

    @property
    def active(self) -> bool:
        return self._running

    @property
    def uses_pactl_anchor(self) -> bool:
        return self._running and self.mode == "usb_sink"

    def suppress_for(self, seconds: float = 0.6) -> None:
        self._suppress_until = max(self._suppress_until, time.monotonic() + seconds)

    def _set_sink_anchor(self, sink: str) -> int:
        self.suppress_for(0.45)
        _run_pactl(["set-sink-mute", sink, "0"])
        _run_pactl(["set-sink-volume", sink, f"{PACTL_ANCHOR_PCT}%"])
        vol_out = _run_pactl(["get-sink-volume", sink]) or ""
        mute_out = _run_pactl(["get-sink-mute", sink]) or ""
        pct, _muted = parse_linux_pactl_volume(vol_out, mute_out)
        if pct is not None and 90 <= pct <= 98:
            return pct
        return PACTL_ANCHOR_PCT

    def sync_anchor(self) -> None:
        """Anchor the default Edifier USB sink to 95% when running in ``usb_sink`` mode."""
        if not self.uses_pactl_anchor or not self._is_connected():
            return
        default_sink = (_run_pactl(["get-default-sink"]) or "").strip()
        if not default_sink or not is_edifier_usb_sink_name(default_sink):
            self._anchored_sink = None
            return
        if self._anchored_sink == default_sink:
            return
        pct = self._set_sink_anchor(default_sink)
        self._anchored_sink = default_sink
        self._anchor_pct = pct

    def _restore_anchored_sink(self) -> None:
        sink = self._anchored_sink
        self._anchored_sink = None
        if not sink:
            return
        _run_pactl(["set-sink-volume", sink, "100%"])
        _run_pactl(["set-sink-mute", sink, "0"])

    def start(self) -> bool:
        with self._lock:
            if self._running:
                return True
            self.last_error = None
            self.mode = None
            self._stop_event.clear()

            if sys.platform == "win32":
                ready = threading.Event()
                self._thread = threading.Thread(
                    target=self._run_windows_loop,
                    args=(ready,),
                    daemon=True,
                    name="EdifierHotkeys",
                )
                self._thread.start()
                ready.wait(timeout=2.0)
                return self._running

            if sys.platform.startswith("linux"):
                return self._start_linux_locked()

            self.last_error = (
                "Global volume key binding is currently supported on Windows and Linux."
            )
            return False

    def _start_linux_locked(self) -> bool:
        # Tier 1: try opening readable /dev/input/event* devices with volume/mute keys.
        opened: dict[int, str] = {}
        for path in _discover_linux_volume_key_devices():
            try:
                fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK)
                opened[fd] = path
            except OSError:
                continue

        if opened:
            self.mode = "evdev"
            self._running = True
            self._thread = threading.Thread(
                target=self._run_linux_evdev_loop,
                args=(opened,),
                daemon=True,
                name="EdifierHotkeysEvdev",
            )
            self._thread.start()
            return True

        # Tier 2: zero-permission pactl subscribe anchor on the Edifier USB-C sink.
        if _run_pactl(["info"], timeout=2.0) is None:
            self.last_error = (
                "Cannot read /dev/input/event* (add user to 'input' group) "
                "and 'pactl' is unavailable."
            )
            self.mode = None
            self._running = False
            return False

        self.mode = "usb_sink"
        self._running = True
        self._thread = threading.Thread(
            target=self._run_linux_pactl_loop,
            daemon=True,
            name="EdifierHotkeysPactl",
        )
        self._thread.start()
        return True

    def stop(self) -> None:
        with self._lock:
            if not self._running and self._thread is None:
                return
            tid = self._thread_id
            proc = self._pactl_proc
            self._pactl_proc = None
            thread = self._thread
            self._thread = None
            self._thread_id = None
            prev_mode = self.mode
            self._running = False
            self._stop_event.set()

        if tid and sys.platform == "win32":
            try:
                ctypes.windll.user32.PostThreadMessageW(tid, WM_QUIT, 0, 0)
            except Exception:
                pass
        if proc is not None:
            try:
                proc.terminate()
                proc.wait(timeout=1.5)
            except Exception:
                try:
                    proc.kill()
                except Exception:
                    pass
        if thread and thread.is_alive():
            thread.join(timeout=1.5)
        if prev_mode == "usb_sink":
            self._restore_anchored_sink()
        self.mode = None

    def _run_linux_evdev_loop(self, opened: dict[int, str]) -> None:
        long_size = struct.calcsize("l")
        ev_size = struct.calcsize("<qqHHi" if long_size == 8 else "<iiHHi")
        next_rescan = time.monotonic() + 5.0
        try:
            while not self._stop_event.is_set():
                now = time.monotonic()
                if now >= next_rescan:
                    known = set(opened.values())
                    for path in _discover_linux_volume_key_devices():
                        if path in known:
                            continue
                        try:
                            fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK)
                            opened[fd] = path
                        except OSError:
                            continue
                    next_rescan = now + 5.0

                if not opened:
                    self._stop_event.wait(0.2)
                    continue

                try:
                    readable, _, _ = select.select(list(opened.keys()), [], [], 0.15)
                except (OSError, ValueError):
                    self._stop_event.wait(0.1)
                    continue

                for fd in readable:
                    while not self._stop_event.is_set():
                        try:
                            data = os.read(fd, ev_size * 16)
                        except OSError as exc:
                            if exc.errno in (errno.EAGAIN, errno.EWOULDBLOCK):
                                break
                            # Device unplugged or revoked.
                            try:
                                os.close(fd)
                            except OSError:
                                pass
                            opened.pop(fd, None)
                            break
                        if not data:
                            break
                        for offset in range(0, len(data) - (len(data) % ev_size), ev_size):
                            decoded = decode_linux_input_event(
                                data[offset : offset + ev_size], long_size
                            )
                            if decoded is None:
                                continue
                            ev_type, code, value = decoded
                            if ev_type != EV_KEY:
                                continue
                            if code == KEY_VOLUMEUP and value in (1, 2):
                                asyncio.run_coroutine_threadsafe(
                                    self._on_step(1), self._loop
                                )
                            elif code == KEY_VOLUMEDOWN and value in (1, 2):
                                asyncio.run_coroutine_threadsafe(
                                    self._on_step(-1), self._loop
                                )
                            elif code == KEY_MUTE and value == 1:
                                asyncio.run_coroutine_threadsafe(
                                    self._on_toggle_mute(), self._loop
                                )
        except Exception as exc:
            self.last_error = str(exc)
            logger.debug("Linux evdev hotkey loop error", exc_info=True)
        finally:
            for fd in list(opened.keys()):
                try:
                    os.close(fd)
                except OSError:
                    pass
            opened.clear()
            with self._lock:
                self._running = False
                if self.mode == "evdev":
                    self.mode = None

    def _run_linux_pactl_loop(self) -> None:
        try:
            proc = subprocess.Popen(
                ["pactl", "subscribe"],
                stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL,
                text=True,
                bufsize=1,
            )
            with self._lock:
                if self._stop_event.is_set():
                    proc.terminate()
                    return
                self._pactl_proc = proc

            self.sync_anchor()

            assert proc.stdout is not None
            for line in proc.stdout:
                if self._stop_event.is_set():
                    break
                low = line.lower()
                if "on sink" not in low and "on server" not in low:
                    continue
                if not self._is_connected():
                    continue
                if time.monotonic() < self._suppress_until:
                    continue

                default_sink = (_run_pactl(["get-default-sink"]) or "").strip()
                if not default_sink or not is_edifier_usb_sink_name(default_sink):
                    self._anchored_sink = None
                    continue

                if self._anchored_sink != default_sink:
                    pct = self._set_sink_anchor(default_sink)
                    self._anchored_sink = default_sink
                    self._anchor_pct = pct
                    continue

                vol_out = _run_pactl(["get-sink-volume", default_sink]) or ""
                mute_out = _run_pactl(["get-sink-mute", default_sink]) or ""
                pct, muted = parse_linux_pactl_volume(vol_out, mute_out)
                action = evaluate_pactl_anchor(pct, muted, self._anchor_pct)
                if action == "none":
                    continue

                if action == "up":
                    asyncio.run_coroutine_threadsafe(self._on_step(1), self._loop)
                elif action == "down":
                    asyncio.run_coroutine_threadsafe(self._on_step(-1), self._loop)
                elif action == "mute":
                    asyncio.run_coroutine_threadsafe(
                        self._on_toggle_mute(), self._loop
                    )

                self._anchor_pct = self._set_sink_anchor(default_sink)
        except Exception as exc:
            if not self._stop_event.is_set():
                self.last_error = str(exc)
                logger.debug("Linux pactl hotkey loop error", exc_info=True)
        finally:
            with self._lock:
                self._pactl_proc = None
                if not self._stop_event.is_set():
                    self._running = False
                    if self.mode == "usb_sink":
                        self.mode = None

    def _run_windows_loop(self, ready: threading.Event) -> None:
        user32 = ctypes.windll.user32
        kernel32 = ctypes.windll.kernel32
        self._thread_id = kernel32.GetCurrentThreadId()

        registered_ids: list[int] = []
        try:
            for hk_id, vk in (
                (HOTKEY_VOL_UP, VK_VOLUME_UP),
                (HOTKEY_VOL_DOWN, VK_VOLUME_DOWN),
                (HOTKEY_VOL_MUTE, VK_VOLUME_MUTE),
            ):
                if user32.RegisterHotKey(None, hk_id, MOD_NOREPEAT, vk):
                    registered_ids.append(hk_id)
                else:
                    logger.warning("RegisterHotKey failed for vk=0x%02X", vk)

            if not registered_ids:
                self.last_error = (
                    "Could not register Windows volume hotkeys (another app may hold them)."
                )
                self._running = False
                ready.set()
                return

            self.mode = "windows"
            self._running = True
            ready.set()

            msg = wintypes.MSG()
            while user32.GetMessageW(ctypes.byref(msg), None, 0, 0) > 0:
                if msg.message == WM_HOTKEY:
                    hk_id = msg.wParam
                    if hk_id == HOTKEY_VOL_UP:
                        asyncio.run_coroutine_threadsafe(self._on_step(1), self._loop)
                    elif hk_id == HOTKEY_VOL_DOWN:
                        asyncio.run_coroutine_threadsafe(self._on_step(-1), self._loop)
                    elif hk_id == HOTKEY_VOL_MUTE:
                        asyncio.run_coroutine_threadsafe(
                            self._on_toggle_mute(), self._loop
                        )
        except Exception as exc:
            self.last_error = str(exc)
            logger.debug("Hotkey loop error", exc_info=True)
        finally:
            for hk_id in registered_ids:
                try:
                    user32.UnregisterHotKey(None, hk_id)
                except Exception:
                    pass
            self._running = False
            self.mode = None
            ready.set()
