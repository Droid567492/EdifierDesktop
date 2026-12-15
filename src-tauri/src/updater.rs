//! GitHub Releases auto-updater with repository move/rename detection.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use reqwest::redirect::Policy;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::version::{APP_VERSION, GITHUB_OWNER, GITHUB_REPO, GITHUB_REPO_URL, GITHUB_SEARCH_URL, PROJECT_NAME};

pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn parse_sha256sums(text: &str, filename: &str) -> Option<String> {
    let target = Path::new(filename)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(filename)
        .trim();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let Some(hash) = parts.next() else { continue };
        let Some(rest) = parts.next() else { continue };
        let candidate = rest.trim().trim_start_matches('*');
        let cand_name = Path::new(candidate)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(candidate);
        if (candidate == target || cand_name == target)
            && hash.len() == 64
            && hash.chars().all(|c| c.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn safe_unpack_tar_gz(archive_path: &Path, extract_dir: &Path) -> Result<(), String> {
    use std::path::Component;
    let file = std::fs::File::open(archive_path).map_err(|e| format!("Failed to open archive: {e}"))?;
    let gz = flate2::read::GzDecoder::new(file);
    let mut archive = tar::Archive::new(gz);
    let canon_root = std::fs::canonicalize(extract_dir)
        .map_err(|e| format!("Failed to resolve extract directory: {e}"))?;

    for entry_res in archive
        .entries()
        .map_err(|e| format!("Invalid tar archive: {e}"))?
    {
        let mut entry = entry_res.map_err(|e| format!("Corrupt tar entry: {e}"))?;
        let etype = entry.header().entry_type();
        if etype.is_symlink() || etype.is_hard_link() || !(etype.is_file() || etype.is_dir()) {
            return Err("Rejected unsupported link or special file inside update archive.".into());
        }
        let rel = entry
            .path()
            .map_err(|e| format!("Invalid entry path in archive: {e}"))?
            .into_owned();
        let mut clean = PathBuf::new();
        for comp in rel.components() {
            match comp {
                Component::Normal(p) => clean.push(p),
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err(format!(
                        "Rejected unsafe path inside update archive: {}",
                        rel.display()
                    ));
                }
            }
        }
        if clean.as_os_str().is_empty() {
            continue;
        }
        let dest = canon_root.join(&clean);
        if etype.is_dir() {
            std::fs::create_dir_all(&dest)
                .map_err(|e| format!("Failed creating directory: {e}"))?;
        } else {
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating parent directory: {e}"))?;
                let canon_parent = std::fs::canonicalize(parent)
                    .map_err(|e| format!("Failed resolving parent directory: {e}"))?;
                if !canon_parent.starts_with(&canon_root) {
                    return Err("Update archive entry escaped target directory.".into());
                }
            }
            entry
                .unpack(&dest)
                .map_err(|e| format!("Failed extracting {}: {e}", clean.display()))?;
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateState {
    pub status: String,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub release_url: Option<String>,
    pub release_notes: Option<String>,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: Option<u64>,
    pub install_mode: String,
    pub message: Option<String>,
    pub repo_url: String,
    pub repo_search_url: String,
    pub checked_at: Option<String>,
}

impl Default for UpdateState {
    fn default() -> Self {
        Self {
            status: "idle".into(),
            current_version: APP_VERSION.into(),
            latest_version: None,
            release_url: None,
            release_notes: None,
            asset_name: None,
            asset_url: None,
            asset_size: None,
            install_mode: detect_install_mode(),
            message: None,
            repo_url: GITHUB_REPO_URL.into(),
            repo_search_url: GITHUB_SEARCH_URL.into(),
            checked_at: None,
        }
    }
}

pub fn parse_version(tag: &str) -> Vec<u32> {
    let clean = tag.trim().trim_start_matches(['v', 'V']);
    let head = clean.split('-').next().unwrap_or("");
    let nums: Vec<u32> = head
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u32>().ok())
        .collect();
    if nums.is_empty() {
        vec![0]
    } else {
        nums
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum PrePart {
    Num(u32),
    Str(String),
}

pub fn is_prerelease_version(tag: &str) -> bool {
    let clean = tag.trim().trim_start_matches(['v', 'V']);
    clean.contains('-')
}

fn parse_prerelease(tag: &str) -> Option<Vec<PrePart>> {
    let clean = tag.trim().trim_start_matches(['v', 'V']);
    let (_, suffix) = clean.split_once('-')?;
    let mut parts = Vec::new();
    for raw in suffix.split(['.', '-']) {
        if raw.is_empty() {
            continue;
        }
        if let Ok(n) = raw.parse::<u32>() {
            parts.push(PrePart::Num(n));
        } else {
            parts.push(PrePart::Str(raw.to_ascii_lowercase()));
        }
    }
    if parts.is_empty() {
        parts.push(PrePart::Str(suffix.to_ascii_lowercase()));
    }
    Some(parts)
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    let mut a = parse_version(latest);
    let mut b = parse_version(current);
    let max_len = a.len().max(b.len());
    a.resize(max_len, 0);
    b.resize(max_len, 0);
    if a != b {
        return a > b;
    }
    match (parse_prerelease(latest), parse_prerelease(current)) {
        (None, Some(_)) => true,
        (Some(_), None) => false,
        (None, None) => false,
        (Some(lp), Some(cp)) => lp > cp,
    }
}

pub fn detect_linux_package_mode(app_dir: &Path) -> String {
    let marker = app_dir.join(".install-method");
    if let Ok(content) = std::fs::read_to_string(&marker) {
        let trimmed = content.trim();
        if matches!(trimmed, "linux_deb" | "linux_rpm" | "linux_arch") {
            return trimmed.to_string();
        }
    }
    let has_dpkg = which_exists("dpkg");
    if which_exists("pacman") && !has_dpkg {
        return "linux_arch".into();
    }
    if (which_exists("dnf") || which_exists("zypper") || which_exists("rpm")) && !has_dpkg {
        return "linux_rpm".into();
    }
    "linux_deb".into()
}

fn which_exists(bin: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths).any(|dir| {
                let p = dir.join(bin);
                p.is_file()
            })
        })
        .unwrap_or(false)
}

pub fn detect_install_mode() -> String {
    let Ok(exe) = std::env::current_exe() else {
        return "portable".into();
    };
    let exe_str = exe.to_string_lossy().to_ascii_lowercase();
    #[cfg(target_os = "windows")]
    {
        if exe
            .parent()
            .map(|p| p.join("uninstall.exe").exists() || p.join("unins000.exe").exists())
            .unwrap_or(false)
            || exe_str.contains("program files")
            || exe_str.contains("\\programs\\edifier")
        {
            return "windows_installer".into();
        }
        return "windows_portable".into();
    }
    #[cfg(target_os = "linux")]
    {
        if exe_str.starts_with("/usr/bin")
            || exe_str.starts_with("/opt/edifier-desktop")
            || exe_str.starts_with("/opt/edifier-m60-control")
        {
            return detect_linux_package_mode(exe.parent().unwrap_or(Path::new("/opt/edifier-desktop")));
        }
        return "linux_portable".into();
    }
    #[cfg(target_os = "macos")]
    {
        if exe_str.contains("/homebrew/") || exe_str.contains("/caskroom/") {
            return "macos_homebrew".into();
        }
        if exe_str.contains(".app/contents/macos") {
            return "macos_app".into();
        }
        return "macos_portable".into();
    }
    #[allow(unreachable_code)]
    "portable".into()
}

fn is_portable_linux_tar(n: &str) -> bool {
    n.ends_with(".tar.gz") && !n.contains(".pkg.tar.")
}

fn is_arch_pkg(n: &str) -> bool {
    n.ends_with(".pkg.tar.zst") || n.ends_with(".pkg.tar.xz")
}

pub fn select_release_asset<'a>(
    assets: &'a [ReleaseAsset],
    platform: &str,
    install_mode: &str,
) -> Option<&'a ReleaseAsset> {
    let find_matching = |preds: Vec<Box<dyn Fn(&str) -> bool>>| -> Option<&'a ReleaseAsset> {
        for pred in preds {
            for asset in assets {
                let low = asset.name.to_ascii_lowercase();
                if pred(&low) {
                    return Some(asset);
                }
            }
        }
        None
    };

    if platform == "win32" {
        if install_mode == "windows_installer" {
            return find_matching(vec![
                Box::new(|n| {
                    n.ends_with("win64-setup.exe") || (n.contains("setup") && n.ends_with(".exe"))
                }),
                Box::new(|n| n.ends_with(".msi")),
                Box::new(|n| {
                    n.ends_with("win64-portable.exe")
                        || n == "edifierdesktop.exe"
                        || n == "edifierm60control.exe"
                }),
                Box::new(|n| n.ends_with(".exe")),
            ]);
        }
        return find_matching(vec![
            Box::new(|n| {
                n.ends_with("win64-portable.exe")
                    || n == "edifierdesktop.exe"
                    || n == "edifierm60control.exe"
            }),
            Box::new(|n| n.ends_with(".exe") && !n.contains("setup")),
            Box::new(|n| n.ends_with(".exe")),
        ]);
    }

    if platform.starts_with("linux") {
        return match install_mode {
            "linux_deb" => find_matching(vec![
                Box::new(|n| n.ends_with(".deb")),
                Box::new(is_portable_linux_tar),
            ]),
            "linux_rpm" => find_matching(vec![
                Box::new(|n| n.ends_with(".rpm")),
                Box::new(is_portable_linux_tar),
            ]),
            "linux_arch" => find_matching(vec![
                Box::new(is_arch_pkg),
                Box::new(is_portable_linux_tar),
            ]),
            _ => find_matching(vec![
                Box::new(|n| {
                    n.ends_with("linux-x86_64.tar.gz")
                        || (n.contains("linux") && is_portable_linux_tar(n))
                }),
                Box::new(is_portable_linux_tar),
                Box::new(|n| n.ends_with(".deb")),
                Box::new(|n| n.ends_with(".rpm")),
                Box::new(is_arch_pkg),
            ]),
        };
    }

    if platform == "darwin" {
        return find_matching(vec![
            Box::new(|n| n.ends_with(".dmg")),
            Box::new(|n| n.ends_with(".zip") && (n.contains("mac") || n.contains("darwin"))),
            Box::new(|n| n.ends_with(".app.tar.gz")),
        ]);
    }

    None
}

fn update_cache_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    let base = PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into()))
        .join("EdifierDesktop");
    #[cfg(not(target_os = "windows"))]
    let base = PathBuf::from(
        std::env::var("XDG_CACHE_HOME")
            .unwrap_or_else(|_| format!("{}/.cache", std::env::var("HOME").unwrap_or_default())),
    )
    .join("EdifierDesktop");
    let dir = base.join("updates");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub struct UpdateManager {
    owner: String,
    repo: String,
    current_version: String,
    state: Mutex<UpdateState>,
    checksums_url: Mutex<Option<String>>,
}

impl UpdateManager {
    pub fn new() -> Self {
        Self::with_config(GITHUB_OWNER, GITHUB_REPO, APP_VERSION)
    }

    pub fn with_config(owner: &str, repo: &str, current_version: &str) -> Self {
        Self {
            owner: owner.to_string(),
            repo: repo.to_string(),
            current_version: current_version.to_string(),
            state: Mutex::new(UpdateState {
                current_version: current_version.to_string(),
                repo_url: format!("https://github.com/{owner}/{repo}"),
                ..Default::default()
            }),
            checksums_url: Mutex::new(None),
        }
    }

    pub fn snapshot(&self) -> UpdateState {
        self.state.lock().unwrap().clone()
    }

    fn repo_moved_message(&self, location: Option<&str>) -> String {
        let extra = location
            .map(|l| format!(" (returned location: {l})"))
            .unwrap_or_default();
        format!(
            "The GitHub repository '{}/{}' appears to have been renamed or moved{}, so auto-update could not verify the release. Please look up '{}' on GitHub to confirm the new repository name and avoid mistaking a renamed repo for a broken updater.",
            self.owner, self.repo, extra, PROJECT_NAME
        )
    }

    fn repo_not_found_message(&self) -> String {
        format!(
            "The GitHub repository '{}/{}' could not be found (HTTP 404). It may have changed name, moved, or been deleted. Please look up '{}' on GitHub to verify whether the repository changed its name.",
            self.owner, self.repo, PROJECT_NAME
        )
    }

    pub async fn check_for_updates(&self) -> UpdateState {
        let api_url = if is_prerelease_version(&self.current_version) {
            format!(
                "https://api.github.com/repos/{}/{}/releases?per_page=30",
                self.owner, self.repo
            )
        } else {
            format!(
                "https://api.github.com/repos/{}/{}/releases/latest",
                self.owner, self.repo
            )
        };
        self.check_against_url(&api_url, false).await
    }

    pub async fn check_against_url(&self, url: &str, follow_redirects: bool) -> UpdateState {
        {
            let mut st = self.state.lock().unwrap();
            st.status = "checking".into();
            st.message = None;
        }

        let client = reqwest::Client::builder()
            .redirect(if follow_redirects {
                Policy::limited(5)
            } else {
                Policy::none()
            })
            .timeout(std::time::Duration::from_secs(12))
            .build();

        let Ok(client) = client else {
            let mut st = self.state.lock().unwrap();
            st.status = "error".into();
            st.message = Some("Failed to build HTTP client.".into());
            return st.clone();
        };

        let resp = client
            .get(url)
            .header("Accept", "application/vnd.github+json")
            .header(
                "User-Agent",
                format!("EdifierDesktop/{}", self.current_version),
            )
            .header("X-GitHub-Api-Version", "2022-11-28")
            .send()
            .await;

        let checked_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);

        let resp = match resp {
            Ok(r) => r,
            Err(err) => {
                let mut st = self.state.lock().unwrap();
                st.checked_at = Some(checked_at);
                st.status = "error".into();
                st.message = Some(format!("Could not check for updates: {err}"));
                return st.clone();
            }
        };

        let code = resp.status().as_u16();
        if matches!(code, 301 | 302 | 307 | 308) {
            let loc = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            let mut st = self.state.lock().unwrap();
            st.checked_at = Some(checked_at);
            st.status = "repo_moved".into();
            st.message = Some(self.repo_moved_message(loc.as_deref()));
            return st.clone();
        }
        if matches!(code, 404 | 410) {
            let mut st = self.state.lock().unwrap();
            st.checked_at = Some(checked_at);
            st.status = "repo_not_found".into();
            st.message = Some(self.repo_not_found_message());
            return st.clone();
        }
        if code >= 400 {
            let mut st = self.state.lock().unwrap();
            st.checked_at = Some(checked_at);
            st.status = "error".into();
            st.message = Some(format!("Update check failed (GitHub HTTP {code})."));
            return st.clone();
        }

        let Ok(json) = resp.json::<serde_json::Value>().await else {
            let mut st = self.state.lock().unwrap();
            st.checked_at = Some(checked_at);
            st.status = "error".into();
            st.message = Some("Invalid JSON response from GitHub.".into());
            return st.clone();
        };

        let release: serde_json::Value = if let Some(items) = json.as_array() {
            let mut best: Option<&serde_json::Value> = None;
            for item in items {
                if item["draft"].as_bool().unwrap_or(false) {
                    continue;
                }
                let tag_str = item["tag_name"].as_str().unwrap_or("").trim();
                if tag_str.is_empty() {
                    continue;
                }
                match best {
                    None => best = Some(item),
                    Some(prev) => {
                        let prev_tag = prev["tag_name"].as_str().unwrap_or("").trim();
                        if is_newer_version(tag_str, prev_tag) {
                            best = Some(item);
                        }
                    }
                }
            }
            let Some(chosen_rel) = best else {
                let mut st = self.state.lock().unwrap();
                st.checked_at = Some(checked_at);
                st.status = "up_to_date".into();
                st.message = Some(format!(
                    "You are running the latest version ({}).",
                    self.current_version
                ));
                return st.clone();
            };
            chosen_rel.clone()
        } else {
            json
        };

        let html_url = release["html_url"].as_str().unwrap_or("").to_string();
        let expected_prefix = format!(
            "https://github.com/{}/{}/",
            self.owner, self.repo
        )
        .to_ascii_lowercase();
        if !html_url.is_empty() && !html_url.to_ascii_lowercase().starts_with(&expected_prefix) {
            let mut st = self.state.lock().unwrap();
            st.checked_at = Some(checked_at);
            st.status = "repo_moved".into();
            st.release_url = Some(html_url.clone());
            st.message = Some(self.repo_moved_message(Some(&html_url)));
            return st.clone();
        }

        let tag = release["tag_name"].as_str().unwrap_or("").trim().to_string();
        let latest = tag.trim_start_matches(['v', 'V']).to_string();
        let notes = release["body"]
            .as_str()
            .map(|s| s.chars().take(1500).collect::<String>())
            .filter(|s| !s.is_empty());

        let assets: Vec<ReleaseAsset> =
            serde_json::from_value(release["assets"].clone()).unwrap_or_default();
        let mode = self.state.lock().unwrap().install_mode.clone();
        let plat = if cfg!(target_os = "windows") {
            "win32"
        } else if cfg!(target_os = "macos") {
            "darwin"
        } else {
            "linux"
        };
        let chosen = select_release_asset(&assets, plat, &mode).cloned();
        let checksum_asset_url = assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case("sha256sums.txt"))
            .map(|a| a.browser_download_url.clone());
        *self.checksums_url.lock().unwrap() = checksum_asset_url;

        let mut st = self.state.lock().unwrap();
        st.checked_at = Some(checked_at);
        st.latest_version = if latest.is_empty() { None } else { Some(latest.clone()) };
        st.release_url = if html_url.is_empty() {
            Some(st.repo_url.clone())
        } else {
            Some(html_url)
        };
        st.release_notes = notes;
        if let Some(a) = chosen {
            st.asset_name = Some(a.name);
            st.asset_url = Some(a.browser_download_url);
            st.asset_size = a.size;
        } else {
            st.asset_name = None;
            st.asset_url = None;
            st.asset_size = None;
        }

        if !tag.is_empty() && is_newer_version(&tag, &self.current_version) {
            st.status = "update_available".into();
            st.message = Some(format!(
                "Version {latest} is available (you have {}).",
                self.current_version
            ));
        } else {
            st.status = "up_to_date".into();
            st.message = Some(format!(
                "You are running the latest version ({}).",
                self.current_version
            ));
        }
        st.clone()
    }

    pub async fn apply_update<F: FnOnce()>(&self, shutdown_cb: F) -> UpdateState {
        let st_now = self.snapshot();
        if st_now.status != "update_available" || st_now.asset_url.is_none() {
            let refreshed = self.check_for_updates().await;
            if refreshed.status != "update_available" {
                return refreshed;
            }
        }
        let st = self.snapshot();
        let mode = detect_install_mode();
        if mode == "macos_homebrew" {
            let mut g = self.state.lock().unwrap();
            g.status = "update_available".into();
            g.message = Some(
                "Installed via Homebrew. Run `brew upgrade --cask edifier-desktop` in Terminal to update."
                    .into(),
            );
            return g.clone();
        }
        let (Some(asset_url), Some(asset_name)) = (st.asset_url.clone(), st.asset_name.clone())
        else {
            let mut g = self.state.lock().unwrap();
            g.status = "error".into();
            g.message = Some("No compatible binary asset was found on the latest GitHub release.".into());
            return g.clone();
        };

        {
            let mut g = self.state.lock().unwrap();
            g.status = "updating".into();
            g.message = Some(format!("Downloading {asset_name}..."));
        }

        let cache_dir = update_cache_dir();
        let dest_file = cache_dir.join(
            Path::new(&asset_name)
                .file_name()
                .unwrap_or_else(|| std::ffi::OsStr::new("update.bin")),
        );

        let Ok(client) = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(180))
            .build()
        else {
            let mut g = self.state.lock().unwrap();
            g.status = "error".into();
            g.message = Some("Could not initialize download client.".into());
            return g.clone();
        };

        let bytes = match client.get(&asset_url).send().await {
            Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                Ok(b) => b,
                Err(err) => {
                    let mut g = self.state.lock().unwrap();
                    g.status = "error".into();
                    g.message = Some(format!("Update download failed: {err}"));
                    return g.clone();
                }
            },
            Ok(resp) => {
                let mut g = self.state.lock().unwrap();
                g.status = "error".into();
                g.message = Some(format!("Update download failed: HTTP {}", resp.status()));
                return g.clone();
            }
            Err(err) => {
                let mut g = self.state.lock().unwrap();
                g.status = "error".into();
                g.message = Some(format!("Update download failed: {err}"));
                return g.clone();
            }
        };

        let checksum_url_opt = self.checksums_url.lock().unwrap().clone();
        if let Some(checksum_url) = checksum_url_opt {
            match client.get(&checksum_url).send().await {
                Ok(resp) if resp.status().is_success() => match resp.text().await {
                    Ok(sums_text) => {
                        let Some(expected) = parse_sha256sums(&sums_text, &asset_name) else {
                            let mut g = self.state.lock().unwrap();
                            g.status = "error".into();
                            g.message = Some(format!(
                                "Update verification failed: checksum for {asset_name} missing in SHA256SUMS.txt."
                            ));
                            return g.clone();
                        };
                        let actual = sha256_hex(&bytes);
                        if actual != expected {
                            let mut g = self.state.lock().unwrap();
                            g.status = "error".into();
                            g.message = Some(
                                "Update verification failed: SHA-256 checksum mismatch.".into(),
                            );
                            return g.clone();
                        }
                    }
                    Err(err) => {
                        let mut g = self.state.lock().unwrap();
                        g.status = "error".into();
                        g.message = Some(format!("Could not read SHA256SUMS.txt: {err}"));
                        return g.clone();
                    }
                },
                Ok(resp) => {
                    let mut g = self.state.lock().unwrap();
                    g.status = "error".into();
                    g.message = Some(format!(
                        "Could not download SHA256SUMS.txt (HTTP {}).",
                        resp.status()
                    ));
                    return g.clone();
                }
                Err(err) => {
                    let mut g = self.state.lock().unwrap();
                    g.status = "error".into();
                    g.message = Some(format!("Could not download SHA256SUMS.txt: {err}"));
                    return g.clone();
                }
            }
        }

        if let Err(err) = std::fs::write(&dest_file, &bytes) {
            let mut g = self.state.lock().unwrap();
            g.status = "error".into();
            g.message = Some(format!("Failed writing update: {err}"));
            return g.clone();
        }

        #[cfg(target_os = "windows")]
        {
            if mode == "windows_installer" {
                let _ = std::process::Command::new(&dest_file).spawn();
                let mut g = self.state.lock().unwrap();
                g.status = "updated".into();
                g.message = Some("Installer launched. Restarting app to finish update...".into());
                shutdown_cb();
                return g.clone();
            }
            let current_exe = std::env::current_exe().unwrap_or_default();
            let bat_path = cache_dir.join("apply_update.bat");
            let bat = format!(
                "@echo off\r\ntimeout /t 2 /nobreak >nul\r\n:retry\r\nmove /y \"{}\" \"{}\" >nul 2>&1\r\nif errorlevel 1 (\r\n  timeout /t 1 /nobreak >nul\r\n  goto retry\r\n)\r\nstart \"\" \"{}\"\r\ndel \"%~f0\"\r\n",
                dest_file.display(),
                current_exe.display(),
                current_exe.display()
            );
            let _ = std::fs::write(&bat_path, bat);
            let _ = std::process::Command::new("cmd")
                .args(["/c", &bat_path.to_string_lossy()])
                .spawn();
            let mut g = self.state.lock().unwrap();
            g.status = "updated".into();
            g.message = Some("Replacing portable executable and restarting...".into());
            shutdown_cb();
            return g.clone();
        }

        #[cfg(target_os = "linux")]
        {
            let raw_exe = std::env::current_exe().unwrap_or_default();
            let raw_exe_str = raw_exe.to_string_lossy();
            let clean_exe_str = raw_exe_str
                .strip_suffix(" (deleted)")
                .unwrap_or(&raw_exe_str)
                .to_string();
            let old_pid = std::process::id();

            if matches!(mode.as_str(), "linux_deb" | "linux_rpm" | "linux_arch") {
                let relaunch_exe = if Path::new("/usr/bin/edifier-desktop").exists() {
                    "/usr/bin/edifier-desktop".to_string()
                } else if !clean_exe_str.is_empty() {
                    clean_exe_str
                } else {
                    "/usr/bin/edifier-desktop".to_string()
                };
                let cmd: Vec<String> = if mode == "linux_rpm" {
                    if which_exists("dnf") {
                        vec!["pkexec".into(), "dnf".into(), "install".into(), "-y".into(), dest_file.to_string_lossy().into()]
                    } else if which_exists("zypper") {
                        vec!["pkexec".into(), "zypper".into(), "--non-interactive".into(), "install".into(), "--allow-unsigned-rpm".into(), dest_file.to_string_lossy().into()]
                    } else {
                        vec!["pkexec".into(), "rpm".into(), "-Uvh".into(), dest_file.to_string_lossy().into()]
                    }
                } else if mode == "linux_arch" {
                    vec!["pkexec".into(), "pacman".into(), "-U".into(), "--noconfirm".into(), dest_file.to_string_lossy().into()]
                } else {
                    vec!["pkexec".into(), "apt-get".into(), "install".into(), "-y".into(), dest_file.to_string_lossy().into()]
                };
                let install_ok = if let Some((prog, args)) = cmd.split_first() {
                    match tokio::process::Command::new(prog).args(args).status().await {
                        Ok(status) => status.success(),
                        Err(_) => false,
                    }
                } else {
                    false
                };
                if !install_ok {
                    let mut g = self.state.lock().unwrap();
                    g.status = "error".into();
                    g.message = Some("Package update failed or was cancelled.".into());
                    return g.clone();
                }

                let sh_path = cache_dir.join("relaunch_update.sh");
                let script = concat!(
                    "#!/bin/sh\n",
                    "OLD_PID=\"$1\"\n",
                    "NEW_EXE=\"$2\"\n",
                    "i=0\n",
                    "while kill -0 \"$OLD_PID\" 2>/dev/null && [ \"$i\" -lt 40 ]; do\n",
                    "  sleep 0.25\n",
                    "  i=$((i + 1))\n",
                    "done\n",
                    "if [ -x \"$NEW_EXE\" ]; then\n",
                    "  nohup \"$NEW_EXE\" >/dev/null 2>&1 &\n",
                    "elif [ -x /usr/bin/edifier-desktop ]; then\n",
                    "  nohup /usr/bin/edifier-desktop >/dev/null 2>&1 &\n",
                    "fi\n",
                    "rm -f \"$0\"\n",
                );
                let _ = std::fs::write(&sh_path, script);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&sh_path, std::fs::Permissions::from_mode(0o755));
                }
                let _ = std::process::Command::new("/bin/sh")
                    .arg(&sh_path)
                    .arg(old_pid.to_string())
                    .arg(&relaunch_exe)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();

                let mut g = self.state.lock().unwrap();
                g.status = "updated".into();
                g.message = Some("Update installed. Restarting Edifier Desktop...".into());
                shutdown_cb();
                return g.clone();
            }

            let extract_dir = cache_dir.join("extracted");
            let _ = std::fs::remove_dir_all(&extract_dir);
            let _ = std::fs::create_dir_all(&extract_dir);
            if let Err(err) = safe_unpack_tar_gz(&dest_file, &extract_dir) {
                let mut g = self.state.lock().unwrap();
                g.status = "error".into();
                g.message = Some(err);
                return g.clone();
            }
            let current_exe = PathBuf::from(&clean_exe_str);
            let app_dir = current_exe.parent().unwrap_or(Path::new("."));
            let sh_path = cache_dir.join("apply_update.sh");
            let script = concat!(
                "#!/bin/sh\n",
                "OLD_PID=\"$1\"\n",
                "EXTRACT_DIR=\"$2\"\n",
                "APP_DIR=\"$3\"\n",
                "NEW_EXE=\"$4\"\n",
                "i=0\n",
                "while kill -0 \"$OLD_PID\" 2>/dev/null && [ \"$i\" -lt 40 ]; do\n",
                "  sleep 0.25\n",
                "  i=$((i + 1))\n",
                "done\n",
                "cp -rf \"$EXTRACT_DIR/.\" \"$APP_DIR/\"\n",
                "chmod +x \"$NEW_EXE\"\n",
                "nohup \"$NEW_EXE\" >/dev/null 2>&1 &\n",
                "rm -f \"$0\"\n",
            );
            let _ = std::fs::write(&sh_path, script);
            let _ = std::process::Command::new("/bin/sh")
                .arg(&sh_path)
                .arg(old_pid.to_string())
                .arg(&extract_dir)
                .arg(app_dir)
                .arg(&current_exe)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
            let mut g = self.state.lock().unwrap();
            g.status = "updated".into();
            g.message = Some("Replacing Linux portable bundle and restarting...".into());
            shutdown_cb();
            return g.clone();
        }

        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("open").arg(&dest_file).spawn();
            let _ = shutdown_cb;
            let mut g = self.state.lock().unwrap();
            g.status = "updated".into();
            g.message = Some(format!("Opened {asset_name} in Finder."));
            return g.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_parsing_and_comparison() {
        assert_eq!(parse_version("v1.2.0"), vec![1, 2, 0]);
        assert_eq!(parse_version("1.10.2"), vec![1, 10, 2]);
        assert!(is_newer_version("v2.0.0", "1.3.2"));
        assert!(!is_newer_version("v2.0.0", "2.0.0"));
        assert!(!is_newer_version("v1.9.9", "2.0.0"));
        assert!(is_prerelease_version("2.0.0-beta.4"));
        assert!(!is_prerelease_version("1.4.2"));
        assert!(is_newer_version("v2.0.0-beta.4", "2.0.0-beta.3"));
        assert!(is_newer_version("v2.0.0-beta.10", "2.0.0-beta.2"));
        assert!(is_newer_version("v2.0.0-rc.1", "2.0.0-beta.9"));
        assert!(is_newer_version("v2.0.0", "2.0.0-beta.4"));
        assert!(!is_newer_version("v2.0.0-beta.4", "2.0.0"));
        assert!(!is_newer_version("v2.0.0-beta.4", "2.0.0-beta.4"));
        assert!(is_newer_version("v2.1.0", "2.0.0-beta.4"));
    }

    #[test]
    fn asset_selection_windows_linux_macos() {
        let assets = vec![
            ReleaseAsset { name: "EdifierDesktop-v2.0.0-win64-setup.exe".into(), browser_download_url: "u1".into(), size: None },
            ReleaseAsset { name: "EdifierDesktop-v2.0.0-win64-portable.exe".into(), browser_download_url: "u2".into(), size: None },
            ReleaseAsset { name: "edifier-desktop_2.0.0_amd64.deb".into(), browser_download_url: "u3".into(), size: None },
            ReleaseAsset { name: "edifier-desktop-2.0.0-1-x86_64.pkg.tar.zst".into(), browser_download_url: "u4".into(), size: None },
            ReleaseAsset { name: "edifier-desktop-v2.0.0-linux-x86_64.tar.gz".into(), browser_download_url: "u5".into(), size: None },
            ReleaseAsset { name: "edifier-desktop-2.0.0-1.x86_64.rpm".into(), browser_download_url: "u6".into(), size: None },
            ReleaseAsset { name: "EdifierDesktop_2.0.0_aarch64.dmg".into(), browser_download_url: "u7".into(), size: None },
        ];
        assert!(select_release_asset(&assets, "win32", "windows_installer").unwrap().name.ends_with("setup.exe"));
        assert!(select_release_asset(&assets, "win32", "windows_portable").unwrap().name.ends_with("portable.exe"));
        assert_eq!(select_release_asset(&assets, "linux", "linux_deb").unwrap().name, "edifier-desktop_2.0.0_amd64.deb");
        assert_eq!(select_release_asset(&assets, "linux", "linux_rpm").unwrap().name, "edifier-desktop-2.0.0-1.x86_64.rpm");
        assert_eq!(select_release_asset(&assets, "linux", "linux_arch").unwrap().name, "edifier-desktop-2.0.0-1-x86_64.pkg.tar.zst");
        assert_eq!(select_release_asset(&assets, "linux", "linux_portable").unwrap().name, "edifier-desktop-v2.0.0-linux-x86_64.tar.gz");
        assert_eq!(select_release_asset(&assets, "darwin", "macos_app").unwrap().name, "EdifierDesktop_2.0.0_aarch64.dmg");
    }

    #[test]
    fn detect_linux_package_markers() {
        let tmp = std::env::temp_dir().join(format!(
            "edifier_upd_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        for mode in ["linux_deb", "linux_rpm", "linux_arch"] {
            std::fs::write(tmp.join(".install-method"), format!("{mode}\n")).unwrap();
            assert_eq!(detect_linux_package_mode(&tmp), mode);
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn repo_move_and_404_messages() {
        let mgr = UpdateManager::with_config("Droid567492", "EdifierDesktop", "2.0.0");
        assert!(mgr.repo_moved_message(None).contains("Edifier Desktop"));
        assert!(mgr.repo_not_found_message().contains("Edifier Desktop"));
    }

    #[test]
    fn parses_sha256sums_and_hashes_bytes() {
        let h = sha256_hex(b"edifier");
        assert_eq!(
            h,
            "5707e2d3abcc56ae829d762f01ef33fd89430a348173714e951931b02850e4b0"
        );
        let manifest = format!(
            "# checksums\n{h}  EdifierDesktop-v2.0.0-win64-setup.exe\n\
             AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA *edifier-desktop.deb\n"
        );
        assert_eq!(
            parse_sha256sums(&manifest, "EdifierDesktop-v2.0.0-win64-setup.exe").as_deref(),
            Some(h.as_str())
        );
        assert_eq!(
            parse_sha256sums(&manifest, "edifier-desktop.deb").as_deref(),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
        assert_eq!(parse_sha256sums(&manifest, "missing.exe"), None);
    }
}
