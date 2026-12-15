import type { BleState, ScannedDevice, UsbState } from './types'

export async function copyTextToClipboard(text: string): Promise<boolean> {
  if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text)
      return true
    } catch {
      // fall through to execCommand fallback (e.g. WebKitGTK)
    }
  }

  if (typeof document === 'undefined') {
    return false
  }

  const textarea = document.createElement('textarea')
  textarea.value = text
  textarea.setAttribute('readonly', '')
  textarea.style.position = 'fixed'
  textarea.style.left = '-9999px'
  textarea.style.top = '-9999px'
  document.body.appendChild(textarea)
  textarea.select()
  let copied = false
  try {
    copied = document.execCommand('copy')
  } catch {
    copied = false
  }
  document.body.removeChild(textarea)
  return copied
}

export function formatBleScanDiagnosticsMarkdown(opts: {
  devices: ScannedDevice[]
  appVersion?: string | null
  platform?: string | null
  ble?: BleState | null
  usb?: UsbState | null
}): string {
  const { devices, appVersion, platform, ble, usb } = opts
  const lines: string[] = [
    '### Edifier Desktop BLE Scan Diagnostics',
    `- **App Version:** ${appVersion || 'unknown'}`,
    `- **Platform:** ${platform || 'unknown'}`,
  ]

  if (usb?.usb_hardware_present || usb?.usb_vid_pid || usb?.device_name || usb?.usb_pnp_name) {
    lines.push(
      `- **USB-C Audio:** \`${usb.usb_vid_pid || 'n/a'}\` (${usb.device_name || usb.usb_pnp_name || 'endpoint not matched'})`,
    )
  }

  if (ble?.connected) {
    lines.push(
      `- **Connected Speaker:** ${ble.device_name || 'unknown'} (model: \`${ble.model}\`, BLE: \`${ble.address || 'n/a'}\`, Classic MAC: \`${ble.classic_mac || 'n/a'}\`, FW: \`${ble.firmware || 'n/a'}\`)`,
    )
    if (ble.capabilities?.raw_hex) {
      lines.push(`- **Capabilities (0xD8):** \`${ble.capabilities.raw_hex}\``)
    }
  }

  lines.push('')
  lines.push(`**Scanned Peripherals (${devices.length}):**`)

  if (devices.length === 0) {
    lines.push('- *(No peripherals returned by last BLE scan)*')
  } else {
    for (const dev of devices) {
      const mfrEntries = Object.entries(dev.manufacturer_data ?? {}).sort(([a], [b]) =>
        a.localeCompare(b),
      )
      const uuidText =
        dev.service_uuids.length > 0
          ? dev.service_uuids.map((u) => `\`${u}\``).join(', ')
          : '*(none)*'
      const mfrText =
        mfrEntries.length > 0
          ? mfrEntries.map(([id, hex]) => `\`${id}\`: \`${hex}\``).join(', ')
          : '*(none)*'

      lines.push(
        `- **${dev.name || '(Unnamed)'}** — Address: \`${dev.address}\` | RSSI: ${dev.rssi ?? 'n/a'} dBm | Edifier: \`${dev.is_edifier}\`${dev.model ? ` | Model: \`${dev.model}\`` : ''}`,
      )
      lines.push(`  - Service UUIDs: ${uuidText}`)
      lines.push(`  - Manufacturer Data: ${mfrText}`)
    }
  }

  return lines.join('\n')
}
