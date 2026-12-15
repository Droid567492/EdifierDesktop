"""GitHub Releases auto-updater with repository move/rename detection."""

from __future__ import annotations

import asyncio
from dataclasses import asdict, dataclass
import hashlib
import logging
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
from typing import Any, Callable

import httpx

from .version import (
    APP_VERSION,
    GITHUB_OWNER,
    GITHUB_REPO,
    GITHUB_REPO_URL,
    GITHUB_SEARCH_URL,
    PROJECT_NAME,
)

logger = logging.getLogger(__name__)


def parse_sha256sums(text: str, filename: str) -> str | None:
    target = Path(filename).name.strip()
    for line in text.splitlines():
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        parts = stripped.split(None, 1)
        if len(parts) != 2:
            continue
        digest, raw_name = parts
        candidate = raw_name.strip().lstrip("*")
        if (
            (candidate == target or Path(candidate).name == target)
            and len(digest) == 64
            and all(c in "0123456789abcdefABCDEF" for c in digest)
        ):
            return digest.lower()
    return None


def parse_version(tag: str) -> tuple[int, ...]:
    """Parse a release tag like 'v1.2.3' or '1.2.3' into a numeric tuple."""
    clean = tag.strip().lstrip("vV")
    nums = [int(m) for m in re.findall(r"\d+", clean.split("-", 1)[0])]
    return tuple(nums) if nums else (0,)


def is_prerelease_version(tag: str) -> bool:
    """Return True if a version or tag carries a SemVer pre-release suffix (e.g. -beta.4)."""
    clean = tag.strip().lstrip("vV")
    return "-" in clean


def parse_prerelease(tag: str) -> tuple[tuple[int, int | str], ...] | None:
    """Parse pre-release identifiers per SemVer 2.0 precedence (None for stable releases)."""
    clean = tag.strip().lstrip("vV")
    if "-" not in clean:
        return None
    suffix = clean.split("-", 1)[1]
    parts = [p for p in re.split(r"[.\-]+", suffix) if p]
    if not parts:
        return ((1, suffix.lower()),)
    parsed: list[tuple[int, int | str]] = []
    for part in parts:
        if part.isdigit():
            parsed.append((0, int(part)))
        else:
            parsed.append((1, part.lower()))
    return tuple(parsed)


def is_newer_version(latest: str, current: str = APP_VERSION) -> bool:
    a = list(parse_version(latest))
    b = list(parse_version(current))
    max_len = max(len(a), len(b))
    a.extend([0] * (max_len - len(a)))
    b.extend([0] * (max_len - len(b)))
    if tuple(a) != tuple(b):
        return tuple(a) > tuple(b)
    latest_pre = parse_prerelease(latest)
    current_pre = parse_prerelease(current)
    if latest_pre is None and current_pre is not None:
        return True
    if latest_pre is not None and current_pre is None:
        return False
    if latest_pre is None and current_pre is None:
        return False
    assert latest_pre is not None and current_pre is not None
    return latest_pre > current_pre


def detect_install_mode() -> str:
    """Identify how the app is currently installed/running."""
    if not getattr(sys, "frozen", False):
        return "source"
    exe_path = Path(sys.executable).resolve()
    if sys.platform == "win32":
        if (exe_path.parent / "unins000.exe").exists() or "program files" in str(
            exe_path
        ).lower():
            return "windows_installer"
        return "windows_portable"
    if sys.platform.startswith("linux"):
        exe_str = str(exe_path)
        if exe_str.startswith("/opt/edifier-desktop") or exe_str.startswith(
            "/opt/edifier-m60-control"
        ):
            return detect_linux_package_mode(exe_path.parent)
        return "linux_portable"
    return "portable"


LINUX_PACKAGE_MODES = frozenset({"linux_deb", "linux_rpm", "linux_arch"})


def detect_linux_package_mode(app_dir: Path) -> str:
    """Return linux_deb / linux_rpm / linux_arch for a system-installed package."""
    marker = app_dir / ".install-method"
    try:
        if marker.is_file():
            value = marker.read_text(encoding="utf-8").strip()
            if value in LINUX_PACKAGE_MODES:
                return value
    except OSError:
        pass
    has_dpkg = bool(shutil.which("dpkg"))
    if shutil.which("pacman") and not has_dpkg:
        return "linux_arch"
    if (shutil.which("dnf") or shutil.which("zypper") or shutil.which("rpm")) and not has_dpkg:
        return "linux_rpm"
    return "linux_deb"


def select_release_asset(
    assets: list[dict[str, Any]],
    platform_name: str | None = None,
    install_mode: str | None = None,
) -> dict[str, Any] | None:
    """Select the best matching release asset for the current OS and install mode."""
    plat = platform_name or sys.platform
    mode = install_mode or detect_install_mode()

    def _find_matching(preds: list[Callable[[str], bool]]) -> dict[str, Any] | None:
        for pred in preds:
            for asset in assets:
                name = str(asset.get("name") or "").lower()
                if pred(name):
                    return asset
        return None

    if plat == "win32":
        if mode == "windows_installer":
            return _find_matching(
                [
                    lambda n: n.endswith("win64-setup.exe") or "setup" in n and n.endswith(".exe"),
                    lambda n: n.endswith("win64-portable.exe")
                    or n in {"edifierdesktop.exe", "edifierm60control.exe"},
                    lambda n: n.endswith(".exe"),
                ]
            )
        return _find_matching(
            [
                lambda n: n.endswith("win64-portable.exe")
                or n in {"edifierdesktop.exe", "edifierm60control.exe"},
                lambda n: n.endswith(".exe") and "setup" not in n,
                lambda n: n.endswith(".exe"),
            ]
        )

    if plat.startswith("linux"):

        def _is_portable_tar(n: str) -> bool:
            return n.endswith(".tar.gz") and ".pkg.tar." not in n

        def _is_arch_pkg(n: str) -> bool:
            return n.endswith(".pkg.tar.zst") or n.endswith(".pkg.tar.xz")

        if mode == "linux_deb":
            return _find_matching([lambda n: n.endswith(".deb"), _is_portable_tar])
        if mode == "linux_rpm":
            return _find_matching([lambda n: n.endswith(".rpm"), _is_portable_tar])
        if mode == "linux_arch":
            return _find_matching([_is_arch_pkg, _is_portable_tar])
        return _find_matching(
            [
                lambda n: n.endswith("linux-x86_64.tar.gz")
                or ("linux" in n and _is_portable_tar(n)),
                _is_portable_tar,
                lambda n: n.endswith(".deb"),
                lambda n: n.endswith(".rpm"),
                _is_arch_pkg,
            ]
        )

    return None


@dataclass
class UpdateState:
    status: str = "idle"  # idle | checking | up_to_date | update_available | updating | updated | repo_moved | repo_not_found | error
    current_version: str = APP_VERSION
    latest_version: str | None = None
    release_url: str | None = None
    release_notes: str | None = None
    asset_name: str | None = None
    asset_url: str | None = None
    asset_size: int | None = None
    install_mode: str = detect_install_mode()
    message: str | None = None
    repo_url: str = GITHUB_REPO_URL
    repo_search_url: str = GITHUB_SEARCH_URL
    checked_at: str | None = None

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


def _update_cache_dir() -> Path:
    if sys.platform == "win32":
        base = Path(os.environ.get("LOCALAPPDATA", Path.cwd())) / "EdifierDesktop"
    else:
        base = (
            Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache"))
            / "EdifierDesktop"
        )
    path = base / "updates"
    path.mkdir(parents=True, exist_ok=True)
    return path


class UpdateManager:
    """Checks GitHub Releases and installs compatible updates for Windows & Linux."""

    def __init__(
        self,
        owner: str = GITHUB_OWNER,
        repo: str = GITHUB_REPO,
        current_version: str = APP_VERSION,
    ) -> None:
        self.owner = owner
        self.repo = repo
        self.current_version = current_version
        self.state = UpdateState(
            current_version=current_version,
            install_mode=detect_install_mode(),
            repo_url=f"https://github.com/{owner}/{repo}",
        )
        self._checksums_url: str | None = None

    def _repo_moved_message(self, location: str | None = None) -> str:
        extra = f" (returned location: {location})" if location else ""
        return (
            f"The GitHub repository '{self.owner}/{self.repo}' appears to have been "
            f"renamed or moved{extra}, so auto-update could not verify the release. "
            f"Please look up '{PROJECT_NAME}' on GitHub to confirm the new repository "
            "name and avoid mistaking a renamed repo for a broken updater."
        )

    def _repo_not_found_message(self) -> str:
        return (
            f"The GitHub repository '{self.owner}/{self.repo}' could not be found "
            "(HTTP 404). It may have changed name, moved, or been deleted. "
            f"Please look up '{PROJECT_NAME}' on GitHub to verify whether the "
            "repository changed its name."
        )

    async def check_for_updates(
        self, client: httpx.AsyncClient | None = None
    ) -> dict[str, Any]:
        from datetime import datetime, timezone

        self.state.status = "checking"
        self.state.message = None
        if is_prerelease_version(self.current_version):
            api_url = (
                f"https://api.github.com/repos/{self.owner}/{self.repo}/releases?per_page=30"
            )
        else:
            api_url = (
                f"https://api.github.com/repos/{self.owner}/{self.repo}/releases/latest"
            )
        headers = {
            "Accept": "application/vnd.github+json",
            "User-Agent": f"EdifierDesktop/{self.current_version}",
            "X-GitHub-Api-Version": "2022-11-28",
        }

        own_client = client is None
        if own_client:
            client = httpx.AsyncClient(
                headers=headers, follow_redirects=False, timeout=12.0
            )
        try:
            resp = await client.get(api_url, headers=headers)
            self.state.checked_at = datetime.now(timezone.utc).isoformat(
                timespec="seconds"
            )

            if resp.status_code in (301, 302, 307, 308):
                loc = resp.headers.get("location")
                self.state.status = "repo_moved"
                self.state.message = self._repo_moved_message(loc)
                return self.state.to_dict()

            if resp.status_code in (404, 410):
                self.state.status = "repo_not_found"
                self.state.message = self._repo_not_found_message()
                return self.state.to_dict()

            if resp.status_code >= 400:
                self.state.status = "error"
                self.state.message = (
                    f"Update check failed (GitHub HTTP {resp.status_code})."
                )
                return self.state.to_dict()

            raw_data = resp.json()
            if isinstance(raw_data, list):
                candidates = [
                    item
                    for item in raw_data
                    if isinstance(item, dict)
                    and not item.get("draft")
                    and str(item.get("tag_name") or "").strip()
                ]
                if not candidates:
                    self.state.status = "up_to_date"
                    self.state.message = (
                        f"You are running the latest version ({self.current_version})."
                    )
                    return self.state.to_dict()
                best = candidates[0]
                for item in candidates[1:]:
                    if is_newer_version(
                        str(item.get("tag_name") or ""),
                        str(best.get("tag_name") or ""),
                    ):
                        best = item
                data = best
            else:
                data = raw_data
            html_url = str(data.get("html_url") or "")
            expected_prefix = f"https://github.com/{self.owner}/{self.repo}/".lower()
            if html_url and not html_url.lower().startswith(expected_prefix):
                self.state.status = "repo_moved"
                self.state.release_url = html_url
                self.state.message = self._repo_moved_message(html_url)
                return self.state.to_dict()

            tag = str(data.get("tag_name") or "").strip()
            self.state.latest_version = tag.lstrip("vV") or None
            self.state.release_url = html_url or self.state.repo_url
            self.state.release_notes = str(data.get("body") or "")[:1500] or None

            assets = list(data.get("assets") or [])
            self._checksums_url = next(
                (
                    a.get("browser_download_url")
                    for a in assets
                    if str(a.get("name") or "").lower() == "sha256sums.txt"
                    and a.get("browser_download_url")
                ),
                None,
            )
            chosen = select_release_asset(
                assets, platform_name=sys.platform, install_mode=self.state.install_mode
            )
            if chosen:
                self.state.asset_name = chosen.get("name")
                self.state.asset_url = chosen.get("browser_download_url")
                self.state.asset_size = chosen.get("size")
            else:
                self.state.asset_name = None
                self.state.asset_url = None
                self.state.asset_size = None

            if tag and is_newer_version(tag, self.current_version):
                self.state.status = "update_available"
                self.state.message = (
                    f"Version {self.state.latest_version} is available "
                    f"(you have {self.current_version})."
                )
            else:
                self.state.status = "up_to_date"
                self.state.message = (
                    f"You are running the latest version ({self.current_version})."
                )
            return self.state.to_dict()
        except Exception as exc:
            self.state.status = "error"
            self.state.message = f"Could not check for updates: {exc}"
            return self.state.to_dict()
        finally:
            if own_client and client is not None:
                await client.aclose()

    async def apply_update(
        self, shutdown_cb: Callable[[], None] | None = None
    ) -> dict[str, Any]:
        """Download and install the latest compatible release asset."""
        if self.state.status != "update_available" or not self.state.asset_url:
            await self.check_for_updates()
        if self.state.status != "update_available":
            return self.state.to_dict()

        mode = detect_install_mode()
        self.state.install_mode = mode
        if mode == "source":
            self.state.message = (
                "Running from source — pull the latest commit with 'git pull' or "
                "download the release binary from GitHub."
            )
            return self.state.to_dict()

        if not self.state.asset_url or not self.state.asset_name:
            self.state.status = "error"
            self.state.message = (
                "No compatible binary asset was found on the latest GitHub release."
            )
            return self.state.to_dict()

        self.state.status = "updating"
        self.state.message = f"Downloading {self.state.asset_name}..."
        cache_dir = _update_cache_dir()
        dest_file = cache_dir / Path(self.state.asset_name).name

        try:
            hasher = hashlib.sha256()
            async with httpx.AsyncClient(follow_redirects=True, timeout=180.0) as client:
                async with client.stream("GET", self.state.asset_url) as resp:
                    resp.raise_for_status()
                    with dest_file.open("wb") as f:
                        async for chunk in resp.aiter_bytes(65536):
                            hasher.update(chunk)
                            f.write(chunk)
                if self._checksums_url:
                    sums_resp = await client.get(self._checksums_url)
                    sums_resp.raise_for_status()
                    expected_hash = parse_sha256sums(sums_resp.text, self.state.asset_name)
                    if expected_hash is None:
                        dest_file.unlink(missing_ok=True)
                        self.state.status = "error"
                        self.state.message = (
                            f"Update verification failed: checksum for {self.state.asset_name} missing in SHA256SUMS.txt."
                        )
                        return self.state.to_dict()
                    if hasher.hexdigest().lower() != expected_hash:
                        dest_file.unlink(missing_ok=True)
                        self.state.status = "error"
                        self.state.message = (
                            "Update verification failed: SHA-256 checksum mismatch."
                        )
                        return self.state.to_dict()
        except Exception as exc:
            dest_file.unlink(missing_ok=True)
            self.state.status = "error"
            self.state.message = f"Update download failed: {exc}"
            return self.state.to_dict()

        try:
            if mode == "windows_installer":
                subprocess.Popen(
                    [
                        str(dest_file),
                        "/SILENT",
                        "/CLOSEAPPLICATIONS",
                        "/RESTARTAPPLICATIONS",
                    ],
                    creationflags=getattr(subprocess, "DETACHED_PROCESS", 0),
                )
                self.state.status = "updated"
                self.state.message = "Installer launched. Restarting app to finish update..."
                if shutdown_cb:
                    shutdown_cb()
                return self.state.to_dict()

            if mode == "windows_portable":
                current_exe = Path(sys.executable).resolve()
                bat_path = cache_dir / "apply_update.bat"
                bat_content = (
                    "@echo off\r\n"
                    "timeout /t 2 /nobreak >nul\r\n"
                    ":retry\r\n"
                    f'move /y "{dest_file}" "{current_exe}" >nul 2>&1\r\n'
                    "if errorlevel 1 (\r\n"
                    "  timeout /t 1 /nobreak >nul\r\n"
                    "  goto retry\r\n"
                    ")\r\n"
                    f'start "" "{current_exe}"\r\n'
                    'del "%~f0"\r\n'
                )
                bat_path.write_text(bat_content, encoding="utf-8")
                subprocess.Popen(
                    ["cmd", "/c", str(bat_path)],
                    creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0)
                    | getattr(subprocess, "DETACHED_PROCESS", 0),
                )
                self.state.status = "updated"
                self.state.message = "Replacing portable executable and restarting..."
                if shutdown_cb:
                    shutdown_cb()
                return self.state.to_dict()

            if mode in LINUX_PACKAGE_MODES:
                old_pid = os.getpid()
                usr_launcher = Path("/usr/bin/edifier-desktop")
                if usr_launcher.exists() and os.access(usr_launcher, os.X_OK):
                    relaunch_exe = str(usr_launcher)
                else:
                    relaunch_exe = str(Path(sys.executable).resolve()).removesuffix(" (deleted)")
                if mode == "linux_rpm":
                    if shutil.which("dnf"):
                        cmd = ["pkexec", "dnf", "install", "-y", str(dest_file)]
                    elif shutil.which("zypper"):
                        cmd = [
                            "pkexec",
                            "zypper",
                            "--non-interactive",
                            "install",
                            "--allow-unsigned-rpm",
                            str(dest_file),
                        ]
                    else:
                        cmd = ["pkexec", "rpm", "-Uvh", str(dest_file)]
                elif mode == "linux_arch":
                    cmd = ["pkexec", "pacman", "-U", "--noconfirm", str(dest_file)]
                else:
                    cmd = ["pkexec", "apt-get", "install", "-y", str(dest_file)]
                res = await asyncio.to_thread(
                    subprocess.run,
                    cmd,
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
                if res.returncode != 0:
                    self.state.status = "error"
                    self.state.message = (
                        f"Package update failed or was cancelled (exit code {res.returncode})."
                    )
                    return self.state.to_dict()
                sh_path = cache_dir / "relaunch_update.sh"
                sh_script = (
                    "#!/bin/sh\n"
                    'OLD_PID="$1"\n'
                    'NEW_EXE="$2"\n'
                    "i=0\n"
                    'while kill -0 "$OLD_PID" 2>/dev/null && [ "$i" -lt 40 ]; do\n'
                    "  sleep 0.25\n"
                    "  i=$((i + 1))\n"
                    "done\n"
                    'if [ -x "$NEW_EXE" ]; then\n'
                    '  nohup "$NEW_EXE" >/dev/null 2>&1 &\n'
                    "elif [ -x /usr/bin/edifier-desktop ]; then\n"
                    "  nohup /usr/bin/edifier-desktop >/dev/null 2>&1 &\n"
                    "fi\n"
                    'rm -f "$0"\n'
                )
                sh_path.write_text(sh_script, encoding="utf-8")
                os.chmod(sh_path, 0o755)
                subprocess.Popen(
                    ["/bin/sh", str(sh_path), str(old_pid), relaunch_exe],
                    start_new_session=True,
                    stdin=subprocess.DEVNULL,
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
                self.state.status = "updated"
                self.state.message = "Update installed. Restarting Edifier Desktop..."
                if shutdown_cb:
                    shutdown_cb()
                return self.state.to_dict()

            if mode == "linux_portable":
                extract_dir = cache_dir / "extracted"
                if extract_dir.exists():
                    import shutil

                    shutil.rmtree(extract_dir, ignore_errors=True)
                extract_dir.mkdir(parents=True, exist_ok=True)
                with tarfile.open(dest_file, "r:gz") as tf:
                    tf.extractall(extract_dir, filter="data")
                current_exe = Path(sys.executable).resolve()
                app_dir = current_exe.parent
                sh_path = cache_dir / "apply_update.sh"
                # Locate extracted binary directory
                src_dir = extract_dir
                for candidate in extract_dir.rglob(current_exe.name):
                    if candidate.is_file():
                        src_dir = candidate.parent
                        break
                sh_script = (
                    "#!/bin/sh\n"
                    "sleep 2\n"
                    f'cp -rf "{src_dir}/." "{app_dir}/"\n'
                    f'chmod +x "{current_exe}"\n'
                    f'nohup "{current_exe}" >/dev/null 2>&1 &\n'
                    'rm -f "$0"\n'
                )
                sh_path.write_text(sh_script, encoding="utf-8")
                os.chmod(sh_path, 0o755)
                subprocess.Popen(["/bin/sh", str(sh_path)], start_new_session=True)
                self.state.status = "updated"
                self.state.message = "Replacing Linux portable bundle and restarting..."
                if shutdown_cb:
                    shutdown_cb()
                return self.state.to_dict()
        except Exception as exc:
            self.state.status = "error"
            self.state.message = f"Failed to launch updater: {exc}"
        return self.state.to_dict()
