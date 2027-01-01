//! Opt-in global media volume key hook -> Edifier M60 / M90 / MR3 BLE hardware volume.
//!
//! - **Windows**: Win32 `RegisterHotKey` (`VK_VOLUME_UP` / `DOWN` / `MUTE`).
//! - **Linux (Tier 1)**: `evdev` reading `/dev/input/event*` (works on X11 and Wayland when the
//!   user has read permission, typically via the `input` group).
//! - **Linux (Tier 2)**: Zero-permission `pactl subscribe` fallback anchored at 95% on the
//!   Edifier USB-C PipeWire/PulseAudio sink when it is the default output sink.

use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const EV_KEY: u16 = 0x01;
pub const KEY_MUTE: u16 = 113;
pub const KEY_VOLUMEDOWN: u16 = 114;
pub const KEY_VOLUMEUP: u16 = 115;
pub const PACTL_ANCHOR_PCT: i32 = 95;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PactlAnchorAction {
    None,
    StepUp,
    StepDown,
    ToggleMute,
}

/// Parse `/sys/class/input/event*/device/capabilities/key` into LSB-first words.
pub fn parse_sysfs_key_bitmap(text: &str) -> Vec<u64> {
    let mut words = Vec::new();
    for tok in text.split_whitespace() {
        match u64::from_str_radix(tok, 16) {
            Ok(v) => words.push(v),
            Err(_) => return Vec::new(),
        }
    }
    words.reverse();
    words
}

/// Return `true` if `keycode` is set in an LSB-first sysfs capability bitmap.
pub fn sysfs_bitmap_has_key(words_lsb_first: &[u64], word_bits: usize, keycode: u16) -> bool {
    if word_bits == 0 {
        return false;
    }
    let code = keycode as usize;
    let idx = code / word_bits;
    let bit = code % word_bits;
    if bit >= 64 {
        return false;
    }
    words_lsb_first
        .get(idx)
        .is_some_and(|word| ((word >> bit) & 1) == 1)
}

/// Decode a Linux `struct input_event` into `(ev_type, code, value)`.
pub fn decode_linux_input_event(buf: &[u8], isize_bytes: usize) -> Option<(u16, u16, i32)> {
    if isize_bytes != 8 && isize_bytes != 4 {
        return None;
    }
    let header = isize_bytes * 2;
    if buf.len() < header + 8 {
        return None;
    }
    let ev_type = u16::from_ne_bytes([buf[header], buf[header + 1]]);
    let code = u16::from_ne_bytes([buf[header + 2], buf[header + 3]]);
    let value = i32::from_ne_bytes([
        buf[header + 4],
        buf[header + 5],
        buf[header + 6],
        buf[header + 7],
    ]);
    Some((ev_type, code, value))
}

/// Compare a sink's current volume/mute against the anchor percentage.
pub fn evaluate_pactl_anchor(
    vol_pct: Option<i32>,
    muted: Option<bool>,
    anchor_pct: i32,
) -> PactlAnchorAction {
    if muted == Some(true) {
        return PactlAnchorAction::ToggleMute;
    }
    match vol_pct {
        Some(v) if v > anchor_pct => PactlAnchorAction::StepUp,
        Some(v) if v < anchor_pct => PactlAnchorAction::StepDown,
        _ => PactlAnchorAction::None,
    }
}

pub trait HotkeySink: Send + Sync + 'static {
    fn on_step(&self, delta: i32);
    fn on_toggle_mute(&self);
    fn is_connected(&self) -> bool;
}

#[derive(Default)]
struct HotkeyInner {
    running: bool,
    mode: Option<String>,
    last_error: Option<String>,
    #[cfg(target_os = "windows")]
    thread_id: Option<u32>,
    #[cfg(target_os = "linux")]
    stop_flag: Option<Arc<std::sync::atomic::AtomicBool>>,
    #[cfg(target_os = "linux")]
    pactl_child: Option<Arc<Mutex<Option<std::process::Child>>>>,
    #[cfg(target_os = "linux")]
    anchored_sink: Option<String>,
    #[cfg(target_os = "linux")]
    anchor_pct: i32,
    #[cfg(target_os = "linux")]
    suppress_until: Option<std::time::Instant>,
}

pub struct VolumeHotkeyBridge {
    inner: Arc<Mutex<HotkeyInner>>,
    sink: Arc<dyn HotkeySink>,
}

impl VolumeHotkeyBridge {
    pub fn new(sink: Arc<dyn HotkeySink>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HotkeyInner::default())),
            sink,
        }
    }

    pub fn is_active(&self) -> bool {
        self.inner.lock().unwrap().running
    }

    pub fn active_mode(&self) -> Option<String> {
        self.inner.lock().unwrap().mode.clone()
    }

    pub fn uses_pactl_anchor(&self) -> bool {
        let g = self.inner.lock().unwrap();
        g.running && g.mode.as_deref() == Some("usb_sink")
    }

    pub fn last_error(&self) -> Option<String> {
        self.inner.lock().unwrap().last_error.clone()
    }

    pub fn suppress_for(&self, _dur: Duration) {
        #[cfg(target_os = "linux")]
        {
            let until = std::time::Instant::now() + _dur;
            let mut g = self.inner.lock().unwrap();
            g.suppress_until = Some(match g.suppress_until {
                Some(prev) if prev > until => prev,
                _ => until,
            });
        }
    }

    pub fn sync_anchor(&self) {
        #[cfg(target_os = "linux")]
        {
            if !self.uses_pactl_anchor() || !self.sink.is_connected() {
                return;
            }
            let Some(default_sink) = linux_hotkeys::run_pactl(&["get-default-sink"]) else {
                self.inner.lock().unwrap().anchored_sink = None;
                return;
            };
            let default_sink = default_sink.trim().to_string();
            if default_sink.is_empty()
                || !crate::usb_audio::is_edifier_usb_sink_name(&default_sink)
            {
                self.inner.lock().unwrap().anchored_sink = None;
                return;
            }
            {
                let g = self.inner.lock().unwrap();
                if g.anchored_sink.as_deref() == Some(default_sink.as_str()) {
                    return;
                }
            }
            let pct = linux_hotkeys::set_sink_anchor(&self.inner, &default_sink);
            let mut g = self.inner.lock().unwrap();
            g.anchored_sink = Some(default_sink);
            g.anchor_pct = pct;
        }
    }

    pub fn start(&self) -> bool {
        #[cfg(target_os = "windows")]
        {
            use std::sync::mpsc;
            let mut guard = self.inner.lock().unwrap();
            if guard.running {
                return true;
            }
            guard.last_error = None;
            guard.mode = None;
            drop(guard);

            let (tx, rx) = mpsc::channel::<bool>();
            let inner = Arc::clone(&self.inner);
            let sink = Arc::clone(&self.sink);

            std::thread::Builder::new()
                .name("EdifierHotkeys".into())
                .spawn(move || {
                    use windows::Win32::System::Threading::GetCurrentThreadId;
                    use windows::Win32::UI::Input::KeyboardAndMouse::{
                        RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, VK_VOLUME_DOWN,
                        VK_VOLUME_MUTE, VK_VOLUME_UP,
                    };
                    use windows::Win32::UI::WindowsAndMessaging::{
                        GetMessageW, MSG, WM_HOTKEY,
                    };

                    const ID_VOL_UP: i32 = 1001;
                    const ID_VOL_DOWN: i32 = 1002;
                    const ID_VOL_MUTE: i32 = 1003;

                    let tid = unsafe { GetCurrentThreadId() };
                    {
                        let mut g = inner.lock().unwrap();
                        g.thread_id = Some(tid);
                    }

                    let registered = unsafe {
                        RegisterHotKey(None, ID_VOL_UP, HOT_KEY_MODIFIERS(0), VK_VOLUME_UP.0 as u32)
                            .is_ok()
                            && RegisterHotKey(
                                None,
                                ID_VOL_DOWN,
                                HOT_KEY_MODIFIERS(0),
                                VK_VOLUME_DOWN.0 as u32,
                            )
                            .is_ok()
                            && RegisterHotKey(
                                None,
                                ID_VOL_MUTE,
                                HOT_KEY_MODIFIERS(0),
                                VK_VOLUME_MUTE.0 as u32,
                            )
                            .is_ok()
                    };

                    if !registered {
                        unsafe {
                            let _ = UnregisterHotKey(None, ID_VOL_UP);
                            let _ = UnregisterHotKey(None, ID_VOL_DOWN);
                            let _ = UnregisterHotKey(None, ID_VOL_MUTE);
                        }
                        {
                            let mut g = inner.lock().unwrap();
                            g.running = false;
                            g.mode = None;
                            g.thread_id = None;
                            g.last_error = Some(
                                "Another application already registered Windows media volume hotkeys."
                                    .into(),
                            );
                        }
                        let _ = tx.send(false);
                        return;
                    }

                    {
                        let mut g = inner.lock().unwrap();
                        g.running = true;
                        g.mode = Some("windows".into());
                    }
                    let _ = tx.send(true);

                    let mut msg = MSG::default();
                    unsafe {
                        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                            if msg.message == WM_HOTKEY {
                                match msg.wParam.0 as i32 {
                                    ID_VOL_UP => sink.on_step(1),
                                    ID_VOL_DOWN => sink.on_step(-1),
                                    ID_VOL_MUTE => sink.on_toggle_mute(),
                                    _ => {}
                                }
                            }
                        }
                        let _ = UnregisterHotKey(None, ID_VOL_UP);
                        let _ = UnregisterHotKey(None, ID_VOL_DOWN);
                        let _ = UnregisterHotKey(None, ID_VOL_MUTE);
                    }

                    let mut g = inner.lock().unwrap();
                    g.running = false;
                    g.mode = None;
                    g.thread_id = None;
                })
                .ok();

            rx.recv_timeout(Duration::from_secs(2)).unwrap_or(false)
        }

        #[cfg(target_os = "linux")]
        {
            linux_hotkeys::start(&self.inner, &self.sink)
        }

        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            let mut g = self.inner.lock().unwrap();
            g.mode = None;
            g.last_error =
                Some("Global volume key binding is currently supported on Windows and Linux.".into());
            false
        }
    }

    pub fn stop(&self) {
        #[cfg(target_os = "windows")]
        {
            let tid = {
                let mut g = self.inner.lock().unwrap();
                if !g.running {
                    return;
                }
                g.running = false;
                g.mode = None;
                g.thread_id.take()
            };
            if let Some(tid) = tid {
                use windows::Win32::Foundation::{LPARAM, WPARAM};
                use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
                unsafe {
                    let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
                }
            }
        }

        #[cfg(target_os = "linux")]
        {
            linux_hotkeys::stop(&self.inner);
        }
    }
}

#[cfg(target_os = "linux")]
mod linux_hotkeys {
    use super::*;
    use std::fs::{File, OpenOptions};
    use std::io::{BufRead, BufReader, ErrorKind, Read};
    use std::os::unix::fs::OpenOptionsExt;
    use std::path::Path;
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    const O_NONBLOCK_FLAG: i32 = 0o4000;

    pub fn run_pactl(args: &[&str]) -> Option<String> {
        let output = Command::new("pactl").args(args).output().ok()?;
        if !output.status.success() {
            return None;
        }
        Some(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn set_suppress(inner: &Arc<Mutex<HotkeyInner>>, dur: Duration) {
        let until = Instant::now() + dur;
        let mut g = inner.lock().unwrap();
        g.suppress_until = Some(match g.suppress_until {
            Some(prev) if prev > until => prev,
            _ => until,
        });
    }

    pub fn set_sink_anchor(inner: &Arc<Mutex<HotkeyInner>>, sink: &str) -> i32 {
        set_suppress(inner, Duration::from_millis(450));
        let pct_arg = format!("{PACTL_ANCHOR_PCT}%");
        let _ = run_pactl(&["set-sink-mute", sink, "0"]);
        let _ = run_pactl(&["set-sink-volume", sink, &pct_arg]);
        let vol_out = run_pactl(&["get-sink-volume", sink]).unwrap_or_default();
        let mute_out = run_pactl(&["get-sink-mute", sink]).unwrap_or_default();
        let (pct, _muted) = crate::usb_audio::parse_linux_pactl_volume(&vol_out, &mute_out);
        match pct {
            Some(v) if (90..=98).contains(&v) => v,
            _ => PACTL_ANCHOR_PCT,
        }
    }

    fn discover_volume_key_devices() -> Vec<String> {
        let root = Path::new("/sys/class/input");
        let Ok(entries) = std::fs::read_dir(root) else {
            return Vec::new();
        };
        let word_bits = std::mem::size_of::<usize>() * 8;
        let mut found = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with("event") {
                continue;
            }
            let cap_path = entry.path().join("device/capabilities/key");
            let Ok(raw) = std::fs::read_to_string(&cap_path) else {
                continue;
            };
            let words = parse_sysfs_key_bitmap(&raw);
            let has_vol_key = [KEY_VOLUMEUP, KEY_VOLUMEDOWN, KEY_MUTE]
                .iter()
                .any(|&code| sysfs_bitmap_has_key(&words, word_bits, code));
            if has_vol_key {
                let dev_path = format!("/dev/input/{name}");
                if Path::new(&dev_path).exists() {
                    found.push(dev_path);
                }
            }
        }
        found.sort();
        found
    }

    fn open_evdev_nonblock(path: &str) -> Option<File> {
        OpenOptions::new()
            .read(true)
            .custom_flags(O_NONBLOCK_FLAG)
            .open(path)
            .ok()
    }

    pub fn start(inner: &Arc<Mutex<HotkeyInner>>, sink: &Arc<dyn HotkeySink>) -> bool {
        {
            let mut g = inner.lock().unwrap();
            if g.running {
                return true;
            }
            g.last_error = None;
            g.mode = None;
            g.anchored_sink = None;
            g.anchor_pct = PACTL_ANCHOR_PCT;
            g.suppress_until = None;
        }

        // Tier 1: try opening readable /dev/input/event* devices carrying volume/mute keys.
        let mut opened: Vec<(String, File)> = Vec::new();
        for path in discover_volume_key_devices() {
            if let Some(file) = open_evdev_nonblock(&path) {
                opened.push((path, file));
            }
        }

        if !opened.is_empty() {
            let stop_flag = Arc::new(AtomicBool::new(false));
            {
                let mut g = inner.lock().unwrap();
                g.running = true;
                g.mode = Some("evdev".into());
                g.stop_flag = Some(Arc::clone(&stop_flag));
                g.pactl_child = None;
            }

            let inner_bg = Arc::clone(inner);
            let sink_bg = Arc::clone(sink);
            let spawned = std::thread::Builder::new()
                .name("EdifierHotkeysEvdev".into())
                .spawn(move || run_evdev_loop(opened, stop_flag, inner_bg, sink_bg));
            if spawned.is_err() {
                let mut g = inner.lock().unwrap();
                g.running = false;
                g.mode = None;
                g.stop_flag = None;
                g.last_error = Some("Failed to spawn Linux evdev hotkey listener thread.".into());
                return false;
            }
            return true;
        }

        // Tier 2: zero-permission pactl subscribe anchor on the Edifier USB-C sink.
        if run_pactl(&["info"]).is_none() {
            let mut g = inner.lock().unwrap();
            g.running = false;
            g.mode = None;
            g.last_error = Some(
                "Cannot read /dev/input/event* (add user to 'input' group) and 'pactl' is unavailable."
                    .into(),
            );
            return false;
        }

        let stop_flag = Arc::new(AtomicBool::new(false));
        let pactl_child: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
        {
            let mut g = inner.lock().unwrap();
            g.running = true;
            g.mode = Some("usb_sink".into());
            g.stop_flag = Some(Arc::clone(&stop_flag));
            g.pactl_child = Some(Arc::clone(&pactl_child));
        }

        let inner_bg = Arc::clone(inner);
        let sink_bg = Arc::clone(sink);
        let spawned = std::thread::Builder::new()
            .name("EdifierHotkeysPactl".into())
            .spawn(move || run_pactl_loop(stop_flag, pactl_child, inner_bg, sink_bg));
        if spawned.is_err() {
            let mut g = inner.lock().unwrap();
            g.running = false;
            g.mode = None;
            g.stop_flag = None;
            g.pactl_child = None;
            g.last_error = Some("Failed to spawn Linux pactl hotkey listener thread.".into());
            return false;
        }
        true
    }

    pub fn stop(inner: &Arc<Mutex<HotkeyInner>>) {
        let (stop_flag, pactl_child, anchored_sink) = {
            let mut g = inner.lock().unwrap();
            g.running = false;
            g.mode = None;
            g.suppress_until = None;
            (
                g.stop_flag.take(),
                g.pactl_child.take(),
                g.anchored_sink.take(),
            )
        };

        if let Some(flag) = stop_flag {
            flag.store(true, Ordering::Relaxed);
        }
        if let Some(child_slot) = pactl_child {
            let child = child_slot.lock().unwrap().take();
            if let Some(mut c) = child {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
        if let Some(sink) = anchored_sink {
            let _ = run_pactl(&["set-sink-volume", &sink, "100%"]);
            let _ = run_pactl(&["set-sink-mute", &sink, "0"]);
        }
    }

    fn run_evdev_loop(
        mut opened: Vec<(String, File)>,
        stop_flag: Arc<AtomicBool>,
        inner: Arc<Mutex<HotkeyInner>>,
        sink: Arc<dyn HotkeySink>,
    ) {
        let isize_bytes = std::mem::size_of::<isize>();
        let ev_size = isize_bytes * 2 + 8;
        let mut buf = vec![0u8; ev_size * 16];
        let mut next_rescan = Instant::now() + Duration::from_secs(5);

        while !stop_flag.load(Ordering::Relaxed) {
            let now = Instant::now();
            if now >= next_rescan {
                for path in discover_volume_key_devices() {
                    if opened.iter().any(|(p, _)| p == &path) {
                        continue;
                    }
                    if let Some(file) = open_evdev_nonblock(&path) {
                        opened.push((path, file));
                    }
                }
                next_rescan = now + Duration::from_secs(5);
            }

            let mut idx = 0;
            while idx < opened.len() && !stop_flag.load(Ordering::Relaxed) {
                let mut remove_dev = false;
                loop {
                    match opened[idx].1.read(&mut buf) {
                        Ok(0) => {
                            remove_dev = true;
                            break;
                        }
                        Ok(n) => {
                            let usable = n - (n % ev_size);
                            for offset in (0..usable).step_by(ev_size) {
                                if let Some((ev_type, code, value)) =
                                    decode_linux_input_event(&buf[offset..offset + ev_size], isize_bytes)
                                {
                                    if ev_type != EV_KEY {
                                        continue;
                                    }
                                    if code == KEY_VOLUMEUP && (value == 1 || value == 2) {
                                        sink.on_step(1);
                                    } else if code == KEY_VOLUMEDOWN && (value == 1 || value == 2) {
                                        sink.on_step(-1);
                                    } else if code == KEY_MUTE && value == 1 {
                                        sink.on_toggle_mute();
                                    }
                                }
                            }
                        }
                        Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                        Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                        Err(_) => {
                            remove_dev = true;
                            break;
                        }
                    }
                }
                if remove_dev {
                    opened.swap_remove(idx);
                } else {
                    idx += 1;
                }
            }

            std::thread::sleep(Duration::from_millis(15));
        }

        let mut g = inner.lock().unwrap();
        if !stop_flag.load(Ordering::Relaxed) {
            g.running = false;
            if g.mode.as_deref() == Some("evdev") {
                g.mode = None;
            }
        }
    }

    fn run_pactl_loop(
        stop_flag: Arc<AtomicBool>,
        pactl_child: Arc<Mutex<Option<Child>>>,
        inner: Arc<Mutex<HotkeyInner>>,
        sink: Arc<dyn HotkeySink>,
    ) {
        let mut child = match Command::new("pactl")
            .args(["subscribe"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(err) => {
                let mut g = inner.lock().unwrap();
                g.running = false;
                g.mode = None;
                g.last_error = Some(format!("Failed to start pactl subscribe: {err}"));
                return;
            }
        };

        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            let mut g = inner.lock().unwrap();
            g.running = false;
            g.mode = None;
            g.last_error = Some("Failed to capture pactl subscribe output.".into());
            return;
        };

        {
            let mut slot = pactl_child.lock().unwrap();
            if stop_flag.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
            *slot = Some(child);
        }

        // Initial anchor if already connected on an Edifier USB-C default sink.
        if sink.is_connected() {
            if let Some(def) = run_pactl(&["get-default-sink"]) {
                let def = def.trim().to_string();
                if crate::usb_audio::is_edifier_usb_sink_name(&def) {
                    let pct = set_sink_anchor(&inner, &def);
                    let mut g = inner.lock().unwrap();
                    g.anchored_sink = Some(def);
                    g.anchor_pct = pct;
                }
            }
        }

        let reader = BufReader::new(stdout);
        for line in reader.lines() {
            if stop_flag.load(Ordering::Relaxed) {
                break;
            }
            let Ok(line) = line else {
                break;
            };
            let low = line.to_ascii_lowercase();
            if !low.contains("on sink") && !low.contains("on server") {
                continue;
            }
            if !sink.is_connected() {
                continue;
            }
            let suppressed = {
                let g = inner.lock().unwrap();
                g.suppress_until.is_some_and(|t| Instant::now() < t)
            };
            if suppressed {
                continue;
            }

            let Some(default_sink_raw) = run_pactl(&["get-default-sink"]) else {
                continue;
            };
            let default_sink = default_sink_raw.trim().to_string();
            if default_sink.is_empty()
                || !crate::usb_audio::is_edifier_usb_sink_name(&default_sink)
            {
                inner.lock().unwrap().anchored_sink = None;
                continue;
            }

            let current_anchor = {
                let g = inner.lock().unwrap();
                if g.anchored_sink.as_deref() == Some(default_sink.as_str()) {
                    Some(g.anchor_pct)
                } else {
                    None
                }
            };

            let Some(anchor_pct) = current_anchor else {
                let pct = set_sink_anchor(&inner, &default_sink);
                let mut g = inner.lock().unwrap();
                g.anchored_sink = Some(default_sink);
                g.anchor_pct = pct;
                continue;
            };

            let vol_out = run_pactl(&["get-sink-volume", &default_sink]).unwrap_or_default();
            let mute_out = run_pactl(&["get-sink-mute", &default_sink]).unwrap_or_default();
            let (pct, muted) = crate::usb_audio::parse_linux_pactl_volume(&vol_out, &mute_out);
            match evaluate_pactl_anchor(pct, muted, anchor_pct) {
                PactlAnchorAction::None => continue,
                PactlAnchorAction::StepUp => sink.on_step(1),
                PactlAnchorAction::StepDown => sink.on_step(-1),
                PactlAnchorAction::ToggleMute => sink.on_toggle_mute(),
            }

            let new_pct = set_sink_anchor(&inner, &default_sink);
            inner.lock().unwrap().anchor_pct = new_pct;
        }

        let leftover = pactl_child.lock().unwrap().take();
        if let Some(mut c) = leftover {
            let _ = c.kill();
            let _ = c.wait();
        }
        if !stop_flag.load(Ordering::Relaxed) {
            let mut g = inner.lock().unwrap();
            g.running = false;
            if g.mode.as_deref() == Some("usb_sink") {
                g.mode = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sysfs_key_bitmap_64bit_and_32bit() {
        let sample = "ffffc000000000 3ff 0 400000320fc200 40830c900000000 \
                      0 210300 49d2c040ec00 1e378000000000 8010000010000000";
        let words = parse_sysfs_key_bitmap(sample);
        assert_eq!(words.len(), 10);
        assert!(sysfs_bitmap_has_key(&words, 64, KEY_MUTE));
        assert!(sysfs_bitmap_has_key(&words, 64, KEY_VOLUMEDOWN));
        assert!(sysfs_bitmap_has_key(&words, 64, KEY_VOLUMEUP));
        assert!(!sysfs_bitmap_has_key(&words, 64, 117));

        let zero = parse_sysfs_key_bitmap("0");
        assert!(!sysfs_bitmap_has_key(&zero, 64, KEY_VOLUMEUP));

        // 32-bit word layout: key 115 = word 3, bit 19 (0x80000)
        let words32 = parse_sysfs_key_bitmap("80000 0 0 0");
        assert!(sysfs_bitmap_has_key(&words32, 32, KEY_VOLUMEUP));
        assert!(!sysfs_bitmap_has_key(&words32, 32, KEY_VOLUMEDOWN));
    }

    #[test]
    fn decodes_linux_input_event_64_and_32_bit() {
        let mut ev64 = Vec::new();
        ev64.extend_from_slice(&123456i64.to_ne_bytes());
        ev64.extend_from_slice(&789i64.to_ne_bytes());
        ev64.extend_from_slice(&EV_KEY.to_ne_bytes());
        ev64.extend_from_slice(&KEY_VOLUMEUP.to_ne_bytes());
        ev64.extend_from_slice(&1i32.to_ne_bytes());
        assert_eq!(
            decode_linux_input_event(&ev64, 8),
            Some((EV_KEY, KEY_VOLUMEUP, 1))
        );
        assert_eq!(decode_linux_input_event(&ev64[..10], 8), None);

        let mut ev32 = Vec::new();
        ev32.extend_from_slice(&100i32.to_ne_bytes());
        ev32.extend_from_slice(&200i32.to_ne_bytes());
        ev32.extend_from_slice(&EV_KEY.to_ne_bytes());
        ev32.extend_from_slice(&KEY_MUTE.to_ne_bytes());
        ev32.extend_from_slice(&1i32.to_ne_bytes());
        assert_eq!(
            decode_linux_input_event(&ev32, 4),
            Some((EV_KEY, KEY_MUTE, 1))
        );
        assert_eq!(decode_linux_input_event(&ev32[..8], 4), None);
    }

    #[test]
    fn evaluates_pactl_anchor_actions() {
        assert_eq!(
            evaluate_pactl_anchor(Some(95), Some(false), 95),
            PactlAnchorAction::None
        );
        assert_eq!(
            evaluate_pactl_anchor(Some(100), Some(false), 95),
            PactlAnchorAction::StepUp
        );
        assert_eq!(
            evaluate_pactl_anchor(Some(90), Some(false), 95),
            PactlAnchorAction::StepDown
        );
        assert_eq!(
            evaluate_pactl_anchor(Some(95), Some(true), 95),
            PactlAnchorAction::ToggleMute
        );
        assert_eq!(
            evaluate_pactl_anchor(None, Some(false), 95),
            PactlAnchorAction::None
        );
    }
}
