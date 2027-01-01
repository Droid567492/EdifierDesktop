import { useEffect, useRef, useState } from 'react'
import { Keyboard, Lock, Minus, Plus, Usb, Volume2, VolumeX } from 'lucide-react'
import type { AppSettings, BleState, UsbState } from '../types'

interface VolumeCardProps {
  ble: BleState
  usb: UsbState
  settings: AppSettings
  onSetVolume: (level: number) => void
  onSetUsbVolume: (percent: number) => void
  onSetUsbMute: (muted: boolean) => void
  onLockBitPerfect: () => void
  onToggleHotkeys: (enabled: boolean, lockUsb100: boolean) => void
}

export function VolumeCard({
  ble,
  usb,
  settings,
  onSetVolume,
  onSetUsbVolume,
  onSetUsbMute,
  onLockBitPerfect,
  onToggleHotkeys,
}: VolumeCardProps) {
  const [draftVol, setDraftVol] = useState(ble.volume)
  const [draftUsbVol, setDraftUsbVol] = useState(usb.volume_percent ?? 100)
  const [prevNonZero, setPrevNonZero] = useState(8)
  const draggingVolRef = useRef(false)

  useEffect(() => {
    if (!draggingVolRef.current) {
      setDraftVol(ble.volume)
    }
    if (ble.volume > 0) setPrevNonZero(ble.volume)
  }, [ble.volume])

  useEffect(() => {
    if (usb.volume_percent !== null) setDraftUsbVol(usb.volume_percent)
  }, [usb.volume_percent])

  const disabled = !ble.connected
  // The MR3 has no USB input, so there is no USB-C audio endpoint to manage.
  const isMr3 = ble.model === 'mr3'

  return (
    <section className="card">
      <div className="card-header">
        <h2 className="card-title">
          <Volume2 size={15} style={{ color: 'var(--accent-amber)' }} />
          {isMr3 ? 'Hardware Gain' : 'Hardware Gain & USB-C Audio'}
        </h2>
        <span className="badge mono">0 – {ble.max_volume} STEPS</span>
      </div>

      <div className="vol-hero">
        <div className="vol-readout">
          <span className="vol-num mono">{draftVol}</span>
          <span className="vol-max mono">/ {ble.max_volume}</span>
        </div>
        <div style={{ display: 'flex', gap: 6 }}>
          <button
            className="btn btn-icon"
            disabled={disabled}
            onClick={() =>
              onSetVolume(draftVol === 0 ? Math.max(1, prevNonZero) : 0)
            }
            title={draftVol === 0 ? 'Unmute speaker' : 'Mute speaker (step 0)'}
          >
            {draftVol === 0 ? <VolumeX size={16} style={{ color: 'var(--accent-rose)' }} /> : <Volume2 size={16} />}
          </button>
          <button
            className="btn btn-icon"
            disabled={disabled || draftVol <= 0}
            onClick={() => onSetVolume(Math.max(0, draftVol - 1))}
            title="Volume -1"
          >
            <Minus size={16} />
          </button>
          <button
            className="btn btn-icon"
            disabled={disabled || draftVol >= ble.max_volume}
            onClick={() => onSetVolume(Math.min(ble.max_volume, draftVol + 1))}
            title="Volume +1"
          >
            <Plus size={16} />
          </button>
        </div>
      </div>

      <div className="vol-steps" aria-label="Hardware volume step meter">
        {Array.from(
          { length: ble.max_volume > 25 ? 25 : Math.max(1, ble.max_volume) },
          (_, idx) => {
            const totalBars = ble.max_volume > 25 ? 25 : Math.max(1, ble.max_volume)
            const step = Math.round(((idx + 1) / totalBars) * ble.max_volume)
            return (
              <div
                key={idx}
                className={`vol-step-bar ${draftVol >= step || (draftVol > 0 && idx === 0) ? 'active' : ''}`}
                onClick={() => {
                  if (!disabled) {
                    setDraftVol(step)
                    onSetVolume(step)
                  }
                }}
                title={`Set hardware volume to ${step}/${ble.max_volume}`}
              />
            )
          },
        )}
      </div>

      <input
        type="range"
        className="studio-slider"
        min={0}
        max={ble.max_volume}
        step={1}
        disabled={disabled}
        value={draftVol}
        onPointerDown={() => {
          draggingVolRef.current = true
        }}
        onPointerUp={() => {
          draggingVolRef.current = false
          onSetVolume(draftVol)
        }}
        onPointerCancel={() => {
          draggingVolRef.current = false
        }}
        onChange={(e) => setDraftVol(Number(e.target.value))}
        onMouseUp={() => {
          draggingVolRef.current = false
          onSetVolume(draftVol)
        }}
        onTouchEnd={() => {
          draggingVolRef.current = false
          onSetVolume(draftVol)
        }}
        onKeyUp={() => onSetVolume(draftVol)}
      />

      {/* USB-C bridge panel (on the MR3 it only holds the volume-key binding) */}
      <div className="usb-subpanel">
        {!isMr3 && (
          <>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 7, fontSize: 12.5, fontWeight: 600 }}>
                <Usb size={14} style={{ color: 'var(--accent-cyan)' }} />
                <span>OS USB-C Audio Endpoint</span>
                {usb.usb_vid_pid && (
                  <span className="badge mono">{usb.usb_vid_pid}</span>
                )}
              </div>
              {usb.connected ? (
                <span className="badge ok">{usb.is_default ? 'Default Output' : 'Active'}</span>
              ) : (
                <span className="badge">Not Detected</span>
              )}
            </div>

            {usb.connected ? (
              <>
                <div style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'center', gap: 10 }}>
                  <button
                    className="btn btn-icon"
                    onClick={() => onSetUsbMute(!(usb.muted ?? false))}
                    title="Toggle Windows USB Mute"
                  >
                    {usb.muted ? <VolumeX size={14} style={{ color: 'var(--accent-rose)' }} /> : <Volume2 size={14} style={{ color: 'var(--accent-cyan)' }} />}
                  </button>
                  <input
                    type="range"
                    className="studio-slider cyan"
                    style={{ flex: '1 1 130px', minWidth: 110 }}
                    min={0}
                    max={100}
                    value={draftUsbVol}
                    onChange={(e) => setDraftUsbVol(Number(e.target.value))}
                    onMouseUp={() => onSetUsbVolume(draftUsbVol)}
                    onTouchEnd={() => onSetUsbVolume(draftUsbVol)}
                  />
                  <span className="mono" style={{ width: 42, textAlign: 'right', fontSize: 12.5 }}>
                    {draftUsbVol}%
                  </span>
                  <button
                    className="btn btn-cyan"
                    onClick={onLockBitPerfect}
                    title="Set OS USB output to 100% and unmuted while controlling loudness on the speaker hardware amp"
                  >
                    <Lock size={13} />
                    100% Bit-Perfect
                  </button>
                </div>
              </>
            ) : (
              <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>
                Plug the speaker in via USB-C and switch input to USB-C to manage the OS
                USB mixer alongside BLE hardware volume.
              </div>
            )}
          </>
        )}

        <div
          style={{
            display: 'flex',
            flexWrap: 'wrap',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 8,
            paddingTop: isMr3 ? 0 : 6,
            borderTop: isMr3 ? 'none' : '1px solid var(--border-subtle)',
          }}
        >
          <label
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: 7,
              fontSize: 12,
              color: 'var(--text-secondary)',
              cursor: 'pointer',
            }}
          >
            <input
              type="checkbox"
              checked={settings.hotkey_sync_enabled}
              onChange={(e) =>
                onToggleHotkeys(e.target.checked, settings.lock_usb_volume_on_sync)
              }
            />
            <Keyboard size={13} />
            <span>Bind PC Volume Keys → Speaker Hardware Volume</span>
          </label>
          {settings.hotkey_sync_enabled && (
            <span
              className={`badge ${settings.hotkey_active ? 'ok' : ''}`}
              title={
                settings.hotkey_active && settings.hotkey_mode === 'usb_sink'
                  ? "Syncing via PipeWire/PulseAudio Edifier USB sink (95% anchor). For global keys on all inputs at 100% Bit-Perfect, add your user to the 'input' group and re-login."
                  : undefined
              }
            >
              {settings.hotkey_active
                ? settings.hotkey_mode === 'evdev'
                  ? 'Hotkeys Active (evdev)'
                  : settings.hotkey_mode === 'usb_sink'
                    ? 'Hotkeys Active (USB Audio)'
                    : 'Hotkeys Active'
                : settings.hotkey_error || 'Inactive'}
            </span>
          )}
        </div>
      </div>
    </section>
  )
}
