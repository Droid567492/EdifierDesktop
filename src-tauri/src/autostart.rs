//! Cross-platform login autostart integration (Windows Registry, Linux XDG, macOS LaunchAgents).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[cfg(target_os = "windows")]
const RUN_KEY_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(target_os = "windows")]
const RUN_VALUE_NAME: &str = "EdifierDesktop";
#[cfg(target_os = "windows")]
const LEGACY_RUN_VALUE_NAME: &str = "EdifierM60Control";

#[cfg(target_os = "linux")]
const LINUX_DESKTOP_FILENAME: &str = "edifier-desktop.desktop";
#[cfg(target_os = "linux")]
const LEGACY_LINUX_DESKTOP_FILENAME: &str = "edifier-m60-control.desktop";

#[cfg(target_os = "macos")]
const MACOS_PLIST_NAME: &str = "com.droid567492.edifierdesktop.plist";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutostartResult {
    pub enabled: bool,
    pub command: Option<String>,
    pub error: Option<String>,
}

pub fn get_startup_command() -> String {
    let exe = std::env::current_exe()
        .unwrap_or_else(|_| PathBuf::from("edifier-desktop"));
    format!("\"{}\" --background", exe.display())
}

#[cfg(target_os = "linux")]
fn linux_autostart_file(filename: &str) -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("autostart").join(filename);
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home)
        .join(".config")
        .join("autostart")
        .join(filename)
}

#[cfg(target_os = "macos")]
fn macos_launch_agent_file() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home)
        .join("Library")
        .join("LaunchAgents")
        .join(MACOS_PLIST_NAME)
}

pub fn is_autostart_enabled() -> bool {
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(key) = hkcu.open_subkey(RUN_KEY_PATH) {
            for name in [RUN_VALUE_NAME, LEGACY_RUN_VALUE_NAME] {
                if let Ok(val) = key.get_value::<String, _>(name) {
                    if !val.trim().is_empty() {
                        return true;
                    }
                }
            }
        }
        return false;
    }

    #[cfg(target_os = "linux")]
    {
        return linux_autostart_file(LINUX_DESKTOP_FILENAME).exists()
            || linux_autostart_file(LEGACY_LINUX_DESKTOP_FILENAME).exists();
    }

    #[cfg(target_os = "macos")]
    {
        return macos_launch_agent_file().exists();
    }

    #[allow(unreachable_code)]
    false
}

pub fn set_autostart(enabled: bool) -> AutostartResult {
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if enabled {
            let cmd = get_startup_command();
            match hkcu.create_subkey(RUN_KEY_PATH) {
                Ok((key, _)) => {
                    if let Err(err) = key.set_value(RUN_VALUE_NAME, &cmd) {
                        return AutostartResult {
                            enabled: is_autostart_enabled(),
                            command: None,
                            error: Some(err.to_string()),
                        };
                    }
                    let _ = key.delete_value(LEGACY_RUN_VALUE_NAME);
                    return AutostartResult {
                        enabled: true,
                        command: Some(cmd),
                        error: None,
                    };
                }
                Err(err) => {
                    return AutostartResult {
                        enabled: is_autostart_enabled(),
                        command: None,
                        error: Some(err.to_string()),
                    };
                }
            }
        } else {
            if let Ok(key) = hkcu.open_subkey_with_flags(
                RUN_KEY_PATH,
                winreg::enums::KEY_SET_VALUE,
            ) {
                let _ = key.delete_value(RUN_VALUE_NAME);
                let _ = key.delete_value(LEGACY_RUN_VALUE_NAME);
            }
            return AutostartResult {
                enabled: false,
                command: None,
                error: None,
            };
        }
    }

    #[cfg(target_os = "linux")]
    {
        let desktop_file = linux_autostart_file(LINUX_DESKTOP_FILENAME);
        let legacy_file = linux_autostart_file(LEGACY_LINUX_DESKTOP_FILENAME);
        if enabled {
            let cmd = get_startup_command();
            if let Some(parent) = desktop_file.parent() {
                if let Err(err) = std::fs::create_dir_all(parent) {
                    return AutostartResult {
                        enabled: is_autostart_enabled(),
                        command: None,
                        error: Some(err.to_string()),
                    };
                }
            }
            let content = format!(
                "[Desktop Entry]\nType=Application\nName=Edifier Desktop\nComment=Control Edifier M60 & M90 speakers over Bluetooth LE and USB-C\nExec={cmd}\nIcon=edifier-desktop\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
            );
            if let Err(err) = std::fs::write(&desktop_file, content) {
                return AutostartResult {
                    enabled: is_autostart_enabled(),
                    command: None,
                    error: Some(err.to_string()),
                };
            }
            let _ = std::fs::remove_file(&legacy_file);
            return AutostartResult {
                enabled: true,
                command: Some(cmd),
                error: None,
            };
        } else {
            let _ = std::fs::remove_file(&desktop_file);
            let _ = std::fs::remove_file(&legacy_file);
            return AutostartResult {
                enabled: false,
                command: None,
                error: None,
            };
        }
    }

    #[cfg(target_os = "macos")]
    {
        let plist = macos_launch_agent_file();
        if enabled {
            let exe = std::env::current_exe()
                .unwrap_or_else(|_| PathBuf::from("edifier-desktop"));
            if let Some(parent) = plist.parent() {
                if let Err(err) = std::fs::create_dir_all(parent) {
                    return AutostartResult {
                        enabled: is_autostart_enabled(),
                        command: None,
                        error: Some(err.to_string()),
                    };
                }
            }
            let content = format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>com.droid567492.edifierdesktop</string>
  <key>ProgramArguments</key>
  <array>
    <string>{}</string>
    <string>--background</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
</dict>
</plist>
"#,
                exe.display()
            );
            if let Err(err) = std::fs::write(&plist, content) {
                return AutostartResult {
                    enabled: is_autostart_enabled(),
                    command: None,
                    error: Some(err.to_string()),
                };
            }
            return AutostartResult {
                enabled: true,
                command: Some(get_startup_command()),
                error: None,
            };
        } else {
            let _ = std::fs::remove_file(&plist);
            return AutostartResult {
                enabled: false,
                command: None,
                error: None,
            };
        }
    }

    #[allow(unreachable_code)]
    AutostartResult {
        enabled: false,
        command: None,
        error: Some("Start at login is not supported on this OS.".into()),
    }
}
