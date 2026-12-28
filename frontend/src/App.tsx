import { useCallback, useEffect, useState, type MouseEvent } from 'react'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { AlertTriangle, Download, ExternalLink, Info, Search } from 'lucide-react'
import { api } from './api'
import { AlertBanner } from './components/AlertBanner'
import { CalibrationCard } from './components/CalibrationCard'
import { DeviceModal } from './components/DeviceModal'
import { DiagnosticsDrawer } from './components/DiagnosticsDrawer'
import { EqualizerCard } from './components/EqualizerCard'
import { InputSourceCard } from './components/InputSourceCard'
import { SettingsCard } from './components/SettingsCard'
import { TopBar } from './components/TopBar'
import { VolumeCard } from './components/VolumeCard'
import { applyTheme, loadSavedTheme, type ThemeId } from './themes'
import type {
  AppSettings,
  AppSnapshot,
  BleState,
  EqPreset,
  FrameLogEntry,
  InputSource,
  LdacMode,
  SavedEqPreset,
  ScannedDevice,
  SmartLightSensitivity,
  SmartLightTimer,
  SpeakerModel,
  SubOutLevel,
  UpdateState,
  UsbState,
} from './types'

const INITIAL_BLE: BleState = {
  connected: false,
  connecting: false,
  demo_mode: false,
  model: 'm60',
  address: null,
  device_name: 'EDIFIER M60 / M90 / MR3',
  firmware: null,
  classic_mac: null,
  capabilities: null,
  input_source: 'bluetooth',
  input_settling: false,
  volume: 0,
  max_volume: 16,
  eq_preset: 'music',
  custom_eq: {
    format: 3,
    bands: [
      { index: 0, freq: 62, gain_code: 6, gain_db: 0, q_raw: 7, filter_raw: 0 },
      { index: 1, freq: 250, gain_code: 6, gain_db: 0, q_raw: 7, filter_raw: 0 },
      { index: 2, freq: 1000, gain_code: 6, gain_db: 0, q_raw: 7, filter_raw: 0 },
      { index: 3, freq: 4000, gain_code: 6, gain_db: 0, q_raw: 7, filter_raw: 0 },
      { index: 4, freq: 8000, gain_code: 6, gain_db: 0, q_raw: 7, filter_raw: 0 },
      { index: 5, freq: 16000, gain_code: 6, gain_db: 0, q_raw: 7, filter_raw: 0 },
    ],
    timestamp: null,
    name: '',
  },
  eq_calibration: null,
  ldac_mode: 'disabled',
  prompt_tone: true,
  smart_light_timer: '10s',
  smart_light_sensitivity: 'general',
  sub_out_level: 'medium',
  multipoint: false,
  power_save: false,
  timed_off_minutes: 0,
  channel_master: 'right',
  power_on_volume: 'range',
  paired_devices_max: 0,
  paired_devices_connected: 0,
  paired_devices: [],
  a2dp_state_code: null,
  a2dp_state: 'unknown',
  audio_decoding_code: null,
  audio_decoding: 'Unknown',
  notice: null,
  last_error: null,
}

const INITIAL_USB: UsbState = {
  connected: false,
  device_name: null,
  device_id: null,
  is_default: false,
  volume_percent: null,
  muted: null,
  usb_hardware_present: false,
  usb_vid_pid: null,
  usb_pnp_name: null,
  hid_interfaces: [],
  protocol_note: '',
  error: null,
}

const INITIAL_SETTINGS: AppSettings = {
  last_device_address: null,
  last_device_name: null,
  hotkey_sync_enabled: false,
  lock_usb_volume_on_sync: true,
  auto_check_updates: true,
  auto_reconnect: true,
  dismissed_alerts: [],
  app_version: '2.0.0-beta.14',
  platform: 'win32',
}

const INITIAL_UPDATE: UpdateState = {
  status: 'idle',
  current_version: '2.0.0-beta.14',
  latest_version: null,
  release_url: null,
  release_notes: null,
  asset_name: null,
  asset_url: null,
  asset_size: null,
  install_mode: 'source',
  message: null,
  repo_url: 'https://github.com/Droid567492/EdifierDesktop',
  repo_search_url: 'https://github.com/search?q=Edifier+Desktop&type=repositories',
  checked_at: null,
}

export default function App() {
  const [ble, setBle] = useState<BleState>(INITIAL_BLE)
  const [usb, setUsb] = useState<UsbState>(INITIAL_USB)
  const [savedPresets, setSavedPresets] = useState<SavedEqPreset[]>([])
  const [settings, setSettings] = useState<AppSettings>(INITIAL_SETTINGS)
  const [updateState, setUpdateState] = useState<UpdateState>(INITIAL_UPDATE)
  const [logs, setLogs] = useState<FrameLogEntry[]>([])
  const [wsConnected, setWsConnected] = useState(false)
  const [showConnectModal, setShowConnectModal] = useState(false)
  const [showDiagnostics, setShowDiagnostics] = useState(false)
  const [lastScannedDevices, setLastScannedDevices] = useState<ScannedDevice[]>([])
  const [toastError, setToastError] = useState<string | null>(null)
  const [manualUpdateCheck, setManualUpdateCheck] = useState(false)
  const [sessionHiddenAlerts, setSessionHiddenAlerts] = useState<string[]>([])
  const [theme, setTheme] = useState<ThemeId>(() => loadSavedTheme())

  useEffect(() => {
    applyTheme(theme)
  }, [theme])

  const applySnapshot = useCallback((snap: AppSnapshot) => {
    setBle(snap.ble_state)
    setUsb(snap.usb_state)
    setSavedPresets(snap.saved_eq_presets)
    setSettings(snap.settings)
    if (snap.update_state) setUpdateState(snap.update_state)
    setLogs(snap.recent_logs)
  }, [])

  useEffect(() => {
    let active = true
    const unlisteners: UnlistenFn[] = []

    const init = async () => {
      try {
        const snap = await api.getState()
        if (active) {
          applySnapshot(snap)
          setWsConnected(true)
        }
      } catch {
        // ignore startup fetch errors
      }

      const register = async <T,>(eventName: string, handler: (payload: T) => void) => {
        const unlisten = await listen<T>(eventName, (event) => {
          if (active) handler(event.payload)
        })
        if (!active) {
          unlisten()
        } else {
          unlisteners.push(unlisten)
        }
      }

      await Promise.all([
        register<BleState>('ble_state', (data) => setBle(data)),
        register<UsbState>('usb_state', (data) => setUsb(data)),
        register<AppSettings>('settings', (data) => setSettings(data)),
        register<UpdateState>('update_state', (data) => setUpdateState(data)),
        register<{ presets: SavedEqPreset[] }>('saved_eq_presets', (data) =>
          setSavedPresets(data.presets),
        ),
        register<FrameLogEntry>('frame_log', (data) =>
          setLogs((prev) => [...prev.slice(-199), data]),
        ),
      ])
      if (active) setWsConnected(true)
    }

    void init()
    return () => {
      active = false
      for (const unlisten of unlisteners) {
        unlisten()
      }
    }
  }, [applySnapshot])

  const runAction = async (fn: () => Promise<unknown>) => {
    setToastError(null)
    try {
      await fn()
    } catch (err) {
      setToastError(err instanceof Error ? err.message : String(err))
    }
  }

  const dismissedForever = settings.dismissed_alerts ?? []
  const isAlertVisible = (id: string) =>
    !dismissedForever.includes(id) && !sessionHiddenAlerts.includes(id)

  const hideForSession = (id: string) => {
    setSessionHiddenAlerts((prev) => (prev.includes(id) ? prev : [...prev, id]))
  }

  const dontShowAgain = (id: string) => {
    void runAction(async () => {
      const res = await api.dismissAlert(id)
      setSettings(res.settings)
    })
  }

  const updateAvailableId = `update_available:${updateState.latest_version ?? 'new'}`

  const handleOpenExternal = (e: MouseEvent<HTMLAnchorElement>, url: string) => {
    e.preventDefault()
    void api.openExternalUrl(url).catch(() => {
      window.open(url, '_blank', 'noopener,noreferrer')
    })
  }

  return (
    <div className="app-shell">
      <TopBar
        ble={ble}
        usb={usb}
        settings={settings}
        updateState={updateState}
        wsConnected={wsConnected}
        onOpenConnect={() => setShowConnectModal(true)}
        onDisconnectBle={() => void runAction(() => api.disconnectBle())}
        onRefresh={() => void runAction(() => api.refreshBle())}
        onToggleDemo={(targetModel: SpeakerModel) =>
          void runAction(async () => {
            const disable = ble.demo_mode && ble.model === targetModel
            const res = await api.setDemoMode(!disable, targetModel)
            setBle(res.ble_state)
          })
        }
        onToggleDiagnostics={() => setShowDiagnostics((s) => !s)}
        onToggleAutoCheckUpdates={(enabled) =>
          void runAction(async () => {
            const res = await api.setAutoCheckUpdates(enabled)
            setSettings(res.settings)
          })
        }
        onCheckUpdatesNow={() => {
          setManualUpdateCheck(true)
          setSessionHiddenAlerts((prev) =>
            prev.filter(
              (id) =>
                id !== 'update_repo_missing' &&
                id !== 'update_error' &&
                id !== 'update_up_to_date',
            ),
          )
          void runAction(async () => {
            const res = await api.checkForUpdates()
            setUpdateState(res.update_state)
          })
        }}
        onResetDismissedAlerts={() => {
          setSessionHiddenAlerts([])
          void runAction(async () => {
            const res = await api.resetDismissedAlerts()
            setSettings(res.settings)
          })
        }}
        showDiagnostics={showDiagnostics}
        theme={theme}
        onSelectTheme={setTheme}
      />

      {updateState.status === 'update_available' &&
        isAlertVisible(updateAvailableId) && (
          <AlertBanner
            alertId={updateAvailableId}
            variant="update"
            icon={<Download size={16} />}
            title={`Update available: v${updateState.latest_version}`}
            message={
              <span>
                {updateState.message}
                {updateState.asset_name ? ` (${updateState.asset_name})` : ''}
              </span>
            }
            actions={
              <>
                {updateState.install_mode !== 'source' && updateState.asset_url && (
                  <button
                    className="btn btn-primary"
                    style={{ padding: '4px 10px', fontSize: 12 }}
                    onClick={() =>
                      void runAction(async () => {
                        const res = await api.applyUpdate()
                        setUpdateState(res.update_state)
                      })
                    }
                  >
                    <Download size={13} />
                    Update Now
                  </button>
                )}
                {updateState.release_url && (
                  <a
                    className="btn"
                    style={{ padding: '4px 10px', fontSize: 12, textDecoration: 'none' }}
                    href={updateState.release_url}
                    target="_blank"
                    rel="noreferrer"
                    onClick={(e) => handleOpenExternal(e, updateState.release_url!)}
                  >
                    <ExternalLink size={12} />
                    Release Notes
                  </a>
                )}
              </>
            }
            onDismiss={() => hideForSession(updateAvailableId)}
            onDontShowAgain={dontShowAgain}
          />
        )}

      {(updateState.status === 'repo_moved' ||
        updateState.status === 'repo_not_found') &&
        isAlertVisible('update_repo_missing') && (
          <AlertBanner
            alertId="update_repo_missing"
            variant="warning"
            icon={<AlertTriangle size={16} />}
            title="Auto-Update could not reach the GitHub repository"
            message={
              <span>
                {updateState.message ||
                  'The repository could not be found or appears to have changed name. Please look up the project on GitHub to confirm whether the repository was renamed.'}
              </span>
            }
            actions={
              <a
                className="btn btn-primary"
                style={{ padding: '4px 10px', fontSize: 12, textDecoration: 'none' }}
                href={updateState.repo_search_url}
                target="_blank"
                rel="noreferrer"
                onClick={(e) => handleOpenExternal(e, updateState.repo_search_url)}
              >
                <Search size={12} />
                Look Up Project on GitHub
              </a>
            }
            onDismiss={() => hideForSession('update_repo_missing')}
            onDontShowAgain={dontShowAgain}
          />
        )}

      {(updateState.status === 'updating' || updateState.status === 'updated') &&
        updateState.message && (
          <AlertBanner
            alertId="update_progress"
            variant="info"
            icon={<Download size={15} />}
            message={updateState.message}
            onDismiss={() => hideForSession('update_progress')}
            onDontShowAgain={dontShowAgain}
          />
        )}

      {updateState.status === 'error' &&
        updateState.message &&
        isAlertVisible('update_error') && (
          <AlertBanner
            alertId="update_error"
            variant="error"
            icon={<AlertTriangle size={15} />}
            message={updateState.message}
            onDismiss={() => hideForSession('update_error')}
            onDontShowAgain={dontShowAgain}
          />
        )}

      {manualUpdateCheck &&
        updateState.status === 'up_to_date' &&
        updateState.message &&
        isAlertVisible('update_up_to_date') && (
          <AlertBanner
            alertId="update_up_to_date"
            variant="info"
            icon={<Info size={15} />}
            message={updateState.message}
            onDismiss={() => {
              setManualUpdateCheck(false)
              hideForSession('update_up_to_date')
            }}
            onDontShowAgain={(id) => {
              setManualUpdateCheck(false)
              dontShowAgain(id)
            }}
          />
        )}

      {toastError && isAlertVisible('toast_error') && (
        <AlertBanner
          alertId="toast_error"
          variant="error"
          icon={<AlertTriangle size={15} />}
          message={toastError}
          onDismiss={() => setToastError(null)}
          onDontShowAgain={(id) => {
            dontShowAgain(id)
            setToastError(null)
          }}
        />
      )}

      {ble.notice && isAlertVisible('ble_notice') && (
        <AlertBanner
          alertId="ble_notice"
          variant="warning"
          icon={<Info size={15} />}
          message={ble.notice}
          onDismiss={() => hideForSession('ble_notice')}
          onDontShowAgain={dontShowAgain}
        />
      )}

      {!ble.connected && !ble.connecting && isAlertVisible('welcome_connect') && (
        <div
          className="card"
          style={{
            flexDirection: 'row',
            flexWrap: 'wrap',
            alignItems: 'center',
            justifyContent: 'space-between',
            background:
              'linear-gradient(90deg, var(--accent-amber-soft), var(--accent-cyan-soft))',
          }}
        >
          <div style={{ minWidth: 0, flex: '1 1 240px' }}>
            <div style={{ fontWeight: 700, fontSize: 15 }}>
              Ready to connect your Edifier M60, M90 or MR3
            </div>
            <div style={{ fontSize: 12.5, color: 'var(--text-secondary)' }}>
              Connect over Bluetooth LE to control volume, inputs, 6/9-band EQ, LDAC,
              and hardware settings.
            </div>
          </div>
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
            <button
              className="btn"
              onClick={() => dontShowAgain('welcome_connect')}
            >
              Don&apos;t show again
            </button>
            <button
              className="btn btn-primary"
              onClick={() => setShowConnectModal(true)}
            >
              Scan &amp; Connect BLE
            </button>
          </div>
        </div>
      )}

      <main className="main-grid">
        <VolumeCard
          ble={ble}
          usb={usb}
          settings={settings}
          onSetVolume={(lvl) =>
            void runAction(async () => {
              const res = await api.setVolume(lvl)
              setBle(res.ble_state)
            })
          }
          onSetUsbVolume={(pct) =>
            void runAction(async () => {
              const res = await api.setUsbVolume(pct)
              setUsb(res.usb_state)
            })
          }
          onSetUsbMute={(muted) =>
            void runAction(async () => {
              const res = await api.setUsbMute(muted)
              setUsb(res.usb_state)
            })
          }
          onLockBitPerfect={() =>
            void runAction(async () => {
              const res = await api.lockUsbBitPerfect()
              setUsb(res.usb_state)
            })
          }
          onToggleHotkeys={(enabled, lockUsb100) =>
            void runAction(async () => {
              const res = await api.setHotkeys(enabled, lockUsb100)
              setSettings(res.settings)
            })
          }
        />

        <InputSourceCard
          ble={ble}
          onSelectInput={(src: InputSource) =>
            void runAction(async () => {
              const res = await api.setInput(src)
              setBle(res.ble_state)
            })
          }
          onPlayback={(act) => void runAction(() => api.sendPlayback(act))}
        />

        <EqualizerCard
          ble={ble}
          savedPresets={savedPresets}
          onSelectPreset={(preset: EqPreset) =>
            void runAction(async () => {
              const res = await api.setEqPreset(preset)
              setBle(res.ble_state)
            })
          }
          onUpdateBand={(index, gainDb, freq, qRaw) =>
            void runAction(async () => {
              const res = await api.setCustomEqBand(index, gainDb, freq, qRaw)
              setBle(res.ble_state)
            })
          }
          onApplyAllBands={(bands, name) =>
            void runAction(async () => {
              const res = await api.applyCustomEqAll(bands, name)
              setBle(res.ble_state)
            })
          }
          onSaveProfile={(name, gainsDb, freqs, model) =>
            void runAction(async () => {
              const res = await api.saveEqProfile(name, gainsDb, freqs, model)
              setSavedPresets(res.presets)
            })
          }
          onDeleteProfile={(id) =>
            void runAction(async () => {
              const res = await api.deleteEqProfile(id)
              setSavedPresets(res.presets)
            })
          }
        />

        {ble.model === 'mr3' && (
          <CalibrationCard
            ble={ble}
            onChange={(change) =>
              void runAction(async () => {
                const res = await api.setEqCalibration(change)
                setBle(res.ble_state)
              })
            }
          />
        )}

        <SettingsCard
          ble={ble}
          settings={settings}
          onSetSmartLight={(timer: SmartLightTimer, sens: SmartLightSensitivity) =>
            void runAction(async () => {
              const res = await api.setSmartLight(timer, sens)
              setBle(res.ble_state)
            })
          }
          onSetSubOut={(level: SubOutLevel) =>
            void runAction(async () => {
              const res = await api.setSubOut(level)
              setBle(res.ble_state)
            })
          }
          onSetChannelMaster={(side) =>
            void runAction(async () => {
              const res = await api.setChannelMaster(side)
              setBle(res.ble_state)
            })
          }
          onSetPowerOnVolume={(mode) =>
            void runAction(async () => {
              const res = await api.setPowerOnVolume(mode)
              setBle(res.ble_state)
            })
          }
          onRefreshPairedDevices={() =>
            void runAction(async () => {
              const res = await api.refreshPairedDevices()
              setBle(res.ble_state)
            })
          }
          onConnectPairedDevice={(mac) =>
            void runAction(async () => {
              const res = await api.connectPairedDevice(mac)
              setBle(res.ble_state)
            })
          }
          onDisconnectPairedDevice={(mac) =>
            void runAction(async () => {
              const res = await api.disconnectPairedDevice(mac)
              setBle(res.ble_state)
            })
          }
          onForgetPairedDevice={(mac) =>
            void runAction(async () => {
              const res = await api.forgetPairedDevice(mac)
              setBle(res.ble_state)
            })
          }
          onSetMultipoint={(enabled) =>
            void runAction(async () => {
              const res = await api.setMultipoint(enabled)
              setBle(res.ble_state)
            })
          }
          onSetPowerSave={(enabled) =>
            void runAction(async () => {
              const res = await api.setPowerSave(enabled)
              setBle(res.ble_state)
            })
          }
          onSetTimedOff={(minutes) =>
            void runAction(async () => {
              const res = await api.setTimedOff(minutes)
              setBle(res.ble_state)
            })
          }
          onPowerOff={() =>
            void runAction(async () => {
              const res = await api.powerOffDevice()
              setBle(res.ble_state)
            })
          }
          onSetPromptTone={(enabled) =>
            void runAction(async () => {
              const res = await api.setPromptTone(enabled)
              setBle(res.ble_state)
            })
          }
          onSetLdac={(mode: LdacMode) =>
            void runAction(async () => {
              const res = await api.setLdac(mode)
              setBle(res.ble_state)
            })
          }
          onRename={(name) =>
            void runAction(async () => {
              const res = await api.renameDevice(name)
              setBle(res.ble_state)
            })
          }
          onDisconnectBtAudio={() =>
            void runAction(async () => {
              const res = await api.disconnectBtAudio()
              setBle(res.ble_state)
            })
          }
          onToggleAutostart={(enabled) =>
            void runAction(async () => {
              const res = await api.setAutostart(enabled)
              setSettings(res.settings)
            })
          }
          onToggleAutoReconnect={(enabled) =>
            void runAction(async () => {
              const res = await api.setAutoReconnect(enabled)
              setSettings(res.settings)
            })
          }
          onDontShowAgain={dontShowAgain}
        />
      </main>

      <DiagnosticsDrawer
        open={showDiagnostics}
        ble={ble}
        usb={usb}
        logs={logs}
        appVersion={settings.app_version}
        platform={settings.platform}
        lastScannedDevices={lastScannedDevices}
        onScanComplete={setLastScannedDevices}
        onClose={() => setShowDiagnostics(false)}
      />

      <DeviceModal
        open={showConnectModal}
        lastAddress={settings.last_device_address}
        lastName={settings.last_device_name}
        dismissedAlerts={dismissedForever}
        showDiagnostics={showDiagnostics}
        appVersion={settings.app_version}
        platform={settings.platform}
        ble={ble}
        usb={usb}
        onScanComplete={setLastScannedDevices}
        onDontShowAgain={dontShowAgain}
        onClose={() => setShowConnectModal(false)}
        onConnect={async (addr) => {
          const res = await api.connectBle(addr)
          setBle(res.ble_state)
        }}
        onClearLastDevice={async () => {
          const res = await api.clearLastDevice()
          setSettings(res.settings)
        }}
      />

      <footer className="app-footer">
        <span>
          <strong className="mono">v{settings.app_version ?? '2.0.0-beta.14'}</strong> •{' '}
          <a
            href={updateState.repo_url}
            target="_blank"
            rel="noreferrer"
            onClick={(e) => handleOpenExternal(e, updateState.repo_url)}
          >
            GitHub Repository
          </a>
        </span>
        <span>
          Unofficial Edifier M60 / M90 / MR3 controller • Built using AI assistance • Provided as-is
        </span>
      </footer>
    </div>
  )
}
