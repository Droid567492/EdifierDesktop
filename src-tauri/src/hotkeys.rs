//! Opt-in Windows global media volume key hook -> Edifier BLE hardware volume.

use std::sync::{Arc, Mutex};

pub trait HotkeySink: Send + Sync + 'static {
    fn on_step(&self, delta: i32);
    fn on_toggle_mute(&self);
}

#[derive(Default)]
struct HotkeyInner {
    running: bool,
    last_error: Option<String>,
    #[cfg(target_os = "windows")]
    thread_id: Option<u32>,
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

    pub fn last_error(&self) -> Option<String> {
        self.inner.lock().unwrap().last_error.clone()
    }

    pub fn start(&self) -> bool {
        #[cfg(not(target_os = "windows"))]
        {
            self.inner.lock().unwrap().last_error =
                Some("Global RegisterHotKey is only supported on Windows.".into());
            return false;
        }

        #[cfg(target_os = "windows")]
        {
            use std::sync::mpsc;
            let mut guard = self.inner.lock().unwrap();
            if guard.running {
                return true;
            }
            guard.last_error = None;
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
                    g.thread_id = None;
                })
                .ok();

            rx.recv_timeout(std::time::Duration::from_secs(2))
                .unwrap_or(false)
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
    }
}
