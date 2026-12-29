import { useEffect, useState } from 'react'
import { Bluetooth, Check, Copy, Info, Loader2, Radio, Search, X } from 'lucide-react'
import { api } from '../api'
import { copyTextToClipboard, formatBleScanDiagnosticsMarkdown } from '../diagnosticsReport'
import type { BleState, ScannedDevice, UsbState } from '../types'
import { AlertBanner } from './AlertBanner'

interface DeviceModalProps {
  open: boolean
  lastAddress: string | null
  lastName: string | null
  dismissedAlerts: string[]
  showDiagnostics?: boolean
  appVersion?: string | null
  platform?: string | null
  ble?: BleState
  usb?: UsbState
  onScanComplete?: (devices: ScannedDevice[]) => void
  onDontShowAgain: (alertId: string) => void
  onClose: () => void
  onConnect: (address: string) => Promise<void>
  onClearLastDevice?: () => Promise<void>
}

export function DeviceModal({
  open,
  lastAddress,
  lastName,
  dismissedAlerts,
  showDiagnostics = false,
  appVersion,
  platform,
  ble,
  usb,
  onScanComplete,
  onDontShowAgain,
  onClose,
  onConnect,
  onClearLastDevice,
}: DeviceModalProps) {
  const [devices, setDevices] = useState<ScannedDevice[]>([])
  const [scanning, setScanning] = useState(false)
  const [showAll, setShowAll] = useState(false)
  const [manualAddr, setManualAddr] = useState(lastAddress ?? '')
  const [connectingAddr, setConnectingAddr] = useState<string | null>(null)
  const [copiedDiag, setCopiedDiag] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const runScan = async (includeAll = showAll) => {
    setScanning(true)
    setError(null)
    try {
      const res = await api.scanBle(6, includeAll)
      setDevices(res.devices)
      onScanComplete?.(res.devices)
    } catch (err) {
      setError(err instanceof Error ? err.message : 'BLE scan failed')
    } finally {
      setScanning(false)
    }
  }

  const handleCopyDiagnostics = async () => {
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
      setError('Failed to copy BLE scan diagnostics to clipboard.')
    }
  }

  useEffect(() => {
    if (open) {
      setManualAddr(lastAddress ?? '')
      void runScan(showAll)
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open])

  if (!open) return null

  const isM60UsbActive =
    Boolean(usb && (usb.connected || usb.usb_hardware_present)) &&
    ((usb?.usb_vid_pid ?? '').toUpperCase().includes('A094') ||
      (usb?.device_name ?? '').toUpperCase().includes('M60') ||
      (usb?.usb_pnp_name ?? '').toUpperCase().includes('M60') ||
      (lastName ?? '').toUpperCase().includes('M60'))

  const handleConnect = async (addr: string) => {
    setConnectingAddr(addr)
    setError(null)
    try {
      await onConnect(addr)
      onClose()
    } catch (err) {
      const rawMsg = err instanceof Error ? err.message : 'Connection failed'
      const m60UsbHint =
        isM60UsbActive && !rawMsg.toLowerCase().includes('already in progress')
          ? ' Hint: Your M60 appears to be on USB-C. On M60 FW 2.4.1, after a power cycle in USB-C mode the Bluetooth radio stays asleep until you briefly tap Bluetooth on the speaker — connect once, then switch back to USB-C (BLE control will stay connected).'
          : ''
      setError(`${rawMsg}${m60UsbHint}`)
    } finally {
      setConnectingAddr(null)
    }
  }

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-card" onClick={(e) => e.stopPropagation()}>
        <div className="card-header">
          <h2 className="card-title">
            <Bluetooth size={16} style={{ color: 'var(--accent-amber)' }} />
            Connect Edifier M60 / M90 / MR3 (BLE)
          </h2>
          <button className="btn btn-icon" onClick={onClose} aria-label="Close">
            <X size={16} />
          </button>
        </div>

        {!dismissedAlerts.includes('ble_connect_tips') && (
          <AlertBanner
            alertId="ble_connect_tips"
            variant="warning"
            icon={<Info size={15} />}
            message={
              <span style={{ fontSize: 12 }}>
                <strong>Connection tips:</strong> Edifier M60, M90 and MR3 speakers allow only{' '}
                <strong>one BLE connection at a time</strong> — close the EDIFIER
                ConneX phone app first. If the speaker isn&apos;t advertising while
                idle, wake it by playing audio or toggling Bluetooth/power.
              </span>
            }
            onDontShowAgain={onDontShowAgain}
          />
        )}

        {lastAddress && (
          <div className="device-row edifier">
            <div>
              <div style={{ fontWeight: 600 }}>
                Last Device: {lastName || 'Edifier Speaker'}
              </div>
              <div className="mono" style={{ fontSize: 12, color: 'var(--text-secondary)' }}>
                {lastAddress}
              </div>
            </div>
            <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
              {onClearLastDevice && (
                <button
                  className="btn"
                  disabled={connectingAddr !== null}
                  onClick={async () => {
                    try {
                      await onClearLastDevice()
                      setManualAddr('')
                    } catch (err) {
                      setError(err instanceof Error ? err.message : 'Failed to clear saved device')
                    }
                  }}
                  title="Forget saved speaker address"
                >
                  Forget
                </button>
              )}
              <button
                className="btn btn-primary"
                disabled={connectingAddr !== null}
                onClick={() => void handleConnect(lastAddress)}
              >
                {connectingAddr === lastAddress ? (
                  <Loader2 size={14} className="spin" />
                ) : (
                  'Reconnect'
                )}
              </button>
            </div>
          </div>
        )}

        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10 }}>
          <label style={{ display: 'flex', alignItems: 'center', gap: 7, fontSize: 12.5, color: 'var(--text-secondary)', cursor: 'pointer' }}>
            <input
              type="checkbox"
              checked={showAll}
              onChange={(e) => {
                const next = e.target.checked
                setShowAll(next)
                void runScan(next)
              }}
            />
            Show unnamed / all BLE devices
          </label>
          <button
            className="btn"
            onClick={() => void runScan(showAll)}
            disabled={scanning}
          >
            {scanning ? <Loader2 size={14} /> : <Search size={14} />}
            {scanning ? 'Scanning…' : 'Rescan'}
          </button>
        </div>

        {showDiagnostics && (
          <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
            <button
              className="btn"
              type="button"
              onClick={() => void handleCopyDiagnostics()}
              disabled={scanning}
              title="Copy scanned BLE UUIDs and manufacturer data as Markdown for a GitHub Device Support Request"
            >
              {copiedDiag ? (
                <Check size={14} style={{ color: 'var(--accent-emerald)' }} />
              ) : (
                <Copy size={14} />
              )}
              {copiedDiag ? 'Copied for GitHub!' : 'Copy BLE Scan Diagnostics for GitHub'}
            </button>
          </div>
        )}

        {error && !dismissedAlerts.includes('ble_modal_error') && (
          <AlertBanner
            alertId="ble_modal_error"
            variant="error"
            message={error}
            onDismiss={() => setError(null)}
            onDontShowAgain={(id) => {
              onDontShowAgain(id)
              setError(null)
            }}
          />
        )}

        <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
          {devices.length === 0 && !scanning && (
            <div style={{ padding: 18, textAlign: 'center', color: 'var(--text-muted)', fontSize: 13 }}>
              No matching BLE peripherals found. Enable &quot;Show unnamed / all BLE
              devices&quot; or enter the speaker address manually below.
              {isM60UsbActive && (
                <div style={{ marginTop: 8, color: 'var(--text-secondary)' }}>
                  Your M60 appears to be on USB-C. On M60 FW 2.4.1, after a power cycle
                  in USB-C mode the Bluetooth radio stays asleep until you briefly tap
                  Bluetooth on the speaker.
                </div>
              )}
            </div>
          )}

          {devices.map((dev) => (
            <div
              key={dev.address}
              className={`device-row ${dev.is_edifier ? 'edifier' : ''}`}
            >
              <div>
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, fontWeight: 600 }}>
                  <span>{dev.name}</span>
                  {dev.is_edifier && (
                    <span className="badge hires">
                      {dev.model ? `EDIFIER ${dev.model.toUpperCase()}` : 'EDIFIER'}
                    </span>
                  )}
                </div>
                <div className="mono" style={{ fontSize: 11.5, color: 'var(--text-secondary)' }}>
                  {dev.address} {dev.rssi !== null ? `• ${dev.rssi} dBm` : ''}
                </div>
              </div>
              <button
                className="btn btn-primary"
                disabled={connectingAddr !== null}
                onClick={() => void handleConnect(dev.address)}
              >
                {connectingAddr === dev.address ? 'Connecting…' : 'Connect'}
              </button>
            </div>
          ))}
        </div>

        <div style={{ borderTop: '1px solid var(--border-subtle)', paddingTop: 12 }}>
          <div style={{ fontSize: 12, color: 'var(--text-secondary)', marginBottom: 6 }}>
            Manual BLE MAC / Device ID
          </div>
          <div style={{ display: 'flex', gap: 8 }}>
            <input
              className="text-input mono"
              style={{ flex: 1 }}
              placeholder="e.g. AA:BB:CC:DD:EE:FF"
              value={manualAddr}
              onChange={(e) => setManualAddr(e.target.value)}
            />
            <button
              className="btn"
              disabled={!manualAddr.trim() || connectingAddr !== null}
              onClick={() => void handleConnect(manualAddr)}
            >
              <Radio size={14} />
              Connect
            </button>
          </div>
        </div>
      </div>
    </div>
  )
}
