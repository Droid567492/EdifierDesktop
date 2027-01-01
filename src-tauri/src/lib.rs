//! Tauri v2 application bootstrap, IPC commands, tray integration, and background services.

pub mod autostart;
pub mod ble_client;
pub mod hotkeys;
pub mod presets_store;
pub mod protocol;
pub mod simulator;
pub mod updater;
pub mod usb_audio;
pub mod version;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

use crate::autostart::{is_autostart_enabled, set_autostart};
use crate::ble_client::{
    BleController, CustomEqBandInput, FrameLogEntry, RawHexResponse, ScannedDevice, SpeakerState,
};
use crate::hotkeys::{HotkeySink, VolumeHotkeyBridge};
use crate::presets_store::{PresetsStore, SavedEqProfile, SettingsSnapshot};
use crate::updater::{UpdateManager, UpdateState};
use crate::usb_audio::{UsbAudioManager, UsbAudioStatus};

#[derive(Debug, Clone, Serialize)]
pub struct EnrichedSettings {
    #[serde(flatten)]
    pub base: SettingsSnapshot,
    pub hotkey_active: bool,
    pub hotkey_mode: Option<String>,
    pub hotkey_error: Option<String>,
    pub autostart_enabled: bool,
    pub autostart_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppSnapshot {
    pub ble_state: SpeakerState,
    pub usb_state: UsbAudioStatus,
    pub saved_eq_presets: Vec<SavedEqProfile>,
    pub settings: EnrichedSettings,
    pub update_state: UpdateState,
    pub recent_logs: Vec<FrameLogEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DevicesResponse {
    pub devices: Vec<ScannedDevice>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BleResponse {
    pub ble_state: SpeakerState,
}

#[derive(Debug, Clone, Serialize)]
pub struct PresetsResponse {
    pub presets: Vec<SavedEqProfile>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SaveEqProfileResponse {
    pub preset: SavedEqProfile,
    pub presets: Vec<SavedEqProfile>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UsbResponse {
    pub usb_state: UsbAudioStatus,
}

#[derive(Debug, Clone, Serialize)]
pub struct SettingsResponse {
    pub settings: EnrichedSettings,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateResponse {
    pub update_state: UpdateState,
}

pub struct AppContext {
    pub store: Arc<PresetsStore>,
    pub ble: Arc<BleController>,
    pub usb: Arc<UsbAudioManager>,
    pub updater: Arc<UpdateManager>,
    pub hotkeys: Mutex<Option<Arc<VolumeHotkeyBridge>>>,
    pub last_usb_snapshot: Mutex<Option<UsbAudioStatus>>,
    pub saved_mute_restore_vol: Mutex<u8>,
    pub app_handle: Mutex<Option<AppHandle>>,
}

impl AppContext {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            store: Arc::new(PresetsStore::open(None)),
            ble: BleController::new(),
            usb: Arc::new(UsbAudioManager::new()),
            updater: Arc::new(UpdateManager::new()),
            hotkeys: Mutex::new(None),
            last_usb_snapshot: Mutex::new(None),
            saved_mute_restore_vol: Mutex::new(8),
            app_handle: Mutex::new(None),
        })
    }

    pub fn emit_event<S: Serialize>(&self, name: &str, payload: &S) {
        if let Some(ref handle) = *self.app_handle.lock().unwrap() {
            let _ = handle.emit(name, payload);
        }
    }

    pub fn enriched_settings(&self, autostart_error: Option<String>) -> EnrichedSettings {
        let base = self.store.get_settings();
        let (hotkey_active, hotkey_mode, hotkey_error) = {
            let guard = self.hotkeys.lock().unwrap();
            match guard.as_ref() {
                Some(h) => (h.is_active(), h.active_mode(), h.last_error()),
                None => (false, None, None),
            }
        };
        EnrichedSettings {
            base,
            hotkey_active,
            hotkey_mode,
            hotkey_error,
            autostart_enabled: is_autostart_enabled(),
            autostart_error,
        }
    }

    pub async fn full_snapshot(&self) -> AppSnapshot {
        let usb_state = self.usb.get_status(false).await;
        *self.last_usb_snapshot.lock().unwrap() = Some(usb_state.clone());
        AppSnapshot {
            ble_state: self.ble.snapshot(),
            usb_state,
            saved_eq_presets: self.store.list_eq_presets(),
            settings: self.enriched_settings(None),
            update_state: self.updater.snapshot(),
            recent_logs: self.ble.recent_logs(),
        }
    }
}

struct TauriHotkeySink {
    ctx: Arc<AppContext>,
}

impl HotkeySink for TauriHotkeySink {
    fn is_connected(&self) -> bool {
        self.ctx.ble.snapshot().connected
    }

    fn on_step(&self, delta: i32) {
        let ctx = Arc::clone(&self.ctx);
        tauri::async_runtime::spawn(async move {
            if !ctx.ble.snapshot().connected {
                return;
            }
            if ctx.ble.step_volume(delta).await.is_ok() {
                let settings = ctx.store.get_settings();
                let uses_anchor = ctx
                    .hotkeys
                    .lock()
                    .unwrap()
                    .as_ref()
                    .is_some_and(|b| b.uses_pactl_anchor());
                if settings.lock_usb_volume_on_sync && !uses_anchor {
                    let usb = ctx.usb.get_status(false).await;
                    if usb.connected && (usb.volume_percent != Some(100) || usb.muted == Some(true))
                    {
                        let locked = ctx.usb.lock_bit_perfect().await;
                        *ctx.last_usb_snapshot.lock().unwrap() = Some(locked.clone());
                        ctx.emit_event("usb_state", &locked);
                    }
                }
            }
        });
    }

    fn on_toggle_mute(&self) {
        let ctx = Arc::clone(&self.ctx);
        tauri::async_runtime::spawn(async move {
            let snap = ctx.ble.snapshot();
            if !snap.connected {
                return;
            }
            let cur = snap.volume;
            if cur > 0 {
                *ctx.saved_mute_restore_vol.lock().unwrap() = cur;
                let _ = ctx.ble.set_volume(0).await;
            } else {
                let restore = (*ctx.saved_mute_restore_vol.lock().unwrap()).max(1);
                let _ = ctx.ble.set_volume(restore as i32).await;
            }
            let settings = ctx.store.get_settings();
            let uses_anchor = ctx
                .hotkeys
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|b| b.uses_pactl_anchor());
            if settings.lock_usb_volume_on_sync && !uses_anchor {
                let usb = ctx.usb.get_status(false).await;
                if usb.connected && usb.muted == Some(true) {
                    let locked = ctx.usb.lock_bit_perfect().await;
                    *ctx.last_usb_snapshot.lock().unwrap() = Some(locked.clone());
                    ctx.emit_event("usb_state", &locked);
                }
            }
        });
    }
}

pub fn focus_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

// ---------------------------------------------------------------------------
// Tauri IPC Commands
// ---------------------------------------------------------------------------

#[tauri::command(rename_all = "snake_case")]
async fn get_state(ctx: State<'_, Arc<AppContext>>) -> Result<AppSnapshot, String> {
    Ok(ctx.full_snapshot().await)
}

#[tauri::command(rename_all = "snake_case")]
async fn scan_ble(
    ctx: State<'_, Arc<AppContext>>,
    timeout: Option<f64>,
    show_all: Option<bool>,
) -> Result<DevicesResponse, String> {
    let devices = ctx
        .ble
        .scan(timeout.unwrap_or(6.0), show_all.unwrap_or(false))
        .await?;
    Ok(DevicesResponse { devices })
}

#[tauri::command(rename_all = "snake_case")]
async fn connect_ble(
    ctx: State<'_, Arc<AppContext>>,
    address: String,
) -> Result<BleResponse, String> {
    let ble_state = ctx.ble.connect(&address).await?;
    let actual_addr = ble_state
        .address
        .clone()
        .unwrap_or_else(|| address.trim().to_string());
    let saved_classic = ctx.ble.saved_classic_mac();
    let classic_mac = ble_state
        .classic_mac
        .as_deref()
        .or(saved_classic.as_deref());
    ctx.store
        .set_last_device(&actual_addr, Some(&ble_state.device_name), classic_mac);
    ctx.ble.set_saved_address(Some(actual_addr));
    if let Some(cm) = classic_mac {
        ctx.ble.set_saved_classic_mac(Some(cm.to_string()));
    }
    let settings = ctx.enriched_settings(None);
    ctx.emit_event("settings", &settings);
    Ok(BleResponse { ble_state })
}

#[tauri::command(rename_all = "snake_case")]
async fn disconnect_ble(ctx: State<'_, Arc<AppContext>>) -> Result<BleResponse, String> {
    Ok(BleResponse {
        ble_state: ctx.ble.disconnect_full().await,
    })
}

#[tauri::command(rename_all = "snake_case")]
async fn refresh_ble(ctx: State<'_, Arc<AppContext>>) -> Result<BleResponse, String> {
    Ok(BleResponse {
        ble_state: ctx.ble.refresh_all().await?,
    })
}

#[tauri::command(rename_all = "snake_case")]
async fn set_demo_mode(
    ctx: State<'_, Arc<AppContext>>,
    enabled: bool,
    model: Option<String>,
) -> Result<BleResponse, String> {
    let m = model.unwrap_or_else(|| "m60".into());
    Ok(BleResponse {
        ble_state: ctx.ble.set_demo_mode(enabled, &m).await?,
    })
}

#[tauri::command(rename_all = "snake_case")]
async fn set_volume(
    ctx: State<'_, Arc<AppContext>>,
    level: i32,
) -> Result<BleResponse, String> {
    Ok(BleResponse {
        ble_state: ctx.ble.set_volume(level).await?,
    })
}

#[tauri::command(rename_all = "snake_case")]
async fn set_input(
    ctx: State<'_, Arc<AppContext>>,
    source: String,
) -> Result<BleResponse, String> {
    Ok(BleResponse {
        ble_state: ctx.ble.set_input(&source).await?,
    })
}

#[tauri::command(rename_all = "snake_case")]
async fn send_playback(
    ctx: State<'_, Arc<AppContext>>,
    action: String,
) -> Result<BleResponse, String> {
    Ok(BleResponse {
        ble_state: ctx.ble.send_playback(&action).await?,
    })
}

#[tauri::command(rename_all = "snake_case")]
async fn set_eq_preset(
    ctx: State<'_, Arc<AppContext>>,
    preset: String,
) -> Result<BleResponse, String> {
    Ok(BleResponse {
        ble_state: ctx.ble.set_eq_preset(&preset).await?,
    })
}

#[tauri::command(rename_all = "snake_case")]
async fn set_eq_calibration(
    ctx: State<'_, Arc<AppContext>>,
    low_cutoff_hz: Option<i32>,
    slope_db: Option<i32>,
    acoustic_space_db: Option<i32>,
    desktop_control: Option<bool>,
    reset_low_cutoff: Option<bool>,
) -> Result<BleResponse, String> {
    Ok(BleResponse {
        ble_state: ctx
            .ble
            .set_eq_calibration(
                low_cutoff_hz,
                slope_db,
                acoustic_space_db,
                desktop_control,
                reset_low_cutoff.unwrap_or(false),
            )
            .await?,
    })
}

#[tauri::command(rename_all = "snake_case")]
async fn set_custom_eq_band(
    ctx: State<'_, Arc<AppContext>>,
    index: u8,
    gain_db: f64,
    freq: Option<u16>,
    q_raw: Option<u8>,
) -> Result<BleResponse, String> {
    Ok(BleResponse {
        ble_state: ctx
            .ble
            .set_custom_eq_band(index, gain_db, freq, q_raw)
            .await?,
    })
}

#[tauri::command(rename_all = "snake_case")]
async fn apply_custom_eq_all(
    ctx: State<'_, Arc<AppContext>>,
    bands: Vec<CustomEqBandInput>,
    name: Option<String>,
) -> Result<BleResponse, String> {
    Ok(BleResponse {
        ble_state: ctx.ble.apply_custom_eq_all(bands, name).await?,
    })
}

#[tauri::command(rename_all = "snake_case")]
async fn save_eq_profile(
    ctx: State<'_, Arc<AppContext>>,
    name: String,
    gains_db: Vec<f64>,
    freqs: Vec<u16>,
    model: Option<String>,
) -> Result<SaveEqProfileResponse, String> {
    let preset = ctx
        .store
        .save_eq_preset(&name, &gains_db, &freqs, model.as_deref());
    let presets = ctx.store.list_eq_presets();
    let payload = PresetsResponse {
        presets: presets.clone(),
    };
    ctx.emit_event("saved_eq_presets", &payload);
    Ok(SaveEqProfileResponse { preset, presets })
}

#[tauri::command(rename_all = "snake_case")]
async fn delete_eq_profile(
    ctx: State<'_, Arc<AppContext>>,
    id: String,
) -> Result<PresetsResponse, String> {
    if !ctx.store.delete_eq_preset(&id) {
        return Err("Preset not found or is built-in.".into());
    }
    let presets = ctx.store.list_eq_presets();
    let payload = PresetsResponse {
        presets: presets.clone(),
    };
    ctx.emit_event("saved_eq_presets", &payload);
    Ok(payload)
}

#[tauri::command(rename_all = "snake_case")]
async fn set_smart_light(
    ctx: State<'_, Arc<AppContext>>,
    timer: String,
    sensitivity: String,
) -> Result<BleResponse, String> {
    Ok(BleResponse {
        ble_state: ctx.ble.set_smart_light(&timer, &sensitivity).await?,
    })
}

#[tauri::command(rename_all = "snake_case")]
async fn set_sub_out(
    ctx: State<'_, Arc<AppContext>>,
    level: String,
) -> Result<BleResponse, String> {
    Ok(BleResponse {
        ble_state: ctx.ble.set_sub_out(&level).await?,
    })
}

#[tauri::command(rename_all = "snake_case")]
async fn set_multipoint(
    ctx: State<'_, Arc<AppContext>>,
    enabled: bool,
) -> Result<BleResponse, String> {
    Ok(BleResponse {
        ble_state: ctx.ble.set_multipoint(enabled).await?,
    })
}

#[tauri::command(rename_all = "snake_case")]
async fn set_power_save(
    ctx: State<'_, Arc<AppContext>>,
    enabled: bool,
) -> Result<BleResponse, String> {
    Ok(BleResponse {
        ble_state: ctx.ble.set_power_save(enabled).await?,
    })
}

#[tauri::command(rename_all = "snake_case")]
async fn set_timed_off(
    ctx: State<'_, Arc<AppContext>>,
    minutes: u16,
) -> Result<BleResponse, String> {
    Ok(BleResponse {
        ble_state: ctx.ble.set_timed_off(minutes).await?,
    })
}

#[tauri::command(rename_all = "snake_case")]
async fn power_off_device(ctx: State<'_, Arc<AppContext>>) -> Result<BleResponse, String> {
    Ok(BleResponse {
        ble_state: ctx.ble.power_off_device().await?,
    })
}

#[tauri::command(rename_all = "snake_case")]
async fn set_prompt_tone(
    ctx: State<'_, Arc<AppContext>>,
    enabled: bool,
) -> Result<BleResponse, String> {
    Ok(BleResponse {
        ble_state: ctx.ble.set_prompt_tone(enabled).await?,
    })
}

#[tauri::command(rename_all = "snake_case")]
async fn set_ldac(
    ctx: State<'_, Arc<AppContext>>,
    mode: String,
) -> Result<BleResponse, String> {
    Ok(BleResponse {
        ble_state: ctx.ble.set_ldac(&mode).await?,
    })
}

#[tauri::command(rename_all = "snake_case")]
async fn rename_device(
    ctx: State<'_, Arc<AppContext>>,
    name: String,
) -> Result<BleResponse, String> {
    Ok(BleResponse {
        ble_state: ctx.ble.rename_device(&name).await?,
    })
}

#[tauri::command(rename_all = "snake_case")]
async fn disconnect_bt_audio(ctx: State<'_, Arc<AppContext>>) -> Result<BleResponse, String> {
    Ok(BleResponse {
        ble_state: ctx.ble.disconnect_bt_audio().await?,
    })
}

#[tauri::command(rename_all = "snake_case")]
async fn send_raw_hex(
    ctx: State<'_, Arc<AppContext>>,
    hex: String,
    expect_reply: Option<bool>,
    auto_checksum: Option<bool>,
) -> Result<RawHexResponse, String> {
    ctx.ble
        .send_raw_hex(
            &hex,
            expect_reply.unwrap_or(true),
            auto_checksum.unwrap_or(true),
        )
        .await
}

#[tauri::command(rename_all = "snake_case")]
async fn refresh_usb(ctx: State<'_, Arc<AppContext>>) -> Result<UsbResponse, String> {
    let usb_state = ctx.usb.get_status(true).await;
    *ctx.last_usb_snapshot.lock().unwrap() = Some(usb_state.clone());
    Ok(UsbResponse { usb_state })
}

#[tauri::command(rename_all = "snake_case")]
async fn set_usb_volume(
    ctx: State<'_, Arc<AppContext>>,
    percent: i32,
) -> Result<UsbResponse, String> {
    if let Some(bridge) = ctx.hotkeys.lock().unwrap().as_ref() {
        bridge.suppress_for(Duration::from_millis(600));
    }
    let usb_state = ctx.usb.set_volume(percent).await;
    *ctx.last_usb_snapshot.lock().unwrap() = Some(usb_state.clone());
    ctx.emit_event("usb_state", &usb_state);
    Ok(UsbResponse { usb_state })
}

#[tauri::command(rename_all = "snake_case")]
async fn set_usb_mute(
    ctx: State<'_, Arc<AppContext>>,
    muted: bool,
) -> Result<UsbResponse, String> {
    if let Some(bridge) = ctx.hotkeys.lock().unwrap().as_ref() {
        bridge.suppress_for(Duration::from_millis(600));
    }
    let usb_state = ctx.usb.set_muted(muted).await;
    *ctx.last_usb_snapshot.lock().unwrap() = Some(usb_state.clone());
    ctx.emit_event("usb_state", &usb_state);
    Ok(UsbResponse { usb_state })
}

#[tauri::command(rename_all = "snake_case")]
async fn lock_usb_bit_perfect(ctx: State<'_, Arc<AppContext>>) -> Result<UsbResponse, String> {
    if let Some(bridge) = ctx.hotkeys.lock().unwrap().as_ref() {
        bridge.suppress_for(Duration::from_millis(600));
    }
    let usb_state = ctx.usb.lock_bit_perfect().await;
    *ctx.last_usb_snapshot.lock().unwrap() = Some(usb_state.clone());
    ctx.emit_event("usb_state", &usb_state);
    Ok(UsbResponse { usb_state })
}

#[tauri::command(rename_all = "snake_case")]
async fn set_hotkeys(
    ctx: State<'_, Arc<AppContext>>,
    enabled: bool,
    lock_usb_100: Option<bool>,
) -> Result<SettingsResponse, String> {
    let lock = lock_usb_100.unwrap_or(true);
    let _ = ctx.store.set_hotkey_settings(enabled, lock);
    if let Some(bridge) = ctx.hotkeys.lock().unwrap().as_ref().cloned() {
        if enabled {
            bridge.start();
        } else {
            bridge.stop();
        }
    }
    let settings = ctx.enriched_settings(None);
    ctx.emit_event("settings", &settings);
    Ok(SettingsResponse { settings })
}

#[tauri::command(rename_all = "snake_case")]
async fn set_autostart_setting(
    ctx: State<'_, Arc<AppContext>>,
    enabled: bool,
) -> Result<SettingsResponse, String> {
    let res = set_autostart(enabled);
    let mut settings = ctx.enriched_settings(res.error);
    settings.autostart_enabled = res.enabled;
    ctx.emit_event("settings", &settings);
    Ok(SettingsResponse { settings })
}

#[tauri::command(rename_all = "snake_case")]
async fn set_update_setting(
    ctx: State<'_, Arc<AppContext>>,
    auto_check_updates: bool,
) -> Result<SettingsResponse, String> {
    let _ = ctx.store.set_auto_check_updates(auto_check_updates);
    let settings = ctx.enriched_settings(None);
    ctx.emit_event("settings", &settings);
    Ok(SettingsResponse { settings })
}

#[tauri::command(rename_all = "snake_case")]
async fn check_for_updates(ctx: State<'_, Arc<AppContext>>) -> Result<UpdateResponse, String> {
    let update_state = ctx.updater.check_for_updates().await;
    ctx.emit_event("update_state", &update_state);
    Ok(UpdateResponse { update_state })
}

#[tauri::command(rename_all = "snake_case")]
async fn apply_update(
    app: AppHandle,
    ctx: State<'_, Arc<AppContext>>,
) -> Result<UpdateResponse, String> {
    let app_for_shutdown = app.clone();
    let update_state = ctx
        .updater
        .apply_update(move || {
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(800)).await;
                app_for_shutdown.exit(0);
            });
        })
        .await;
    ctx.emit_event("update_state", &update_state);
    Ok(UpdateResponse { update_state })
}

#[tauri::command(rename_all = "snake_case")]
async fn dismiss_alert(
    ctx: State<'_, Arc<AppContext>>,
    alert_id: String,
) -> Result<SettingsResponse, String> {
    let _ = ctx.store.dismiss_alert(&alert_id);
    let settings = ctx.enriched_settings(None);
    ctx.emit_event("settings", &settings);
    Ok(SettingsResponse { settings })
}

#[tauri::command(rename_all = "snake_case")]
async fn reset_dismissed_alerts(ctx: State<'_, Arc<AppContext>>) -> Result<SettingsResponse, String> {
    let _ = ctx.store.reset_dismissed_alerts();
    let settings = ctx.enriched_settings(None);
    ctx.emit_event("settings", &settings);
    Ok(SettingsResponse { settings })
}

#[tauri::command(rename_all = "snake_case")]
async fn clear_last_device(ctx: State<'_, Arc<AppContext>>) -> Result<SettingsResponse, String> {
    let _ = ctx.store.clear_last_device();
    ctx.ble.set_saved_address(None);
    ctx.ble.set_saved_classic_mac(None);
    let settings = ctx.enriched_settings(None);
    ctx.emit_event("settings", &settings);
    Ok(SettingsResponse { settings })
}

#[tauri::command(rename_all = "snake_case")]
async fn open_external_url(url: String) -> Result<(), String> {
    let clean = url.trim().to_string();
    if !(clean.starts_with("https://") || clean.starts_with("http://")) {
        return Err("Only http/https URLs are allowed.".into());
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", &clean])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Failed to open browser: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&clean)
            .spawn()
            .map_err(|e| format!("Failed to open browser: {e}"))?;
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&clean)
            .spawn()
            .map_err(|e| format!("Failed to open browser: {e}"))?;
    }
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
async fn set_channel_master(
    ctx: State<'_, Arc<AppContext>>,
    side: String,
) -> Result<BleResponse, String> {
    let ble_state = ctx.ble.set_channel_master(&side).await?;
    Ok(BleResponse { ble_state })
}

#[tauri::command(rename_all = "snake_case")]
async fn set_power_on_volume(
    ctx: State<'_, Arc<AppContext>>,
    mode: String,
) -> Result<BleResponse, String> {
    let ble_state = ctx.ble.set_power_on_volume(&mode).await?;
    Ok(BleResponse { ble_state })
}

#[tauri::command(rename_all = "snake_case")]
async fn refresh_paired_devices(
    ctx: State<'_, Arc<AppContext>>,
) -> Result<BleResponse, String> {
    let ble_state = ctx.ble.refresh_paired_devices().await?;
    Ok(BleResponse { ble_state })
}

#[tauri::command(rename_all = "snake_case")]
async fn connect_paired_device(
    ctx: State<'_, Arc<AppContext>>,
    mac: String,
) -> Result<BleResponse, String> {
    let ble_state = ctx.ble.connect_paired_device(&mac).await?;
    Ok(BleResponse { ble_state })
}

#[tauri::command(rename_all = "snake_case")]
async fn disconnect_paired_device(
    ctx: State<'_, Arc<AppContext>>,
    mac: String,
) -> Result<BleResponse, String> {
    let ble_state = ctx.ble.disconnect_paired_device(&mac).await?;
    Ok(BleResponse { ble_state })
}

#[tauri::command(rename_all = "snake_case")]
async fn forget_paired_device(
    ctx: State<'_, Arc<AppContext>>,
    mac: String,
) -> Result<BleResponse, String> {
    let ble_state = ctx.ble.forget_paired_device(&mac).await?;
    Ok(BleResponse { ble_state })
}

#[tauri::command(rename_all = "snake_case")]
async fn set_auto_reconnect(
    ctx: State<'_, Arc<AppContext>>,
    enabled: bool,
) -> Result<SettingsResponse, String> {
    let _ = ctx.store.set_auto_reconnect(enabled);
    ctx.ble.set_auto_reconnect(enabled);
    let settings = ctx.enriched_settings(None);
    ctx.emit_event("settings", &settings);
    Ok(SettingsResponse { settings })
}

// ---------------------------------------------------------------------------
// Entry Point
// ---------------------------------------------------------------------------

pub fn run() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();

    let ctx = AppContext::new();
    let background_mode = std::env::args().any(|a| a == "--background");

    let ctx_setup = Arc::clone(&ctx);
    let builder = tauri::Builder::default()
        .manage(Arc::clone(&ctx))
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if !argv.iter().any(|a| a == "--background") {
                focus_main_window(app);
            }
        }))
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            *ctx_setup.app_handle.lock().unwrap() = Some(handle.clone());

            let emit_handle = handle.clone();
            let ctx_events = Arc::clone(&ctx_setup);
            let prev_ble_connected = Arc::new(std::sync::atomic::AtomicBool::new(false));
            ctx_setup.ble.set_event_sink(Arc::new(move |event_name, val| {
                let _ = emit_handle.emit(event_name, &val);
                if event_name == "ble_state" {
                    let now_connected = val
                        .get("connected")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    let was_connected = prev_ble_connected
                        .swap(now_connected, std::sync::atomic::Ordering::Relaxed);
                    if now_connected && !was_connected {
                        let maybe_bridge = ctx_events.hotkeys.lock().unwrap().as_ref().cloned();
                        if let Some(bridge) = maybe_bridge {
                            if bridge.uses_pactl_anchor() {
                                tauri::async_runtime::spawn_blocking(move || bridge.sync_anchor());
                            }
                        }
                    }
                }
            }));
            let startup_settings = ctx_setup.store.get_settings();
            ctx_setup
                .ble
                .set_auto_reconnect(startup_settings.auto_reconnect);
            ctx_setup
                .ble
                .set_saved_address(startup_settings.last_device_address);
            ctx_setup
                .ble
                .set_saved_classic_mac(startup_settings.last_classic_mac);
            tauri::async_runtime::spawn(Arc::clone(&ctx_setup.ble).run_presence_watcher());

            let bridge = Arc::new(VolumeHotkeyBridge::new(Arc::new(TauriHotkeySink {
                ctx: Arc::clone(&ctx_setup),
            })));
            if startup_settings.hotkey_sync_enabled {
                bridge.start();
            }
            *ctx_setup.hotkeys.lock().unwrap() = Some(bridge);

            // System tray setup
            let show_item =
                MenuItem::with_id(app, "show", "Open Edifier Desktop", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &sep, &quit_item])?;

            let tray_icon = Image::from_bytes(include_bytes!("../icons/tray.png"))?;
            let ctx_quit = Arc::clone(&ctx_setup);
            TrayIconBuilder::with_id("main-tray")
                .icon(tray_icon)
                .tooltip("Edifier Desktop")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| match event {
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                    | TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    } => {
                        focus_main_window(tray.app_handle());
                    }
                    _ => {}
                })
                .on_menu_event(move |app_handle, event| match event.id().as_ref() {
                    "show" => focus_main_window(app_handle),
                    "quit" => {
                        if let Some(bridge) = ctx_quit.hotkeys.lock().unwrap().as_ref() {
                            bridge.stop();
                        }
                        let ble = Arc::clone(&ctx_quit.ble);
                        let handle_exit = app_handle.clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = tokio::time::timeout(
                                Duration::from_millis(800),
                                ble.disconnect(),
                            )
                            .await;
                            handle_exit.exit(0);
                        });
                    }
                    _ => {}
                })
                .build(app)?;

            if !background_mode {
                focus_main_window(&handle);
            }

            // USB audio polling task (every 3s)
            let ctx_usb = Arc::clone(&ctx_setup);
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(3)).await;
                    let usb_state = ctx_usb.usb.get_status(false).await;
                    let changed = {
                        let mut last = ctx_usb.last_usb_snapshot.lock().unwrap();
                        if last.as_ref() != Some(&usb_state) {
                            *last = Some(usb_state.clone());
                            true
                        } else {
                            false
                        }
                    };
                    if changed {
                        ctx_usb.emit_event("usb_state", &usb_state);
                    }
                }
            });

            // Startup auto update check (3s after launch)
            let ctx_upd = Arc::clone(&ctx_setup);
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_secs(3)).await;
                if ctx_upd.store.get_settings().auto_check_updates {
                    let st = ctx_upd.updater.check_for_updates().await;
                    ctx_upd.emit_event("update_state", &st);
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            scan_ble,
            connect_ble,
            disconnect_ble,
            refresh_ble,
            set_demo_mode,
            set_volume,
            set_input,
            send_playback,
            set_eq_preset,
            set_eq_calibration,
            set_custom_eq_band,
            apply_custom_eq_all,
            save_eq_profile,
            delete_eq_profile,
            set_smart_light,
            set_sub_out,
            set_multipoint,
            set_power_save,
            set_timed_off,
            power_off_device,
            set_prompt_tone,
            set_ldac,
            rename_device,
            disconnect_bt_audio,
            send_raw_hex,
            refresh_usb,
            set_usb_volume,
            set_usb_mute,
            lock_usb_bit_perfect,
            set_hotkeys,
            set_autostart_setting,
            set_update_setting,
            check_for_updates,
            apply_update,
            dismiss_alert,
            reset_dismissed_alerts,
            clear_last_device,
            open_external_url,
            set_channel_master,
            set_power_on_volume,
            refresh_paired_devices,
            connect_paired_device,
            disconnect_paired_device,
            forget_paired_device,
            set_auto_reconnect,
        ]);

    builder
        .run(tauri::generate_context!())
        .expect("error while running Edifier Desktop");
}
