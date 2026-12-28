import { invoke } from '@tauri-apps/api/core'
import type {
  AppSettings,
  AppSnapshot,
  BleState,
  ChannelMaster,
  EqPreset,
  InputSource,
  LdacMode,
  PowerOnVolumeMode,
  SavedEqPreset,
  ScannedDevice,
  SmartLightSensitivity,
  SmartLightTimer,
  SpeakerModel,
  SubOutLevel,
  UpdateState,
  UsbState,
} from './types'

async function callCommand<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args)
  } catch (err) {
    throw new Error(typeof err === 'string' ? err : err instanceof Error ? err.message : String(err))
  }
}

export const api = {
  getState: (): Promise<AppSnapshot> => callCommand<AppSnapshot>('get_state'),

  scanBle: (timeout = 6, show_all = false) =>
    callCommand<{ devices: ScannedDevice[] }>('scan_ble', { timeout, show_all }),

  connectBle: (address: string) =>
    callCommand<{ ble_state: BleState }>('connect_ble', { address }),

  disconnectBle: () => callCommand<{ ble_state: BleState }>('disconnect_ble'),

  refreshBle: () => callCommand<{ ble_state: BleState }>('refresh_ble'),

  setDemoMode: (enabled: boolean, model: SpeakerModel = 'm60') =>
    callCommand<{ ble_state: BleState }>('set_demo_mode', { enabled, model }),

  setVolume: (level: number) =>
    callCommand<{ ble_state: BleState }>('set_volume', { level }),

  setInput: (source: InputSource) =>
    callCommand<{ ble_state: BleState }>('set_input', { source }),

  sendPlayback: (action: 'play' | 'pause' | 'next' | 'previous') =>
    callCommand<{ ble_state: BleState }>('send_playback', { action }),

  setEqPreset: (preset: EqPreset) =>
    callCommand<{ ble_state: BleState }>('set_eq_preset', { preset }),

  setEqCalibration: (change: {
    low_cutoff_hz?: number
    slope_db?: number
    acoustic_space_db?: number
    desktop_control?: boolean
    reset_low_cutoff?: boolean
  }) =>
    callCommand<{ ble_state: BleState }>('set_eq_calibration', {
      low_cutoff_hz: change.low_cutoff_hz ?? null,
      slope_db: change.slope_db ?? null,
      acoustic_space_db: change.acoustic_space_db ?? null,
      desktop_control: change.desktop_control ?? null,
      reset_low_cutoff: change.reset_low_cutoff ?? false,
    }),

  setCustomEqBand: (
    index: number,
    gain_db: number,
    freq?: number,
    q_raw?: number,
  ) =>
    callCommand<{ ble_state: BleState }>('set_custom_eq_band', {
      index,
      gain_db,
      freq: freq ?? null,
      q_raw: q_raw ?? null,
    }),

  applyCustomEqAll: (
    bands: { index: number; gain_db: number; freq?: number; q_raw?: number }[],
    name?: string,
  ) =>
    callCommand<{ ble_state: BleState }>('apply_custom_eq_all', {
      bands,
      name: name ?? null,
    }),

  saveEqProfile: (
    name: string,
    gains_db: number[],
    freqs: number[],
    model?: SpeakerModel,
  ) =>
    callCommand<{ preset: SavedEqPreset; presets: SavedEqPreset[] }>(
      'save_eq_profile',
      {
        name,
        gains_db,
        freqs,
        model: model ?? null,
      },
    ),

  deleteEqProfile: (id: string) =>
    callCommand<{ presets: SavedEqPreset[] }>('delete_eq_profile', { id }),

  setSmartLight: (timer: SmartLightTimer, sensitivity: SmartLightSensitivity) =>
    callCommand<{ ble_state: BleState }>('set_smart_light', {
      timer,
      sensitivity,
    }),

  setSubOut: (level: SubOutLevel) =>
    callCommand<{ ble_state: BleState }>('set_sub_out', { level }),

  setMultipoint: (enabled: boolean) =>
    callCommand<{ ble_state: BleState }>('set_multipoint', { enabled }),

  setPowerSave: (enabled: boolean) =>
    callCommand<{ ble_state: BleState }>('set_power_save', { enabled }),

  setTimedOff: (minutes: number) =>
    callCommand<{ ble_state: BleState }>('set_timed_off', { minutes }),

  powerOffDevice: () =>
    callCommand<{ ble_state: BleState }>('power_off_device'),

  setPromptTone: (enabled: boolean) =>
    callCommand<{ ble_state: BleState }>('set_prompt_tone', { enabled }),

  setLdac: (mode: LdacMode) =>
    callCommand<{ ble_state: BleState }>('set_ldac', { mode }),

  renameDevice: (name: string) =>
    callCommand<{ ble_state: BleState }>('rename_device', { name }),

  disconnectBtAudio: () =>
    callCommand<{ ble_state: BleState }>('disconnect_bt_audio'),

  sendRawHex: (hex: string, expect_reply = true, auto_checksum = true) =>
    callCommand<{ sent_hex: string; reply_hex: string | null }>(
      'send_raw_hex',
      {
        hex,
        expect_reply,
        auto_checksum,
      },
    ),

  refreshUsb: (): Promise<{ usb_state: UsbState }> =>
    callCommand<{ usb_state: UsbState }>('refresh_usb'),

  setUsbVolume: (percent: number) =>
    callCommand<{ usb_state: UsbState }>('set_usb_volume', { percent }),

  setUsbMute: (muted: boolean) =>
    callCommand<{ usb_state: UsbState }>('set_usb_mute', { muted }),

  lockUsbBitPerfect: () =>
    callCommand<{ usb_state: UsbState }>('lock_usb_bit_perfect'),

  setHotkeys: (enabled: boolean, lock_usb_100: boolean) =>
    callCommand<{ settings: AppSettings }>('set_hotkeys', {
      enabled,
      lock_usb_100,
    }),

  setAutostart: (enabled: boolean) =>
    callCommand<{ settings: AppSettings }>('set_autostart_setting', {
      enabled,
    }),

  setAutoCheckUpdates: (auto_check_updates: boolean) =>
    callCommand<{ settings: AppSettings }>('set_update_setting', {
      auto_check_updates,
    }),

  checkForUpdates: () =>
    callCommand<{ update_state: UpdateState }>('check_for_updates'),

  applyUpdate: () =>
    callCommand<{ update_state: UpdateState }>('apply_update'),

  dismissAlert: (alert_id: string) =>
    callCommand<{ settings: AppSettings }>('dismiss_alert', { alert_id }),

  resetDismissedAlerts: () =>
    callCommand<{ settings: AppSettings }>('reset_dismissed_alerts'),

  clearLastDevice: () =>
    callCommand<{ settings: AppSettings }>('clear_last_device'),

  openExternalUrl: (url: string) =>
    callCommand<void>('open_external_url', { url }),

  setChannelMaster: (side: ChannelMaster) =>
    callCommand<{ ble_state: BleState }>('set_channel_master', { side }),

  setPowerOnVolume: (mode: PowerOnVolumeMode) =>
    callCommand<{ ble_state: BleState }>('set_power_on_volume', { mode }),

  refreshPairedDevices: () =>
    callCommand<{ ble_state: BleState }>('refresh_paired_devices'),

  connectPairedDevice: (mac: string) =>
    callCommand<{ ble_state: BleState }>('connect_paired_device', { mac }),

  disconnectPairedDevice: (mac: string) =>
    callCommand<{ ble_state: BleState }>('disconnect_paired_device', { mac }),

  forgetPairedDevice: (mac: string) =>
    callCommand<{ ble_state: BleState }>('forget_paired_device', { mac }),

  setAutoReconnect: (enabled: boolean) =>
    callCommand<{ settings: AppSettings }>('set_auto_reconnect', { enabled }),
}
