cask "edifier-desktop" do
  version "2.0.0"
  sha256 :no_check

  url "https://github.com/Droid567492/EdifierDesktop/releases/download/v#{version}/EdifierDesktop-v#{version}-macos-universal.dmg"
  name "Edifier Desktop"
  desc "Unofficial desktop controller for Edifier M60 and M90 speakers over BLE & USB-C"
  homepage "https://github.com/Droid567492/EdifierDesktop"

  depends_on macos: ">= :monterey"

  app "Edifier Desktop.app"

  postflight do
    # Ad-hoc signed build (zero Apple Developer fee): clear Gatekeeper quarantine flag
    system_command "/usr/bin/xattr",
                   args: ["-dr", "com.apple.quarantine", "#{appdir}/Edifier Desktop.app"],
                   sudo: false
  end

  zap trash: [
    "~/Library/Application Support/com.Droid567492.EdifierDesktop",
    "~/Library/Application Support/com.droid567492.edifierdesktop",
    "~/Library/Application Support/EdifierDesktop",
    "~/Library/Caches/com.droid567492.edifierdesktop",
    "~/Library/Caches/EdifierDesktop",
    "~/Library/WebKit/com.droid567492.edifierdesktop",
    "~/Library/LaunchAgents/com.droid567492.edifierdesktop.plist",
    "~/Library/Preferences/com.droid567492.edifierdesktop.plist",
  ]
end
