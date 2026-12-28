# Helping Add Support for Another Edifier Speaker

Want **Edifier Desktop** to support your speaker model (e.g., MR4, MR5, QR65, G2000, S1000MKII, etc.)? **No programming experience is required!**

Because we don't physically own every Edifier speaker, community contributions of device details, captures, and testing are what make adding new models possible. Pick whichever option matches how much time you have:

---

## Option 1 — Share Advertised BLE & USB IDs (2 minutes, easiest)

Even basic scan details let us see whether your speaker uses a ConneX-compatible protocol or a different chip/service layout.

1. Make sure your speaker is powered on and **closed out of the official EDIFIER ConneX app** on your phone (speakers allow only one BLE connection at a time).
2. In **Edifier Desktop**:
   - Open **Connect** and check **Show unnamed / all BLE devices** -> **Rescan**.
   - Note the advertised device name and any listed **Service UUIDs** / address.
   - *(Tip — Diagnostics mode)* In **Edifier Desktop v2**, turn on **Diagnostics** (3-dot menu -> Diagnostics) to reveal a 1-click **Copy BLE Scan Diagnostics for GitHub** button inside both the Connect modal and the Diagnostics drawer.
   - *(Optional, Python)* If you have Python and `bleak` installed, you can run the read-only `python tools/enumerate_gatt.py` helper to save a `gatt_dump.txt` snapshot of your speaker's GATT services and query replies.
   - *(Optional, mobile)* On Android/iOS you can also use **nRF Connect for Mobile**, tap **Scan**, and copy/screenshot the **Device Name**, **Service UUIDs**, and **Manufacturer Data** (look for company ID `0x07E0` / `2016` or similar).
3. If your speaker also connects via **USB-C**:
   - **Windows**: Open *Device Manager* -> *Sound, video and game controllers* (or *Audio inputs and outputs*) -> speaker *Properties* -> *Details* -> *Hardware Ids* (`VID_XXXX&PID_XXXX`).
   - **Linux**: Run `lsusb | grep -i edifier` (Edifier's VID is `2d99`).
   - **macOS**: Run `system_profiler SPUSBDataType | grep -A 8 -i edifier`.

---

## Option 2 — Capture an Android Bluetooth HCI Snoop Log (5 minutes, best for full control support)

If your speaker works with the official **EDIFIER ConneX** (or **Edifier Connect**) Android app, a 1-minute Bluetooth capture lets us decode volume, input codes, EQ bands, lighting, and extras accurately.

1. On your Android phone, open **Settings -> About phone** and tap **Build number** 7 times to enable **Developer options**.
2. Open **Settings -> System -> Developer options** and enable **Bluetooth HCI snoop log** (some phones require toggling Bluetooth Off -> On once afterwards).
3. Turn off any nearby unneeded Bluetooth audio/wearable devices (optional, just keeps the log cleaner).
4. Open **EDIFIER ConneX**, connect to your speaker, and perform one clean change at a time, noting the order:
   - Change **Volume** (e.g., to 10, then 5, then Mute)
   - Switch through each **Input** (Bluetooth, USB-C, Optical, AUX, etc.)
   - Switch **EQ presets** and move one **Custom EQ** band up/down
   - Toggle any **device-specific extras** (lighting, sub-out, multipoint, power-save, codecs)
5. Turn **Bluetooth HCI snoop log** back **Off** and export the log:
   - Using ADB on a PC: `adb bugreport bugreport.zip` (inside the zip, look for `FS/data/misc/bluetooth/logs/btsnoop_hci.log` or `btsnoop_hci.cfa`).
   - Or on some Samsung/OnePlus/Pixel phones, share the Bluetooth logs from *Developer options* -> *Take bug report* / *Report logs*.
   - You can inspect it in **Wireshark** (filtering `btatt && bluetooth.addr == <speaker_mac>`) to trim out unrelated traffic before uploading if you prefer.

> **Privacy note:** A Bluetooth HCI snoop log records Bluetooth traffic while enabled. Avoid capturing unrelated Bluetooth keyboards/devices if possible, or filter to only the speaker's MAC packets in Wireshark before sharing.

---

## Option 3 — Test Preview Builds on Your Hardware

Once a draft protocol mapping is ready, we'll post a test build or branch update on your issue so you can verify volume scaling, input switching, EQ sliders, and live sync on your real speaker.

---

## Where to Submit

- **Request support / share captures**: Open a **[Device Support Request](https://github.com/Droid567492/EdifierDesktop/issues/new?template=device_support.yml)** issue.
- **Ask questions or vote on models**: Join **[GitHub Discussions](https://github.com/Droid567492/EdifierDesktop/discussions)**.
