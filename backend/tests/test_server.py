"""Integration tests for FastAPI endpoints, Demo Mode, and WebSocket updates."""

from pathlib import Path

from fastapi.testclient import TestClient
import pytest

from backend.presets_store import PresetsStore
from backend.server import create_app


def _make_client(tmp_path: Path) -> TestClient:
    store = PresetsStore(path=tmp_path / "config.json")
    app = create_app(
        store=store,
        enable_hotkeys=False,
        enable_auto_update_check=False,
    )
    return TestClient(app)


def test_demo_mode_full_control_flow(tmp_path: Path) -> None:
    with _make_client(tmp_path) as client:
        # Initial state
        r = client.get("/api/state")
        assert r.status_code == 200
        snap = r.json()
        assert snap["ble_state"]["connected"] is False
        assert len(snap["saved_eq_presets"]) >= 4

        # Enable Demo Mode
        r = client.post("/api/demo", json={"enabled": True})
        assert r.status_code == 200
        ble = r.json()["ble_state"]
        assert ble["connected"] is True
        assert ble["demo_mode"] is True
        assert ble["firmware"] == "2.4.1"
        assert ble["device_name"] == "EDIFIER M60"

        # Volume control (0..16)
        r = client.post("/api/volume", json={"level": 13})
        assert r.status_code == 200
        assert r.json()["ble_state"]["volume"] == 13

        # Invalid volume rejected by Pydantic
        r = client.post("/api/volume", json={"level": 17})
        assert r.status_code == 422

        # Input source switching
        r = client.post("/api/input", json={"source": "bluetooth"})
        assert r.status_code == 200
        assert r.json()["ble_state"]["input_source"] == "bluetooth"
        assert r.json()["ble_state"]["a2dp_state"] == "streaming"

        # Playback (fire-and-forget AVRCP)
        r = client.post("/api/playback", json={"action": "next"})
        assert r.status_code == 200

        # EQ preset & Custom 6-band EQ
        r = client.post("/api/eq/preset", json={"preset": "game"})
        assert r.status_code == 200
        assert r.json()["ble_state"]["eq_preset"] == "game"

        # Updating a band auto-switches to customized
        r = client.post(
            "/api/eq/custom/band", json={"index": 0, "gain_db": 2.5}
        )
        assert r.status_code == 200
        ble = r.json()["ble_state"]
        assert ble["eq_preset"] == "customized"
        assert ble["custom_eq"]["bands"][0]["gain_db"] == 2.5

        # Smart light & prompt tone
        r = client.post(
            "/api/smart-light", json={"timer": "20s", "sensitivity": "low"}
        )
        assert r.status_code == 200
        assert r.json()["ble_state"]["smart_light_timer"] == "20s"
        assert r.json()["ble_state"]["smart_light_sensitivity"] == "low"

        r = client.post("/api/prompt-tone", json={"enabled": False})
        assert r.status_code == 200
        assert r.json()["ble_state"]["prompt_tone"] is False

        # LDAC
        r = client.post("/api/ldac", json={"mode": "48khz"})
        assert r.status_code == 200
        assert r.json()["ble_state"]["ldac_mode"] == "48khz"

        # Rename validation + execution
        r = client.post("/api/device/name", json={"name": "Desk M60"})
        assert r.status_code == 200
        assert r.json()["ble_state"]["device_name"] == "Desk M60"

        r = client.post("/api/device/name", json={"name": "A" * 36})
        assert r.status_code == 422

        # Save & delete local EQ profile
        r = client.post(
            "/api/eq/saved",
            json={
                "name": "My Curve",
                "gains_db": [1.0, 0.5, 0.0, 0.5, 1.0, 0.5],
                "freqs": [62, 250, 1000, 4000, 8000, 16000],
            },
        )
        assert r.status_code == 200
        pid = r.json()["preset"]["id"]

        r = client.delete(f"/api/eq/saved/{pid}")
        assert r.status_code == 200

        # USB status endpoint responds cleanly even without hardware attached
        r = client.get("/api/usb/status")
        assert r.status_code == 200
        assert "usb_vid_pid" in r.json()["usb_state"]

        # Raw frame sender
        r = client.post(
            "/api/raw",
            json={"hex": "AA EC 66 00 00", "expect_reply": True, "auto_checksum": True},
        )
        assert r.status_code == 200
        assert r.json()["sent_hex"] == "AA EC 66 00 00 FC"
        assert r.json()["reply_hex"].startswith("BB EC 66 00 02 10 0D")


def test_websocket_snapshot_and_broadcast(tmp_path: Path) -> None:
    with _make_client(tmp_path) as client:
        with client.websocket_connect("/ws") as ws:
            msg = ws.receive_json()
            assert msg["type"] == "snapshot"
            assert "ble_state" in msg["data"]

            client.post("/api/demo", json={"enabled": True})
            seen_connected = False
            for _ in range(30):
                evt = ws.receive_json()
                if evt["type"] == "ble_state" and evt["data"].get("connected"):
                    seen_connected = True
                    break
            assert seen_connected


def test_app_icons_and_manifest_served(tmp_path: Path) -> None:
    with _make_client(tmp_path) as client:
        ico = client.get("/favicon.ico")
        assert ico.status_code == 200
        assert ico.headers["content-type"].startswith("image/x-icon")
        assert ico.content[:4] == b"\x00\x00\x01\x00"

        png = client.get("/icon.png")
        assert png.status_code == 200
        assert png.headers["content-type"].startswith("image/png")
        assert png.content[:4] == b"\x89PNG"

        manifest = client.get("/manifest.webmanifest")
        assert manifest.status_code == 200
        data = manifest.json()
        assert data["icons"][0]["src"] == "/icon.png"


def test_autostart_setting_endpoint(tmp_path: Path, monkeypatch) -> None:
    import backend.server as srv

    state = {"enabled": False}

    def fake_is_enabled() -> bool:
        return state["enabled"]

    def fake_set_autostart(enabled: bool) -> dict:
        state["enabled"] = bool(enabled)
        return {"enabled": state["enabled"], "command": "mock", "error": None}

    monkeypatch.setattr(srv, "is_autostart_enabled", fake_is_enabled)
    monkeypatch.setattr(srv, "set_autostart", fake_set_autostart)

    with _make_client(tmp_path) as client:
        snap = client.get("/api/state").json()
        assert snap["settings"]["autostart_enabled"] is False

        r = client.post("/api/settings/autostart", json={"enabled": True})
        assert r.status_code == 200
        assert r.json()["settings"]["autostart_enabled"] is True

        r = client.post("/api/settings/autostart", json={"enabled": False})
        assert r.status_code == 200
        assert r.json()["settings"]["autostart_enabled"] is False


def test_updates_toggle_and_alert_dismiss_endpoints(tmp_path: Path) -> None:
    with _make_client(tmp_path) as client:
        snap = client.get("/api/state").json()
        assert snap["settings"]["auto_check_updates"] is True
        assert snap["settings"]["dismissed_alerts"] == []

        r = client.post("/api/settings/updates", json={"auto_check_updates": False})
        assert r.status_code == 200
        assert r.json()["settings"]["auto_check_updates"] is False

        r = client.post(
            "/api/settings/alerts/dismiss", json={"alert_id": "welcome_connect"}
        )
        assert r.status_code == 200
        assert "welcome_connect" in r.json()["settings"]["dismissed_alerts"]

        r = client.post("/api/settings/alerts/reset")
        assert r.status_code == 200
        assert r.json()["settings"]["dismissed_alerts"] == []


def test_m90_demo_mode_full_control_flow(tmp_path: Path) -> None:
    with _make_client(tmp_path) as client:
        r = client.post("/api/demo", json={"enabled": True, "model": "m90"})
        assert r.status_code == 200
        ble = r.json()["ble_state"]
        assert ble["connected"] is True
        assert ble["demo_mode"] is True
        assert ble["model"] == "m90"
        assert ble["max_volume"] == 50
        assert ble["device_name"] == "EDIFIER M90"
        assert len(ble["custom_eq"]["bands"]) == 9

        # M90 Volume (0..50)
        r = client.post("/api/volume", json={"level": 38})
        assert r.status_code == 200
        assert r.json()["ble_state"]["volume"] == 38

        r = client.post("/api/volume", json={"level": 51})
        assert r.status_code == 422

        # M90 5 Inputs
        for src in ("hdmi", "optical", "bluetooth"):
            r = client.post("/api/input", json={"source": src})
            assert r.status_code == 200
            assert r.json()["ble_state"]["input_source"] == src

        # M90 EQ Presets & 9-band Custom EQ
        r = client.post("/api/eq/preset", json={"preset": "dynamic"})
        assert r.status_code == 200
        assert r.json()["ble_state"]["eq_preset"] == "dynamic"

        r = client.post("/api/eq/custom/band", json={"index": 8, "gain_db": 2.0})
        assert r.status_code == 200
        ble = r.json()["ble_state"]
        assert ble["eq_preset"] == "custom"
        assert ble["custom_eq"]["bands"][8]["gain_db"] == 2.0

        # M90 hardware features: Sub Out, Multipoint, Power Save, Timed Off
        r = client.post("/api/sub-out", json={"level": "high"})
        assert r.status_code == 200
        assert r.json()["ble_state"]["sub_out_level"] == "high"

        r = client.post("/api/multipoint", json={"enabled": True})
        assert r.status_code == 200
        assert r.json()["ble_state"]["multipoint"] is True

        r = client.post("/api/power-save", json={"enabled": False})
        assert r.status_code == 200
        assert r.json()["ble_state"]["power_save"] is False

        r = client.post("/api/timed-off", json={"minutes": 30})
        assert r.status_code == 200
        assert r.json()["ble_state"]["timed_off_minutes"] == 30

        r = client.post("/api/timed-off", json={"minutes": 0})
        assert r.status_code == 200
        assert r.json()["ble_state"]["timed_off_minutes"] == 0

        # Save 9-band M90 local EQ profile
        r = client.post(
            "/api/eq/saved",
            json={
                "name": "M90 Curve",
                "model": "m90",
                "gains_db": [1.0, 0.5, 0.0, 0.0, 0.0, 0.5, 1.0, 0.5, 0.0],
                "freqs": [62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000],
            },
        )
        assert r.status_code == 200
        assert len(r.json()["preset"]["freqs"]) == 9

        # Remote shutdown
        r = client.post("/api/device/power-off")
        assert r.status_code == 200
        assert "0xCE" in (r.json()["ble_state"]["notice"] or "")


def test_mr3_demo_mode_control_flow(tmp_path: Path) -> None:
    with _make_client(tmp_path) as client:
        r = client.post("/api/demo", json={"enabled": True, "model": "mr3"})
        assert r.status_code == 200
        ble = r.json()["ble_state"]
        assert ble["model"] == "mr3"
        assert ble["device_name"] == "EDIFIER MR3"
        assert ble["max_volume"] == 30
        assert ble["input_source"] == "bluetooth"
        assert len(ble["custom_eq"]["bands"]) == 9
        calibration = ble["eq_calibration"]

        # Volume (0..30)
        r = client.post("/api/volume", json={"level": 30})
        assert r.status_code == 200
        assert r.json()["ble_state"]["volume"] == 30
        assert client.post("/api/volume", json={"level": 31}).status_code == 422

        # Only Bluetooth is verified, so input switching is refused.
        assert client.post("/api/input", json={"source": "usb"}).status_code == 400

        # Music / Monitor / Custom; switching modes must not disturb the calibration.
        for mode in ("music", "monitor", "custom"):
            r = client.post("/api/eq/preset", json={"preset": mode})
            assert r.status_code == 200
            assert r.json()["ble_state"]["eq_preset"] == mode
            assert r.json()["ble_state"]["eq_calibration"] == calibration
        assert client.post("/api/eq/preset", json={"preset": "classic"}).status_code == 400

        # 9-band custom EQ
        r = client.post("/api/eq/custom/band", json={"index": 8, "gain_db": 2.5})
        assert r.status_code == 200
        assert r.json()["ble_state"]["custom_eq"]["bands"][8]["gain_db"] == 2.5

        # Acoustic tuning: only the fields sent change
        r = client.post(
            "/api/eq/calibration",
            json={"low_cutoff_hz": 50, "slope_db": 12, "acoustic_space_db": -2},
        )
        assert r.status_code == 200
        cal = r.json()["ble_state"]["eq_calibration"]
        assert (cal["low_cutoff_hz"], cal["slope_db"], cal["acoustic_space_db"]) == (50, 12, -2)
        assert cal["desktop_control"] is False

        r = client.post("/api/eq/calibration", json={"desktop_control": True})
        assert r.status_code == 200
        cal = r.json()["ble_state"]["eq_calibration"]
        assert cal["desktop_control"] is True
        assert cal["low_cutoff_hz"] == 50

        assert client.post("/api/eq/calibration", json={"low_cutoff_hz": 15}).status_code == 422
        assert client.post("/api/eq/calibration", json={"low_cutoff_hz": 52}).status_code == 400
        assert client.post("/api/eq/calibration", json={"slope_db": 7}).status_code == 400

        # Save a 9-band profile
        r = client.post(
            "/api/eq/saved",
            json={
                "name": "MR3 Curve",
                "model": "mr3",
                "gains_db": [1.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 0.5],
                "freqs": [62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000],
            },
        )
        assert r.status_code == 200
        assert len(r.json()["preset"]["freqs"]) == 9
        assert len(r.json()["preset"]["gains_db"]) == 9

        # Features the MR3 lacks are refused rather than sent to the speaker.
        assert client.post("/api/ldac", json={"mode": "96khz"}).status_code == 400
        assert client.post("/api/smart-light", json={"timer": "10s", "sensitivity": "general"}).status_code == 400
        assert client.post("/api/device/name", json={"name": "Desk"}).status_code == 400

        # What it does have: prompt tone and Bluetooth audio disconnect
        r = client.post("/api/prompt-tone", json={"enabled": False})
        assert r.status_code == 200
        assert r.json()["ble_state"]["prompt_tone"] is False
        assert client.post("/api/device/disconnect-bt").status_code == 200

        # The M60 has no acoustic tuning.
        client.post("/api/demo", json={"enabled": True, "model": "m60"})
        assert client.post("/api/eq/calibration", json={"low_cutoff_hz": 40}).status_code == 400


def test_security_rejects_foreign_origin_and_non_loopback_host(tmp_path: Path) -> None:
    with _make_client(tmp_path) as client:
        # Loopback host & origin succeed
        ok = client.get(
            "/api/state",
            headers={"Host": "127.0.0.1:18600", "Origin": "http://127.0.0.1:18600"},
        )
        assert ok.status_code == 200

        ok_v6 = client.get("/api/state", headers={"Host": "[::1]:18600"})
        assert ok_v6.status_code == 200

        # Foreign Host header rejected (DNS rebinding guard)
        bad_host = client.get("/api/state", headers={"Host": "evil.example:18600"})
        assert bad_host.status_code == 403

        # Foreign Origin header & null Origin rejected (CSRF guard)
        bad_origin = client.post(
            "/api/demo",
            json={"enabled": True},
            headers={"Origin": "https://evil.example"},
        )
        assert bad_origin.status_code == 403

        null_origin = client.post(
            "/api/demo",
            json={"enabled": True},
            headers={"Origin": "null"},
        )
        assert null_origin.status_code == 403

        cross_site = client.post(
            "/api/demo",
            json={"enabled": True},
            headers={"Sec-Fetch-Site": "cross-site"},
        )
        assert cross_site.status_code == 403

        # Cross-origin WebSocket rejected before accept
        with pytest.raises(Exception):
            with client.websocket_connect("/ws", headers={"Origin": "https://evil.example"}):
                pass
