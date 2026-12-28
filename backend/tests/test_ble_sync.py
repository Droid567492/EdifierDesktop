"""Tests for unsolicited BLE notifications and background speaker state sync."""

import pytest

from backend.ble_client import M60Controller
from backend.protocol import InputSource, M90InputSource


@pytest.mark.asyncio
async def test_unsolicited_ble_notify_broadcasts_state() -> None:
    ctrl = M60Controller()
    ctrl.state.connected = True

    events: list[tuple[str, dict]] = []

    async def listener(event_type: str, payload: dict) -> None:
        events.append((event_type, payload))

    ctrl.add_listener(listener)

    # Simulate physical volume button press pushing BB EC 66 00 02 10 0B 2A (volume=11)
    ctrl._on_ble_notify(None, bytearray.fromhex("BB EC 66 00 02 10 0B 2A"))

    # Allow scheduled tasks to run
    import asyncio

    await asyncio.sleep(0)

    assert ctrl.state.volume == 11
    ble_events = [p for t, p in events if t == "ble_state"]
    assert ble_events
    assert ble_events[-1]["volume"] == 11


@pytest.mark.asyncio
async def test_sync_fast_state_detects_physical_speaker_changes() -> None:
    ctrl = M60Controller()
    await ctrl.set_demo_mode(True)

    events: list[tuple[str, dict]] = []

    async def listener(event_type: str, payload: dict) -> None:
        events.append((event_type, payload))

    ctrl.add_listener(listener)

    # Mutate simulator directly as if physical buttons on the speaker were pressed
    assert ctrl._sim is not None
    ctrl._sim.volume = 14
    ctrl._sim.input_source = InputSource.AUX

    changed = await ctrl.sync_fast_state()
    assert changed is True
    assert ctrl.state.volume == 14
    assert ctrl.state.input_source == "aux"

    ble_events = [p for t, p in events if t == "ble_state"]
    assert len(ble_events) == 1
    assert ble_events[0]["volume"] == 14
    assert ble_events[0]["input_source"] == "aux"

    # Second sync with no changes must not emit redundant ble_state
    events.clear()
    changed_again = await ctrl.sync_fast_state()
    assert changed_again is False
    assert [p for t, p in events if t == "ble_state"] == []


@pytest.mark.asyncio
async def test_m90_sync_fast_state_detects_physical_speaker_changes() -> None:
    ctrl = M60Controller()
    await ctrl.set_demo_mode(True, model="m90")

    assert ctrl._sim is not None
    ctrl._sim.volume = 32
    ctrl._sim.input_source = M90InputSource.OPTICAL

    changed = await ctrl.sync_fast_state()
    assert changed is True
    assert ctrl.state.model == "m90"
    assert ctrl.state.volume == 32
    assert ctrl.state.input_source == "optical"


@pytest.mark.asyncio
async def test_mr3_demo_state_reflects_the_mr3() -> None:
    ctrl = M60Controller()
    state = await ctrl.set_demo_mode(True, model="mr3")

    assert state["model"] == "mr3"
    assert state["device_name"] == "EDIFIER MR3"
    assert state["max_volume"] == 30
    assert state["eq_preset"] == "custom"
    assert [b["freq"] for b in state["custom_eq"]["bands"]] == [
        62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000,
    ]
    assert state["eq_calibration"]["low_cutoff_hz"] == 35
    assert state["eq_calibration"]["slope_db"] == 24
    assert state["capabilities"]["power_off"] is True
    assert state["capabilities"]["smart_light"] is False
    # Nothing M60/M90-only is polled on the MR3.
    assert state["ldac_mode"] == "disabled"
    assert state["paired_devices"] == []


@pytest.mark.asyncio
async def test_mr3_eq_mode_switch_echoes_the_calibration() -> None:
    ctrl = M60Controller()
    await ctrl.set_demo_mode(True, model="mr3")
    assert ctrl._sim is not None
    ctrl._sim.eq_calibration = bytes.fromhex("01 00 28 02 03 01")

    for mode in ("monitor", "music", "custom"):
        state = await ctrl.set_eq_preset(mode)
        assert state["eq_preset"] == mode
        assert ctrl._sim.eq_calibration == bytes.fromhex("01 00 28 02 03 01")
    assert state["eq_calibration"] == {
        "low_cutoff_hz": 40,
        "low_cutoff_min_hz": 20,
        "low_cutoff_max_hz": 100,
        "low_cutoff_step_hz": 5,
        "slope_db": 18,
        "acoustic_space_db": -3,
        "desktop_control": True,
    }


@pytest.mark.asyncio
async def test_mr3_calibration_write_changes_only_what_was_asked() -> None:
    ctrl = M60Controller()
    await ctrl.set_demo_mode(True, model="mr3")
    assert ctrl._sim is not None

    state = await ctrl.set_eq_calibration(low_cutoff_hz=60, desktop_control=True)
    assert ctrl._sim.eq_calibration == bytes.fromhex("01 00 3C 03 00 01")
    assert state["eq_calibration"]["low_cutoff_hz"] == 60
    assert state["eq_calibration"]["slope_db"] == 24
    assert state["eq_calibration"]["desktop_control"] is True
    assert state["eq_preset"] == "custom"  # the current EQ mode is re-sent, not changed

    await ctrl.set_eq_calibration(slope_db=12, acoustic_space_db=-2)
    assert ctrl._sim.eq_calibration == bytes.fromhex("01 00 3C 01 02 01")

    # Reset puts the low cutoff and slope back to the speaker's defaults; the rest is kept.
    state = await ctrl.set_eq_calibration(reset_low_cutoff=True)
    assert ctrl._sim.eq_calibration == bytes.fromhex("01 00 23 03 02 01")
    assert state["eq_calibration"]["low_cutoff_hz"] == 35
    assert state["eq_calibration"]["slope_db"] == 24
    assert state["eq_calibration"]["acoustic_space_db"] == -2


@pytest.mark.asyncio
async def test_mr3_calibration_rejects_bad_values_before_writing() -> None:
    ctrl = M60Controller()
    await ctrl.set_demo_mode(True, model="mr3")
    assert ctrl._sim is not None
    before = ctrl._sim.eq_calibration

    for bad in ({"low_cutoff_hz": 22}, {"slope_db": 7}, {"acoustic_space_db": 2}):
        with pytest.raises(ValueError):
            await ctrl.set_eq_calibration(**bad)
    assert ctrl._sim.eq_calibration == before

    await ctrl.set_demo_mode(True, model="m60")
    with pytest.raises(ValueError):
        await ctrl.set_eq_calibration(low_cutoff_hz=40)


@pytest.mark.asyncio
async def test_mr3_eq_mode_write_is_refused_while_calibration_is_unknown() -> None:
    ctrl = M60Controller()
    await ctrl.set_demo_mode(True, model="mr3")
    assert ctrl._sim is not None
    sent: list[bytes] = []

    async def deaf_speaker(frame: bytes, *args, **kwargs):  # never answers, like a timed-out query
        sent.append(frame)

    ctrl._send_frame = deaf_speaker  # type: ignore[method-assign]
    ctrl.state.eq_calibration = b""

    with pytest.raises(RuntimeError):
        await ctrl.set_eq_preset("monitor")
    # Only the 0xD5 query went out; the mode write that would zero the calibration did not.
    assert [f[2] for f in sent] == [0xD5]


@pytest.mark.asyncio
async def test_mr3_calibration_write_never_overrides_an_unknown_eq_mode() -> None:
    ctrl = M60Controller()
    await ctrl.set_demo_mode(True, model="mr3")
    assert ctrl._sim is not None
    ctrl._sim.eq_preset = 3  # a mode byte the speaker accepts but this app can't name
    before = ctrl._sim.eq_calibration

    with pytest.raises(RuntimeError):
        await ctrl.set_eq_calibration(slope_db=6)
    assert ctrl._sim.eq_preset == 3
    assert ctrl._sim.eq_calibration == before

    # Picking a mode explicitly is still fine, and keeps the calibration.
    state = await ctrl.set_eq_preset("music")
    assert state["eq_preset"] == "music"
    assert ctrl._sim.eq_calibration == before


@pytest.mark.asyncio
async def test_mr3_band_writes_keep_fixed_centres_and_skip_the_profile_name() -> None:
    ctrl = M60Controller()
    await ctrl.set_demo_mode(True, model="mr3")
    assert ctrl._sim is not None

    state = await ctrl.set_custom_eq_band(8, -3.0, freq=999)
    assert state["custom_eq"]["bands"][8]["freq"] == 16000
    assert state["custom_eq"]["bands"][8]["gain_db"] == -3.0
    assert ctrl._sim.custom_eq.bands[8].gain_code == 0

    await ctrl.apply_custom_eq_all(
        [{"index": i, "gain_db": 0.0, "freq": 1234} for i in range(9)], name="Flat"
    )
    assert [b.gain_db for b in ctrl._sim.custom_eq.bands] == [0.0] * 9
    assert [b.freq for b in ctrl._sim.custom_eq.bands][:3] == [62, 125, 250]


@pytest.mark.asyncio
async def test_mr3_input_switching_is_not_offered() -> None:
    ctrl = M60Controller()
    await ctrl.set_demo_mode(True, model="mr3")
    with pytest.raises(ValueError):
        await ctrl.set_input("usb")


@pytest.mark.asyncio
async def test_mr3_refuses_commands_for_features_it_does_not_have() -> None:
    ctrl = M60Controller()
    await ctrl.set_demo_mode(True, model="mr3")
    assert ctrl._sim is not None
    sent: list[bytes] = []
    real_send = ctrl._send_frame

    async def spy(frame: bytes, *args, **kwargs):
        sent.append(frame)
        return await real_send(frame, *args, **kwargs)

    ctrl._send_frame = spy  # type: ignore[method-assign]

    for call in (
        lambda: ctrl.set_smart_light("10s", "general"),
        lambda: ctrl.set_ldac("96khz"),
        lambda: ctrl.set_sub_out("high"),
        lambda: ctrl.set_multipoint(True),
        lambda: ctrl.set_power_save(True),
        lambda: ctrl.set_timed_off(30),
        lambda: ctrl.set_channel_master("left"),
        lambda: ctrl.set_power_on_volume("restore"),
        lambda: ctrl.refresh_paired_devices(),
        lambda: ctrl.connect_paired_device("AA:BB:CC:DD:EE:FF"),
        lambda: ctrl.disconnect_paired_device("AA:BB:CC:DD:EE:FF"),
        lambda: ctrl.forget_paired_device("AA:BB:CC:DD:EE:FF"),
        lambda: ctrl.rename_device("Desk speakers"),
    ):
        with pytest.raises(ValueError):
            await call()
    assert sent == []  # nothing reached the speaker


@pytest.mark.asyncio
async def test_mr3_supports_prompt_tone_bt_disconnect_and_power_off() -> None:
    ctrl = M60Controller()
    state = await ctrl.set_demo_mode(True, model="mr3")
    assert state["prompt_tone"] is True
    state = await ctrl.set_prompt_tone(False)
    assert state["prompt_tone"] is False

    state = await ctrl.disconnect_bt_audio()
    assert state["a2dp_state"] == "closed"

    state = await ctrl.power_off_device()
    assert "MR3" in state["notice"]
