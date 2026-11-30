"""Unit tests for tray window focus/raise behavior vs spawning a new window."""

from __future__ import annotations

import subprocess
import sys
import webbrowser

from backend import app as app_mod


def test_open_app_window_focuses_existing_without_spawning(monkeypatch) -> None:
    monkeypatch.setattr(app_mod, "focus_existing_window", lambda: True)

    def fail_popen(*_args, **_kwargs):
        raise AssertionError("subprocess.Popen should not be called when window is already open")

    def fail_web(*_args, **_kwargs):
        raise AssertionError("webbrowser.open should not be called when window is already open")

    monkeypatch.setattr(subprocess, "Popen", fail_popen)
    monkeypatch.setattr(webbrowser, "open", fail_web)

    app_mod.open_app_window("http://127.0.0.1:18600")


def test_open_app_window_launches_when_not_open(monkeypatch, tmp_path) -> None:
    monkeypatch.setattr(app_mod, "focus_existing_window", lambda: False)
    monkeypatch.setattr(app_mod, "_find_app_browser", lambda: "/fake/browser")
    monkeypatch.setattr(app_mod, "_app_data_dir", lambda: tmp_path)
    monkeypatch.setattr(app_mod, "_apply_window_icon_later", lambda *_a, **_kw: None)

    launched: list[list[str]] = []

    def fake_popen(cmd, **_kwargs):
        launched.append(list(cmd))
        return object()

    monkeypatch.setattr(subprocess, "Popen", fake_popen)

    app_mod.open_app_window("http://127.0.0.1:18600")
    assert len(launched) == 1
    assert launched[0][0] == "/fake/browser"
    assert "--app=http://127.0.0.1:18600" in launched[0]


def test_focus_window_linux_wmctrl_and_xdotool(monkeypatch) -> None:
    monkeypatch.setattr(sys, "platform", "linux")

    # 1) wmctrl path: matches edifier-desktop WM_CLASS, ignores unrelated windows
    calls_wmctrl: list[list[str]] = []
    monkeypatch.setattr(
        app_mod.shutil,
        "which",
        lambda name: "/usr/bin/wmctrl" if name == "wmctrl" else None,
    )

    def fake_run_wmctrl(cmd, **_kwargs):
        calls_wmctrl.append(list(cmd))
        if cmd == ["/usr/bin/wmctrl", "-lx"]:
            return subprocess.CompletedProcess(
                cmd,
                0,
                stdout=(
                    "0x01200003  0 Thunar.Thunar         host EdifierDesktop - File Manager\n"
                    "0x04a00001  0 edifier-desktop.Chrome host Edifier M60 / M90 // Studio Control\n"
                ),
                stderr="",
            )
        return subprocess.CompletedProcess(cmd, 0, stdout="", stderr="")

    monkeypatch.setattr(app_mod.subprocess, "run", fake_run_wmctrl)
    assert app_mod.focus_existing_window() is True
    assert calls_wmctrl == [
        ["/usr/bin/wmctrl", "-lx"],
        ["/usr/bin/wmctrl", "-i", "-a", "0x04a00001"],
    ]

    # 2) xdotool fallback when wmctrl is unavailable
    calls_xdotool: list[list[str]] = []
    monkeypatch.setattr(
        app_mod.shutil,
        "which",
        lambda name: "/usr/bin/xdotool" if name == "xdotool" else None,
    )

    def fake_run_xdotool(cmd, **_kwargs):
        calls_xdotool.append(list(cmd))
        if cmd[:2] == ["/usr/bin/xdotool", "search"]:
            return subprocess.CompletedProcess(cmd, 0, stdout="98765432\n", stderr="")
        return subprocess.CompletedProcess(cmd, 0, stdout="", stderr="")

    monkeypatch.setattr(app_mod.subprocess, "run", fake_run_xdotool)
    assert app_mod.focus_existing_window() is True
    assert calls_xdotool == [
        ["/usr/bin/xdotool", "search", "--onlyvisible", "--name", app_mod.APP_WINDOW_TITLE],
        ["/usr/bin/xdotool", "windowactivate", "98765432"],
    ]


def test_window_title_matches_ignores_unrelated_edifier_windows() -> None:
    assert app_mod._window_title_matches("Edifier M60 / M90 // Studio Control") is True
    assert app_mod._window_title_matches("edifier m60 / m90 // studio control") is True
    assert app_mod._window_title_matches("EdifierDesktop - File Explorer") is False
