//! Async Edifier M60 / M90 / MR3 BLE controller (real btleplug hardware + Demo Mode simulator).

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use btleplug::api::{
    Central, CentralEvent, CentralState, Characteristic, Manager as _, Peripheral as _, ScanFilter,
    Service, WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use chrono::Utc;
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use tokio::sync::{oneshot, Mutex as AsyncMutex};
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::protocol::{
    build_frame_with_xor, cmd_cancel_timed_off, cmd_connect_paired_device, cmd_disconnect_bt_audio,
    cmd_disconnect_paired_device, cmd_forget_paired_device, cmd_playback, cmd_power_off_device,
    cmd_query_a2dp_state, cmd_query_audio_decoding, cmd_query_capabilities, cmd_query_channel,
    cmd_query_classic_mac, cmd_query_codec_m90, cmd_query_custom_eq, cmd_query_eq_preset,
    cmd_query_firmware, cmd_query_input, cmd_query_ldac, cmd_query_multipoint, cmd_query_name,
    cmd_query_pairing_record, cmd_query_power_on_volume, cmd_query_power_save,
    cmd_query_prompt_tone, cmd_query_smart_light, cmd_query_sub_out, cmd_query_timed_off,
    cmd_query_volume, cmd_set_channel, cmd_set_codec_m90, cmd_set_custom_eq_band,
    cmd_set_custom_eq_meta, cmd_set_eq_preset_code, cmd_set_input_code, cmd_set_ldac,
    cmd_set_mr3_eq_preset, cmd_set_multipoint, cmd_set_name, cmd_set_power_on_volume,
    cmd_set_power_save, cmd_set_prompt_tone, cmd_set_smart_light, cmd_set_sub_out,
    cmd_set_timed_off, cmd_set_volume, compute_checksum, decode_a2dp_state, decode_audio_decoding,
    decode_capabilities, decode_channel, decode_classic_mac, decode_codec_m90, decode_custom_eq,
    decode_eq_preset_label, decode_firmware, decode_input_label, decode_ldac, decode_multipoint,
    decode_name, decode_paired_action_status, decode_pairing_record, decode_power_on_volume,
    decode_power_save, decode_prompt_tone, decode_smart_light, decode_sub_out, decode_timed_off,
    decode_volume, default_custom_eq_bands, describe_frame, extract_xor_key_from_mfr_data,
    m60_adv_uuid, m60_service_uuid, m90_adv_uuid, m90_service_uuid, mr3_adv_uuid,
    mr3_service_uuid, notify_char_uuid, opcode, parse_frame, to_hex_upper, write_char_uuid,
    Capabilities, CustomEqState, EqBand, EqPreset, Frame, FrameReassembler, InputSource, LdacMode,
    M90EqPreset, M90InputSource, Mr3Calibration, Mr3CalibrationDto, Mr3EqPreset, PairedBtDevice,
    PlaybackAction, ProtocolError, SmartLightSensitivity, SmartLightTimer, SpeakerModel,
    SubOutLevel, EDIFIER_MFR_COMPANY_ID, HEADER_MAGIC_ED, M60_INPUT_GROUP, M60_MAX_VOLUME,
    M90_INPUT_GROUP, MR3_CALIBRATION_LEN, MR3_INPUT_GROUP,
};
use crate::simulator::SimulatedEdifierDevice;

const MAX_FRAME_LOGS: usize = 200;
const BLE_CONFIRMED_SCORE: u32 = 30;

#[derive(PartialEq, Eq)]
enum BtDeviceStatus {
    Connected,
    PairedDisconnected,
    Other,
}

#[derive(Debug, Clone)]
struct ClassicBtDevice {
    mac: String,
    name: String,
    connected: bool,
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn format_bt_mac_u64(mac: u64) -> String {
    format!(
        "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
        (mac >> 40) & 0xFF,
        (mac >> 32) & 0xFF,
        (mac >> 24) & 0xFF,
        (mac >> 16) & 0xFF,
        (mac >> 8) & 0xFF,
        mac & 0xFF
    )
}

#[cfg(target_os = "windows")]
fn list_win_paired_edifier(preferred_mac: Option<u64>) -> Vec<ClassicBtDevice> {
    use windows::Win32::Devices::Bluetooth::{
        BluetoothFindDeviceClose, BluetoothFindFirstDevice, BluetoothFindNextDevice,
        BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS,
    };
    use windows::Win32::Foundation::{BOOL, HANDLE};

    let mut results = Vec::new();
    unsafe {
        let search_params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
            fReturnAuthenticated: BOOL(1),
            fReturnRemembered: BOOL(1),
            fReturnUnknown: BOOL(0),
            fReturnConnected: BOOL(1),
            fIssueInquiry: BOOL(0),
            cTimeoutMultiplier: 0,
            hRadio: HANDLE::default(),
        };
        let mut device_info = BLUETOOTH_DEVICE_INFO {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
            ..Default::default()
        };
        let Ok(h_find) = BluetoothFindFirstDevice(&search_params, &mut device_info) else {
            return results;
        };
        loop {
            let mac_u64 = device_info.Address.Anonymous.ullLong;
            let is_paired = device_info.fRemembered.as_bool()
                || device_info.fAuthenticated.as_bool()
                || device_info.fConnected.as_bool();
            if is_paired && mac_u64 != 0 {
                let nul_pos = device_info
                    .szName
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(device_info.szName.len());
                let dev_name = String::from_utf16_lossy(&device_info.szName[..nul_pos])
                    .trim()
                    .to_string();
                let low = dev_name.to_ascii_lowercase();
                let is_pref = preferred_mac == Some(mac_u64);
                let is_edifier_audio = low.contains("edifier") && low != "edifier ble";
                if is_pref || is_edifier_audio {
                    results.push(ClassicBtDevice {
                        mac: format_bt_mac_u64(mac_u64),
                        name: if dev_name.is_empty() {
                            "EDIFIER Speaker".into()
                        } else {
                            dev_name
                        },
                        connected: device_info.fConnected.as_bool(),
                    });
                }
            }
            if BluetoothFindNextDevice(h_find, &mut device_info).is_err() {
                break;
            }
        }
        let _ = BluetoothFindDeviceClose(h_find);
    }
    results
}

#[cfg(target_os = "windows")]
fn find_win_bt_device(
    mac: u64,
) -> Option<windows::Win32::Devices::Bluetooth::BLUETOOTH_DEVICE_INFO> {
    use windows::Win32::Devices::Bluetooth::{
        BluetoothFindDeviceClose, BluetoothFindFirstDevice, BluetoothFindNextDevice,
        BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS,
    };
    use windows::Win32::Foundation::{BOOL, HANDLE};

    unsafe {
        let search_params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
            fReturnAuthenticated: BOOL(1),
            fReturnRemembered: BOOL(1),
            fReturnUnknown: BOOL(0),
            fReturnConnected: BOOL(1),
            fIssueInquiry: BOOL(0),
            cTimeoutMultiplier: 0,
            hRadio: HANDLE::default(),
        };
        let mut device_info = BLUETOOTH_DEVICE_INFO {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
            ..Default::default()
        };
        let Ok(h_find) = BluetoothFindFirstDevice(&search_params, &mut device_info) else {
            return None;
        };
        let mut matched = None;
        loop {
            if device_info.Address.Anonymous.ullLong == mac {
                matched = Some(device_info);
                break;
            }
            if BluetoothFindNextDevice(h_find, &mut device_info).is_err() {
                break;
            }
        }
        let _ = BluetoothFindDeviceClose(h_find);
        matched
    }
}

#[cfg(target_os = "windows")]
fn set_win_bt_audio_state(mac: u64, enable: bool) -> bool {
    use windows::core::GUID;
    use windows::Win32::Devices::Bluetooth::{
        BluetoothFindFirstRadio, BluetoothFindRadioClose, BluetoothSetServiceState,
        BLUETOOTH_FIND_RADIO_PARAMS, BLUETOOTH_SERVICE_DISABLE, BLUETOOTH_SERVICE_ENABLE,
    };
    use windows::Win32::Foundation::{CloseHandle, HANDLE};

    let Some(device_info) = find_win_bt_device(mac) else {
        return false;
    };
    let audio_sink_guid = GUID::from_u128(0x0000110b_0000_1000_8000_00805f9b34fb);
    let avrcp_guid = GUID::from_u128(0x0000110e_0000_1000_8000_00805f9b34fb);

    unsafe {
        let radio_params = BLUETOOTH_FIND_RADIO_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
        };
        let mut h_radio = HANDLE::default();
        if let Ok(h_radio_find) = BluetoothFindFirstRadio(&radio_params, &mut h_radio) {
            let _ = BluetoothFindRadioClose(h_radio_find);
        }

        let ok = if enable {
            let _ = BluetoothSetServiceState(
                h_radio,
                &device_info,
                &audio_sink_guid,
                BLUETOOTH_SERVICE_DISABLE,
            );
            let res = BluetoothSetServiceState(
                h_radio,
                &device_info,
                &audio_sink_guid,
                BLUETOOTH_SERVICE_ENABLE,
            );
            let _ = BluetoothSetServiceState(
                h_radio,
                &device_info,
                &avrcp_guid,
                BLUETOOTH_SERVICE_ENABLE,
            );
            res == 0
        } else {
            let res = BluetoothSetServiceState(
                h_radio,
                &device_info,
                &audio_sink_guid,
                BLUETOOTH_SERVICE_DISABLE,
            );
            let _ = BluetoothSetServiceState(
                h_radio,
                &device_info,
                &avrcp_guid,
                BLUETOOTH_SERVICE_DISABLE,
            );
            res == 0
        };

        if !h_radio.is_invalid() {
            let _ = CloseHandle(h_radio);
        }
        ok
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpeakerState {
    pub connected: bool,
    pub connecting: bool,
    pub demo_mode: bool,
    pub model: String,
    pub address: Option<String>,
    pub device_name: String,
    pub firmware: Option<String>,
    pub classic_mac: Option<String>,
    pub capabilities: Option<Capabilities>,
    pub input_source: String,
    pub input_settling: bool,
    pub volume: u8,
    pub max_volume: u8,
    pub eq_preset: String,
    pub custom_eq: CustomEqState,
    pub eq_calibration: Option<Mr3CalibrationDto>,
    pub ldac_mode: String,
    pub prompt_tone: bool,
    pub smart_light_timer: String,
    pub smart_light_sensitivity: String,
    pub sub_out_level: String,
    pub multipoint: bool,
    pub power_save: bool,
    pub timed_off_minutes: u16,
    pub channel_master: String,
    pub power_on_volume: String,
    pub paired_devices_max: u8,
    pub paired_devices_connected: u8,
    pub paired_devices: Vec<PairedBtDevice>,
    pub a2dp_state_code: Option<u8>,
    pub a2dp_state: String,
    pub audio_decoding_code: Option<u8>,
    pub audio_decoding: String,
    pub notice: Option<String>,
    pub last_error: Option<String>,
}

impl Default for SpeakerState {
    fn default() -> Self {
        Self {
            connected: false,
            connecting: false,
            demo_mode: false,
            model: SpeakerModel::M60.as_str().into(),
            address: None,
            device_name: "EDIFIER M60".into(),
            firmware: None,
            classic_mac: None,
            capabilities: None,
            input_source: "bluetooth".into(),
            input_settling: false,
            volume: 0,
            max_volume: M60_MAX_VOLUME,
            eq_preset: "music".into(),
            custom_eq: CustomEqState::default(),
            eq_calibration: None,
            ldac_mode: "disabled".into(),
            prompt_tone: true,
            smart_light_timer: "10s".into(),
            smart_light_sensitivity: "general".into(),
            sub_out_level: "medium".into(),
            multipoint: false,
            power_save: false,
            timed_off_minutes: 0,
            channel_master: "right".into(),
            power_on_volume: "range".into(),
            paired_devices_max: 0,
            paired_devices_connected: 0,
            paired_devices: Vec::new(),
            a2dp_state_code: None,
            a2dp_state: "unknown".into(),
            audio_decoding_code: None,
            audio_decoding: "Unknown".into(),
            notice: None,
            last_error: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameLogEntry {
    pub ts: String,
    pub direction: String,
    pub hex: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScannedDevice {
    pub address: String,
    pub name: String,
    pub rssi: Option<i16>,
    pub service_uuids: Vec<String>,
    pub manufacturer_data: HashMap<String, String>,
    pub is_edifier: bool,
    pub model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomEqBandInput {
    pub index: u8,
    pub gain_db: f64,
    #[serde(default)]
    pub freq: Option<u16>,
    #[serde(default)]
    pub q_raw: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawHexResponse {
    pub sent_hex: String,
    pub reply_hex: Option<String>,
}

pub type EventSink = Arc<dyn Fn(&str, serde_json::Value) + Send + Sync>;

struct ActiveBleLink {
    peripheral: Peripheral,
    write_char: Characteristic,
    notify_char: Characteristic,
    notify_task: JoinHandle<()>,
    disconnect_task: JoinHandle<()>,
}

struct BleGattSession {
    peripheral: Peripheral,
    actual_ble_addr: String,
    detected_model: SpeakerModel,
    notify_char: Characteristic,
    write_char: Characteristic,
    xor_key: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConnectMode {
    Manual,
    AutoReconnect,
    BackgroundProbe,
}

#[derive(Default)]
struct Tasks {
    poll: Option<JoinHandle<()>>,
    settle: Option<JoinHandle<()>>,
    reconnect: Option<JoinHandle<()>>,
}

pub struct BleController {
    state: Arc<Mutex<SpeakerState>>,
    adapter: Arc<AsyncMutex<Option<(Manager, Adapter)>>>,
    sim: Arc<Mutex<Option<SimulatedEdifierDevice>>>,
    link: Arc<Mutex<Option<ActiveBleLink>>>,
    reassembler: Arc<Mutex<FrameReassembler>>,
    cmd_lock: Arc<AsyncMutex<()>>,
    connect_lock: Arc<AsyncMutex<()>>,
    pending: Arc<Mutex<HashMap<(u8, u8), oneshot::Sender<Frame>>>>,
    frame_logs: Arc<Mutex<VecDeque<FrameLogEntry>>>,
    tasks: Arc<Mutex<Tasks>>,
    poll_cycle: Arc<Mutex<u64>>,
    event_sink: Mutex<Option<EventSink>>,
    xor_key: Mutex<Option<u8>>,
    last_emitted_json: Mutex<Option<String>>,
    auto_reconnect_enabled: AtomicBool,
    user_disconnected: AtomicBool,
    reconnect_address: Mutex<Option<String>>,
    saved_address: Mutex<Option<String>>,
    saved_classic_mac: Mutex<Option<String>>,
    suppress_auto_connect_until_bt_drop: AtomicBool,
}

impl BleController {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Arc::new(Mutex::new(SpeakerState::default())),
            adapter: Arc::new(AsyncMutex::new(None)),
            sim: Arc::new(Mutex::new(None)),
            link: Arc::new(Mutex::new(None)),
            reassembler: Arc::new(Mutex::new(FrameReassembler::new(true))),
            cmd_lock: Arc::new(AsyncMutex::new(())),
            connect_lock: Arc::new(AsyncMutex::new(())),
            pending: Arc::new(Mutex::new(HashMap::new())),
            frame_logs: Arc::new(Mutex::new(VecDeque::with_capacity(MAX_FRAME_LOGS))),
            tasks: Arc::new(Mutex::new(Tasks::default())),
            poll_cycle: Arc::new(Mutex::new(0)),
            event_sink: Mutex::new(None),
            xor_key: Mutex::new(None),
            last_emitted_json: Mutex::new(None),
            auto_reconnect_enabled: AtomicBool::new(true),
            user_disconnected: AtomicBool::new(false),
            reconnect_address: Mutex::new(None),
            saved_address: Mutex::new(None),
            saved_classic_mac: Mutex::new(None),
            suppress_auto_connect_until_bt_drop: AtomicBool::new(false),
        })
    }

    pub fn set_saved_address(&self, address: Option<String>) {
        let clean = address
            .map(|a| a.trim().to_string())
            .filter(|a| !a.is_empty());
        *self.saved_address.lock().unwrap() = clean;
    }

    pub fn set_saved_classic_mac(&self, mac: Option<String>) {
        let clean = mac
            .map(|m| m.trim().to_ascii_uppercase())
            .filter(|m| !m.is_empty());
        *self.saved_classic_mac.lock().unwrap() = clean;
    }

    pub fn saved_classic_mac(&self) -> Option<String> {
        self.saved_classic_mac.lock().unwrap().clone()
    }

    pub fn set_auto_reconnect(&self, enabled: bool) {
        self.auto_reconnect_enabled.store(enabled, Ordering::Relaxed);
        if !enabled {
            if let Some(h) = self.tasks.lock().unwrap().reconnect.take() {
                h.abort();
            }
        }
    }

    fn is_reconnect_task_running(&self) -> bool {
        self.tasks
            .lock()
            .unwrap()
            .reconnect
            .as_ref()
            .is_some_and(|h| !h.is_finished())
    }

    fn should_probe_direct_ble(
        auto_reconnect: bool,
        user_disconnected: bool,
        has_saved_addr: bool,
        active_or_recovering: bool,
    ) -> bool {
        auto_reconnect && !user_disconnected && has_saved_addr && !active_or_recovering
    }

    fn next_ble_probe_backoff(failures: u32) -> Duration {
        match failures {
            0 => Duration::from_secs(5),
            1 => Duration::from_secs(10),
            2 => Duration::from_secs(20),
            _ => Duration::from_secs(30),
        }
    }

    pub fn set_event_sink(&self, sink: EventSink) {
        *self.event_sink.lock().unwrap() = Some(sink);
    }

    pub fn snapshot(&self) -> SpeakerState {
        self.state.lock().unwrap().clone()
    }

    pub fn recent_logs(&self) -> Vec<FrameLogEntry> {
        self.frame_logs.lock().unwrap().iter().cloned().collect()
    }

    fn emit(&self, event_name: &str, payload: serde_json::Value) {
        if let Some(cb) = self.event_sink.lock().unwrap().clone() {
            cb(event_name, payload);
        }
    }

    fn emit_state(&self) {
        let snap = self.snapshot();
        if let Ok(val) = serde_json::to_value(&snap) {
            if let Ok(json) = serde_json::to_string(&val) {
                let mut prev = self.last_emitted_json.lock().unwrap();
                if prev.as_deref() == Some(json.as_str()) {
                    return;
                }
                *prev = Some(json);
            }
            self.emit("ble_state", val);
        }
    }

    fn record_log(&self, direction: &str, raw: &[u8], summary: String) -> FrameLogEntry {
        let entry = FrameLogEntry {
            ts: Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            direction: direction.to_string(),
            hex: to_hex_upper(raw),
            summary,
        };
        let mut guard = self.frame_logs.lock().unwrap();
        if guard.len() >= MAX_FRAME_LOGS {
            guard.pop_front();
        }
        guard.push_back(entry.clone());
        entry
    }

    fn current_model(&self) -> SpeakerModel {
        let model_str = self.state.lock().unwrap().model.clone();
        SpeakerModel::from_str(&model_str).unwrap_or(SpeakerModel::M60)
    }

    async fn reset_adapter_cache(&self) {
        *self.adapter.lock().await = None;
    }

    async fn get_ready_adapter(&self) -> Result<Adapter, String> {
        'outer: for attempt in 0..2 {
            let (adapter, was_cached) = {
                let mut guard = self.adapter.lock().await;
                if let Some((_, existing)) = guard.as_ref() {
                    (existing.clone(), true)
                } else {
                    let manager = Manager::new()
                        .await
                        .map_err(|e| format!("Failed to initialize Bluetooth manager: {e}"))?;
                    let adapters = manager
                        .adapters()
                        .await
                        .map_err(|e| format!("Failed to enumerate Bluetooth adapters: {e}"))?;
                    let first = adapters
                        .into_iter()
                        .next()
                        .ok_or_else(|| {
                            "No Bluetooth Low Energy adapter found on this system.".to_string()
                        })?;
                    *guard = Some((manager, first.clone()));
                    (first, false)
                }
            };

            // On macOS CoreBluetooth, CBCentralManager starts asynchronously in Unknown state;
            // calling start_scan before PoweredOn silently produces zero peripherals.
            let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
            loop {
                match adapter.adapter_state().await {
                    Ok(CentralState::PoweredOn) => return Ok(adapter),
                    Ok(CentralState::PoweredOff) => {
                        return Err(
                            "Bluetooth adapter is turned off. Enable Bluetooth and try again."
                                .into(),
                        );
                    }
                    Ok(state) => {
                        if tokio::time::Instant::now() >= deadline {
                            self.reset_adapter_cache().await;
                            #[cfg(target_os = "macos")]
                            return Err(format!(
                                "macOS Bluetooth adapter did not become ready (state: {state:?}). Ensure Bluetooth is enabled and allowed for Edifier Desktop in System Settings -> Privacy & Security -> Bluetooth."
                            ));
                            #[cfg(not(target_os = "macos"))]
                            return Err(format!(
                                "Bluetooth adapter is not ready (state: {state:?})."
                            ));
                        }
                    }
                    Err(err) => {
                        if was_cached && attempt == 0 {
                            self.reset_adapter_cache().await;
                            continue 'outer;
                        }
                        if tokio::time::Instant::now() >= deadline {
                            self.reset_adapter_cache().await;
                            return Err(format!("Failed to query Bluetooth adapter state: {err}"));
                        }
                    }
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
        }
        Err("Failed to initialize ready Bluetooth adapter.".into())
    }

    fn normalize_peripheral_id(raw: &str) -> String {
        let trimmed = raw.trim();
        if let Some(inner) = trimmed
            .strip_prefix("PeripheralId(")
            .and_then(|s| s.strip_suffix(')'))
        {
            inner.trim().to_string()
        } else {
            trimmed.to_string()
        }
    }

    fn peripheral_address_str(
        peripheral: &Peripheral,
        props: Option<&btleplug::api::PeripheralProperties>,
    ) -> String {
        let bd = props.map(|p| p.address).unwrap_or_else(|| peripheral.address());
        let bd_str = bd.to_string();
        if bd_str != "00:00:00:00:00:00" && !bd_str.is_empty() {
            bd_str
        } else {
            Self::normalize_peripheral_id(&peripheral.id().to_string())
        }
    }

    fn matches_address(
        target: &str,
        peripheral: &Peripheral,
        props: Option<&btleplug::api::PeripheralProperties>,
    ) -> bool {
        let want = Self::normalize_peripheral_id(target).to_ascii_lowercase();
        let addr = Self::peripheral_address_str(peripheral, props).to_ascii_lowercase();
        let id_str = Self::normalize_peripheral_id(&peripheral.id().to_string()).to_ascii_lowercase();
        let raw_bd = peripheral.address().to_string().to_ascii_lowercase();
        want == addr
            || want == id_str
            || (!raw_bd.is_empty() && raw_bd != "00:00:00:00:00:00" && want == raw_bd)
    }

    fn is_generic_ble_name(name: &str) -> bool {
        let low = name.trim().to_ascii_lowercase();
        low.is_empty()
            || low == "edifier ble"
            || low == "edifier speaker"
            || low == "edifier speaker (ble)"
            || low.starts_with("(unnamed")
    }

    pub async fn scan(&self, timeout_secs: f64, show_all: bool) -> Result<Vec<ScannedDevice>, String> {
        let adapter = self.get_ready_adapter().await?;
        let wait_secs = timeout_secs.clamp(1.0, 20.0);
        if let Err(e) = adapter.start_scan(ScanFilter::default()).await {
            self.reset_adapter_cache().await;
            return Err(format!("Failed to start BLE scan: {e}"));
        }
        tokio::time::sleep(Duration::from_secs_f64(wait_secs)).await;
        let _ = adapter.stop_scan().await;

        let peripherals = adapter
            .peripherals()
            .await
            .map_err(|e| format!("Failed to read scanned BLE peripherals: {e}"))?;

        let m60_adv = m60_adv_uuid();
        let m90_adv = m90_adv_uuid();
        let mr3_adv = mr3_adv_uuid();
        let m60_svc = m60_service_uuid();
        let m90_svc = m90_service_uuid();
        let mr3_svc = mr3_service_uuid();

        let mut by_addr: HashMap<String, (ScannedDevice, bool)> = HashMap::new();
        for p in peripherals {
            let props = p.properties().await.ok().flatten();
            let address = Self::peripheral_address_str(&p, props.as_ref());
            let name = props
                .as_ref()
                .and_then(|pr| pr.local_name.clone())
                .unwrap_or_default()
                .trim()
                .to_string();
            let rssi = props.as_ref().and_then(|pr| pr.rssi);
            let uuids: Vec<Uuid> = props
                .as_ref()
                .map(|pr| pr.services.clone())
                .unwrap_or_default();
            let uuid_strs: Vec<String> = uuids.iter().map(|u| u.to_string().to_ascii_lowercase()).collect();
            let mfr_data: HashMap<String, String> = props
                .as_ref()
                .map(|pr| {
                    pr.manufacturer_data
                        .iter()
                        .map(|(id, bytes)| (format!("0x{id:04X}"), to_hex_upper(bytes)))
                        .collect()
                })
                .unwrap_or_default();

            let low_name = name.to_ascii_lowercase();
            let is_m90 =
                low_name.contains("m90") || uuids.contains(&m90_adv) || uuids.contains(&m90_svc);
            let is_mr3 =
                low_name.contains("mr3") || uuids.contains(&mr3_adv) || uuids.contains(&mr3_svc);
            let is_m60 =
                low_name.contains("m60") || uuids.contains(&m60_adv) || uuids.contains(&m60_svc);
            let has_ble_service = Self::is_edifier_ble_candidate(props.as_ref());
            let is_edifier =
                low_name.contains("edifier") || is_m60 || is_m90 || is_mr3 || has_ble_service;

            if !show_all && !is_edifier {
                continue;
            }
            let model = if is_m90 {
                Some("m90".into())
            } else if is_mr3 {
                Some("mr3".into())
            } else if is_m60 {
                Some("m60".into())
            } else {
                None
            };

            let display_name = if !Self::is_generic_ble_name(&name) {
                name
            } else if is_m90 {
                "EDIFIER M90".into()
            } else if is_mr3 {
                "EDIFIER MR3".into()
            } else if is_m60 {
                "EDIFIER M60".into()
            } else if is_edifier {
                "EDIFIER Speaker".into()
            } else {
                "(Unnamed BLE device)".into()
            };

            let key = Self::normalize_peripheral_id(&address).to_ascii_lowercase();
            match by_addr.get_mut(&key) {
                Some((existing, existing_ble)) => {
                    if Self::is_generic_ble_name(&existing.name)
                        && !Self::is_generic_ble_name(&display_name)
                    {
                        existing.name = display_name;
                    }
                    for u in uuid_strs {
                        if !existing.service_uuids.contains(&u) {
                            existing.service_uuids.push(u);
                        }
                    }
                    existing.manufacturer_data.extend(mfr_data);
                    *existing_ble |= has_ble_service;
                    existing.is_edifier |= is_edifier;
                    if existing.model.is_none() {
                        existing.model = model;
                    }
                    existing.rssi = match (existing.rssi, rssi) {
                        (Some(a), Some(b)) => Some(a.max(b)),
                        (a @ Some(_), None) => a,
                        (None, b) => b,
                    };
                }
                None => {
                    by_addr.insert(
                        key,
                        (
                            ScannedDevice {
                                address,
                                name: display_name,
                                rssi,
                                service_uuids: uuid_strs,
                                manufacturer_data: mfr_data,
                                is_edifier,
                                model,
                            },
                            has_ble_service,
                        ),
                    );
                }
            }
        }

        let paired_classic = Self::list_paired_classic_edifier(None).await;

        let mut results: Vec<(ScannedDevice, bool)> = by_addr
            .into_values()
            .map(|(mut dev, has_ble)| {
                if Self::is_generic_ble_name(&dev.name) {
                    if dev.model.as_deref() == Some("m90") {
                        dev.name = "EDIFIER M90".into();
                    } else if dev.model.as_deref() == Some("mr3") {
                        dev.name = "EDIFIER MR3".into();
                    } else if dev.model.as_deref() == Some("m60") {
                        dev.name = "EDIFIER M60".into();
                    } else if dev.is_edifier {
                        dev.name = "EDIFIER Speaker".into();
                    } else {
                        dev.name = "(Unnamed BLE device)".into();
                    }
                }
                (dev, has_ble)
            })
            .collect();

        // Collapse Classic-only Edifier entries into live BLE Edifier entries so the
        // speaker never shows up twice (even when Classic BT and BLE use different MACs).
        let ble_edifiers: Vec<(Option<String>, String)> = results
            .iter()
            .filter(|(d, has_ble)| d.is_edifier && *has_ble)
            .map(|(d, _)| {
                (
                    d.model.clone(),
                    Self::normalize_peripheral_id(&d.address).to_ascii_lowercase(),
                )
            })
            .collect();

        if !ble_edifiers.is_empty() {
            let mut classic_hints: Vec<(Option<String>, String, String)> = Vec::new();
            results.retain(|(d, has_ble)| {
                if d.is_edifier && !*has_ble {
                    let matches_any = ble_edifiers.iter().any(|(bm, _)| {
                        bm == &d.model || bm.is_none() || d.model.is_none()
                    });
                    if matches_any {
                        classic_hints.push((d.model.clone(), d.name.clone(), d.address.clone()));
                        return false;
                    }
                }
                true
            });

            for (c_model, c_name, c_addr) in classic_hints {
                if let Some((ble_dev, _)) = results.iter_mut().find(|(d, has_ble)| {
                    d.is_edifier
                        && *has_ble
                        && (d.model == c_model || d.model.is_none() || c_model.is_none())
                }) {
                    if Self::is_generic_ble_name(&ble_dev.name)
                        && !Self::is_generic_ble_name(&c_name)
                    {
                        ble_dev.name = c_name;
                    }
                    if ble_dev.model.is_none() {
                        ble_dev.model = c_model;
                    }
                }
                if Self::is_bt_mac(&c_addr) && self.saved_classic_mac.lock().unwrap().is_none() {
                    self.set_saved_classic_mac(Some(c_addr));
                }
            }
        } else {
            // Speaker is not advertising BLE yet; ensure paired Classic Edifier speakers still appear once.
            for classic in &paired_classic {
                let c_key = Self::normalize_peripheral_id(&classic.mac).to_ascii_lowercase();
                let low = classic.name.to_ascii_lowercase();
                let c_model = if low.contains("m90") {
                    Some("m90".to_string())
                } else if low.contains("mr3") {
                    Some("mr3".to_string())
                } else if low.contains("m60") {
                    Some("m60".to_string())
                } else {
                    None
                };
                let already_present = results.iter().any(|(d, _)| {
                    Self::normalize_peripheral_id(&d.address).to_ascii_lowercase() == c_key
                        || (d.is_edifier
                            && c_model.is_some()
                            && d.model.as_deref() == c_model.as_deref())
                });
                if !already_present {
                    results.push((
                        ScannedDevice {
                            address: classic.mac.clone(),
                            name: classic.name.clone(),
                            rssi: None,
                            service_uuids: Vec::new(),
                            manufacturer_data: HashMap::new(),
                            is_edifier: true,
                            model: c_model,
                        },
                        false,
                    ));
                }
                if self.saved_classic_mac.lock().unwrap().is_none() {
                    self.set_saved_classic_mac(Some(classic.mac.clone()));
                }
            }
        }

        if let Some(first_classic) = paired_classic.first() {
            if self.saved_classic_mac.lock().unwrap().is_none() {
                self.set_saved_classic_mac(Some(first_classic.mac.clone()));
            }
        }

        results.sort_by(|(a, a_ble), (b, b_ble)| {
            b.is_edifier
                .cmp(&a.is_edifier)
                .then_with(|| b_ble.cmp(a_ble))
                .then_with(|| b.rssi.is_some().cmp(&a.rssi.is_some()))
                .then_with(|| b.rssi.unwrap_or(-999).cmp(&a.rssi.unwrap_or(-999)))
        });
        Ok(results.into_iter().map(|(dev, _)| dev).collect())
    }

    pub async fn set_demo_mode(self: &Arc<Self>, enabled: bool, model: &str) -> Result<SpeakerState, String> {
        if enabled {
            let m = SpeakerModel::from_str(model).map_err(|e| e.to_string())?;
            self.disconnect().await;
            *self.sim.lock().unwrap() = Some(SimulatedEdifierDevice::new(m));
            {
                let mut st = self.state.lock().unwrap();
                *st = SpeakerState {
                    connected: true,
                    demo_mode: true,
                    model: m.as_str().into(),
                    address: Some(format!("DEMO:{}:00:00:01", m.as_str().to_ascii_uppercase())),
                    device_name: m.default_device_name().into(),
                    max_volume: m.max_volume(),
                    eq_preset: m.default_eq_preset_label().into(),
                    custom_eq: CustomEqState {
                        format_byte: m.custom_eq_format_byte(),
                        bands: default_custom_eq_bands(m),
                        timestamp: None,
                        name: String::new(),
                    },
                    notice: Some(format!(
                        "Demo Mode active — interacting with an in-memory Edifier {} emulator.",
                        m.as_str().to_ascii_uppercase()
                    )),
                    ..SpeakerState::default()
                };
            }
            self.refresh_all().await?;
            return Ok(self.snapshot());
        }

        if self.state.lock().unwrap().demo_mode {
            *self.sim.lock().unwrap() = None;
            *self.state.lock().unwrap() = SpeakerState::default();
            self.emit_state();
        }
        Ok(self.snapshot())
    }

    fn is_edifier_ble_candidate(props: Option<&btleplug::api::PeripheralProperties>) -> bool {
        let Some(pr) = props else {
            return false;
        };
        let m60_adv = m60_adv_uuid();
        let m90_adv = m90_adv_uuid();
        let mr3_adv = mr3_adv_uuid();
        let m60_svc = m60_service_uuid();
        let m90_svc = m90_service_uuid();
        let mr3_svc = mr3_service_uuid();
        if pr
            .services
            .iter()
            .any(|u| {
                *u == m60_adv
                    || *u == m90_adv
                    || *u == mr3_adv
                    || *u == m60_svc
                    || *u == m90_svc
                    || *u == mr3_svc
            })
        {
            return true;
        }
        if pr.manufacturer_data.contains_key(&EDIFIER_MFR_COMPANY_ID) {
            return true;
        }
        pr.local_name.as_deref().is_some_and(|n| {
            let low = n.to_ascii_lowercase();
            low.contains("edifier") && low.contains("ble")
        })
    }

    fn ble_candidate_score(props: Option<&btleplug::api::PeripheralProperties>) -> u32 {
        let Some(pr) = props else {
            return 0;
        };
        let m60_adv = m60_adv_uuid();
        let m90_adv = m90_adv_uuid();
        let mr3_adv = mr3_adv_uuid();
        let m60_svc = m60_service_uuid();
        let m90_svc = m90_service_uuid();
        let mr3_svc = mr3_service_uuid();
        let mut score = 0u32;
        if pr.services.iter().any(|u| {
            *u == m60_adv
                || *u == m90_adv
                || *u == mr3_adv
                || *u == m60_svc
                || *u == m90_svc
                || *u == mr3_svc
        }) {
            score += 100;
        }
        if pr.manufacturer_data.contains_key(&EDIFIER_MFR_COMPANY_ID) {
            score += 50;
        }
        if pr.local_name.as_deref().is_some_and(|n| {
            let low = n.to_ascii_lowercase();
            low.contains("edifier") && low.contains("ble")
        }) {
            score += 30;
        }
        if pr.rssi.is_some() {
            score += 10;
        }
        score
    }

    async fn list_paired_classic_edifier(preferred_mac: Option<&str>) -> Vec<ClassicBtDevice> {
        #[cfg(target_os = "linux")]
        {
            let pref_clean = preferred_mac
                .map(|m| m.trim().to_ascii_uppercase())
                .filter(|m| Self::is_bt_mac(m));
            let mut candidates: Vec<(String, String)> = Vec::new();
            if let Ok(Ok(out)) = tokio::time::timeout(
                Duration::from_secs(5),
                tokio::process::Command::new("bluetoothctl")
                    .args(["devices"])
                    .output(),
            )
            .await
            {
                let text = String::from_utf8_lossy(&out.stdout);
                for raw in text.lines() {
                    if let Some(rest) = raw.trim().strip_prefix("Device ") {
                        if let Some((mac_raw, name_raw)) = rest.split_once(' ') {
                            let mac = mac_raw.trim().to_ascii_uppercase();
                            let name = name_raw.trim().to_string();
                            let low = name.to_ascii_lowercase();
                            let is_pref = pref_clean
                                .as_deref()
                                .is_some_and(|p| p.eq_ignore_ascii_case(&mac));
                            let is_edifier_name =
                                low.contains("edifier") && low != "edifier ble";
                            if Self::is_bt_mac(&mac) && (is_pref || is_edifier_name) {
                                candidates.push((mac, name));
                            }
                        }
                    }
                }
            }
            if let Some(pref) = pref_clean {
                if !candidates
                    .iter()
                    .any(|(m, _)| m.eq_ignore_ascii_case(&pref))
                {
                    candidates.push((pref, String::new()));
                }
            }

            let mut results = Vec::new();
            for (mac, hint_name) in candidates {
                let Ok(Ok(out)) = tokio::time::timeout(
                    Duration::from_secs(5),
                    tokio::process::Command::new("bluetoothctl")
                        .args(["info", &mac])
                        .output(),
                )
                .await
                else {
                    continue;
                };
                let text = String::from_utf8_lossy(&out.stdout);
                let mut paired = false;
                let mut bredr_paired = false;
                let mut connected = false;
                let mut has_audio_sink = false;
                let mut info_name = String::new();
                for raw in text.lines() {
                    let line = raw.trim();
                    if line == "Paired: yes" {
                        paired = true;
                    } else if line == "BREDR.Paired: yes" {
                        paired = true;
                        bredr_paired = true;
                    } else if line == "Connected: yes" || line == "BREDR.Connected: yes" {
                        connected = true;
                    } else if line.contains("0000110b-") || line.starts_with("UUID: Audio Sink") {
                        has_audio_sink = true;
                    } else if let Some(n) = line.strip_prefix("Name: ") {
                        info_name = n.trim().to_string();
                    } else if info_name.is_empty() {
                        if let Some(a) = line.strip_prefix("Alias: ") {
                            info_name = a.trim().to_string();
                        }
                    }
                }
                let final_name = if !info_name.is_empty() {
                    info_name
                } else if !hint_name.is_empty() {
                    hint_name
                } else {
                    "EDIFIER Speaker".to_string()
                };
                let low = final_name.to_ascii_lowercase();
                if paired && (!low.contains("ble") || bredr_paired || has_audio_sink) {
                    results.push(ClassicBtDevice {
                        mac,
                        name: final_name,
                        connected,
                    });
                }
            }
            results
        }

        #[cfg(target_os = "windows")]
        {
            let pref_u64 = preferred_mac.and_then(Self::parse_bt_mac_u64);
            tokio::task::spawn_blocking(move || list_win_paired_edifier(pref_u64))
                .await
                .unwrap_or_default()
        }

        #[cfg(target_os = "macos")]
        {
            let pref_arg = preferred_mac.unwrap_or("");
            let script = r#"
ObjC.import('IOBluetooth');
function run(argv) {
  var pref = String(argv[0] || '').toLowerCase().replace(/[:-]/g, '');
  var raw = $.IOBluetoothDevice.pairedDevices();
  var list = raw ? ObjC.unwrap(raw) : [];
  var out = [];
  for (var i = 0; i < list.length; i++) {
    var d = list[i];
    var name = String(ObjC.unwrap(d.name()) || '').trim();
    var addr = String(ObjC.unwrap(d.addressString()) || '').trim().toUpperCase().replace(/-/g, ':');
    var low = name.toLowerCase();
    var normAddr = addr.toLowerCase().replace(/[:-]/g, '');
    var isPref = pref.length === 12 && normAddr === pref;
    var isEdifier = low.indexOf('edifier') !== -1 && low !== 'edifier ble';
    if (addr && (isPref || isEdifier)) {
      out.push(addr + '\t' + (d.isConnected() ? '1' : '0') + '\t' + (name || 'EDIFIER Speaker'));
    }
  }
  return out.join('\n');
}
"#;
            let Ok(Ok(out)) = tokio::time::timeout(
                Duration::from_secs(5),
                tokio::process::Command::new("osascript")
                    .args(["-l", "JavaScript", "-e", script, pref_arg])
                    .output(),
            )
            .await
            else {
                return Vec::new();
            };
            let mut results = Vec::new();
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let mut parts = line.splitn(3, '\t');
                let Some(mac) = parts.next().map(str::trim).filter(|s| !s.is_empty()) else {
                    continue;
                };
                let connected = parts.next().map(str::trim) == Some("1");
                let name = parts
                    .next()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("EDIFIER Speaker");
                results.push(ClassicBtDevice {
                    mac: mac.to_string(),
                    name: name.to_string(),
                    connected,
                });
            }
            results
        }

        #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
        {
            let _ = preferred_mac;
            Vec::new()
        }
    }

    async fn resolve_classic_bt_target(&self, addr_hint: &str) -> Option<ClassicBtDevice> {
        let saved_classic = self.saved_classic_mac.lock().unwrap().clone();
        let pref = if Self::is_bt_mac(addr_hint) {
            Some(addr_hint)
        } else {
            saved_classic.as_deref()
        };
        let list = Self::list_paired_classic_edifier(pref).await;
        if list.is_empty() {
            return None;
        }
        if Self::is_bt_mac(addr_hint) {
            if let Some(m) = list
                .iter()
                .find(|d| d.mac.eq_ignore_ascii_case(addr_hint.trim()))
            {
                return Some(m.clone());
            }
        }
        if let Some(ref sc) = saved_classic {
            if let Some(m) = list.iter().find(|d| d.mac.eq_ignore_ascii_case(sc)) {
                return Some(m.clone());
            }
        }
        list.iter()
            .find(|d| d.connected)
            .cloned()
            .or_else(|| list.into_iter().next())
    }

    #[allow(dead_code)]
    fn parse_bt_mac_u64(addr: &str) -> Option<u64> {
        let trimmed = addr.trim();
        let parts: Vec<&str> = if trimmed.contains(':') {
            trimmed.split(':').collect()
        } else if trimmed.contains('-') {
            trimmed.split('-').collect()
        } else {
            return None;
        };
        if parts.len() != 6 {
            return None;
        }
        let mut val: u64 = 0;
        for part in parts {
            if part.len() != 2 || !part.chars().all(|c| c.is_ascii_hexdigit()) {
                return None;
            }
            let byte = u8::from_str_radix(part, 16).ok()?;
            val = (val << 8) | u64::from(byte);
        }
        Some(val)
    }

    #[allow(dead_code)]
    fn is_bt_mac(addr: &str) -> bool {
        Self::parse_bt_mac_u64(addr).is_some()
    }

    async fn bt_device_status(addr: &str) -> BtDeviceStatus {
        #[cfg(target_os = "linux")]
        {
            if !Self::is_bt_mac(addr) {
                return BtDeviceStatus::Other;
            }
            let Ok(Ok(out)) = tokio::time::timeout(
                Duration::from_secs(5),
                tokio::process::Command::new("bluetoothctl")
                    .args(["info", addr])
                    .output(),
            )
            .await
            else {
                return BtDeviceStatus::Other;
            };
            let text = String::from_utf8_lossy(&out.stdout);
            let mut paired = false;
            for raw in text.lines() {
                let line = raw.trim();
                if line == "Connected: yes" || line == "BREDR.Connected: yes" {
                    return BtDeviceStatus::Connected;
                }
                if line == "Paired: yes" || line == "BREDR.Paired: yes" {
                    paired = true;
                }
            }
            if paired {
                BtDeviceStatus::PairedDisconnected
            } else {
                BtDeviceStatus::Other
            }
        }

        #[cfg(target_os = "windows")]
        {
            let Some(mac) = Self::parse_bt_mac_u64(addr) else {
                return BtDeviceStatus::Other;
            };
            let Ok(res) = tokio::task::spawn_blocking(move || find_win_bt_device(mac)).await else {
                return BtDeviceStatus::Other;
            };
            match res {
                Some(info) => {
                    if info.fConnected.as_bool() {
                        BtDeviceStatus::Connected
                    } else if info.fRemembered.as_bool() || info.fAuthenticated.as_bool() {
                        BtDeviceStatus::PairedDisconnected
                    } else {
                        BtDeviceStatus::Other
                    }
                }
                None => BtDeviceStatus::Other,
            }
        }

        #[cfg(target_os = "macos")]
        {
            let script = r#"
ObjC.import('IOBluetooth');
function run(argv) {
  var target = String(argv[0] || '').toLowerCase().replace(/[:-]/g, '');
  var isMac = /^[0-9a-f]{12}$/.test(target);
  var raw = $.IOBluetoothDevice.pairedDevices();
  var list = raw ? ObjC.unwrap(raw) : [];
  var anyMatched = false;
  for (var i = 0; i < list.length; i++) {
    var d = list[i];
    var matched = isMac
      ? String(ObjC.unwrap(d.addressString()) || '').toLowerCase().replace(/[:-]/g, '') === target
      : String(ObjC.unwrap(d.name()) || '').toLowerCase().indexOf('edifier') !== -1;
    if (matched) {
      anyMatched = true;
      if (d.isConnected()) {
        return 'CONNECTED';
      }
    }
  }
  return anyMatched ? 'PAIRED_DISCONNECTED' : 'OTHER';
}
"#;
            let Ok(Ok(out)) = tokio::time::timeout(
                Duration::from_secs(5),
                tokio::process::Command::new("osascript")
                    .args(["-l", "JavaScript", "-e", script, addr])
                    .output(),
            )
            .await
            else {
                return BtDeviceStatus::Other;
            };
            let stdout = String::from_utf8_lossy(&out.stdout);
            match stdout.trim() {
                "CONNECTED" => BtDeviceStatus::Connected,
                "PAIRED_DISCONNECTED" => BtDeviceStatus::PairedDisconnected,
                _ => BtDeviceStatus::Other,
            }
        }

        #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
        {
            let _ = addr;
            BtDeviceStatus::Other
        }
    }

    async fn connect_bt_device(addr: &str) -> Result<(), String> {
        #[cfg(target_os = "linux")]
        {
            let _ = tokio::time::timeout(
                Duration::from_secs(12),
                tokio::process::Command::new("bluetoothctl")
                    .args(["connect", addr])
                    .output(),
            )
            .await;
        }

        #[cfg(target_os = "windows")]
        {
            if let Some(mac) = Self::parse_bt_mac_u64(addr) {
                let _ = tokio::time::timeout(
                    Duration::from_secs(12),
                    tokio::task::spawn_blocking(move || set_win_bt_audio_state(mac, true)),
                )
                .await;
            }
        }

        #[cfg(target_os = "macos")]
        {
            let script = r#"
ObjC.import('IOBluetooth');
function run(argv) {
  var target = String(argv[0] || '').toLowerCase().replace(/[:-]/g, '');
  var isMac = /^[0-9a-f]{12}$/.test(target);
  var raw = $.IOBluetoothDevice.pairedDevices();
  var list = raw ? ObjC.unwrap(raw) : [];
  for (var i = 0; i < list.length; i++) {
    var d = list[i];
    var matched = isMac
      ? String(ObjC.unwrap(d.addressString()) || '').toLowerCase().replace(/[:-]/g, '') === target
      : String(ObjC.unwrap(d.name()) || '').toLowerCase().indexOf('edifier') !== -1;
    if (matched) {
      d.openConnection();
    }
  }
}
"#;
            let _ = tokio::time::timeout(
                Duration::from_secs(12),
                tokio::process::Command::new("osascript")
                    .args(["-l", "JavaScript", "-e", script, addr])
                    .output(),
            )
            .await;
        }

        #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
        {
            let _ = addr;
        }

        for _ in 0..15 {
            if Self::bt_device_status(addr).await == BtDeviceStatus::Connected {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        Err(format!(
            "Could not connect to {addr} over Bluetooth. Please connect to the speaker in your system Bluetooth settings first, then click Connect."
        ))
    }

    async fn disconnect_bt_device(addr: &str) {
        #[cfg(target_os = "linux")]
        {
            if Self::is_bt_mac(addr) {
                let _ = tokio::time::timeout(
                    Duration::from_secs(8),
                    tokio::process::Command::new("bluetoothctl")
                        .args(["disconnect", addr])
                        .output(),
                )
                .await;
            }
        }

        #[cfg(target_os = "windows")]
        {
            if let Some(mac) = Self::parse_bt_mac_u64(addr) {
                let _ = tokio::time::timeout(
                    Duration::from_secs(8),
                    tokio::task::spawn_blocking(move || set_win_bt_audio_state(mac, false)),
                )
                .await;
            }
        }

        #[cfg(target_os = "macos")]
        {
            let script = r#"
ObjC.import('IOBluetooth');
function run(argv) {
  var target = String(argv[0] || '').toLowerCase().replace(/[:-]/g, '');
  var isMac = /^[0-9a-f]{12}$/.test(target);
  var raw = $.IOBluetoothDevice.pairedDevices();
  var list = raw ? ObjC.unwrap(raw) : [];
  for (var i = 0; i < list.length; i++) {
    var d = list[i];
    var matched = isMac
      ? String(ObjC.unwrap(d.addressString()) || '').toLowerCase().replace(/[:-]/g, '') === target
      : String(ObjC.unwrap(d.name()) || '').toLowerCase().indexOf('edifier') !== -1;
    if (matched && d.isConnected()) {
      d.closeConnection();
    }
  }
}
"#;
            let _ = tokio::time::timeout(
                Duration::from_secs(8),
                tokio::process::Command::new("osascript")
                    .args(["-l", "JavaScript", "-e", script, addr])
                    .output(),
            )
            .await;
        }

        #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
        {
            let _ = addr;
        }
    }

    async fn discover_edifier_service(
        peripheral: &Peripheral,
        attempts: usize,
    ) -> (Option<(Service, SpeakerModel)>, Option<String>, Vec<String>) {
        let m90_svc = m90_service_uuid();
        let mr3_svc = mr3_service_uuid();
        let m60_svc = m60_service_uuid();
        let mut found_service = None;
        let mut last_discover_err: Option<String> = None;
        let mut last_seen_uuids: Vec<String> = Vec::new();

        for attempt in 0..attempts {
            match peripheral.discover_services().await {
                Ok(()) => {
                    let services = peripheral.services();
                    last_seen_uuids = services
                        .iter()
                        .map(|s| s.uuid.to_string().to_ascii_lowercase())
                        .collect();
                    if let Some(s) = services.iter().find(|s| s.uuid == mr3_svc) {
                        found_service = Some((s.clone(), SpeakerModel::Mr3));
                        break;
                    }
                    if let Some(s) = services.iter().find(|s| s.uuid == m90_svc) {
                        found_service = Some((s.clone(), SpeakerModel::M90));
                        break;
                    }
                    if let Some(s) = services.iter().find(|s| s.uuid == m60_svc) {
                        found_service = Some((s.clone(), SpeakerModel::M60));
                        break;
                    }
                }
                Err(e) => {
                    last_discover_err = Some(e.to_string());
                }
            }
            if attempt + 1 < attempts {
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }
        (found_service, last_discover_err, last_seen_uuids)
    }

    async fn find_ble_peripheral(
        adapter: &Adapter,
        target_addr: &str,
        allow_edifier_ble_fallback: bool,
        scan_timeout: Duration,
    ) -> Result<Peripheral, String> {
        let mut best_exact: Option<(Peripheral, u32)> = None;
        let mut best_edifier_ble: Option<(Peripheral, u32)> = None;

        if let Ok(list) = adapter.peripherals().await {
            for p in list {
                let props = p.properties().await.ok().flatten();
                let score = Self::ble_candidate_score(props.as_ref());
                if Self::matches_address(target_addr, &p, props.as_ref())
                    && best_exact.as_ref().is_none_or(|(_, s)| score > *s)
                {
                    best_exact = Some((p.clone(), score));
                }
                if Self::is_edifier_ble_candidate(props.as_ref())
                    && score >= BLE_CONFIRMED_SCORE
                    && best_edifier_ble.as_ref().is_none_or(|(_, s)| score > *s)
                {
                    best_edifier_ble = Some((p, score));
                }
            }
        }

        if let Some((p, score)) = best_exact.as_ref() {
            if *score >= BLE_CONFIRMED_SCORE {
                return Ok(p.clone());
            }
        }

        adapter
            .start_scan(ScanFilter::default())
            .await
            .map_err(|e| format!("Failed to scan for {target_addr}: {e}"))?;
        let started = tokio::time::Instant::now();
        let deadline = started + scan_timeout;
        while tokio::time::Instant::now() < deadline {
            if let Ok(list) = adapter.peripherals().await {
                for p in list {
                    let props = p.properties().await.ok().flatten();
                    let score = Self::ble_candidate_score(props.as_ref());
                    if Self::matches_address(target_addr, &p, props.as_ref())
                        && best_exact.as_ref().is_none_or(|(_, s)| score > *s)
                    {
                        best_exact = Some((p.clone(), score));
                    }
                    if Self::is_edifier_ble_candidate(props.as_ref())
                        && score >= BLE_CONFIRMED_SCORE
                        && best_edifier_ble.as_ref().is_none_or(|(_, s)| score > *s)
                    {
                        best_edifier_ble = Some((p, score));
                    }
                }
            }
            if best_exact
                .as_ref()
                .is_some_and(|(_, s)| *s >= BLE_CONFIRMED_SCORE)
            {
                break;
            }
            if allow_edifier_ble_fallback
                && best_edifier_ble.is_some()
                && started.elapsed() >= Duration::from_secs(1)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        let _ = adapter.stop_scan().await;

        if let Some((p, score)) = best_exact.as_ref() {
            if *score >= BLE_CONFIRMED_SCORE {
                return Ok(p.clone());
            }
        }
        if allow_edifier_ble_fallback {
            if let Some((p, _)) = best_edifier_ble {
                return Ok(p);
            }
        }
        best_exact.map(|(p, _)| p).ok_or_else(|| {
            format!("Bluetooth device {target_addr} not found nearby. Click Scan first and make sure the speaker is awake.")
        })
    }

    async fn attempt_ble_connect(
        &self,
        adapter: &Adapter,
        clean_addr: &str,
        allow_ble_fallback: bool,
        scan_timeout: Duration,
    ) -> Result<BleGattSession, String> {
        let peripheral = match Self::find_ble_peripheral(
            adapter,
            clean_addr,
            allow_ble_fallback,
            scan_timeout,
        )
        .await
        {
            Ok(p) => p,
            Err(e) => {
                self.reset_adapter_cache().await;
                return Err(e);
            }
        };

        let props = peripheral.properties().await.ok().flatten();
        let actual_ble_addr = Self::peripheral_address_str(&peripheral, props.as_ref());
        let xor_key = props
            .as_ref()
            .and_then(|pr| pr.manufacturer_data.get(&EDIFIER_MFR_COMPANY_ID))
            .and_then(|d| extract_xor_key_from_mfr_data(d));

        let (found_service, last_discover_err, last_seen_uuids) =
            if !peripheral.is_connected().await.unwrap_or(false) {
                tokio::time::timeout(Duration::from_secs(15), peripheral.connect())
                    .await
                    .map_err(|_| format!("Timed out connecting to {actual_ble_addr}"))?
                    .map_err(|e| format!("Failed to connect to {actual_ble_addr}: {e}"))?;
                Self::discover_edifier_service(&peripheral, 6).await
            } else {
                let (svc, derr, seen) = Self::discover_edifier_service(&peripheral, 6).await;
                if svc.is_none() {
                    let _ = tokio::time::timeout(Duration::from_secs(10), peripheral.connect())
                        .await;
                    Self::discover_edifier_service(&peripheral, 4).await
                } else {
                    (svc, derr, seen)
                }
            };

        let Some((service, detected_model)) = found_service else {
            #[cfg(not(target_os = "linux"))]
            let _ = peripheral.disconnect().await;
            #[cfg(target_os = "linux")]
            if !Self::is_bt_mac(&actual_ble_addr) {
                let _ = peripheral.disconnect().await;
            }
            if let Some(err) = last_discover_err {
                if last_seen_uuids.is_empty() {
                    return Err(format!("Failed to discover GATT services: {err}"));
                }
            }
            let seen_desc = if last_seen_uuids.is_empty() {
                "0 GATT services".to_string()
            } else {
                format!("services: {}", last_seen_uuids.join(", "))
            };
            return Err(format!(
                "Connected to device ({seen_desc}), but none of the Edifier M60 (4809f601-...), M90 (48094503-...) or MR3 (4809f301-...) GATT services was exposed. Ensure you selected the BLE device (not a Classic-only audio entry), close the EDIFIER ConneX phone app (only 1 BLE connection is allowed), or wake the speaker by playing audio."
            ));
        };

        let n_uuid = notify_char_uuid();
        let w_uuid = write_char_uuid();
        let notify_char = service
            .characteristics
            .iter()
            .find(|c| c.uuid == n_uuid)
            .cloned();
        let write_char = service
            .characteristics
            .iter()
            .find(|c| c.uuid == w_uuid)
            .cloned();
        let (Some(notify_char), Some(write_char)) = (notify_char, write_char) else {
            let _ = peripheral.disconnect().await;
            return Err("Edifier GATT control characteristics (48090001/48090002) not found.".into());
        };

        Ok(BleGattSession {
            peripheral,
            actual_ble_addr,
            detected_model,
            notify_char,
            write_char,
            xor_key,
        })
    }

    pub async fn connect(self: &Arc<Self>, address: &str) -> Result<SpeakerState, String> {
        self.connect_inner(address, ConnectMode::Manual).await
    }

    async fn connect_inner(
        self: &Arc<Self>,
        address: &str,
        mode: ConnectMode,
    ) -> Result<SpeakerState, String> {
        let clean_addr = address.trim().to_string();
        if clean_addr.is_empty() {
            return Err("Bluetooth address is required.".into());
        }

        let Ok(_connect_guard) = self.connect_lock.try_lock() else {
            return Err("A Bluetooth connection attempt is already in progress.".into());
        };

        if mode != ConnectMode::Manual {
            let already_active = {
                let st = self.state.lock().unwrap();
                st.connected || st.demo_mode
            };
            if already_active {
                return Ok(self.snapshot());
            }
        }

        match mode {
            ConnectMode::Manual => {
                self.disconnect_inner(false).await;
                *self.sim.lock().unwrap() = None;
                self.user_disconnected.store(false, Ordering::Relaxed);
                self.suppress_auto_connect_until_bt_drop
                    .store(false, Ordering::Relaxed);
                *self.reconnect_address.lock().unwrap() = Some(clean_addr.clone());
                *self.last_emitted_json.lock().unwrap() = None;
                {
                    let mut st = self.state.lock().unwrap();
                    *st = SpeakerState {
                        connected: false,
                        connecting: true,
                        address: Some(clean_addr.clone()),
                        notice: Some(format!("Connecting to {clean_addr}...")),
                        ..SpeakerState::default()
                    };
                }
                self.emit_state();
            }
            ConnectMode::AutoReconnect => {
                self.disconnect_inner(true).await;
                *self.sim.lock().unwrap() = None;
                *self.reconnect_address.lock().unwrap() = Some(clean_addr.clone());
                *self.last_emitted_json.lock().unwrap() = None;
                {
                    let mut st = self.state.lock().unwrap();
                    *st = SpeakerState {
                        connected: false,
                        connecting: true,
                        address: Some(clean_addr.clone()),
                        notice: Some(format!("Reconnecting to {clean_addr}...")),
                        ..SpeakerState::default()
                    };
                }
                self.emit_state();
            }
            ConnectMode::BackgroundProbe => {
                // Keep idle UI state unchanged while probing in the background.
            }
        }

        let connect_result: Result<(), String> = async {
            let classic_target = self.resolve_classic_bt_target(&clean_addr).await;
            if let Some(ref classic) = classic_target {
                self.set_saved_classic_mac(Some(classic.mac.clone()));
            }

            let allow_ble_fallback = classic_target.is_some() || Self::is_bt_mac(&clean_addr);
            let has_classic_wake_fallback = mode == ConnectMode::Manual
                && classic_target.as_ref().is_some_and(|c| !c.connected);
            let direct_timeout = match mode {
                ConnectMode::Manual if has_classic_wake_fallback => Duration::from_secs(4),
                ConnectMode::Manual => Duration::from_secs(8),
                ConnectMode::AutoReconnect => Duration::from_secs(5),
                ConnectMode::BackgroundProbe => Duration::from_secs(4),
            };

            // Attempt 1: Connect directly over BLE without requiring Classic BT audio (keeps USB-C/AUX/HDMI untouched).
            let mut adapter = self.get_ready_adapter().await?;
            let direct_res = self
                .attempt_ble_connect(&adapter, &clean_addr, allow_ble_fallback, direct_timeout)
                .await;

            // Attempt 2: Only on manual connect, if direct BLE failed and Classic BT is disconnected,
            // wake the speaker's BLE radio via Classic Bluetooth and retry discovery.
            let session = match direct_res {
                Ok(sess) => sess,
                Err(direct_err) => {
                    let Some(classic) = classic_target.as_ref().filter(|_| {
                        mode == ConnectMode::Manual && has_classic_wake_fallback
                    }) else {
                        return Err(direct_err);
                    };

                    {
                        let mut st = self.state.lock().unwrap();
                        st.notice = Some(
                            "Speaker BLE not awake yet — connecting Bluetooth audio to wake BLE..."
                                .into(),
                        );
                    }
                    self.emit_state();

                    Self::connect_bt_device(&classic.mac).await?;

                    {
                        let mut st = self.state.lock().unwrap();
                        st.notice = Some("Bluetooth connected. Discovering speaker BLE...".into());
                    }
                    self.emit_state();

                    tokio::time::sleep(Duration::from_millis(1500)).await;
                    self.reset_adapter_cache().await;
                    adapter = self.get_ready_adapter().await?;
                    self.attempt_ble_connect(&adapter, &clean_addr, true, Duration::from_secs(8))
                        .await?
                }
            };

            if mode == ConnectMode::BackgroundProbe {
                let abort_probe = {
                    let st = self.state.lock().unwrap();
                    st.connected || st.demo_mode
                } || self.user_disconnected.load(Ordering::Relaxed)
                    || !self.auto_reconnect_enabled.load(Ordering::Relaxed);
                if abort_probe {
                    let _ = session.peripheral.disconnect().await;
                    return Err("Background probe aborted: session state changed.".into());
                }
            }

            let BleGattSession {
                peripheral,
                actual_ble_addr,
                detected_model,
                notify_char,
                write_char,
                xor_key,
            } = session;

            *self.xor_key.lock().unwrap() = xor_key;
            self.reassembler.lock().unwrap().set_xor_key(xor_key);
            self.reassembler.lock().unwrap().clear();

            if let Err(e) = peripheral.subscribe(&notify_char).await {
                let _ = peripheral.disconnect().await;
                return Err(format!("Failed to subscribe to BLE notifications: {e}"));
            }

            let mut notif_stream = peripheral.notifications().await.map_err(|e| {
                format!("Failed to open BLE notification stream: {e}")
            })?;
            let mut adapter_events = adapter.events().await.ok();
            let target_id = peripheral.id();

            let self_notif = Arc::clone(self);
            let notify_task = tokio::spawn(async move {
                while let Some(notif) = notif_stream.next().await {
                    self_notif.handle_notify_bytes(&notif.value);
                }
                self_notif.handle_unexpected_disconnect().await;
            });

            let self_disc = Arc::clone(self);
            let disconnect_task = tokio::spawn(async move {
                if let Some(ref mut events) = adapter_events {
                    while let Some(ev) = events.next().await {
                        if let CentralEvent::DeviceDisconnected(id) = ev {
                            if id == target_id {
                                self_disc.handle_unexpected_disconnect().await;
                                break;
                            }
                        }
                    }
                }
            });

            *self.link.lock().unwrap() = Some(ActiveBleLink {
                peripheral,
                write_char,
                notify_char,
                notify_task,
                disconnect_task,
            });

            *self.reconnect_address.lock().unwrap() = Some(actual_ble_addr.clone());
            {
                let mut st = self.state.lock().unwrap();
                st.connected = true;
                st.connecting = false;
                st.demo_mode = false;
                st.address = Some(actual_ble_addr);
                if let Some(ref c) = classic_target {
                    st.classic_mac = Some(c.mac.clone());
                }
                st.model = detected_model.as_str().into();
                st.max_volume = detected_model.max_volume();
                st.device_name = detected_model.default_device_name().into();
                st.eq_preset = detected_model.default_eq_preset_label().into();
                st.eq_calibration = None;
                st.custom_eq = CustomEqState {
                    format_byte: detected_model.custom_eq_format_byte(),
                    bands: default_custom_eq_bands(detected_model),
                    timestamp: None,
                    name: String::new(),
                };
                st.last_error = None;
                st.notice = Some(format!(
                    "Connected to Edifier {} over BLE.",
                    detected_model.as_str().to_ascii_uppercase()
                ));
            }
            self.emit_state();
            Ok(())
        }
        .await;

        if let Err(err) = connect_result {
            if mode != ConnectMode::BackgroundProbe {
                self.cleanup_link(false).await;
                {
                    let mut st = self.state.lock().unwrap();
                    st.connected = false;
                    st.connecting = false;
                    st.last_error = Some(err.clone());
                    st.notice = None;
                }
                self.emit_state();
            }
            return Err(err);
        }

        let _ = self.refresh_all().await;
        *self.poll_cycle.lock().unwrap() = 0;
        let self_poll = Arc::clone(self);
        let poll_handle = tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                let (connected, demo) = {
                    let st = self_poll.state.lock().unwrap();
                    (st.connected, st.demo_mode)
                };
                if !connected || demo {
                    break;
                }
                let _ = self_poll.sync_fast_state().await;
            }
        });
        self.tasks.lock().unwrap().poll = Some(poll_handle);

        Ok(self.snapshot())
    }

    async fn cleanup_link(&self, unsubscribe: bool) {
        {
            let mut tasks = self.tasks.lock().unwrap();
            if let Some(h) = tasks.poll.take() {
                h.abort();
            }
            if let Some(h) = tasks.settle.take() {
                h.abort();
            }
        }
        self.pending.lock().unwrap().clear();

        let link = self.link.lock().unwrap().take();
        if let Some(l) = link {
            l.notify_task.abort();
            l.disconnect_task.abort();
            if unsubscribe {
                let _ = l.peripheral.unsubscribe(&l.notify_char).await;
            }
            let _ = l.peripheral.disconnect().await;
        }
    }

    pub async fn disconnect(&self) -> SpeakerState {
        self.disconnect_inner(false).await
    }

    pub async fn disconnect_full(&self) -> SpeakerState {
        let (prev_addr, state_classic_mac) = {
            let st = self.state.lock().unwrap();
            (
                st.address
                    .clone()
                    .or_else(|| self.reconnect_address.lock().unwrap().clone()),
                st.classic_mac.clone(),
            )
        };
        let saved_classic = self.saved_classic_mac();
        self.suppress_auto_connect_until_bt_drop
            .store(true, Ordering::Relaxed);
        let st = self.disconnect_inner(false).await;
        // Only disconnect Classic Bluetooth if it is actually connected so USB-C/AUX/HDMI users are left undisturbed.
        let pref = state_classic_mac
            .as_deref()
            .or(saved_classic.as_deref())
            .or_else(|| prev_addr.as_deref().filter(|a| Self::is_bt_mac(a)));
        let classic_to_disconnect = Self::list_paired_classic_edifier(pref)
            .await
            .into_iter()
            .find(|d| d.connected)
            .map(|d| d.mac);
        if let Some(addr) = classic_to_disconnect {
            Self::disconnect_bt_device(&addr).await;
        }
        st
    }

    async fn disconnect_inner(&self, preserve_reconnect: bool) -> SpeakerState {
        if !preserve_reconnect {
            self.user_disconnected.store(true, Ordering::Relaxed);
            *self.reconnect_address.lock().unwrap() = None;
            if let Some(h) = self.tasks.lock().unwrap().reconnect.take() {
                h.abort();
            }
        }
        self.cleanup_link(true).await;
        *self.sim.lock().unwrap() = None;
        *self.xor_key.lock().unwrap() = None;
        self.reassembler.lock().unwrap().set_xor_key(None);
        *self.last_emitted_json.lock().unwrap() = None;
        *self.state.lock().unwrap() = SpeakerState::default();
        self.emit_state();
        self.snapshot()
    }

    fn start_auto_reconnect_loop(self: &Arc<Self>) {
        let mut tasks = self.tasks.lock().unwrap();
        if let Some(existing) = tasks.reconnect.as_ref() {
            if !existing.is_finished() {
                return;
            }
        }
        let self_arc = Arc::clone(self);
        tasks.reconnect = Some(tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(5)).await;
                let enabled = self_arc.auto_reconnect_enabled.load(Ordering::Relaxed);
                let user_disc = self_arc.user_disconnected.load(Ordering::Relaxed);
                let addr_opt = self_arc.reconnect_address.lock().unwrap().clone();
                let (connected, connecting, demo) = {
                    let st = self_arc.state.lock().unwrap();
                    (st.connected, st.connecting, st.demo_mode)
                };
                if !enabled || user_disc || connected || demo {
                    break;
                }
                if connecting {
                    continue;
                }
                let Some(addr) = addr_opt else {
                    break;
                };
                match self_arc.connect_inner(&addr, ConnectMode::AutoReconnect).await {
                    Ok(_) => break,
                    Err(_) => {
                        if !self_arc.auto_reconnect_enabled.load(Ordering::Relaxed)
                            || self_arc.user_disconnected.load(Ordering::Relaxed)
                        {
                            break;
                        }
                        {
                            let mut st = self_arc.state.lock().unwrap();
                            st.connected = false;
                            st.connecting = false;
                            st.last_error = None;
                            st.notice = Some(
                                "Speaker disconnected — waiting to auto-reconnect when it wakes..."
                                    .into(),
                            );
                        }
                        self_arc.emit_state();
                    }
                }
            }
            self_arc.tasks.lock().unwrap().reconnect = None;
        }));
    }

    pub async fn run_presence_watcher(self: Arc<Self>) {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let mut prev_bt_connected = false;
        let mut ble_probe_failures: u32 = 0;
        let mut next_ble_probe_at = tokio::time::Instant::now();

        loop {
            let auto_reconnect = self.auto_reconnect_enabled.load(Ordering::Relaxed);
            if !auto_reconnect {
                prev_bt_connected = false;
                ble_probe_failures = 0;
                tokio::time::sleep(Duration::from_secs(4)).await;
                continue;
            }

            let (connected, connecting, demo) = {
                let st = self.state.lock().unwrap();
                (st.connected, st.connecting, st.demo_mode)
            };
            let recovering = self.is_reconnect_task_running();
            if connected || connecting || demo || recovering {
                prev_bt_connected = connected;
                ble_probe_failures = 0;
                tokio::time::sleep(Duration::from_secs(4)).await;
                continue;
            }

            let saved_addr = self.saved_address.lock().unwrap().clone();
            let saved_classic = self.saved_classic_mac.lock().unwrap().clone();
            if saved_addr.is_none() && saved_classic.is_none() {
                prev_bt_connected = false;
                ble_probe_failures = 0;
                tokio::time::sleep(Duration::from_secs(4)).await;
                continue;
            }

            let pref = saved_classic
                .as_deref()
                .or_else(|| saved_addr.as_deref().filter(|a| Self::is_bt_mac(a)));
            let classic_list = Self::list_paired_classic_edifier(pref).await;
            let matched_classic = if let Some(ref sc) = saved_classic {
                classic_list
                    .iter()
                    .find(|d| d.mac.eq_ignore_ascii_case(sc))
                    .or_else(|| classic_list.iter().find(|d| d.connected))
                    .cloned()
            } else {
                classic_list
                    .iter()
                    .find(|d| d.connected)
                    .or_else(|| classic_list.first())
                    .cloned()
            };

            let classic_connected = match matched_classic.as_ref() {
                Some(c) => {
                    if saved_classic.is_none() {
                        self.set_saved_classic_mac(Some(c.mac.clone()));
                    }
                    c.connected
                }
                None => match saved_addr.as_deref() {
                    Some(addr) => Self::bt_device_status(addr).await == BtDeviceStatus::Connected,
                    None => false,
                },
            };

            if classic_connected {
                if self
                    .suppress_auto_connect_until_bt_drop
                    .load(Ordering::Relaxed)
                {
                    tokio::time::sleep(Duration::from_secs(4)).await;
                    continue;
                }

                if !prev_bt_connected {
                    tokio::time::sleep(Duration::from_millis(1500)).await;
                    // Fresh physical power-on over Classic BT clears a prior manual disconnect.
                    self.user_disconnected.store(false, Ordering::Relaxed);
                }
                prev_bt_connected = true;

                let still_idle = {
                    let st = self.state.lock().unwrap();
                    !(st.connected || st.connecting || st.demo_mode)
                } && !self.is_reconnect_task_running();
                if !self.auto_reconnect_enabled.load(Ordering::Relaxed)
                    || self
                        .suppress_auto_connect_until_bt_drop
                        .load(Ordering::Relaxed)
                    || !still_idle
                {
                    tokio::time::sleep(Duration::from_secs(4)).await;
                    continue;
                }

                let target_addr = match saved_addr.or_else(|| matched_classic.map(|c| c.mac)) {
                    Some(a) => a,
                    None => {
                        tokio::time::sleep(Duration::from_secs(4)).await;
                        continue;
                    }
                };

                self.reset_adapter_cache().await;
                match self
                    .connect_inner(&target_addr, ConnectMode::BackgroundProbe)
                    .await
                {
                    Ok(_) => {
                        ble_probe_failures = 0;
                        tokio::time::sleep(Duration::from_secs(4)).await;
                    }
                    Err(_) => {
                        tokio::time::sleep(Duration::from_secs(10)).await;
                    }
                }
                continue;
            }

            // Classic BT audio is closed (e.g., speaker is awake on USB-C / AUX / HDMI / Optical).
            prev_bt_connected = false;
            self.suppress_auto_connect_until_bt_drop
                .store(false, Ordering::Relaxed);

            let active_or_recovering = {
                let st = self.state.lock().unwrap();
                st.connected || st.connecting || st.demo_mode
            } || self.is_reconnect_task_running();
            let user_disc = self.user_disconnected.load(Ordering::Relaxed);
            if Self::should_probe_direct_ble(
                self.auto_reconnect_enabled.load(Ordering::Relaxed),
                user_disc,
                saved_addr.is_some(),
                active_or_recovering,
            ) && tokio::time::Instant::now() >= next_ble_probe_at
            {
                if let Some(ble_addr) = saved_addr.as_deref() {
                    match self
                        .connect_inner(ble_addr, ConnectMode::BackgroundProbe)
                        .await
                    {
                        Ok(_) => {
                            ble_probe_failures = 0;
                            next_ble_probe_at =
                                tokio::time::Instant::now() + Duration::from_secs(4);
                        }
                        Err(_) => {
                            let delay = Self::next_ble_probe_backoff(ble_probe_failures);
                            ble_probe_failures = ble_probe_failures.saturating_add(1);
                            next_ble_probe_at = tokio::time::Instant::now() + delay;
                        }
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(4)).await;
        }
    }

    async fn handle_unexpected_disconnect(self: &Arc<Self>) {
        let was_connected = {
            let st = self.state.lock().unwrap();
            st.connected && !st.demo_mode
        };
        if !was_connected && self.link.lock().unwrap().is_none() {
            return;
        }
        self.cleanup_link(false).await;
        let should_reconnect = self.auto_reconnect_enabled.load(Ordering::Relaxed)
            && !self.user_disconnected.load(Ordering::Relaxed)
            && self.reconnect_address.lock().unwrap().is_some();
        {
            let mut st = self.state.lock().unwrap();
            st.connected = false;
            st.connecting = false;
            st.notice = Some(if should_reconnect {
                "Speaker disconnected — waiting to auto-reconnect when it wakes...".into()
            } else {
                "BLE connection closed. If you switched LDAC or disconnected BT audio, reconnect once the speaker finishes restarting its link.".into()
            });
        }
        self.emit_state();
        if should_reconnect {
            self.start_auto_reconnect_loop();
        }
    }

    fn handle_notify_bytes(&self, raw: &[u8]) {
        let frames = self.reassembler.lock().unwrap().feed(raw);
        for frame in frames {
            self.process_incoming_frame(frame);
        }
    }

    fn process_incoming_frame(&self, frame: Frame) {
        let entry = self.record_log("RX", &frame.raw, describe_frame(&frame));
        if let Ok(val) = serde_json::to_value(&entry) {
            self.emit("frame_log", val);
        }
        let key = (frame.magic, frame.opcode);
        let waiter = self.pending.lock().unwrap().remove(&key);
        let unsolicited = waiter.is_none();

        let (state_changed, learned_classic) = {
            let mut st = self.state.lock().unwrap();
            let before = st.clone();
            Self::apply_frame_to_state(&mut st, &frame, unsolicited);
            let classic = if st.classic_mac != before.classic_mac {
                st.classic_mac.clone()
            } else {
                None
            };
            (*st != before, classic)
        };
        if let Some(mac) = learned_classic {
            self.set_saved_classic_mac(Some(mac));
        }

        if let Some(tx) = waiter {
            let _ = tx.send(frame);
        } else if state_changed {
            self.emit_state();
        }
    }

    fn apply_frame_to_state(state: &mut SpeakerState, frame: &Frame, unsolicited: bool) {
        let op = frame.opcode;
        let p = &frame.payload;
        let model = SpeakerModel::from_str(&state.model).unwrap_or(SpeakerModel::M60);

        if frame.magic == HEADER_MAGIC_ED {
            if (op == opcode::QUERY_SUB_OUT || op == opcode::SET_SUB_OUT) && !p.is_empty() {
                if let Ok(lvl) = decode_sub_out(p) {
                    state.sub_out_level = lvl.label().into();
                }
            }
            return;
        }

        match op {
            opcode::QUERY_NAME if !p.is_empty() => {
                state.device_name = decode_name(p);
            }
            opcode::QUERY_FIRMWARE if !p.is_empty() => {
                state.firmware = Some(decode_firmware(p));
            }
            opcode::QUERY_CLASSIC_MAC if !p.is_empty() => {
                state.classic_mac = Some(decode_classic_mac(p));
            }
            opcode::QUERY_CAPABILITIES if !p.is_empty() => {
                state.capabilities = Some(decode_capabilities(p));
            }
            opcode::QUERY_INPUT | opcode::SET_INPUT
                if p.len() >= 2
                    && (p[0] == M60_INPUT_GROUP
                        || p[0] == M90_INPUT_GROUP
                        || p[0] == MR3_INPUT_GROUP) =>
            {
                if let Ok(label) = decode_input_label(p, model) {
                    state.input_source = label.into();
                }
            }
            opcode::QUERY_VOLUME | opcode::SET_VOLUME => {
                if p.len() >= 2 {
                    if let Ok((max_v, cur_v)) = decode_volume(p) {
                        state.max_volume = if max_v > 0 { max_v } else { model.max_volume() };
                        state.volume = cur_v;
                    }
                } else if unsolicited && p.len() == 1 && p[0] <= state.max_volume {
                    state.volume = p[0];
                }
            }
            opcode::QUERY_EQ_PRESET if !p.is_empty() => {
                if let Ok(label) = decode_eq_preset_label(p, model) {
                    state.eq_preset = label.into();
                }
                if model == SpeakerModel::Mr3 && p.len() >= 1 + MR3_CALIBRATION_LEN {
                    if let Ok(cal) = Mr3Calibration::from_bytes(&p[1..1 + MR3_CALIBRATION_LEN]) {
                        state.eq_calibration = Some(cal.to_dto());
                    }
                }
            }
            opcode::SET_EQ_PRESET if unsolicited && p.len() == 1 => {
                if let Ok(label) = decode_eq_preset_label(p, model) {
                    state.eq_preset = label.into();
                }
            }
            opcode::QUERY_CUSTOM_EQ if p.len() >= 2 => {
                if let Ok(eq) = decode_custom_eq(p) {
                    state.custom_eq = eq;
                }
            }
            opcode::QUERY_LDAC if !p.is_empty() => {
                if let Ok(mode) = decode_ldac(p) {
                    state.ldac_mode = mode.label().into();
                }
            }
            opcode::QUERY_CODEC_M90 if !p.is_empty() => {
                if let Ok(mode) = decode_codec_m90(p) {
                    state.ldac_mode = mode.label().into();
                }
            }
            opcode::SET_CODEC_M90 if p.len() >= 2 && p[0] == 0x0F => {
                if let Ok(mode) = LdacMode::from_u8(p[1]) {
                    state.ldac_mode = mode.label().into();
                }
            }
            opcode::QUERY_PROMPT_TONE if !p.is_empty() => {
                if let Ok(en) = decode_prompt_tone(p) {
                    state.prompt_tone = en;
                }
            }
            opcode::QUERY_SMART_LIGHT | opcode::SET_SMART_LIGHT if p.len() >= 3 => {
                if let Ok((t, s)) = decode_smart_light(p) {
                    state.smart_light_timer = t.label().into();
                    state.smart_light_sensitivity = s.label().into();
                }
            }
            opcode::QUERY_MULTIPOINT if !p.is_empty() => {
                if let Ok(en) = decode_multipoint(p) {
                    state.multipoint = en;
                }
            }
            opcode::QUERY_POWER_SAVE if !p.is_empty() => {
                if let Ok(en) = decode_power_save(p) {
                    state.power_save = en;
                }
            }
            opcode::QUERY_TIMED_OFF if !p.is_empty() => {
                if let Ok(mins) = decode_timed_off(p) {
                    state.timed_off_minutes = mins;
                }
            }
            opcode::QUERY_A2DP_STATE if !p.is_empty() => {
                if let Ok((code, label)) = decode_a2dp_state(p) {
                    state.a2dp_state_code = Some(code);
                    state.a2dp_state = label;
                }
            }
            opcode::QUERY_AUDIO_DECODING if !p.is_empty() => {
                if let Ok((code, label)) = decode_audio_decoding(p) {
                    state.audio_decoding_code = Some(code);
                    state.audio_decoding = label;
                }
            }
            opcode::QUERY_CHANNEL if !p.is_empty() => {
                if let Ok(side) = decode_channel(p) {
                    state.channel_master = side.into();
                }
            }
            opcode::QUERY_POWER_ON_VOLUME | opcode::SET_POWER_ON_VOLUME if !p.is_empty() => {
                if let Ok(mode) = decode_power_on_volume(p) {
                    state.power_on_volume = mode.into();
                }
            }
            opcode::QUERY_PAIRING_RECORD if p.len() >= 2 => {
                if let Ok(rec) = decode_pairing_record(p) {
                    state.paired_devices_max = rec.max_connections;
                    state.paired_devices_connected = rec.connected_count;
                    state.paired_devices = rec.devices;
                }
            }
            opcode::CONNECT_PAIRED_DEVICE
            | opcode::DISCONNECT_PAIRED_DEVICE
            | opcode::FORGET_PAIRED_DEVICE
                if !p.is_empty() =>
            {
                if let Ok((_, label)) = decode_paired_action_status(p) {
                    match label {
                        "disable_hd_codec" => {
                            state.notice =
                                Some("Cannot connect paired BT device while HD codec is active.".into());
                        }
                        "enable_multipoint" => {
                            state.notice = Some(
                                "Another BT device is already connected (enable Multipoint first)."
                                    .into(),
                            );
                        }
                        "connected" => {
                            state.notice = Some("Paired Bluetooth device updated.".into());
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    async fn send_frame(
        &self,
        raw_frame: &[u8],
        expect_reply: bool,
        timeout_secs: f64,
        log_frame: bool,
    ) -> Result<Option<Frame>, String> {
        let (connected, demo_mode) = {
            let st = self.state.lock().unwrap();
            (st.connected, st.demo_mode)
        };
        if !connected {
            return Err("Speaker is not connected over BLE.".into());
        }

        let req = parse_frame(raw_frame).map_err(|e| e.to_string())?;
        let _guard = self.cmd_lock.lock().await;

        if log_frame {
            let log_entry = self.record_log("TX", raw_frame, describe_frame(&req));
            if let Ok(val) = serde_json::to_value(&log_entry) {
                self.emit("frame_log", val);
            }
        }

        if demo_mode {
            let replies = {
                let mut sim_guard = self.sim.lock().unwrap();
                let sim = sim_guard
                    .as_mut()
                    .ok_or_else(|| "Demo simulator is not initialized.".to_string())?;
                sim.handle_request(raw_frame)
            };
            let mut last_frame: Option<Frame> = None;
            for reply_bytes in replies {
                let parsed = self.reassembler.lock().unwrap().feed(&reply_bytes);
                for frame in parsed {
                    if log_frame {
                        let rx_entry = self.record_log("RX", &frame.raw, describe_frame(&frame));
                        if let Ok(val) = serde_json::to_value(&rx_entry) {
                            self.emit("frame_log", val);
                        }
                    }
                    {
                        let mut st = self.state.lock().unwrap();
                        Self::apply_frame_to_state(&mut st, &frame, false);
                    }
                    last_frame = Some(frame);
                }
            }
            return Ok(last_frame);
        }

        let (peripheral, write_char) = {
            let link_guard = self.link.lock().unwrap();
            let l = link_guard
                .as_ref()
                .ok_or_else(|| "BLE client is disconnected.".to_string())?;
            (l.peripheral.clone(), l.write_char.clone())
        };

        let pending_key = (req.magic, req.opcode);
        let rx_opt = if expect_reply {
            let (tx, rx) = oneshot::channel();
            self.pending.lock().unwrap().insert(pending_key, tx);
            Some(rx)
        } else {
            None
        };

        let wire_bytes: Vec<u8> = {
            let key = *self.xor_key.lock().unwrap();
            if let Some(k) = key {
                build_frame_with_xor(req.opcode, &req.payload, req.direction, req.magic, Some(k))
                    .map_err(|e| e.to_string())?
            } else {
                raw_frame.to_vec()
            }
        };

        if let Err(e) = peripheral
            .write(&write_char, &wire_bytes, WriteType::WithoutResponse)
            .await
        {
            self.pending.lock().unwrap().remove(&pending_key);
            return Err(format!("BLE GATT write failed: {e}"));
        }

        let Some(rx) = rx_opt else {
            return Ok(None);
        };

        match tokio::time::timeout(Duration::from_secs_f64(timeout_secs), rx).await {
            Ok(Ok(frame)) => Ok(Some(frame)),
            Ok(Err(_)) => {
                self.pending.lock().unwrap().remove(&pending_key);
                Err(format!(
                    "Waiter cancelled waiting for speaker reply to opcode 0x{:02X}",
                    req.opcode
                ))
            }
            Err(_) => {
                self.pending.lock().unwrap().remove(&pending_key);
                Err(format!(
                    "Timed out waiting for speaker reply to opcode 0x{:02X}",
                    req.opcode
                ))
            }
        }
    }

    pub async fn refresh_all(&self) -> Result<SpeakerState, String> {
        let (connected, model) = {
            let st = self.state.lock().unwrap();
            (
                st.connected,
                SpeakerModel::from_str(&st.model).unwrap_or(SpeakerModel::M60),
            )
        };
        if !connected {
            return Ok(self.snapshot());
        }

        let mut queries = vec![
            cmd_query_name(),
            cmd_query_firmware(),
            cmd_query_classic_mac(),
            cmd_query_capabilities(),
            cmd_query_input(),
            cmd_query_volume(),
            cmd_query_eq_preset(),
            cmd_query_custom_eq(),
            cmd_query_prompt_tone(),
            cmd_query_a2dp_state(),
            cmd_query_audio_decoding(),
        ];
        if model == SpeakerModel::M90 {
            queries.extend([
                cmd_query_codec_m90(),
                cmd_query_sub_out(),
                cmd_query_multipoint(),
                cmd_query_power_save(),
                cmd_query_timed_off(),
                cmd_query_channel(),
                cmd_query_power_on_volume(),
                cmd_query_pairing_record(),
            ]);
        } else if model == SpeakerModel::M60 {
            queries.extend([cmd_query_ldac(), cmd_query_smart_light()]);
        }

        for q in queries {
            if let Err(e) = self.send_frame(&q, true, 3.0, true).await {
                log::warn!("Query failed ({}): {}", to_hex_upper(&q), e);
            }
        }
        if model == SpeakerModel::M60 {
            let caps = self.state.lock().unwrap().capabilities.clone();
            if let Some(c) = caps {
                let mut extra = Vec::new();
                if c.channel_setting {
                    extra.push(cmd_query_channel());
                }
                if c.power_on_volume_memory {
                    extra.push(cmd_query_power_on_volume());
                }
                if c.pairing_record {
                    extra.push(cmd_query_pairing_record());
                }
                for q in extra {
                    let _ = self.send_frame(&q, true, 3.0, true).await;
                }
            }
        }
        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn sync_fast_state(&self) -> bool {
        let (connected, input_settling, model) = {
            let st = self.state.lock().unwrap();
            (
                st.connected,
                st.input_settling,
                SpeakerModel::from_str(&st.model).unwrap_or(SpeakerModel::M60),
            )
        };
        if !connected || input_settling || self.cmd_lock.try_lock().is_err() {
            return false;
        }

        let before = self.snapshot();
        let mut queries = vec![
            cmd_query_volume(),
            cmd_query_input(),
            cmd_query_eq_preset(),
            cmd_query_audio_decoding(),
        ];
        {
            let mut cycle = self.poll_cycle.lock().unwrap();
            if *cycle % 5 == 0 {
                queries.push(cmd_query_a2dp_state());
                if model == SpeakerModel::M90 {
                    queries.extend([
                        cmd_query_sub_out(),
                        cmd_query_multipoint(),
                        cmd_query_power_save(),
                        cmd_query_timed_off(),
                    ]);
                } else if model == SpeakerModel::M60 {
                    queries.push(cmd_query_smart_light());
                }
            }
            *cycle += 1;
        }

        for q in queries {
            if !self.state.lock().unwrap().connected {
                return false;
            }
            let _ = self.send_frame(&q, true, 2.0, false).await;
        }

        let after = self.snapshot();
        if after != before {
            self.emit_state();
            return true;
        }
        false
    }

    pub async fn set_volume(&self, level: i32) -> Result<SpeakerState, String> {
        let model = self.current_model();
        let max_v = {
            let st = self.state.lock().unwrap();
            if st.max_volume > 0 {
                st.max_volume
            } else {
                model.max_volume()
            }
        };
        let clamped = level.clamp(0, max_v as i32) as u8;
        let frame = cmd_set_volume(clamped, max_v).map_err(|e| e.to_string())?;
        self.send_frame(&frame, true, 4.0, true).await?;
        self.state.lock().unwrap().volume = clamped;
        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn step_volume(&self, delta: i32) -> Result<SpeakerState, String> {
        let cur = self.state.lock().unwrap().volume as i32;
        self.set_volume(cur + delta).await
    }

    pub async fn set_input(self: &Arc<Self>, source: &str) -> Result<SpeakerState, String> {
        let model = self.current_model();
        let (code, label) = match model {
            SpeakerModel::Mr3 => {
                return Err(
                    "Input switching is not supported on Edifier MR3 yet: only Bluetooth is verified."
                        .into(),
                );
            }
            SpeakerModel::M90 => {
                let s = M90InputSource::from_str(source).map_err(|e| e.to_string())?;
                (s as u8, s.label())
            }
            SpeakerModel::M60 => {
                let s = InputSource::from_str(source).map_err(|e| e.to_string())?;
                (s as u8, s.label())
            }
        };

        let frame = cmd_set_input_code(code, model);
        self.send_frame(&frame, true, 4.0, true).await?;

        let demo_mode = {
            let mut st = self.state.lock().unwrap();
            st.input_source = label.into();
            st.input_settling = !st.demo_mode;
            st.notice = Some(if st.demo_mode {
                format!("Switched input to {}.", label.to_ascii_uppercase())
            } else {
                format!(
                    "Switching input to {} (settling ~2.5s)...",
                    label.to_ascii_uppercase()
                )
            });
            st.demo_mode
        };
        self.emit_state();

        if demo_mode {
            let _ = self.send_frame(&cmd_query_input(), true, 4.0, true).await;
            let _ = self
                .send_frame(&cmd_query_audio_decoding(), true, 4.0, true)
                .await;
            let _ = self
                .send_frame(&cmd_query_a2dp_state(), true, 4.0, true)
                .await;
            self.emit_state();
        } else {
            let mut tasks = self.tasks.lock().unwrap();
            if let Some(prev) = tasks.settle.take() {
                prev.abort();
            }
            let self_settle = Arc::clone(self);
            tasks.settle = Some(tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(2600)).await;
                if self_settle.state.lock().unwrap().connected {
                    let _ = self_settle
                        .send_frame(&cmd_query_input(), true, 3.0, true)
                        .await;
                    let _ = self_settle
                        .send_frame(&cmd_query_audio_decoding(), true, 3.0, true)
                        .await;
                    let _ = self_settle
                        .send_frame(&cmd_query_a2dp_state(), true, 3.0, true)
                        .await;
                    {
                        let mut st = self_settle.state.lock().unwrap();
                        st.input_settling = false;
                        st.notice = None;
                    }
                    self_settle.emit_state();
                }
            }));
        }

        Ok(self.snapshot())
    }

    pub async fn send_playback(&self, action: &str) -> Result<SpeakerState, String> {
        let act = PlaybackAction::from_str(action).map_err(|e| e.to_string())?;
        self.send_frame(&cmd_playback(act), false, 4.0, true).await?;
        Ok(self.snapshot())
    }

    /// Ask the MR3 for its EQ mode byte and 6 Acoustic Tuning bytes right now (never stale).
    async fn read_mr3_eq(&self) -> Result<(u8, [u8; MR3_CALIBRATION_LEN]), String> {
        let reply = self
            .send_frame(&cmd_query_eq_preset(), true, 4.0, true)
            .await?;
        let Some(frame) = reply else {
            return Err(
                "Could not read the MR3's EQ mode and calibration, so nothing was written.".into(),
            );
        };
        if frame.payload.len() != 1 + MR3_CALIBRATION_LEN {
            return Err(
                "Could not read the MR3's EQ mode and calibration, so nothing was written.".into(),
            );
        }
        let mut cal = [0u8; MR3_CALIBRATION_LEN];
        cal.copy_from_slice(&frame.payload[1..1 + MR3_CALIBRATION_LEN]);
        Ok((frame.payload[0], cal))
    }

    async fn mr3_calibration_for_write(&self) -> Result<[u8; MR3_CALIBRATION_LEN], String> {
        let (_mode, raw_cal) = self.read_mr3_eq().await?;
        // Echo the speaker's own values, never a leftover reset flag or 0 Hz cutoff.
        let cleaned = Mr3Calibration::from_bytes(&raw_cal)
            .and_then(|c| c.updated(None, None, None, None, false))
            .map_err(|e| e.to_string())?;
        Ok(cleaned.to_bytes())
    }

    fn refuse_on_mr3(&self, feature: &str) -> Result<(), String> {
        if self.current_model() == SpeakerModel::Mr3 {
            return Err(format!("{feature} is not available on Edifier MR3."));
        }
        Ok(())
    }

    pub async fn set_eq_preset(&self, preset: &str) -> Result<SpeakerState, String> {
        let model = self.current_model();
        let (label, is_custom, frame) = match model {
            SpeakerModel::Mr3 => {
                let p = Mr3EqPreset::from_str(preset).map_err(|e| e.to_string())?;
                let cal = self.mr3_calibration_for_write().await?;
                let f = cmd_set_mr3_eq_preset(p, &cal).map_err(|e| e.to_string())?;
                (p.label(), p == Mr3EqPreset::Custom, f)
            }
            SpeakerModel::M90 => {
                let p = M90EqPreset::from_str(preset).map_err(|e| e.to_string())?;
                (
                    p.label(),
                    p == M90EqPreset::Custom,
                    cmd_set_eq_preset_code(p as u8),
                )
            }
            SpeakerModel::M60 => {
                let p = EqPreset::from_str(preset).map_err(|e| e.to_string())?;
                (
                    p.label(),
                    p == EqPreset::Customized,
                    cmd_set_eq_preset_code(p as u8),
                )
            }
        };
        self.send_frame(&frame, true, 4.0, true).await?;
        self.state.lock().unwrap().eq_preset = label.into();
        let _ = self.send_frame(&cmd_query_eq_preset(), true, 4.0, true).await;
        if is_custom {
            let _ = self.send_frame(&cmd_query_custom_eq(), true, 4.0, true).await;
        }
        self.emit_state();
        Ok(self.snapshot())
    }

    /// MR3 Acoustic Tuning: re-send the current EQ mode together with updated room-compensation bytes.
    pub async fn set_eq_calibration(
        &self,
        low_cutoff_hz: Option<i32>,
        slope_db: Option<i32>,
        acoustic_space_db: Option<i32>,
        desktop_control: Option<bool>,
        reset_low_cutoff: bool,
    ) -> Result<SpeakerState, String> {
        if self.current_model() != SpeakerModel::Mr3 {
            return Err("Acoustic tuning is only available on Edifier MR3.".into());
        }
        let (mode_byte, raw_cal) = self.read_mr3_eq().await?;
        let mode = Mr3EqPreset::from_u8(mode_byte).map_err(|_| {
            format!(
                "The speaker reports EQ mode {mode_byte}, which this app doesn't know, so Acoustic Tuning was left unchanged."
            )
        })?;
        let updated = Mr3Calibration::from_bytes(&raw_cal)
            .and_then(|c| {
                c.updated(
                    low_cutoff_hz,
                    slope_db,
                    acoustic_space_db,
                    desktop_control,
                    reset_low_cutoff,
                )
            })
            .map_err(|e| e.to_string())?;
        let frame = cmd_set_mr3_eq_preset(mode, &updated.to_bytes()).map_err(|e| e.to_string())?;
        self.send_frame(&frame, true, 4.0, true).await?;
        let _ = self.send_frame(&cmd_query_eq_preset(), true, 4.0, true).await;
        self.emit_state();
        Ok(self.snapshot())
    }

    async fn ensure_customized_preset(&self) -> Result<(), String> {
        let (model, cur_preset) = {
            let st = self.state.lock().unwrap();
            (
                SpeakerModel::from_str(&st.model).unwrap_or(SpeakerModel::M60),
                st.eq_preset.clone(),
            )
        };
        let target_label = match model {
            SpeakerModel::Mr3 => Mr3EqPreset::Custom.label(),
            SpeakerModel::M90 => M90EqPreset::Custom.label(),
            SpeakerModel::M60 => EqPreset::Customized.label(),
        };
        if cur_preset != target_label {
            let frame = match model {
                SpeakerModel::Mr3 => {
                    let cal = self.mr3_calibration_for_write().await?;
                    cmd_set_mr3_eq_preset(Mr3EqPreset::Custom, &cal).map_err(|e| e.to_string())?
                }
                SpeakerModel::M90 => cmd_set_eq_preset_code(M90EqPreset::Custom as u8),
                SpeakerModel::M60 => cmd_set_eq_preset_code(EqPreset::Customized as u8),
            };
            self.send_frame(&frame, true, 4.0, true).await?;
            self.state.lock().unwrap().eq_preset = target_label.into();
        }
        Ok(())
    }

    pub async fn set_custom_eq_band(
        &self,
        index: u8,
        gain_db: f64,
        freq: Option<u16>,
        q_raw: Option<u8>,
    ) -> Result<SpeakerState, String> {
        let model = self.current_model();
        let max_idx: u8 = if model.uses_nine_band_eq() { 8 } else { 5 };
        if index > max_idx {
            return Err(format!(
                "{} custom EQ supports band indices 0..{max_idx}",
                model.as_str().to_ascii_uppercase()
            ));
        }

        self.ensure_customized_preset().await?;
        let effective_freq = if model == SpeakerModel::Mr3 {
            None
        } else {
            freq
        };

        let updated = {
            let mut st = self.state.lock().unwrap();
            if st.custom_eq.bands.len() <= max_idx as usize {
                st.custom_eq.bands = default_custom_eq_bands(model);
            }
            let cur = &st.custom_eq.bands[index as usize];
            EqBand::from_db(
                index,
                effective_freq.unwrap_or(cur.freq),
                gain_db,
                q_raw.unwrap_or(cur.q_raw),
                cur.filter_raw,
            )
        };

        let frame = cmd_set_custom_eq_band(&updated, model).map_err(|e| e.to_string())?;
        self.send_frame(&frame, true, 4.0, true).await?;
        self.state.lock().unwrap().custom_eq.bands[index as usize] = updated;
        if effective_freq.is_some() || q_raw.is_some() {
            // Re-read 0x43 so hardware-enforced defaults (e.g. M60 FW 2.4.1 resetting q_raw to 0x07) reflect accurately.
            let _ = self.send_frame(&cmd_query_custom_eq(), true, 4.0, true).await;
        }
        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn apply_custom_eq_all(
        &self,
        bands: Vec<CustomEqBandInput>,
        name: Option<String>,
    ) -> Result<SpeakerState, String> {
        let model = self.current_model();
        let max_idx: u8 = if model.uses_nine_band_eq() { 8 } else { 5 };
        self.ensure_customized_preset().await?;

        {
            let mut st = self.state.lock().unwrap();
            if st.custom_eq.bands.len() <= max_idx as usize {
                st.custom_eq.bands = default_custom_eq_bands(model);
            }
        }

        for item in bands {
            if item.index > max_idx {
                continue;
            }
            let updated = {
                let st = self.state.lock().unwrap();
                let cur = &st.custom_eq.bands[item.index as usize];
                let band_freq = if model == SpeakerModel::Mr3 {
                    cur.freq
                } else {
                    item.freq.unwrap_or(cur.freq)
                };
                EqBand::from_db(
                    item.index,
                    band_freq,
                    item.gain_db,
                    item.q_raw.unwrap_or(cur.q_raw),
                    cur.filter_raw,
                )
            };
            let frame = cmd_set_custom_eq_band(&updated, model).map_err(|e| e.to_string())?;
            self.send_frame(&frame, true, 4.0, true).await?;
            self.state.lock().unwrap().custom_eq.bands[item.index as usize] = updated;
        }

        // The MR3's 0x43 reply carries no profile name, so skip the 0x47 write.
        if model != SpeakerModel::Mr3 {
            if let Some(ref eq_name) = name {
                let ts = Utc::now().timestamp().max(0) as u32;
                let meta = cmd_set_custom_eq_meta(eq_name, ts);
                self.send_frame(&meta, true, 4.0, true).await?;
                self.state.lock().unwrap().custom_eq.name = eq_name.clone();
            }
        }

        let _ = self.send_frame(&cmd_query_custom_eq(), true, 4.0, true).await;
        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn set_smart_light(&self, timer: &str, sensitivity: &str) -> Result<SpeakerState, String> {
        self.refuse_on_mr3("Smart Touch Light")?;
        if self.current_model() == SpeakerModel::M90 {
            return Err("Smart Touch Light settings apply only to Edifier M60.".into());
        }
        let t = SmartLightTimer::from_str(timer).map_err(|e| e.to_string())?;
        let s = SmartLightSensitivity::from_str(sensitivity).map_err(|e| e.to_string())?;
        self.send_frame(&cmd_set_smart_light(t, s), true, 4.0, true)
            .await?;
        {
            let mut st = self.state.lock().unwrap();
            st.smart_light_timer = t.label().into();
            st.smart_light_sensitivity = s.label().into();
        }
        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn set_prompt_tone(&self, enabled: bool) -> Result<SpeakerState, String> {
        self.send_frame(&cmd_set_prompt_tone(enabled), true, 4.0, true)
            .await?;
        self.state.lock().unwrap().prompt_tone = enabled;
        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn set_ldac(&self, mode: &str) -> Result<SpeakerState, String> {
        self.refuse_on_mr3("LDAC")?;
        let m = LdacMode::from_str(mode).map_err(|e| e.to_string())?;
        let model = self.current_model();
        self.state.lock().unwrap().ldac_mode = m.label().into();

        if model == SpeakerModel::M90 {
            let notice = match self
                .send_frame(&cmd_set_codec_m90(m, 0x00), true, 3.0, true)
                .await
            {
                Ok(_) => {
                    let _ = self.send_frame(&cmd_query_codec_m90(), true, 2.0, true).await;
                    "M90 LDAC codec preference sent. Note: changing LDAC mode may restart the speaker's Bluetooth link."
                }
                Err(_) => "M90 LDAC command sent. Reconnect Bluetooth if the link restarted.",
            };
            self.state.lock().unwrap().notice = Some(notice.into());
            self.emit_state();
            return Ok(self.snapshot());
        }

        let notice = match self.send_frame(&cmd_set_ldac(m), true, 3.0, true).await {
            Ok(_) => {
                let _ = self.send_frame(&cmd_query_ldac(), true, 2.0, true).await;
                let _ = self
                    .send_frame(&cmd_query_smart_light(), true, 2.0, true)
                    .await;
                "LDAC preference updated. Note: smart-light sensitivity may reset after LDAC changes."
            }
            Err(_) => {
                "LDAC command sent. The M60 may drop Bluetooth briefly to apply the codec; reconnect via Bluetooth if the link closed."
            }
        };
        self.state.lock().unwrap().notice = Some(notice.into());
        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn set_sub_out(&self, level: &str) -> Result<SpeakerState, String> {
        if self.current_model() != SpeakerModel::M90 {
            return Err("Sub Out level control is only supported on Edifier M90.".into());
        }
        let lvl = SubOutLevel::from_str(level).map_err(|e| e.to_string())?;
        self.send_frame(&cmd_set_sub_out(lvl), true, 4.0, true)
            .await?;
        self.state.lock().unwrap().sub_out_level = lvl.label().into();
        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn set_multipoint(&self, enabled: bool) -> Result<SpeakerState, String> {
        if self.current_model() != SpeakerModel::M90 {
            return Err("Bluetooth multipoint is only supported on Edifier M90.".into());
        }
        self.send_frame(&cmd_set_multipoint(enabled), true, 4.0, true)
            .await?;
        let _ = self
            .send_frame(&cmd_query_multipoint(), true, 4.0, true)
            .await;
        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn set_power_save(&self, enabled: bool) -> Result<SpeakerState, String> {
        if self.current_model() != SpeakerModel::M90 {
            return Err("Power-save mode is only supported on Edifier M90.".into());
        }
        self.send_frame(&cmd_set_power_save(enabled), true, 4.0, true)
            .await?;
        let _ = self
            .send_frame(&cmd_query_power_save(), true, 4.0, true)
            .await;
        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn set_timed_off(&self, minutes: u16) -> Result<SpeakerState, String> {
        if self.current_model() != SpeakerModel::M90 {
            return Err("Timed power-off is only supported on Edifier M90.".into());
        }
        let frame = if minutes == 0 {
            cmd_cancel_timed_off()
        } else {
            cmd_set_timed_off(minutes)
        };
        self.send_frame(&frame, true, 4.0, true).await?;
        let _ = self
            .send_frame(&cmd_query_timed_off(), true, 4.0, true)
            .await;
        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn power_off_device(&self) -> Result<SpeakerState, String> {
        let model = self.current_model();
        if !matches!(model, SpeakerModel::M90 | SpeakerModel::Mr3) {
            return Err(
                "Remote BLE shutdown (0xCE) is only supported on Edifier M90 and MR3.".into(),
            );
        }
        let label = model.as_str().to_ascii_uppercase();
        let _ = self
            .send_frame(&cmd_power_off_device(), false, 4.0, true)
            .await;
        if self.state.lock().unwrap().demo_mode {
            self.state.lock().unwrap().notice = Some(format!(
                "Sent {label} shutdown command (0xCE) to emulator. On real hardware, the speaker powers off immediately."
            ));
            self.emit_state();
            return Ok(self.snapshot());
        }
        let mut st = self.disconnect().await;
        st.notice = Some(format!("Sent shutdown command (0xCE) to Edifier {label}."));
        self.state.lock().unwrap().notice = st.notice.clone();
        self.emit_state();
        Ok(st)
    }

    pub async fn rename_device(&self, name: &str) -> Result<SpeakerState, String> {
        // The MR3 reports a set-name type with unknown length limit.
        self.refuse_on_mr3("Renaming")?;
        let frame = cmd_set_name(name).map_err(|e| e.to_string())?;
        self.send_frame(&frame, true, 4.0, true).await?;
        let _ = self.send_frame(&cmd_query_name(), true, 4.0, true).await;
        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn disconnect_bt_audio(&self) -> Result<SpeakerState, String> {
        if self.current_model() == SpeakerModel::M90 {
            return Err(
                "Classic BT audio disconnect (0xCD) is not supported on Edifier M90. Use Paired Bluetooth Devices instead."
                    .into(),
            );
        }
        let _ = self
            .send_frame(&cmd_disconnect_bt_audio(), false, 4.0, true)
            .await;
        {
            let mut st = self.state.lock().unwrap();
            st.a2dp_state = "closed".into();
            st.a2dp_state_code = Some(0x03);
            st.notice = Some(
                "Sent Bluetooth audio disconnect (0xCD). Reconnect from OS Bluetooth settings when needed."
                    .into(),
            );
        }
        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn set_channel_master(&self, side: &str) -> Result<SpeakerState, String> {
        self.refuse_on_mr3("Channel master selection")?;
        let frame = cmd_set_channel(side).map_err(|e| e.to_string())?;
        self.send_frame(&frame, true, 4.0, true).await?;
        let _ = self.send_frame(&cmd_query_channel(), true, 4.0, true).await;
        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn set_power_on_volume(&self, mode: &str) -> Result<SpeakerState, String> {
        self.refuse_on_mr3("Power-on volume")?;
        let frame = cmd_set_power_on_volume(mode).map_err(|e| e.to_string())?;
        self.send_frame(&frame, true, 4.0, true).await?;
        let _ = self
            .send_frame(&cmd_query_power_on_volume(), true, 4.0, true)
            .await;
        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn refresh_paired_devices(&self) -> Result<SpeakerState, String> {
        self.refuse_on_mr3("The Bluetooth pairing list")?;
        self.send_frame(&cmd_query_pairing_record(), true, 4.0, true)
            .await?;
        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn connect_paired_device(&self, mac: &str) -> Result<SpeakerState, String> {
        self.refuse_on_mr3("The Bluetooth pairing list")?;
        let frame = cmd_connect_paired_device(mac).map_err(|e| e.to_string())?;
        self.send_frame(&frame, true, 4.0, true).await?;
        let _ = self
            .send_frame(&cmd_query_pairing_record(), true, 4.0, true)
            .await;
        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn disconnect_paired_device(&self, mac: &str) -> Result<SpeakerState, String> {
        self.refuse_on_mr3("The Bluetooth pairing list")?;
        let frame = cmd_disconnect_paired_device(mac).map_err(|e| e.to_string())?;
        self.send_frame(&frame, true, 4.0, true).await?;
        let _ = self
            .send_frame(&cmd_query_pairing_record(), true, 4.0, true)
            .await;
        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn forget_paired_device(&self, mac: &str) -> Result<SpeakerState, String> {
        self.refuse_on_mr3("The Bluetooth pairing list")?;
        let frame = cmd_forget_paired_device(mac).map_err(|e| e.to_string())?;
        self.send_frame(&frame, true, 4.0, true).await?;
        let _ = self
            .send_frame(&cmd_query_pairing_record(), true, 4.0, true)
            .await;
        self.emit_state();
        Ok(self.snapshot())
    }

    pub async fn send_raw_hex(
        &self,
        hex_str: &str,
        expect_reply: bool,
        auto_checksum: bool,
    ) -> Result<RawHexResponse, String> {
        let cleaned: String = hex_str
            .replace(',', " ")
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        if cleaned.is_empty() || cleaned.len() % 2 != 0 {
            return Err("Raw hex input must contain an even number of hex nibbles.".into());
        }
        let mut raw = Vec::with_capacity(cleaned.len() / 2);
        for i in (0..cleaned.len()).step_by(2) {
            let byte = u8::from_str_radix(&cleaned[i..i + 2], 16)
                .map_err(|_| format!("Invalid hex byte {:?}", &cleaned[i..i + 2]))?;
            raw.push(byte);
        }
        if auto_checksum {
            if raw.len() < 5 {
                return Err(ProtocolError::Invalid(
                    "Need at least 5 bytes (AA EC OP LEN_HI LEN_LO) to append checksum.".into(),
                )
                .to_string());
            }
            raw.push(compute_checksum(&raw));
        }

        let reply = self.send_frame(&raw, expect_reply, 3.0, true).await?;
        self.emit_state();
        Ok(RawHexResponse {
            sent_hex: to_hex_upper(&raw),
            reply_hex: reply.map(|f| f.hex_str()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn demo_m60_controls_and_physical_button_sync() {
        let ctrl = BleController::new();
        let st = ctrl.set_demo_mode(true, "m60").await.unwrap();
        assert!(st.connected);
        assert!(st.demo_mode);
        assert_eq!(st.model, "m60");
        assert_eq!(st.max_volume, 16);

        let st = ctrl.set_volume(12).await.unwrap();
        assert_eq!(st.volume, 12);

        let st = ctrl.set_input("aux").await.unwrap();
        assert_eq!(st.input_source, "aux");

        let st = ctrl.set_custom_eq_band(2, 2.5, Some(1000), None).await.unwrap();
        assert_eq!(st.eq_preset, "customized");
        assert!((st.custom_eq.bands[2].gain_db - 2.5).abs() < 0.01);

        // Simulate physical volume knob / source change inside device
        {
            let mut guard = ctrl.sim.lock().unwrap();
            let sim = guard.as_mut().unwrap();
            sim.volume = 5;
            sim.input_code = InputSource::Bluetooth as u8;
        }
        assert!(ctrl.sync_fast_state().await);
        let synced = ctrl.snapshot();
        assert_eq!(synced.volume, 5);
        assert_eq!(synced.input_source, "bluetooth");

        let raw = ctrl
            .send_raw_hex("AA EC 66 00 00", true, true)
            .await
            .unwrap();
        assert_eq!(raw.sent_hex, "AA EC 66 00 00 FC");
        assert!(raw.reply_hex.is_some());
    }

    #[test]
    fn normalizes_corebluetooth_peripheral_ids() {
        assert_eq!(
            BleController::normalize_peripheral_id("PeripheralId(A1B2C3D4-1111-2222-3333-445566778899)"),
            "A1B2C3D4-1111-2222-3333-445566778899"
        );
        assert_eq!(
            BleController::normalize_peripheral_id("  a1b2c3d4-1111-2222-3333-445566778899 "),
            "a1b2c3d4-1111-2222-3333-445566778899"
        );
    }

    #[tokio::test]
    async fn demo_m90_exclusive_controls_and_guards() {
        let ctrl = BleController::new();
        let st = ctrl.set_demo_mode(true, "m90").await.unwrap();
        assert_eq!(st.model, "m90");
        assert_eq!(st.max_volume, 50);
        assert_eq!(st.custom_eq.bands.len(), 9);

        let st = ctrl.set_volume(38).await.unwrap();
        assert_eq!(st.volume, 38);

        let st = ctrl.set_input("hdmi").await.unwrap();
        assert_eq!(st.input_source, "hdmi");

        let st = ctrl.set_sub_out("high").await.unwrap();
        assert_eq!(st.sub_out_level, "high");

        let st = ctrl.set_multipoint(true).await.unwrap();
        assert!(st.multipoint);

        let st = ctrl.set_power_save(false).await.unwrap();
        assert!(!st.power_save);

        let st = ctrl.set_timed_off(45).await.unwrap();
        assert_eq!(st.timed_off_minutes, 45);

        let st = ctrl.set_timed_off(0).await.unwrap();
        assert_eq!(st.timed_off_minutes, 0);

        // Smart light is M60-only
        assert!(ctrl.set_smart_light("10s", "general").await.is_err());

        // Switch back to M60 -> M90 controls rejected
        let _ = ctrl.set_demo_mode(true, "m60").await.unwrap();
        assert!(ctrl.set_sub_out("low").await.is_err());
        assert!(ctrl.set_multipoint(true).await.is_err());
    }

    #[tokio::test]
    async fn demo_mr3_controls_calibration_and_safety_guards() {
        let ctrl = BleController::new();
        let st = ctrl.set_demo_mode(true, "mr3").await.unwrap();
        assert_eq!(st.model, "mr3");
        assert_eq!(st.device_name, "EDIFIER MR3");
        assert_eq!(st.max_volume, 30);
        assert_eq!(st.eq_preset, "custom");
        assert_eq!(st.custom_eq.bands.len(), 9);
        assert_eq!(st.eq_calibration.as_ref().unwrap().low_cutoff_hz, 35);
        assert_eq!(st.eq_calibration.as_ref().unwrap().slope_db, 24);
        assert!(st.capabilities.as_ref().unwrap().power_off);
        assert!(st.capabilities.as_ref().unwrap().a2dp_disconnect);
        assert!(!st.capabilities.as_ref().unwrap().smart_light);
        assert_eq!(st.ldac_mode, "disabled");
        assert!(st.paired_devices.is_empty());

        // Switching EQ modes echoes calibration bytes intact.
        {
            let mut guard = ctrl.sim.lock().unwrap();
            guard.as_mut().unwrap().eq_calibration = [0x01, 0x00, 0x28, 0x02, 0x03, 0x01];
        }
        for mode in ["monitor", "music", "custom"] {
            let st = ctrl.set_eq_preset(mode).await.unwrap();
            assert_eq!(st.eq_preset, mode);
            let sim_cal = ctrl.sim.lock().unwrap().as_ref().unwrap().eq_calibration;
            assert_eq!(sim_cal, [0x01, 0x00, 0x28, 0x02, 0x03, 0x01]);
        }

        // Acoustic tuning updates only requested fields and supports reset.
        let st = ctrl
            .set_eq_calibration(Some(60), None, None, Some(true), false)
            .await
            .unwrap();
        assert_eq!(st.eq_calibration.as_ref().unwrap().low_cutoff_hz, 60);
        assert_eq!(st.eq_calibration.as_ref().unwrap().slope_db, 18);
        assert!(st.eq_calibration.as_ref().unwrap().desktop_control);
        let st = ctrl
            .set_eq_calibration(None, None, None, None, true)
            .await
            .unwrap();
        assert_eq!(st.eq_calibration.as_ref().unwrap().low_cutoff_hz, 35);
        assert_eq!(st.eq_calibration.as_ref().unwrap().slope_db, 24);

        // Invalid calibration values and unknown EQ mode byte are refused.
        assert!(ctrl.set_eq_calibration(Some(22), None, None, None, false).await.is_err());
        {
            let mut guard = ctrl.sim.lock().unwrap();
            guard.as_mut().unwrap().eq_preset_code = 3;
        }
        assert!(ctrl.set_eq_calibration(None, Some(6), None, None, false).await.is_err());
        assert_eq!(ctrl.sim.lock().unwrap().as_ref().unwrap().eq_preset_code, 3);
        let st = ctrl.set_eq_preset("music").await.unwrap();
        assert_eq!(st.eq_preset, "music");

        // Fixed centres on MR3 custom EQ.
        let st = ctrl.set_custom_eq_band(8, -3.0, Some(999), None).await.unwrap();
        assert_eq!(st.custom_eq.bands[8].freq, 16000);
        assert!((st.custom_eq.bands[8].gain_db - (-3.0)).abs() < 0.01);

        // Unsupported MR3 commands are refused.
        assert!(ctrl.set_input("usb").await.is_err());
        assert!(ctrl.set_smart_light("10s", "general").await.is_err());
        assert!(ctrl.set_ldac("96khz").await.is_err());
        assert!(ctrl.set_sub_out("high").await.is_err());
        assert!(ctrl.set_multipoint(true).await.is_err());
        assert!(ctrl.set_power_save(true).await.is_err());
        assert!(ctrl.set_timed_off(30).await.is_err());
        assert!(ctrl.set_channel_master("left").await.is_err());
        assert!(ctrl.set_power_on_volume("restore").await.is_err());
        assert!(ctrl.refresh_paired_devices().await.is_err());
        assert!(ctrl.connect_paired_device("AA:BB:CC:DD:EE:FF").await.is_err());
        assert!(ctrl.disconnect_paired_device("AA:BB:CC:DD:EE:FF").await.is_err());
        assert!(ctrl.forget_paired_device("AA:BB:CC:DD:EE:FF").await.is_err());
        assert!(ctrl.rename_device("Desk").await.is_err());

        // Supported MR3 extras.
        let st = ctrl.set_prompt_tone(false).await.unwrap();
        assert!(!st.prompt_tone);
        let st = ctrl.disconnect_bt_audio().await.unwrap();
        assert_eq!(st.a2dp_state, "closed");
        let st = ctrl.power_off_device().await.unwrap();
        assert!(st.notice.unwrap().contains("MR3"));
    }

    #[tokio::test]
    async fn concurrent_connect_attempt_is_rejected_without_disturbing_session() {
        let ctrl = BleController::new();
        let demo = ctrl.set_demo_mode(true, "m60").await.unwrap();
        assert!(demo.connected);
        assert!(demo.demo_mode);

        let _guard = ctrl.connect_lock.lock().await;
        let err = ctrl.connect("AA:BB:CC:DD:EE:FF").await.unwrap_err();
        assert!(err.contains("already in progress"), "unexpected err: {err}");

        let after = ctrl.snapshot();
        assert!(after.connected);
        assert!(after.demo_mode);
        assert_eq!(after.model, "m60");
    }

    #[test]
    fn direct_ble_probe_policy_and_backoff() {
        assert!(BleController::should_probe_direct_ble(true, false, true, false));
        assert!(!BleController::should_probe_direct_ble(false, false, true, false));
        assert!(!BleController::should_probe_direct_ble(true, true, true, false));
        assert!(!BleController::should_probe_direct_ble(true, false, false, false));
        assert!(!BleController::should_probe_direct_ble(true, false, true, true));

        assert_eq!(BleController::next_ble_probe_backoff(0), Duration::from_secs(5));
        assert_eq!(BleController::next_ble_probe_backoff(1), Duration::from_secs(10));
        assert_eq!(BleController::next_ble_probe_backoff(2), Duration::from_secs(20));
        assert_eq!(BleController::next_ble_probe_backoff(3), Duration::from_secs(30));
        assert_eq!(BleController::next_ble_probe_backoff(99), Duration::from_secs(30));
    }
}
