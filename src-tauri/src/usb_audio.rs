//! Cross-platform USB-C UAC audio endpoint detection & volume control for Edifier M60 / M90.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};

pub const EDIFIER_USB_VID: &str = "2D99";
pub const EDIFIER_M60_USB_PID: &str = "A094";
pub const EDIFIER_M90_USB_PID: &str = "A137";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UsbInterfaceInfo {
    pub class: String,
    pub name: String,
    pub instance_id: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UsbAudioStatus {
    pub connected: bool,
    pub device_name: Option<String>,
    pub device_id: Option<String>,
    pub is_default: bool,
    pub volume_percent: Option<i32>,
    pub muted: Option<bool>,
    pub usb_hardware_present: bool,
    pub usb_vid_pid: Option<String>,
    pub usb_pnp_name: Option<String>,
    pub hid_interfaces: Vec<UsbInterfaceInfo>,
    pub protocol_note: String,
    pub error: Option<String>,
}

impl Default for UsbAudioStatus {
    fn default() -> Self {
        Self {
            connected: false,
            device_name: None,
            device_id: None,
            is_default: false,
            volume_percent: None,
            muted: None,
            usb_hardware_present: false,
            usb_vid_pid: None,
            usb_pnp_name: None,
            hid_interfaces: Vec::new(),
            protocol_note: "Edifier M60 / M90 USB-C exposes standard UAC stereo PCM audio (VID 2D99). EQ, input switching, and speaker settings are controlled over BLE concurrently while USB-C plays audio.".into(),
            error: None,
        }
    }
}

pub fn matches_edifier_speaker_name(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    (low.contains("edifier") && (low.contains("m60") || low.contains("m90")))
        || low.contains("edifier m60")
        || low.contains("edifier m90")
}

pub fn is_edifier_usb_endpoint_props(
    dev_id: Option<&str>,
    state_active: bool,
    friendly: &str,
    enumerator: &str,
    hw_blob: &str,
) -> bool {
    if !state_active {
        return false;
    }
    if let Some(id) = dev_id {
        if !id.starts_with("{0.0.0.") {
            return false;
        }
    }
    if !enumerator.trim().eq_ignore_ascii_case("USB") {
        return false;
    }
    let hw_low = hw_blob.to_ascii_lowercase();
    if ["bthenum", "bthle", "bluetooth"].iter().any(|b| hw_low.contains(b)) {
        return false;
    }
    let friend_low = friendly.to_ascii_lowercase();
    if hw_low.contains("vid_2d99")
        && (hw_low.contains("pid_a094")
            || hw_low.contains("pid_a137")
            || friend_low.contains("m90")
            || friend_low.contains("m60")
            || friend_low.contains("edifier"))
    {
        return true;
    }
    matches_edifier_speaker_name(friendly)
}

pub fn is_edifier_usb_sink_name(sink: &str) -> bool {
    let low = sink.trim().to_ascii_lowercase();
    if low.contains("bluez") || low.contains("bluetooth") {
        return false;
    }
    if !(low.contains("alsa_output.usb-") || low.contains("usb-")) {
        return false;
    }
    (low.contains("edifier") && (low.contains("m60") || low.contains("m90")))
        || low.contains("2d99")
        || low.contains("bestechnic")
        || low.contains("jieli")
}

pub fn parse_linux_pactl_sinks(output: &str) -> Option<String> {
    for line in output.lines() {
        let mut parts = line.split('\t');
        let _idx = parts.next()?;
        let Some(sink_raw) = parts.next() else {
            continue;
        };
        let sink = sink_raw.trim();
        if is_edifier_usb_sink_name(sink) {
            return Some(sink.to_string());
        }
    }
    None
}

pub fn parse_linux_pactl_volume(vol_output: &str, mute_output: &str) -> (Option<i32>, Option<bool>) {
    let mut pct: Option<i32> = None;
    for tok in vol_output.split_whitespace() {
        if let Some(num) = tok.strip_suffix('%') {
            if let Ok(v) = num.parse::<i32>() {
                pct = Some(v.clamp(0, 100));
                break;
            }
        }
    }
    let ml = mute_output.to_ascii_lowercase();
    let muted = if ml.contains("yes") {
        Some(true)
    } else if ml.contains("no") {
        Some(false)
    } else {
        None
    };
    (pct, muted)
}

#[cfg(target_os = "windows")]
mod win_audio {
    use super::*;
    use std::ffi::c_void;
    use windows::core::{GUID, PCWSTR};
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED, STGM_READ,
    };
    use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, PROPERTYKEY};

    const PKEY_ENUMERATOR: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0xA45C254E_DF1C_4EFD_8020_67D146A850E0),
        pid: 24,
    };
    const PKEY_DEV_INSTANCE: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0xB3F8FA53_0004_438E_9003_51A46E139BFC),
        pid: 2,
    };
    const PKEY_HW_ID: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0x80F111C3_B103_42E1_AFB6_DB7A6FA8BE1F),
        pid: 0,
    };
    const PKEY_IFACE_PATH: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0x233164C8_1B2C_4C7D_BC68_B671687A2567),
        pid: 1,
    };

    unsafe fn read_prop_string(store: &IPropertyStore, key: &PROPERTYKEY) -> String {
        store
            .GetValue(key)
            .map(|pv| pv.to_string())
            .unwrap_or_default()
    }

    unsafe fn read_device_id(dev: &IMMDevice) -> Option<String> {
        let raw = dev.GetId().ok()?;
        let s = raw.to_string().ok();
        CoTaskMemFree(Some(raw.as_ptr() as *const c_void));
        s
    }

    unsafe fn matching_device_info(dev: &IMMDevice) -> Option<(String, Option<String>)> {
        let state = dev.GetState().ok()?;
        if state != DEVICE_STATE_ACTIVE {
            return None;
        }
        let id = read_device_id(dev);
        let store: IPropertyStore = dev.OpenPropertyStore(STGM_READ).ok()?;
        let friendly = read_prop_string(&store, &PKEY_Device_FriendlyName);
        let enumerator = read_prop_string(&store, &PKEY_ENUMERATOR);
        let dev_inst = read_prop_string(&store, &PKEY_DEV_INSTANCE);
        let hw_id = read_prop_string(&store, &PKEY_HW_ID);
        let iface_path = read_prop_string(&store, &PKEY_IFACE_PATH);
        let blob = format!("{dev_inst} {hw_id} {iface_path}");
        if is_edifier_usb_endpoint_props(id.as_deref(), true, &friendly, &enumerator, &blob) {
            Some((friendly, id))
        } else {
            None
        }
    }

    fn probe_pnp() -> (bool, Option<String>, Vec<UsbInterfaceInfo>) {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let ps = "Get-PnpDevice -PresentOnly -ErrorAction SilentlyContinue | Where-Object { $_.InstanceId -match '^USB\\\\VID_2D99&' -and $_.Status -eq 'OK' } | Select-Object Status, Class, FriendlyName, InstanceId | ConvertTo-Json -Compress";
        let Ok(out) = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", ps])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        else {
            return (false, None, vec![]);
        };
        if !out.status.success() {
            return (false, None, vec![]);
        }
        let stdout = String::from_utf8_lossy(&out.stdout);
        let trimmed = stdout.trim();
        if trimmed.is_empty() {
            return (false, None, vec![]);
        }
        let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            return (false, None, vec![]);
        };
        let rows: Vec<serde_json::Value> = if let Some(arr) = val.as_array() {
            arr.clone()
        } else if val.is_object() {
            vec![val]
        } else {
            vec![]
        };
        let mut pnp_name = None;
        let mut interfaces = Vec::new();
        for item in rows {
            let iid = item["InstanceId"].as_str().unwrap_or("");
            let status = item["Status"].as_str().unwrap_or("");
            let fname = item["FriendlyName"].as_str().unwrap_or("");
            let cls = item["Class"].as_str().unwrap_or("");
            let low = fname.to_ascii_lowercase();
            let iid_up = iid.to_ascii_uppercase();
            if !iid_up.starts_with("USB\\VID_2D99&") || !status.eq_ignore_ascii_case("OK") {
                continue;
            }
            if !iid_up.contains("PID_A094")
                && !iid_up.contains("PID_A137")
                && !low.contains("edifier")
                && !low.contains("m60")
                && !low.contains("m90")
            {
                continue;
            }
            if pnp_name.is_none() && !fname.is_empty() {
                pnp_name = Some(fname.to_string());
            }
            interfaces.push(UsbInterfaceInfo {
                class: cls.to_string(),
                name: fname.to_string(),
                instance_id: iid.to_string(),
                status: status.to_string(),
            });
        }
        (!interfaces.is_empty(), pnp_name, interfaces)
    }

    pub fn get_status(include_pnp: bool) -> UsbAudioStatus {
        let mut status = UsbAudioStatus::default();
        if include_pnp {
            let (present, pnp_name, ifaces) = probe_pnp();
            status.usb_hardware_present = present;
            status.usb_pnp_name = pnp_name;
            status.hid_interfaces = ifaces;
            if present {
                status.usb_vid_pid = Some(format!("{EDIFIER_USB_VID}:{EDIFIER_M60_USB_PID}"));
            }
        }

        unsafe {
            let hr_init = CoInitializeEx(None, COINIT_MULTITHREADED);
            let should_uninit = hr_init.is_ok();
            let res: windows::core::Result<()> = (|| {
                let enumerator: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                let default_id = enumerator
                    .GetDefaultAudioEndpoint(eRender, eConsole)
                    .ok()
                    .and_then(|d| read_device_id(&d));

                let collection = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
                let count = collection.GetCount()?;
                for i in 0..count {
                    let Ok(dev) = collection.Item(i) else { continue };
                    let Some((friendly, dev_id)) = matching_device_info(&dev) else {
                        continue;
                    };
                    status.connected = true;
                    status.device_name = Some(friendly);
                    status.is_default = default_id.is_some() && default_id == dev_id;
                    status.device_id = dev_id;
                    if let Ok(ep) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                        if let Ok(scalar) = ep.GetMasterVolumeLevelScalar() {
                            status.volume_percent = Some((scalar * 100.0).round() as i32);
                        }
                        if let Ok(muted) = ep.GetMute() {
                            status.muted = Some(muted.as_bool());
                        }
                    }
                    break;
                }
                Ok(())
            })();
            if let Err(err) = res {
                status.error = Some(format!("WASAPI inspection unavailable: {err}"));
            }
            if should_uninit {
                CoUninitialize();
            }
        }
        let _ = PCWSTR::null();
        status
    }

    pub fn set_volume_or_mute(volume_percent: Option<i32>, muted: Option<bool>) -> UsbAudioStatus {
        unsafe {
            let hr_init = CoInitializeEx(None, COINIT_MULTITHREADED);
            let should_uninit = hr_init.is_ok();
            let _: windows::core::Result<()> = (|| {
                let enumerator: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                let collection = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
                let count = collection.GetCount()?;
                for i in 0..count {
                    let Ok(dev) = collection.Item(i) else { continue };
                    if matching_device_info(&dev).is_none() {
                        continue;
                    }
                    if let Ok(ep) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                        if let Some(pct) = volume_percent {
                            let scalar = (pct.clamp(0, 100) as f32) / 100.0;
                            let _ = ep.SetMasterVolumeLevelScalar(scalar, std::ptr::null());
                        }
                        if let Some(m) = muted {
                            let _ = ep.SetMute(m, std::ptr::null());
                        }
                    }
                    break;
                }
                Ok(())
            })();
            if should_uninit {
                CoUninitialize();
            }
        }
        get_status(false)
    }
}

#[cfg(target_os = "linux")]
mod linux_audio {
    use super::*;
    use std::path::Path;

    fn probe_sysfs() -> (bool, Option<String>, Vec<UsbInterfaceInfo>) {
        let root = Path::new("/sys/bus/usb/devices");
        let Ok(entries) = std::fs::read_dir(root) else {
            return (false, None, vec![]);
        };
        let mut pnp_name = None;
        let mut interfaces = Vec::new();
        for entry in entries.flatten() {
            let dir = entry.path();
            let Ok(vid) = std::fs::read_to_string(dir.join("idVendor")) else {
                continue;
            };
            let Ok(pid) = std::fs::read_to_string(dir.join("idProduct")) else {
                continue;
            };
            let vid = vid.trim().to_ascii_uppercase();
            let pid = pid.trim().to_ascii_uppercase();
            if vid != EDIFIER_USB_VID {
                continue;
            }
            let prod = std::fs::read_to_string(dir.join("product"))
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|_| "EDIFIER USB".into());
            let low = prod.to_ascii_lowercase();
            if pid != EDIFIER_M60_USB_PID
                && pid != EDIFIER_M90_USB_PID
                && !low.contains("edifier")
                && !low.contains("m60")
                && !low.contains("m90")
            {
                continue;
            }
            if pnp_name.is_none() {
                pnp_name = Some(prod.clone());
            }
            interfaces.push(UsbInterfaceInfo {
                class: "USB".into(),
                name: prod,
                instance_id: format!(
                    "USB\\VID_{vid}&PID_{pid}\\{}",
                    dir.file_name().unwrap_or_default().to_string_lossy()
                ),
                status: "OK".into(),
            });
        }
        (!interfaces.is_empty(), pnp_name, interfaces)
    }

    pub fn get_status(include_pnp: bool) -> UsbAudioStatus {
        let mut status = UsbAudioStatus::default();
        if include_pnp {
            let (present, pnp_name, ifaces) = probe_sysfs();
            status.usb_hardware_present = present;
            status.usb_pnp_name = pnp_name;
            status.hid_interfaces = ifaces;
            if present {
                status.usb_vid_pid = Some(format!("{EDIFIER_USB_VID}:{EDIFIER_M60_USB_PID}"));
            }
        }
        let Ok(sinks) = std::process::Command::new("pactl")
            .args(["list", "short", "sinks"])
            .output()
        else {
            return status;
        };
        if !sinks.status.success() {
            return status;
        }
        if let Some(sink) = parse_linux_pactl_sinks(&String::from_utf8_lossy(&sinks.stdout)) {
            status.connected = true;
            status.device_id = Some(sink.clone());
            status.device_name = Some(sink.clone());
            if let Ok(def) = std::process::Command::new("pactl")
                .args(["get-default-sink"])
                .output()
            {
                status.is_default = String::from_utf8_lossy(&def.stdout).trim() == sink;
            }
            let vol = std::process::Command::new("pactl")
                .args(["get-sink-volume", &sink])
                .output();
            let mute = std::process::Command::new("pactl")
                .args(["get-sink-mute", &sink])
                .output();
            if let (Ok(v), Ok(m)) = (vol, mute) {
                let (pct, muted) = parse_linux_pactl_volume(
                    &String::from_utf8_lossy(&v.stdout),
                    &String::from_utf8_lossy(&m.stdout),
                );
                status.volume_percent = pct;
                status.muted = muted;
            }
        }
        status
    }

    pub fn set_volume_or_mute(volume_percent: Option<i32>, muted: Option<bool>) -> UsbAudioStatus {
        if let Ok(sinks) = std::process::Command::new("pactl")
            .args(["list", "short", "sinks"])
            .output()
        {
            if let Some(sink) = parse_linux_pactl_sinks(&String::from_utf8_lossy(&sinks.stdout)) {
                if let Some(pct) = volume_percent {
                    let _ = std::process::Command::new("pactl")
                        .args(["set-sink-volume", &sink, &format!("{}%", pct.clamp(0, 100))])
                        .output();
                }
                if let Some(m) = muted {
                    let _ = std::process::Command::new("pactl")
                        .args(["set-sink-mute", &sink, if m { "1" } else { "0" }])
                        .output();
                }
            }
        }
        get_status(false)
    }
}

#[cfg(target_os = "macos")]
mod macos_audio {
    use super::*;

    fn probe_spusb() -> Option<String> {
        let out = std::process::Command::new("system_profiler")
            .args(["SPUSBDataType", "-json"])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let low = text.to_ascii_lowercase();
        if low.contains("2d99") || low.contains("edifier m60") || low.contains("edifier m90") {
            Some("EDIFIER USB-C Audio".into())
        } else {
            None
        }
    }

    pub fn get_status(include_pnp: bool) -> UsbAudioStatus {
        let mut status = UsbAudioStatus::default();
        if include_pnp {
            if let Some(name) = probe_spusb() {
                status.usb_hardware_present = true;
                status.usb_pnp_name = Some(name.clone());
                status.usb_vid_pid = Some(format!("{EDIFIER_USB_VID}:{EDIFIER_M60_USB_PID}"));
                status.connected = true;
                status.device_name = Some(name);
            }
        }
        if let Ok(out) = std::process::Command::new("osascript")
            .args(["-e", "get volume settings"])
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout);
                for part in s.split(',') {
                    let trimmed = part.trim();
                    if let Some(v) = trimmed.strip_prefix("output volume:") {
                        if let Ok(n) = v.trim().parse::<i32>() {
                            status.volume_percent = Some(n.clamp(0, 100));
                        }
                    } else if let Some(m) = trimmed.strip_prefix("output muted:") {
                        status.muted = Some(m.trim() == "true");
                    }
                }
            }
        }
        status
    }

    pub fn set_volume_or_mute(volume_percent: Option<i32>, muted: Option<bool>) -> UsbAudioStatus {
        if let Some(pct) = volume_percent {
            let _ = std::process::Command::new("osascript")
                .args(["-e", &format!("set volume output volume {}", pct.clamp(0, 100))])
                .output();
        }
        if let Some(m) = muted {
            let _ = std::process::Command::new("osascript")
                .args(["-e", &format!("set volume output muted {}", if m { "true" } else { "false" })])
                .output();
        }
        get_status(false)
    }
}

pub struct UsbAudioManager {
    last_pnp: Mutex<(bool, Option<String>, Option<String>, Vec<UsbInterfaceInfo>)>,
    counter: Mutex<u64>,
}

impl UsbAudioManager {
    pub fn new() -> Self {
        Self {
            last_pnp: Mutex::new((false, None, None, Vec::new())),
            counter: Mutex::new(0),
        }
    }

    pub async fn get_status(&self, force_pnp: bool) -> UsbAudioStatus {
        let (present, pnp_name, vid_pid, ifaces) = {
            let mut c = self.counter.lock().unwrap();
            let do_it = force_pnp || (*c % 4 == 0);
            *c += 1;
            (do_it, None::<String>, None::<String>, Vec::<UsbInterfaceInfo>::new())
        };
        let _ = (pnp_name, vid_pid, ifaces);
        let st = tokio::task::spawn_blocking(move || {
            #[cfg(target_os = "windows")]
            {
                win_audio::get_status(present)
            }
            #[cfg(target_os = "linux")]
            {
                linux_audio::get_status(present)
            }
            #[cfg(target_os = "macos")]
            {
                macos_audio::get_status(present)
            }
        })
        .await
        .unwrap_or_default();

        let mut out = st;
        if present {
            let mut cache = self.last_pnp.lock().unwrap();
            *cache = (
                out.usb_hardware_present,
                out.usb_pnp_name.clone(),
                out.usb_vid_pid.clone(),
                out.hid_interfaces.clone(),
            );
        } else {
            let cache = self.last_pnp.lock().unwrap();
            out.usb_hardware_present = cache.0;
            out.usb_pnp_name = cache.1.clone();
            if out.usb_vid_pid.is_none() {
                out.usb_vid_pid = cache.2.clone();
            }
            out.hid_interfaces = cache.3.clone();
        }
        out
    }

    pub async fn set_volume(&self, percent: i32) -> UsbAudioStatus {
        let st = tokio::task::spawn_blocking(move || {
            #[cfg(target_os = "windows")]
            {
                win_audio::set_volume_or_mute(Some(percent), None)
            }
            #[cfg(target_os = "linux")]
            {
                linux_audio::set_volume_or_mute(Some(percent), None)
            }
            #[cfg(target_os = "macos")]
            {
                macos_audio::set_volume_or_mute(Some(percent), None)
            }
        })
        .await
        .unwrap_or_default();
        self.merge_cached_pnp(st)
    }

    pub async fn set_muted(&self, muted: bool) -> UsbAudioStatus {
        let st = tokio::task::spawn_blocking(move || {
            #[cfg(target_os = "windows")]
            {
                win_audio::set_volume_or_mute(None, Some(muted))
            }
            #[cfg(target_os = "linux")]
            {
                linux_audio::set_volume_or_mute(None, Some(muted))
            }
            #[cfg(target_os = "macos")]
            {
                macos_audio::set_volume_or_mute(None, Some(muted))
            }
        })
        .await
        .unwrap_or_default();
        self.merge_cached_pnp(st)
    }

    pub async fn lock_bit_perfect(&self) -> UsbAudioStatus {
        let st = tokio::task::spawn_blocking(move || {
            #[cfg(target_os = "windows")]
            {
                win_audio::set_volume_or_mute(Some(100), Some(false))
            }
            #[cfg(target_os = "linux")]
            {
                linux_audio::set_volume_or_mute(Some(100), Some(false))
            }
            #[cfg(target_os = "macos")]
            {
                macos_audio::set_volume_or_mute(Some(100), Some(false))
            }
        })
        .await
        .unwrap_or_default();
        self.merge_cached_pnp(st)
    }

    fn merge_cached_pnp(&self, mut st: UsbAudioStatus) -> UsbAudioStatus {
        let cache = self.last_pnp.lock().unwrap();
        st.usb_hardware_present = cache.0;
        st.usb_pnp_name = cache.1.clone();
        if st.usb_vid_pid.is_none() {
            st.usb_vid_pid = cache.2.clone();
        }
        st.hid_interfaces = cache.3.clone();
        st
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bluetooth_and_unrelated_usb_endpoints() {
        assert!(!is_edifier_usb_endpoint_props(
            Some("{0.0.0.00000000}.{111}"),
            true,
            "Speakers (2- EDIFIER M60)",
            "BTHENUM",
            r"{1}.BTHENUM\{0000110B}",
        ));
        assert!(!is_edifier_usb_endpoint_props(
            Some("{0.0.0.00000000}.{111}"),
            true,
            "Speakers (EDIFIER M90)",
            "BTHENUM",
            r"{1}.BTHENUM\{0000110B}",
        ));
        assert!(!is_edifier_usb_endpoint_props(
            Some("{0.0.0.00000000}.{111}"),
            true,
            "Speakers (USB-C Dock Audio)",
            "USB",
            r"USB\VID_17E9&PID_6006",
        ));
        assert!(is_edifier_usb_endpoint_props(
            Some("{0.0.0.00000000}.{111}"),
            true,
            "Speakers (EDIFIER M60)",
            "USB",
            r"USB\VID_2D99&PID_A094&MI_00",
        ));
        assert!(is_edifier_usb_endpoint_props(
            Some("{0.0.0.00000000}.{111}"),
            true,
            "Speakers (EDIFIER M90)",
            "USB",
            r"USB\VID_2D99&PID_A137&MI_00",
        ));
    }

    #[test]
    fn linux_pactl_parsers_accept_usb_and_reject_bt() {
        let sinks = "42\talsa_output.pci-0000_00_1f.3.analog-stereo\tPipeWire\n\
                     58\tbluez_output.6C_16_29_61_E6_63.1\tPipeWire\n\
                     61\talsa_output.usb-bestechnic_EDIFIER_M60-00.analog-stereo\tPipeWire\n";
        assert_eq!(
            parse_linux_pactl_sinks(sinks).as_deref(),
            Some("alsa_output.usb-bestechnic_EDIFIER_M60-00.analog-stereo")
        );
        assert_eq!(
            parse_linux_pactl_sinks(
                "72\talsa_output.usb-EDIFIER_M90-00.analog-stereo\tPipeWire\n"
            )
            .as_deref(),
            Some("alsa_output.usb-EDIFIER_M90-00.analog-stereo")
        );
        assert_eq!(
            parse_linux_pactl_sinks("58\tbluez_output.6C_16_29_61_E6_63.1\tPipeWire\n"),
            None
        );
        assert_eq!(
            parse_linux_pactl_volume(
                "Volume: front-left: 49152 / 75% / -7.50 dB",
                "Mute: no"
            ),
            (Some(75), Some(false))
        );
    }
}
