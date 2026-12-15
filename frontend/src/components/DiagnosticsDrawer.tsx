import { useState } from 'react'
import { Check, Copy, Loader2, Send, Terminal, X } from 'lucide-react'
import { api } from '../api'
import { copyTextToClipboard, formatBleScanDiagnosticsMarkdown } from '../diagnosticsReport'
import type { BleState, FrameLogEntry, ScannedDevice, UsbState } from '../types'

interface DiagnosticsDrawerProps {
  open: boolean
  ble: BleState
  usb: UsbState
  logs: FrameLogEntry[]
  appVersion?: string | null
  platform?: string | null
  lastScannedDevices?: ScannedDevice[]
  onScanComplete?: (devices: ScannedDevice[]) => void
  onClose: () => void
}

export function DiagnosticsDrawer({
  open,
  ble,
  usb,
  logs,
  appVersion,
  platform,
  lastScannedDevices = [],
  onScanComplete,
  onClose,
}: DiagnosticsDrawerProps) {
  const [rawHex, setRawHex] = useState('AA EC 66 00 00')
  const [autoCs, setAutoCs] = useState(true)
  const [expectReply, setExpectReply] = useState(true)
  const [rawResult, setRawResult] = useState<string | null>(null)
  const [copyingScan, setCopyingScan] = useState(false)
  const [copiedDiag, setCopiedDiag] = useState(false)
  const [diagCopyError, setDiagCopyError] = useState<string | null>(null)

  if (!open) return null

  const handleCopyScanDiagnostics = async () => {
    setCopyingScan(true)
    setDiagCopyError(null)
    try {
      let devices = lastScannedDevices
      if (devices.length === 0) {
        const res = await api.scanBle(5, true)
        devices = res.devices
        onScanComplete?.(devices)
      }
      const md = formatBleScanDiagnosticsMarkdown({
        devices,
        appVersion,
        platform,
        ble,
        usb,
      })
      const ok = await copyTextToClipboard(md)
      if (ok) {
        setCopiedDiag(true)
        window.setTimeout(() => setCopiedDiag(false), 2500)
      } else {
        setDiagCopyError('Failed to copy BLE scan diagnostics to clipboard.')
      }
    } catch (err) {
      setDiagCopyError(
        err instanceof Error ? err.message : 'Failed to scan & copy BLE diagnostics.',
      )
    } finally {
      setCopyingScan(false)
    }
  }

  const handleSendRaw = async (e: React.FormEvent) => {
    e.preventDefault()
    setRawResult(null)
    try {
      const res = await api.sendRawHex(rawHex, expectReply, autoCs)
      setRawResult(
        `Sent: ${res.sent_hex}${res.reply_hex ? `  →  Reply: ${res.reply_hex}` : ' (no reply)'}`,
      )
    } catch (err) {
      setRawResult(`Error: ${err instanceof Error ? err.message : String(err)}`)
    }
  }

  return (
    <section className="card">
      <div className="card-header">
        <h2 className="card-title">
          <Terminal size={15} style={{ color: 'var(--accent-cyan)' }} />
          Hardware Telemetry &amp; BLE Frame Inspector
        </h2>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <button
            className="btn"
            type="button"
            onClick={() => void handleCopyScanDiagnostics()}
            disabled={copyingScan}
            title="Copy scanned BLE UUIDs and manufacturer data as Markdown for a GitHub Device Support Request"
          >
            {copyingScan ? (
              <Loader2 size={14} className="spin" />
            ) : copiedDiag ? (
              <Check size={14} style={{ color: 'var(--accent-emerald)' }} />
            ) : (
              <Copy size={14} />
            )}
            {copyingScan
              ? 'Scanning…'
              : copiedDiag
                ? 'Copied!'
                : 'Copy BLE Scan Diagnostics for GitHub'}
          </button>
          <button className="btn btn-icon" onClick={onClose}>
            <X size={15} />
          </button>
        </div>
      </div>

      {diagCopyError && (
        <div style={{ fontSize: 12, color: 'var(--accent-rose)' }}>{diagCopyError}</div>
      )}

      <div
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(auto-fit, minmax(220px, 1fr))',
          gap: 10,
          fontSize: 12,
        }}
      >
        <div className="usb-subpanel">
          <div style={{ color: 'var(--text-muted)' }}>BLE Address / Classic MAC</div>
          <div className="mono">{ble.address || '—'}</div>
          <div className="mono" style={{ color: 'var(--text-secondary)' }}>
            Classic: {ble.classic_mac || '—'}
          </div>
        </div>
        <div className="usb-subpanel">
          <div style={{ color: 'var(--text-muted)' }}>Capabilities (0xD8)</div>
          <div className="mono" style={{ wordBreak: 'break-all', fontSize: 11 }}>
            {ble.capabilities?.raw_hex || '—'}
          </div>
        </div>
        <div className="usb-subpanel">
          <div style={{ color: 'var(--text-muted)' }}>USB-C Hardware (VID:PID)</div>
          <div className="mono">{usb.usb_vid_pid || 'Not detected'}</div>
          <div style={{ color: 'var(--text-secondary)', fontSize: 11 }}>
            {usb.device_name || usb.usb_pnp_name || 'No WASAPI endpoint'}
          </div>
        </div>
      </div>

      <div className="log-box">
        {logs.length === 0 ? (
          <div style={{ color: 'var(--text-muted)' }}>No BLE frames logged yet.</div>
        ) : (
          logs
            .slice()
            .reverse()
            .map((entry, idx) => (
              <div key={`${entry.ts}-${idx}`} className="log-line">
                <span style={{ color: 'var(--text-muted)' }}>
                  {entry.ts.slice(11, 23)}
                </span>
                <span
                  style={{
                    color:
                      entry.direction === 'TX'
                        ? 'var(--accent-amber)'
                        : 'var(--accent-cyan)',
                    fontWeight: 700,
                  }}
                >
                  {entry.direction}
                </span>
                <span style={{ color: 'var(--text-secondary)' }}>{entry.summary}</span>
                <span style={{ color: 'var(--text-primary)', wordBreak: 'break-all' }}>
                  {entry.hex}
                </span>
              </div>
            ))
        )}
      </div>

      <form
        onSubmit={handleSendRaw}
        style={{ display: 'flex', flexWrap: 'wrap', gap: 8, alignItems: 'center' }}
      >
        <input
          className="text-input mono"
          style={{ flex: 1, minWidth: 240 }}
          value={rawHex}
          onChange={(e) => setRawHex(e.target.value)}
          placeholder="AA EC 66 00 00"
        />
        <label style={{ display: 'flex', alignItems: 'center', gap: 5, fontSize: 12, color: 'var(--text-secondary)' }}>
          <input
            type="checkbox"
            checked={autoCs}
            onChange={(e) => setAutoCs(e.target.checked)}
          />
          Auto checksum
        </label>
        <label style={{ display: 'flex', alignItems: 'center', gap: 5, fontSize: 12, color: 'var(--text-secondary)' }}>
          <input
            type="checkbox"
            checked={expectReply}
            onChange={(e) => setExpectReply(e.target.checked)}
          />
          Wait reply
        </label>
        <button className="btn btn-cyan" type="submit" disabled={!ble.connected}>
          <Send size={13} />
          Send Frame
        </button>
      </form>
      {rawResult && (
        <div className="mono" style={{ fontSize: 11.5, color: 'var(--text-secondary)' }}>
          {rawResult}
        </div>
      )}
    </section>
  )
}
