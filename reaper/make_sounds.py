"""Packs the built-in sounds as Reaper FX chains: make_sounds.py <exported sounds> <FXChains folder>

The exported sounds come from the ignored test `export_sounds` in src/presets.rs.
"""

import base64
import json
import pathlib
import struct
import sys

PLUGIN = '<VST "VST3: Mercy Suite (Mercy)" "Mercy Suite.vst3" 0 "" 1265739382{4569676874666F6C644D756C74694678} ""'
# Reaper's own header: the plugin's id and which track channels reach which pins. The guitar has
# four, as the vocoder's voice comes in on 3 and 4, and plays on two.
HEADER = struct.pack("<2I", 0x4B71A676, 0xFEED5EEE)
PINS = "04000000 0100000000000000 0200000000000000 0400000000000000 0800000000000000"
PINS += "02000000 0100000000000000 0200000000000000"


def lines(data, width=96):
    for at in range(0, len(data), width):
        yield base64.b64encode(data[at : at + width]).decode()


def chain(state):
    body = struct.pack("<2I", len(state), 1) + state + bytes(8)
    head = HEADER + bytes.fromhex(PINS) + struct.pack("<3I", len(body), 1, 0x0010FFFF)
    parts = [PLUGIN, *("  " + line for line in lines(head)), *("  " + line for line in lines(body)), "  AAAQAAAA", ">"]
    return "\r\n".join(["BYPASS 0 0 0", *parts, "WAK 0 0", ""])


def main(source, target):
    count = 0
    for path in sorted(pathlib.Path(source).glob("*.txt")):
        bank, name, _about, state = path.read_text(encoding="utf-8").split("\n", 3)
        fields = json.loads(state)
        # A loaded sound goes straight to its effects, not to the page for new plugins.
        fields["fields"].pop("new", None)
        folder = pathlib.Path(target) / "Mercy Suite" / bank
        folder.mkdir(parents=True, exist_ok=True)
        data = json.dumps(fields, separators=(",", ":"), ensure_ascii=False).encode()
        (folder / f"{name}.RfxChain").write_text(chain(data), encoding="utf-8", newline="")
        count += 1
    print(count, "sounds")


main(*sys.argv[1:])
