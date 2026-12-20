import { useEffect, useRef, useState } from 'react'
import { AudioWaveform, RotateCcw } from 'lucide-react'
import type { BleState } from '../types'

export interface CalibrationChange {
  low_cutoff_hz?: number
  slope_db?: number
  acoustic_space_db?: number
  desktop_control?: boolean
  reset_low_cutoff?: boolean
}

interface CalibrationCardProps {
  ble: BleState
  onChange: (change: CalibrationChange) => void
}

const SLOPES_DB = [6, 12, 18, 24]
const ACOUSTIC_SPACES_DB = [0, -1, -2, -3, -4]

// Wording follows the "Acoustic Tuning" screen of the official ConneX app.
export function CalibrationCard({ ble, onChange }: CalibrationCardProps) {
  const cal = ble.eq_calibration
  const disabled = !ble.connected || !cal
  const [draftCutoff, setDraftCutoff] = useState(cal?.low_cutoff_hz ?? 20)
  const [confirmReset, setConfirmReset] = useState(false)
  const draggingRef = useRef(false)

  // Follow the speaker's own value unless the slider is being dragged.
  useEffect(() => {
    if (cal && !draggingRef.current) setDraftCutoff(cal.low_cutoff_hz)
  }, [cal])

  const commitCutoff = () => {
    if (cal && draftCutoff !== cal.low_cutoff_hz) {
      onChange({ low_cutoff_hz: draftCutoff })
    }
  }

  return (
    <section className="card" style={{ gridColumn: '1 / -1' }}>
      <div className="card-header">
        <h2 className="card-title">
          <AudioWaveform size={15} style={{ color: 'var(--accent-amber)' }} />
          Acoustic Tuning
        </h2>
        <span className="badge">Room compensation</span>
      </div>

      <div className="setting-row">
        <div style={{ flex: '1 1 160px' }}>
          <div style={{ fontWeight: 600, fontSize: 13 }}>Low Cutoff</div>
          <div style={{ fontSize: 11.5, color: 'var(--text-secondary)' }}>
            Attenuate frequencies lower than the specified frequency at a selected slope.
          </div>
        </div>
        <div
          style={{ display: 'flex', alignItems: 'center', gap: 8, flex: '1 1 200px', minWidth: 0 }}
        >
          <input
            type="range"
            className="studio-slider"
            aria-label="Low cutoff frequency"
            min={cal?.low_cutoff_min_hz ?? 20}
            max={cal?.low_cutoff_max_hz ?? 100}
            step={cal?.low_cutoff_step_hz ?? 5}
            value={draftCutoff}
            disabled={disabled}
            onPointerDown={() => {
              draggingRef.current = true
            }}
            onPointerUp={() => {
              draggingRef.current = false
              commitCutoff()
            }}
            onPointerCancel={() => {
              draggingRef.current = false
            }}
            onKeyUp={commitCutoff}
            onChange={(e) => setDraftCutoff(Number(e.target.value))}
          />
          <span
            className="mono"
            style={{ width: 56, textAlign: 'right', fontSize: 12.5, whiteSpace: 'nowrap' }}
          >
            {cal ? `${draftCutoff} Hz` : '—'}
          </span>
          <button
            className="btn btn-icon"
            disabled={disabled || confirmReset}
            onClick={() => setConfirmReset(true)}
            title="Reset Low Cutoff to the speaker's defaults"
            aria-label="Reset Low Cutoff"
          >
            <RotateCcw size={14} />
          </button>
        </div>
        {confirmReset && (
          <div
            style={{
              flex: '1 1 100%',
              display: 'flex',
              flexWrap: 'wrap',
              justifyContent: 'flex-end',
              alignItems: 'center',
              gap: 8,
            }}
          >
            <span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>
              Reset Low Cutoff to the speaker&apos;s defaults?
            </span>
            <button
              className="btn btn-danger"
              disabled={disabled}
              onClick={() => {
                setConfirmReset(false)
                onChange({ reset_low_cutoff: true })
              }}
            >
              Reset
            </button>
            <button className="btn" onClick={() => setConfirmReset(false)}>
              Cancel
            </button>
          </div>
        )}
      </div>

      <div className="setting-row">
        <div>
          <div style={{ fontWeight: 600, fontSize: 13 }}>Slope</div>
          <div style={{ fontSize: 11.5, color: 'var(--text-secondary)' }}>
            How steeply the low cutoff rolls off (dB per octave)
          </div>
        </div>
        <div className="seg-group">
          {SLOPES_DB.map((db) => (
            <button
              key={db}
              className={`seg-btn ${cal?.slope_db === db ? 'active' : ''}`}
              disabled={disabled}
              onClick={() => onChange({ slope_db: db })}
            >
              {db} dB
            </button>
          ))}
        </div>
      </div>

      <div className="setting-row">
        <div style={{ flex: '1 1 160px' }}>
          <div style={{ fontWeight: 600, fontSize: 13 }}>Acoustic Space</div>
          <div style={{ fontSize: 11.5, color: 'var(--text-secondary)' }}>
            Compensates the bass boost from speaker placement: 0 dB in the middle of the room,
            -4 dB in a corner. The closer to a wall or corner, the lower the value.
          </div>
        </div>
        <div className="seg-group">
          {ACOUSTIC_SPACES_DB.map((db) => (
            <button
              key={db}
              className={`seg-btn ${cal?.acoustic_space_db === db ? 'active' : ''}`}
              disabled={disabled}
              onClick={() => onChange({ acoustic_space_db: db })}
            >
              {db} dB
            </button>
          ))}
        </div>
      </div>

      <div className="setting-row">
        <div style={{ flex: '1 1 160px' }}>
          <div style={{ fontWeight: 600, fontSize: 13 }}>Desktop Control</div>
          <div style={{ fontSize: 11.5, color: 'var(--text-secondary)' }}>
            When the speaker sits on a desk or has an object in front of it, some frequencies can
            sound louder. Turn this on to mitigate that.
          </div>
        </div>
        <div className="seg-group">
          <button
            className={`seg-btn ${cal?.desktop_control ? 'active' : ''}`}
            disabled={disabled}
            onClick={() => onChange({ desktop_control: true })}
          >
            On
          </button>
          <button
            className={`seg-btn ${cal && !cal.desktop_control ? 'active' : ''}`}
            disabled={disabled}
            onClick={() => onChange({ desktop_control: false })}
          >
            Off
          </button>
        </div>
      </div>

      <div style={{ fontSize: 11.5, color: 'var(--text-muted)' }}>
        These settings live with the speaker&apos;s EQ mode, so each change re-sends the current
        mode together with them. The ConneX app notes that Acoustic Tuning is disabled while
        headphones are connected.
      </div>
    </section>
  )
}
