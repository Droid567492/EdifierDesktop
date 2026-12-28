"""Enumerate an Edifier speaker's BLE GATT table (e.g. MR3) and probe it safely.

Usage (Windows, speaker on, EDIFIER ConneX phone app closed):
    pip install bleak
    python tools/enumerate_gatt.py                 # scan, pick a device
    python tools/enumerate_gatt.py AA:BB:CC:DD:EE:FF
Output is printed and saved to gatt_dump.txt. Only read-only queries are sent.
"""
import asyncio
import sys

from bleak import BleakClient, BleakScanner

EDIFIER_MFR_ID = 0x07E0
NOTIFY_SUFFIX = "48090001"
WRITE_SUFFIX = "48090002"
# Read-only queries: capabilities, firmware, name, classic MAC, input, volume, EQ preset
QUERY_OPCODES = [0xD8, 0xC6, 0xC9, 0xC8, 0x61, 0x66, 0xD5]

OUT: list[str] = []


def log(msg: str = "") -> None:
    print(msg)
    OUT.append(msg)


def frame(opcode: int, magic: int = 0xEC) -> bytes:
    body = bytes([0xAA, magic, opcode, 0, 0])
    return body + bytes([sum(body) & 0xFF])


async def pick_device() -> str:
    log("Scanning 8s...")
    found = await BleakScanner.discover(timeout=8.0, return_adv=True)
    rows = sorted(found.values(), key=lambda p: -(p[1].rssi or -999))
    cands = []
    for dev, adv in rows:
        name = adv.local_name or dev.name or ""
        if "edifier" in name.lower() or EDIFIER_MFR_ID in (adv.manufacturer_data or {}) or "mr" in name.lower():
            cands.append((dev, adv))
    if not cands:
        cands = rows[:15]
        log("No obvious Edifier device; listing strongest devices.")
    for i, (dev, adv) in enumerate(cands):
        mfr = {hex(k): bytes(v).hex() for k, v in (adv.manufacturer_data or {}).items()}
        log(f"[{i}] {dev.address} name={adv.local_name or dev.name!r} rssi={adv.rssi} "
            f"uuids={adv.service_uuids} mfr={mfr}")
    idx = int(input("Pick index: ").strip() or 0)
    return cands[idx][0].address


async def main() -> None:
    addr = sys.argv[1] if len(sys.argv) > 1 else await pick_device()
    log(f"Connecting to {addr}...")
    async with BleakClient(addr, timeout=20.0) as cli:
        notify_char = write_char = None
        for svc in cli.services:
            log(f"\nSERVICE {svc.uuid}  ({svc.description})")
            for ch in svc.characteristics:
                log(f"  CHAR {ch.uuid} handle={ch.handle} props={ch.properties}")
                if ch.uuid.startswith(NOTIFY_SUFFIX):
                    notify_char = ch
                if ch.uuid.startswith(WRITE_SUFFIX):
                    write_char = ch
                if "read" in ch.properties:
                    try:
                        log(f"    value={bytes(await cli.read_gatt_char(ch)).hex(' ')}")
                    except Exception as e:
                        log(f"    read failed: {e}")
                for d in ch.descriptors:
                    log(f"    DESC {d.uuid}")
        if not (notify_char and write_char):
            log("\nNo 48090001/48090002 characteristics found: MR3 may use a different protocol.")
            return

        def on_notify(_s, data: bytearray) -> None:
            log(f"  <- {bytes(data).hex(' ').upper()}")

        await cli.start_notify(notify_char, on_notify)
        log("\nProbing (read-only queries):")
        for op in QUERY_OPCODES:
            f = frame(op)
            log(f"  -> {f.hex(' ').upper()}")
            await cli.write_gatt_char(write_char, f, response="write" in write_char.properties)
            await asyncio.sleep(1.0)
        await cli.stop_notify(notify_char)
    with open("gatt_dump.txt", "w", encoding="utf-8") as fh:
        fh.write("\n".join(OUT))
    log("\nSaved gatt_dump.txt")


if __name__ == "__main__":
    asyncio.run(main())
