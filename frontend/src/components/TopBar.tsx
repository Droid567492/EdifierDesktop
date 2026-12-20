import { useEffect, useRef, useState } from 'react'
import {
  Activity,
  BellOff,
  Bluetooth,
  BluetoothConnected,
  Check,
  Cpu,
  Download,
  MoreVertical,
  Palette,
  RefreshCw,
  Speaker,
  Usb,
} from 'lucide-react'
import { THEMES, type ThemeId } from '../themes'
import type {
  AppSettings,
  BleState,
  SpeakerModel,
  UpdateState,
  UsbState,
} from '../types'

interface TopBarProps {
  ble: BleState
  usb: UsbState
  settings: AppSettings
  updateState: UpdateState
  wsConnected: boolean
  onOpenConnect: () => void
  onDisconnectBle: () => void
  onRefresh: () => void
  onToggleDemo: (model: SpeakerModel) => void
  onToggleDiagnostics: () => void
  onToggleAutoCheckUpdates: (enabled: boolean) => void
  onCheckUpdatesNow: () => void
  onResetDismissedAlerts: () => void
  showDiagnostics: boolean
  theme: ThemeId
  onSelectTheme: (theme: ThemeId) => void
}

export function TopBar({
  ble,
  usb,
  settings,
  updateState,
  wsConnected,
  onOpenConnect,
  onDisconnectBle,
  onRefresh,
  onToggleDemo,
  onToggleDiagnostics,
  onToggleAutoCheckUpdates,
  onCheckUpdatesNow,
  onResetDismissedAlerts,
  showDiagnostics,
  theme,
  onSelectTheme,
}: TopBarProps) {
  const [menuOpen, setMenuOpen] = useState(false)
  const menuRef = useRef<HTMLDivElement | null>(null)

  useEffect(() => {
    if (!menuOpen) return

    const onMouseDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setMenuOpen(false)
      }
    }
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setMenuOpen(false)
      }
    }

    document.addEventListener('mousedown', onMouseDown)
    document.addEventListener('keydown', onKeyDown)
    return () => {
      document.removeEventListener('mousedown', onMouseDown)
      document.removeEventListener('keydown', onKeyDown)
    }
  }, [menuOpen])

  const autoUpdatesOn = settings.auto_check_updates !== false
  const hasDismissedAlerts = (settings.dismissed_alerts?.length ?? 0) > 0
  const hasMenuBadge =
    ble.demo_mode ||
    showDiagnostics ||
    updateState.status === 'update_available' ||
    updateState.status === 'repo_moved' ||
    updateState.status === 'repo_not_found'

  return (
    <header className="topbar">
      <div className="brand">
        <div className="brand-icon">
          <Speaker size={20} />
        </div>
        <div style={{ minWidth: 0 }}>
          <h1 className="brand-title">Edifier M60 / M90 // Studio Control</h1>
          <div className="brand-sub">
            <span className="mono">{ble.device_name || 'EDIFIER M60 / M90 / MR3'}</span>
            {ble.connected && (
              <span className="badge mono">{(ble.model || 'm60').toUpperCase()}</span>
            )}
            {ble.firmware && <span className="badge mono">FW {ble.firmware}</span>}
            {!wsConnected && <span className="badge">Reconnecting UI…</span>}
          </div>
        </div>
      </div>

      <div className="topbar-controls">
        <button
          className={`status-pill ${ble.connected ? 'ble-on' : ''}`}
          onClick={ble.connected && !ble.demo_mode ? onDisconnectBle : onOpenConnect}
          title={
            ble.connected
              ? 'Click to manage or disconnect BLE link'
              : 'Scan and connect to Edifier M60 / M90 / MR3 via Bluetooth LE'
          }
        >
          {ble.connected ? <BluetoothConnected size={14} /> : <Bluetooth size={14} />}
          <span>
            {ble.connecting
              ? 'BLE Connecting…'
              : ble.connected
                ? ble.demo_mode
                  ? 'BLE: Demo Link'
                  : 'BLE: Connected'
                : 'BLE: Disconnected'}
          </span>
        </button>

        {!ble.connected && (
          <button className="btn btn-primary" onClick={onOpenConnect}>
            <Bluetooth size={14} />
            Connect Speaker
          </button>
        )}

        {ble.model !== 'mr3' && (
          <div
            className={`status-pill ${usb.connected || usb.usb_hardware_present ? 'usb-on' : ''}`}
            title={usb.protocol_note}
          >
            <Usb size={14} />
            <span>
              {usb.connected
                ? `USB-C: ${usb.volume_percent ?? '--'}%`
                : usb.usb_hardware_present
                  ? 'USB-C: Attached'
                  : 'USB-C: Not Detected'}
            </span>
          </div>
        )}

        <button
          className="btn btn-icon"
          onClick={onRefresh}
          disabled={!ble.connected}
          title="Refresh all speaker settings from BLE"
        >
          <RefreshCw size={15} />
        </button>

        <div className="menu-anchor" ref={menuRef}>
          <button
            className={`btn btn-icon ${menuOpen ? 'btn-cyan' : ''}`}
            onClick={() => setMenuOpen((o) => !o)}
            aria-haspopup="menu"
            aria-expanded={menuOpen}
            aria-label="More options"
            title="More options"
          >
            <MoreVertical size={15} />
            {hasMenuBadge && <span className="menu-dot-indicator" />}
          </button>

          {menuOpen && (
            <div className="dropdown-menu" role="menu">
              <button
                className={`dropdown-item ${autoUpdatesOn ? 'active-cyan' : ''}`}
                role="menuitemcheckbox"
                aria-checked={autoUpdatesOn}
                onClick={() => onToggleAutoCheckUpdates(!autoUpdatesOn)}
              >
                <span className="dropdown-item-label">
                  <Download size={14} />
                  <span>Check for Updates</span>
                </span>
                <span className={`badge ${autoUpdatesOn ? 'ok' : ''}`}>
                  {autoUpdatesOn ? 'ON' : 'OFF'}
                </span>
              </button>

              <button
                className="dropdown-item"
                role="menuitem"
                disabled={updateState.status === 'checking'}
                onClick={() => {
                  onCheckUpdatesNow()
                  setMenuOpen(false)
                }}
              >
                <span className="dropdown-item-label">
                  <RefreshCw size={14} />
                  <span>
                    {updateState.status === 'checking'
                      ? 'Checking Updates…'
                      : 'Check for Updates Now'}
                  </span>
                </span>
              </button>

              <div className="dropdown-divider" />

              <button
                className={`dropdown-item ${ble.demo_mode && ble.model === 'm60' ? 'active-amber' : ''}`}
                role="menuitemcheckbox"
                aria-checked={ble.demo_mode && ble.model === 'm60'}
                onClick={() => {
                  onToggleDemo('m60')
                  setMenuOpen(false)
                }}
              >
                <span className="dropdown-item-label">
                  <Cpu size={14} />
                  <span>Demo Mode: M60</span>
                </span>
                <span className={`badge ${ble.demo_mode && ble.model === 'm60' ? 'hires' : ''}`}>
                  {ble.demo_mode && ble.model === 'm60' ? 'ON' : 'OFF'}
                </span>
              </button>

              <button
                className={`dropdown-item ${ble.demo_mode && ble.model === 'm90' ? 'active-amber' : ''}`}
                role="menuitemcheckbox"
                aria-checked={ble.demo_mode && ble.model === 'm90'}
                onClick={() => {
                  onToggleDemo('m90')
                  setMenuOpen(false)
                }}
              >
                <span className="dropdown-item-label">
                  <Cpu size={14} />
                  <span>Demo Mode: M90</span>
                </span>
                <span className={`badge ${ble.demo_mode && ble.model === 'm90' ? 'hires' : ''}`}>
                  {ble.demo_mode && ble.model === 'm90' ? 'ON' : 'OFF'}
                </span>
              </button>

              <button
                className={`dropdown-item ${ble.demo_mode && ble.model === 'mr3' ? 'active-amber' : ''}`}
                role="menuitemcheckbox"
                aria-checked={ble.demo_mode && ble.model === 'mr3'}
                onClick={() => {
                  onToggleDemo('mr3')
                  setMenuOpen(false)
                }}
              >
                <span className="dropdown-item-label">
                  <Cpu size={14} />
                  <span>Demo Mode: MR3</span>
                </span>
                <span className={`badge ${ble.demo_mode && ble.model === 'mr3' ? 'hires' : ''}`}>
                  {ble.demo_mode && ble.model === 'mr3' ? 'ON' : 'OFF'}
                </span>
              </button>

              <button
                className={`dropdown-item ${showDiagnostics ? 'active-cyan' : ''}`}
                role="menuitemcheckbox"
                aria-checked={showDiagnostics}
                onClick={() => {
                  onToggleDiagnostics()
                  setMenuOpen(false)
                }}
              >
                <span className="dropdown-item-label">
                  <Activity size={14} />
                  <span>Diagnostics</span>
                </span>
                <span className={`badge ${showDiagnostics ? 'ok' : ''}`}>
                  {showDiagnostics ? 'Shown' : 'Hidden'}
                </span>
              </button>

              <div className="dropdown-divider" />

              <div className="dropdown-section-label">
                <Palette size={12} />
                <span>Theme</span>
              </div>
              <div className="theme-list" role="radiogroup" aria-label="Color theme">
                {THEMES.map((t) => {
                  const selected = theme === t.id
                  return (
                    <button
                      key={t.id}
                      className={`theme-option ${selected ? 'active' : ''}`}
                      role="menuitemradio"
                      aria-checked={selected}
                      onClick={() => onSelectTheme(t.id)}
                    >
                      <span className="theme-option-left">
                        <span className="theme-swatches" aria-hidden="true">
                          {t.swatches.map((hex, i) => (
                            <span
                              key={i}
                              className="theme-swatch"
                              style={{ backgroundColor: hex }}
                            />
                          ))}
                        </span>
                        <span>{t.label}</span>
                      </span>
                      {selected && (
                        <Check size={14} style={{ color: 'var(--accent-amber)' }} />
                      )}
                    </button>
                  )
                })}
              </div>

              {hasDismissedAlerts && (
                <>
                  <div className="dropdown-divider" />
                  <button
                    className="dropdown-item"
                    role="menuitem"
                    onClick={() => {
                      onResetDismissedAlerts()
                      setMenuOpen(false)
                    }}
                  >
                    <span className="dropdown-item-label">
                      <BellOff size={14} />
                      <span>Restore Hidden Alerts</span>
                    </span>
                  </button>
                </>
              )}
            </div>
          )}
        </div>
      </div>
    </header>
  )
}
