# RPM spec for Edifier Desktop Control (Fedora, RHEL/Alma/Rocky, openSUSE).
# Built from a pre-staged PyInstaller bundle by installer/linux/build_rpm.sh:
#   rpmbuild -bb --define "app_version X.Y.Z" --define "stagedir /abs/path" ...

# PyInstaller bundles ship their own pre-built ELF/.so files: never strip,
# split debuginfo, byte-compile, or auto-scan them for dependencies.
%global debug_package %{nil}
%global __strip /bin/true
%global _build_id_links none
%global __os_install_post %{nil}

Name:           edifier-desktop
Version:        %{app_version}
Release:        1
Summary:        Desktop controller for Edifier M60 / M90 speakers over BLE and USB-C
License:        MIT
URL:            https://github.com/Droid567492/EdifierDesktop
AutoReqProv:    no
Requires:       bluez
Recommends:     gtk3
Recommends:     pipewire-pulseaudio
Obsoletes:      edifier-m60-control < %{app_version}
Provides:       edifier-m60-control = %{app_version}

%description
Unofficial desktop control app for Edifier M60 and M90 speakers: hardware
volume, input source, 6/9-band custom EQ, Sub Out, multipoint, power-save,
smart light, LDAC, AVRCP, and USB-C audio control. Built using AI assistance.
Not affiliated with or endorsed by Edifier.

%prep

%build

%install
mkdir -p %{buildroot}/opt/edifier-desktop %{buildroot}%{_bindir}
cp -a %{stagedir}/opt/edifier-desktop/. %{buildroot}/opt/edifier-desktop/
ln -sf /opt/edifier-desktop/edifier-desktop %{buildroot}%{_bindir}/edifier-desktop
install -Dm644 %{stagedir}/edifier-desktop.desktop %{buildroot}%{_datadir}/applications/edifier-desktop.desktop
install -Dm644 %{stagedir}/edifier-desktop.png %{buildroot}%{_datadir}/icons/hicolor/256x256/apps/edifier-desktop.png
install -Dm644 %{stagedir}/LICENSE %{buildroot}%{_datadir}/licenses/edifier-desktop/LICENSE

%post
update-desktop-database -q %{_datadir}/applications >/dev/null 2>&1 || :
gtk-update-icon-cache -q -t -f %{_datadir}/icons/hicolor >/dev/null 2>&1 || :

%postun
update-desktop-database -q %{_datadir}/applications >/dev/null 2>&1 || :
gtk-update-icon-cache -q -t -f %{_datadir}/icons/hicolor >/dev/null 2>&1 || :

%files
/opt/edifier-desktop
%{_bindir}/edifier-desktop
%{_datadir}/applications/edifier-desktop.desktop
%{_datadir}/icons/hicolor/256x256/apps/edifier-desktop.png
%license %{_datadir}/licenses/edifier-desktop/LICENSE
