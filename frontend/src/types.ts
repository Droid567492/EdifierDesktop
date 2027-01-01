export interface EqBand {
  index: number
  freq: number
  gain_code: number
  gain_db: number
  q_raw: number
  filter_raw: number
}

export interface CustomEqState {
  format: number
  bands: EqBand[]
  timestamp: number | null
  name: string
}

/** MR3 "Acoustic Tuning" (room compensation), as read back from the speaker. */
export interface Mr3Calibration {
  low_cutoff_hz: number
  low_cutoff_min_hz: number
  low_cutoff_max_hz: number
  low_cutoff_step_hz: number
  slope_db: number
  acoustic_space_db: number
  desktop_control: boolean
}

export interface Capabilities {
  raw_hex: string
  eq_profile: number | null
  ldac_flag: number | null
  length: number
  a2dp_disconnect?: boolean
  timed_power_off?: boolean
  power_off?: boolean
  multipoint?: boolean
  smart_light?: boolean
  pairing_record?: boolean
  power_saving?: boolean
  channel_setting?: boolean
  power_on_volume_memory?: boolean
  sub_out?: boolean
}

export type SpeakerModel = 'm60' | 'm90' | 'mr3'
export type ChannelMaster = 'right' | 'left'
export type PowerOnVolumeMode = 'range' | 'restore'
export interface PairedBtDevice {
  name: string
  mac: string
}
export type InputSource = 'bluetooth' | 'usb' | 'hdmi' | 'optical' | 'aux'
export type EqPreset =
  | 'music'
  | 'monitor'
  | 'game'
  | 'movie'
  | 'customized'
  | 'classic'
  | 'dynamic'
  | 'custom'
export type LdacMode = 'disabled' | '48khz' | '96khz'
export type SmartLightTimer = '5s' | '10s' | '20s' | 'always_on'
export type SmartLightSensitivity = 'high' | 'general' | 'low'
export type SubOutLevel = 'low' | 'medium' | 'high'

export interface BleState {
  connected: boolean
  connecting: boolean
  demo_mode: boolean
  model: SpeakerModel
  address: string | null
  device_name: string
  firmware: string | null
  classic_mac: string | null
  capabilities: Capabilities | null
  input_source: InputSource
  input_settling: boolean
  volume: number
  max_volume: number
  eq_preset: EqPreset
  custom_eq: CustomEqState
  eq_calibration: Mr3Calibration | null
  ldac_mode: LdacMode
  prompt_tone: boolean
  smart_light_timer: SmartLightTimer
  smart_light_sensitivity: SmartLightSensitivity
  sub_out_level: SubOutLevel
  multipoint: boolean
  power_save: boolean
  timed_off_minutes: number
  channel_master: ChannelMaster
  power_on_volume: PowerOnVolumeMode
  paired_devices_max: number
  paired_devices_connected: number
  paired_devices: PairedBtDevice[]
  a2dp_state_code: number | null
  a2dp_state: string
  audio_decoding_code: number | null
  audio_decoding: string
  notice: string | null
  last_error: string | null
}

export interface UsbInterfaceInfo {
  class: string
  name: string
  instance_id: string
  status: string
}

export interface UsbState {
  connected: boolean
  device_name: string | null
  device_id: string | null
  is_default: boolean
  volume_percent: number | null
  muted: boolean | null
  usb_hardware_present: boolean
  usb_vid_pid: string | null
  usb_pnp_name: string | null
  hid_interfaces: UsbInterfaceInfo[]
  protocol_note: string
  error: string | null
}

export interface SavedEqPreset {
  id: string
  name: string
  model?: SpeakerModel
  gains_db: number[]
  freqs: number[]
  builtin: boolean
}

export interface AppSettings {
  last_device_address: string | null
  last_device_name: string | null
  hotkey_sync_enabled: boolean
  lock_usb_volume_on_sync: boolean
  hotkey_active?: boolean
  hotkey_mode?: string | null
  hotkey_error?: string | null
  autostart_enabled?: boolean
  autostart_error?: string | null
  auto_check_updates?: boolean
  auto_reconnect?: boolean
  dismissed_alerts?: string[]
  app_version?: string
  platform?: string
}

export interface UpdateState {
  status:
    | 'idle'
    | 'checking'
    | 'up_to_date'
    | 'update_available'
    | 'updating'
    | 'updated'
    | 'repo_moved'
    | 'repo_not_found'
    | 'error'
  current_version: string
  latest_version: string | null
  release_url: string | null
  release_notes: string | null
  asset_name: string | null
  asset_url: string | null
  asset_size: number | null
  install_mode: string
  message: string | null
  repo_url: string
  repo_search_url: string
  checked_at: string | null
}

export interface FrameLogEntry {
  ts: string
  direction: 'TX' | 'RX'
  hex: string
  summary: string
}

export interface ScannedDevice {
  address: string
  name: string
  rssi: number | null
  service_uuids: string[]
  manufacturer_data?: Record<string, string>
  is_edifier: boolean
  model?: SpeakerModel | null
}

export interface AppSnapshot {
  ble_state: BleState
  usb_state: UsbState
  saved_eq_presets: SavedEqPreset[]
  settings: AppSettings
  update_state?: UpdateState
  recent_logs: FrameLogEntry[]
}
