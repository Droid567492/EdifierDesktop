"""Tests for GitHub release auto-updater, version comparison, and repo-move detection."""

from __future__ import annotations

import httpx
import pytest

from backend.updater import (
    UpdateManager,
    detect_linux_package_mode,
    is_newer_version,
    parse_sha256sums,
    parse_version,
    select_release_asset,
)


def test_version_parsing_and_comparison() -> None:
    assert parse_version("v1.2.0") == (1, 2, 0)
    assert parse_version("1.10.2") == (1, 10, 2)
    assert is_newer_version("v1.2.0", "1.1.0") is True
    assert is_newer_version("v1.1.0", "1.1.0") is False
    assert is_newer_version("v1.0.9", "1.1.0") is False


def test_asset_selection_windows_and_linux() -> None:
    assets = [
        {"name": "EdifierDesktop-v1.3.0-win64-setup.exe", "browser_download_url": "u1"},
        {"name": "EdifierDesktop-v1.3.0-win64-portable.exe", "browser_download_url": "u2"},
        {"name": "edifier-desktop_1.3.0_amd64.deb", "browser_download_url": "u3"},
        {"name": "edifier-desktop-1.3.0-1-x86_64.pkg.tar.zst", "browser_download_url": "u6"},
        {"name": "edifier-desktop-v1.3.0-linux-x86_64.tar.gz", "browser_download_url": "u4"},
        {"name": "edifier-desktop-1.3.0-1.x86_64.rpm", "browser_download_url": "u5"},
    ]

    assert select_release_asset(assets, "win32", "windows_installer")["name"].endswith("setup.exe")
    assert select_release_asset(assets, "win32", "windows_portable")["name"].endswith("portable.exe")
    assert select_release_asset(assets, "linux", "linux_deb")["name"] == "edifier-desktop_1.3.0_amd64.deb"
    assert select_release_asset(assets, "linux", "linux_rpm")["name"] == "edifier-desktop-1.3.0-1.x86_64.rpm"
    assert (
        select_release_asset(assets, "linux", "linux_arch")["name"]
        == "edifier-desktop-1.3.0-1-x86_64.pkg.tar.zst"
    )
    # Portable must never pick the Arch .pkg.tar.zst even though it contains ".tar."
    assert (
        select_release_asset(assets, "linux", "linux_portable")["name"]
        == "edifier-desktop-v1.3.0-linux-x86_64.tar.gz"
    )

    # Legacy filenames from <= v1.2.0 still match cleanly
    legacy_assets = [
        {"name": "EdifierM60Control-v1.2.0-win64-setup.exe", "browser_download_url": "l1"},
        {"name": "EdifierM60Control-v1.2.0-win64-portable.exe", "browser_download_url": "l2"},
        {"name": "edifier-m60-control_1.2.0_amd64.deb", "browser_download_url": "l3"},
        {"name": "edifier-m60-control-v1.2.0-linux-x86_64.tar.gz", "browser_download_url": "l4"},
    ]
    assert select_release_asset(legacy_assets, "win32", "windows_installer")["name"].endswith("setup.exe")
    assert select_release_asset(legacy_assets, "win32", "windows_portable")["name"].endswith("portable.exe")
    assert select_release_asset(legacy_assets, "linux", "linux_deb")["name"].endswith(".deb")
    assert select_release_asset(legacy_assets, "linux", "linux_portable")["name"].endswith(".tar.gz")

    # Fallback to portable when a native package is missing from a release
    only_portable = [a for a in assets if a["name"].endswith("linux-x86_64.tar.gz")]
    for mode in ("linux_deb", "linux_rpm", "linux_arch"):
        assert select_release_asset(only_portable, "linux", mode)["name"].endswith(
            "linux-x86_64.tar.gz"
        )


def test_detect_install_mode_linux_markers(tmp_path, monkeypatch) -> None:
    for mode in ("linux_deb", "linux_rpm", "linux_arch"):
        (tmp_path / ".install-method").write_text(f"{mode}\n", encoding="utf-8")
        assert detect_linux_package_mode(tmp_path) == mode

    # Without a marker, fall back to the available package manager
    (tmp_path / ".install-method").unlink()
    import backend.updater as upd

    def fake_which(tools: set[str]):
        return lambda name: f"/usr/bin/{name}" if name in tools else None

    monkeypatch.setattr(upd.shutil, "which", fake_which({"pacman"}))
    assert detect_linux_package_mode(tmp_path) == "linux_arch"
    monkeypatch.setattr(upd.shutil, "which", fake_which({"dnf", "rpm"}))
    assert detect_linux_package_mode(tmp_path) == "linux_rpm"
    monkeypatch.setattr(upd.shutil, "which", fake_which({"dpkg", "apt-get"}))
    assert detect_linux_package_mode(tmp_path) == "linux_deb"


@pytest.mark.asyncio
async def test_check_updates_available_and_up_to_date() -> None:
    def handler(request: httpx.Request) -> httpx.Response:
        return httpx.Response(
            200,
            json={
                "tag_name": "v1.3.0",
                "html_url": "https://github.com/Droid567492/EdifierDesktop/releases/tag/v1.3.0",
                "body": "Release notes",
                "assets": [
                    {
                        "name": "EdifierDesktop-v1.3.0-win64-portable.exe",
                        "browser_download_url": "https://example.com/win.exe",
                        "size": 12345,
                    },
                    {
                        "name": "edifier-desktop-v1.3.0-linux-x86_64.tar.gz",
                        "browser_download_url": "https://example.com/linux.tar.gz",
                        "size": 23456,
                    },
                ],
            },
        )

    mgr = UpdateManager(current_version="1.1.0")
    async with httpx.AsyncClient(transport=httpx.MockTransport(handler)) as client:
        st = await mgr.check_for_updates(client=client)
    assert st["status"] == "update_available"
    assert st["latest_version"] == "1.3.0"
    assert st["asset_url"] is not None

    mgr_same = UpdateManager(current_version="1.3.0")
    async with httpx.AsyncClient(transport=httpx.MockTransport(handler)) as client:
        st_same = await mgr_same.check_for_updates(client=client)
    assert st_same["status"] == "up_to_date"


@pytest.mark.asyncio
async def test_check_updates_detects_repo_redirect_and_404() -> None:
    # 301 redirect -> repo_moved
    def redirect_handler(_req: httpx.Request) -> httpx.Response:
        return httpx.Response(
            301,
            headers={"Location": "https://api.github.com/repositories/999999/releases/latest"},
        )

    mgr = UpdateManager(current_version="1.1.0")
    async with httpx.AsyncClient(
        transport=httpx.MockTransport(redirect_handler), follow_redirects=False
    ) as client:
        st = await mgr.check_for_updates(client=client)
    assert st["status"] == "repo_moved"
    assert "Edifier Desktop" in st["message"]
    assert st["repo_search_url"].startswith("https://github.com/search")

    # 200 whose html_url points to a renamed repo -> repo_moved
    def renamed_handler(_req: httpx.Request) -> httpx.Response:
        return httpx.Response(
            200,
            json={
                "tag_name": "v1.2.0",
                "html_url": "https://github.com/Droid567492/RenamedRepo/releases/tag/v1.2.0",
                "assets": [],
            },
        )

    async with httpx.AsyncClient(transport=httpx.MockTransport(renamed_handler)) as client:
        st2 = await mgr.check_for_updates(client=client)
    assert st2["status"] == "repo_moved"

    # 404 -> repo_not_found
    def not_found_handler(_req: httpx.Request) -> httpx.Response:
        return httpx.Response(404, json={"message": "Not Found"})

    async with httpx.AsyncClient(transport=httpx.MockTransport(not_found_handler)) as client:
        st3 = await mgr.check_for_updates(client=client)
    assert st3["status"] == "repo_not_found"
    assert "Edifier Desktop" in st3["message"]


def test_parse_sha256sums() -> None:
    digest_a = "a" * 64
    digest_b = "B" * 64
    manifest = (
        "# release hashes\n"
        f"{digest_a}  EdifierDesktop-v1.4.1-win64-setup.exe\n"
        f"{digest_b} *dist/edifier-desktop_1.4.1_amd64.deb\n"
    )
    assert parse_sha256sums(manifest, "EdifierDesktop-v1.4.1-win64-setup.exe") == digest_a
    assert parse_sha256sums(manifest, "edifier-desktop_1.4.1_amd64.deb") == "b" * 64
    assert parse_sha256sums(manifest, "other.exe") is None


@pytest.mark.asyncio
async def test_apply_update_rejects_sha256_mismatch(tmp_path, monkeypatch) -> None:
    monkeypatch.setattr("backend.updater._update_cache_dir", lambda: tmp_path)
    monkeypatch.setattr("backend.updater.detect_install_mode", lambda: "windows_portable")

    mgr = UpdateManager(current_version="1.4.0")
    mgr.state.status = "update_available"
    mgr.state.install_mode = "windows_portable"
    mgr.state.asset_name = "EdifierDesktop-v1.4.1-win64-portable.exe"
    mgr.state.asset_url = "https://example.invalid/app.exe"
    mgr._checksums_url = "https://example.invalid/SHA256SUMS.txt"

    def handler(req: httpx.Request) -> httpx.Response:
        if req.url.path.endswith("SHA256SUMS.txt"):
            return httpx.Response(
                200,
                text=("0" * 64) + "  EdifierDesktop-v1.4.1-win64-portable.exe\n",
            )
        return httpx.Response(200, content=b"tampered-binary-payload")

    real_async_client = httpx.AsyncClient

    def patched_client(**kwargs):
        kwargs["transport"] = httpx.MockTransport(handler)
        return real_async_client(**kwargs)

    monkeypatch.setattr("backend.updater.httpx.AsyncClient", patched_client)
    st = await mgr.apply_update()
    assert st["status"] == "error"
    assert "checksum mismatch" in (st["message"] or "").lower()
    assert not (tmp_path / "EdifierDesktop-v1.4.1-win64-portable.exe").exists()
